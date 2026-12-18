#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    CodeVerified, Entity, EntityId, Evidence, Fact, Kind, KindId, Published, RelationSchema,
    Source, Triple,
};
use vg_store::Store;

const VG: &str = env!("CARGO_BIN_EXE_vg");

fn put_fake_claude_first_on_path() -> std::ffi::OsString {
    static PATH: std::sync::OnceLock<std::ffi::OsString> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fake-claude");
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("claude");
        if !script.exists() {
            let temp = folder.join(format!("claude.{}", std::process::id()));
            std::fs::write(&temp, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
            std::fs::rename(&temp, &script).unwrap();
        }
        let rest = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(std::iter::once(folder).chain(std::env::split_paths(&rest))).unwrap()
    })
    .clone()
}

fn run_vg(project: &Path, args: &[&str]) -> String {
    let output = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("PATH", put_fake_claude_first_on_path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn make_evidence(quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/services.md".into(),
        },
        quote: quote.into(),
    }
}

fn add_term(store: &Store, name: &str, kind: Option<&str>, quote: &str) {
    store
        .publish_entity(&Published::wrap_verified(
            Entity {
                id: EntityId::make(name).unwrap(),
                label: name.into(),
                aliases: vec![],
                kinds: kind
                    .map(|kind| KindId::make(kind).unwrap())
                    .into_iter()
                    .collect(),
                anchors: vec![],
                evidence: make_evidence(quote),
                merged_into: None,
            },
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn add_fact(store: &Store, subject: &str, predicate: &str, object: &str) {
    let statement = format!("{subject} {predicate} {object}");
    let fact = Fact::make_from_triple(
        Triple {
            subject: EntityId::make(subject).unwrap(),
            predicate: predicate.into(),
            object: EntityId::make(object).unwrap(),
        },
        statement.clone(),
        make_evidence(&format!("{statement}.")),
    )
    .unwrap();
    store
        .publish_fact(&Published::wrap_verified(
            fact,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn make_project() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    run_vg(dir.path(), &["setup"]);
    let store = Store::open(dir.path());
    for kind in ["service", "team", "database"] {
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: KindId::make(kind).unwrap(),
                label: kind.into(),
                description: format!("A {kind}."),
                parent: None,
            }))
            .unwrap();
    }
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make(
                "owns",
                &KindId::make("team").unwrap(),
                &KindId::make("service").unwrap(),
            )
            .unwrap(),
        ))
        .unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/services.md"),
        "payments team owns billing-api.\nbilling-api uses postgres.\nThe invoice service reads pg.\n",
    )
    .unwrap();
    add_term(
        &store,
        "billing-api",
        Some("service"),
        "payments team owns billing-api.",
    );
    add_term(
        &store,
        "invoice service",
        None,
        "The invoice service reads pg.",
    );
    add_term(
        &store,
        "payments team",
        Some("team"),
        "payments team owns billing-api.",
    );
    add_term(&store, "postgres", None, "billing-api uses postgres.");
    add_term(&store, "pg", None, "The invoice service reads pg.");
    add_fact(&store, "payments team", "owns", "billing-api");
    add_fact(&store, "billing-api", "uses", "postgres");
    add_fact(&store, "invoice service", "reads", "pg");
    (dir, store)
}

struct Review {
    child: Child,
    stdin: Option<ChildStdin>,
    port: u16,
    token: String,
}

struct Answer {
    status: u16,
    body: String,
}

impl Answer {
    fn parse_json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not json: {}", self.body))
    }
}

impl Review {
    fn open(project: &Path) -> Self {
        let mut child = Command::new(VG)
            .args(["review", "open", "--no-browser"])
            .current_dir(project)
            .env("VG_PERSONAL_DIR", project.join("no-personal"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().rsplit(' ').next().unwrap().to_owned();
        let rest = address.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, token) = rest.split_once("/?t=").unwrap();
        Self {
            stdin: child.stdin.take(),
            child,
            port: port.parse().unwrap(),
            token: token.to_owned(),
        }
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        host: &str,
        token: Option<&str>,
        body: &str,
    ) -> Answer {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let token = token.map_or_else(String::new, |token| format!("X-Token: {token}\r\n"));
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{token}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        Answer {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            body: body.to_owned(),
        }
    }

    fn format_host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn correct(&self, body: &Value) -> Answer {
        self.send(
            "POST",
            "/corrections",
            &self.format_host(),
            Some(&self.token),
            &body.to_string(),
        )
    }

    fn take_back(&self, id: u64) -> Answer {
        self.send(
            "DELETE",
            &format!("/corrections/{id}"),
            &self.format_host(),
            Some(&self.token),
            "",
        )
    }

    fn close(mut self) -> String {
        writeln!(self.stdin.take().unwrap()).unwrap();
        let mut rest = String::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut rest)
            .unwrap();
        assert!(self.child.wait().unwrap().success());
        rest
    }
}

impl Drop for Review {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn make_edge(source: &str, predicate: &str, target: &str) -> Value {
    json!({ "subject": source, "predicate": predicate, "object": target })
}

fn list_fact_ids(store: &Store) -> Vec<String> {
    store
        .load()
        .unwrap()
        .facts
        .iter()
        .map(|fact| fact.id.to_string())
        .collect()
}

fn find_kind_of(store: &Store, name: &str) -> Option<String> {
    let ontology = store.load().unwrap();
    ontology
        .find_kind_of(&EntityId::make(name).unwrap())
        .map(ToString::to_string)
}

fn read_judgments(store: &Store) -> Vec<String> {
    store
        .read_judgments()
        .unwrap()
        .iter()
        .map(|judgment| {
            format!(
                "{} {} {}",
                judgment.by.read_text(),
                judgment.action,
                judgment.target
            )
        })
        .collect()
}

#[test]
fn the_file_to_read_is_one_page_that_loads_nothing_and_cannot_edit() {
    let (dir, _store) = make_project();
    let out = run_vg(dir.path(), &["view"]);
    assert!(out.contains("graph.html"), "{out}");
    let page = std::fs::read_to_string(dir.path().join(".vg/cache/graph.html")).unwrap();
    for needed in [
        "payments team owns billing-api.",
        "\"kinds\":[",
        "\"relation_definitions\":[",
        "\"from\":\"team\"",
        "<canvas id=\"c\">",
    ] {
        assert!(page.contains(needed), "{needed} is missing");
    }
    for unwanted in ["\"edit\":", "http://", "https://", "<link", "src="] {
        assert!(!page.contains(unwanted), "{unwanted} is in the page");
    }
    let tracked = std::fs::read_to_string(dir.path().join(".vg/.gitignore")).unwrap();
    assert!(tracked.contains("cache/"));
}

#[test]
fn the_review_page_is_served_only_with_its_token_and_only_to_this_computer() {
    let (dir, store) = make_project();
    let review = Review::open(dir.path());
    let host = review.format_host();
    assert_eq!(review.send("GET", "/", &host, None, "").status, 403);
    assert_eq!(review.send("GET", "/?t=wrong", &host, None, "").status, 403);
    let page = review.send("GET", &format!("/?t={}", review.token), &host, None, "");
    assert_eq!(page.status, 200);
    assert!(page.body.contains("\"edit\":{"), "no editing in the page");

    let reject = json!({ "action": "reject_term", "term": "pg" }).to_string();
    let without = review.send("POST", "/corrections", &host, None, &reject);
    assert_eq!(without.status, 403);
    let elsewhere = review.send(
        "POST",
        "/corrections",
        "evil.example:80",
        Some(&review.token),
        &reject,
    );
    assert_eq!(elsewhere.status, 403);
    assert!(
        store
            .load()
            .unwrap()
            .find_entity(&EntityId::make("pg").unwrap())
            .is_some()
    );
    assert!(read_judgments(&store).is_empty());
    assert!(review.close().contains("0 correction(s) are saved"));
}

#[test]
fn every_correction_changes_the_originals_is_recorded_and_can_be_taken_back() {
    let (dir, store) = make_project();
    let review = Review::open(dir.path());

    let kind =
        review.correct(&json!({ "action": "set_kind", "term": "postgres", "value": "database" }));
    assert_eq!(kind.status, 200, "{}", kind.body);
    assert_eq!(
        find_kind_of(&store, "postgres").as_deref(),
        Some("database")
    );
    assert_eq!(kind.parse_json()["corrections"][0]["id"], 1);

    let renamed = review
        .correct(&json!({ "action": "rename_term", "term": "postgres", "value": "PostgreSQL" }));
    assert_eq!(renamed.status, 200, "{}", renamed.body);
    let ontology = store.load().unwrap();
    let postgres = ontology
        .find_entity(&EntityId::make("postgres").unwrap())
        .unwrap();
    assert_eq!(postgres.label, "PostgreSQL");
    assert_eq!(postgres.aliases, vec!["postgres".to_owned()]);

    let merged = review.correct(
        &json!({ "action": "merge_terms", "term": "invoice service", "into": "billing-api" }),
    );
    assert_eq!(merged.status, 200, "{}", merged.body);
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology
            .find_raw_entity(&EntityId::make("invoice service").unwrap())
            .and_then(|entity| entity.merged_into.clone()),
        Some(EntityId::make("billing-api").unwrap())
    );
    let kept = ontology
        .find_entity(&EntityId::make("billing-api").unwrap())
        .unwrap();
    assert_eq!(kept.aliases, vec!["invoice service".to_owned()]);
    assert!(list_fact_ids(&store).contains(&"invoice-service-reads-pg".to_owned()));
    assert!(
        merged.parse_json()["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|fact| {
                fact["id"] == "invoice-service-reads-pg"
                    && fact["subject"] == "billing-api"
                    && fact["predicate"] == "reads"
                    && fact["object"] == "pg"
            })
    );

    let merged_twice =
        review.correct(&json!({ "action": "merge_terms", "term": "pg", "into": "PostgreSQL" }));
    assert_eq!(merged_twice.status, 200, "{}", merged_twice.body);
    assert!(list_fact_ids(&store).contains(&"invoice-service-reads-pg".to_owned()));
    assert!(
        merged_twice.parse_json()["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|fact| {
                fact["id"] == "invoice-service-reads-pg"
                    && fact["subject"] == "billing-api"
                    && fact["predicate"] == "reads"
                    && fact["object"] == "PostgreSQL"
            })
    );

    let confirmed = review.correct(&json!({
        "action": "confirm_fact", "fact": make_edge("billing-api", "uses", "PostgreSQL"),
    }));
    assert_eq!(confirmed.status, 200, "{}", confirmed.body);
    assert!(
        store
            .load()
            .unwrap()
            .facts
            .iter()
            .any(|fact| fact.confirmed)
    );

    let changed = review.correct(&json!({
        "action": "change_fact",
        "fact": make_edge("billing-api", "reads", "PostgreSQL"),
        "to": make_edge("billing-api", "writes to", "PostgreSQL"),
    }));
    assert_eq!(changed.status, 200, "{}", changed.body);
    let ids = list_fact_ids(&store);
    assert!(
        ids.contains(&"billing-api-writes-to-postgres".to_owned()),
        "{ids:?}"
    );
    assert!(!ids.contains(&"billing-api-reads-postgres".to_owned()));

    let no_quote = review.correct(&json!({
        "action": "add_fact", "fact": make_edge("payments team", "pages", "PostgreSQL"),
    }));
    assert_eq!(no_quote.status, 400);
    assert!(
        no_quote.parse_json()["error"]
            .as_str()
            .unwrap()
            .contains("evidence")
    );
    let added = review.correct(&json!({
        "action": "add_fact",
        "fact": make_edge("payments team", "pages", "PostgreSQL"),
        "quote": { "document": "docs/services.md", "quote": "billing-api uses postgres." },
    }));
    assert_eq!(added.status, 200, "{}", added.body);
    assert!(list_fact_ids(&store).contains(&"payments-team-pages-postgres".to_owned()));

    let rejected = review.correct(&json!({
        "action": "reject_fact", "fact": make_edge("payments team", "owns", "billing-api"),
    }));
    assert_eq!(rejected.status, 200, "{}", rejected.body);
    assert!(!list_fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));
    assert!(
        vg_build::replay_rejections(&store)
            .unwrap()
            .facts
            .contains("payments-team-owns-billing-api")
    );

    let needed_later = review.take_back(2);
    assert_eq!(needed_later.status, 409);
    let refusal = needed_later.parse_json();
    assert_eq!(refusal["refused"], true);
    assert!(refusal["blocked_by"].as_str().is_some(), "{refusal}");
    assert!(
        refusal["error"]
            .as_str()
            .unwrap()
            .contains("merge_entities"),
        "{refusal}"
    );
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology.label_of(&EntityId::make("postgres").unwrap()),
        "PostgreSQL"
    );
    assert!(list_fact_ids(&store).contains(&"billing-api-writes-to-postgres".to_owned()));
    assert!(!list_fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));

    let first = review.take_back(1);
    assert_eq!(first.status, 200, "{}", first.body);
    assert_eq!(find_kind_of(&store, "postgres"), None);
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology.label_of(&EntityId::make("postgres").unwrap()),
        "PostgreSQL"
    );
    assert_eq!(
        ontology
            .find_raw_entity(&EntityId::make("invoice service").unwrap())
            .and_then(|entity| entity.merged_into.clone()),
        Some(EntityId::make("billing-api").unwrap())
    );
    assert!(list_fact_ids(&store).contains(&"billing-api-writes-to-postgres".to_owned()));
    assert!(!list_fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));
    assert_eq!(
        first.parse_json()["corrections"].as_array().unwrap().len(),
        7
    );

    let back = review.take_back(8);
    assert_eq!(back.status, 200, "{}", back.body);
    assert!(list_fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));
    assert!(
        !vg_build::replay_rejections(&store)
            .unwrap()
            .facts
            .contains("payments-team-owns-billing-api")
    );
    assert_eq!(
        back.parse_json()["corrections"].as_array().unwrap().len(),
        6
    );

    let gone = review.correct(&json!({ "action": "reject_term", "term": "payments team" }));
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(
        store
            .load()
            .unwrap()
            .find_entity(&EntityId::make("payments team").unwrap())
            .is_none()
    );
    assert!(
        !list_fact_ids(&store)
            .iter()
            .any(|id| id.starts_with("payments-team"))
    );

    let log = read_judgments(&store);
    for line in [
        "viewer set_kind postgres",
        "viewer rename_entity postgres",
        "viewer merge_entities invoice-service",
        "viewer confirm_fact billing-api-uses-postgres",
        "viewer add_fact billing-api-writes-to-postgres",
        "viewer reject_fact payments-team-owns-billing-api",
        "viewer undo payments-team-owns-billing-api",
        "viewer reject_entity payments-team",
    ] {
        assert!(
            log.iter().any(|entry| entry == line),
            "{line} is not in {log:#?}"
        );
    }
    let judged = store.read_judgments().unwrap();
    assert_eq!(
        judged
            .iter()
            .filter(|judgment| judgment.action == "rename_entity")
            .count(),
        1
    );
    assert!(review.close().contains("7 correction(s) are saved"));
}

#[test]
fn a_held_fact_is_shown_with_its_reason_and_a_person_can_publish_it() {
    let (dir, store) = make_project();
    add_fact(&store, "billing-api", "owns", "payments team");
    vg_build::settle_facts(&store).unwrap();
    let review = Review::open(dir.path());
    let page = review.send(
        "GET",
        &format!("/?t={}", review.token),
        &review.format_host(),
        None,
        "",
    );
    assert!(page.body.contains("\"state\":\"held\""));
    assert!(page.body.contains("the direction is reversed"));
    assert!(page.body.contains("\"direction\":false"));

    let confirmed = review.correct(&json!({
        "action": "confirm_fact", "fact": make_edge("billing-api", "owns", "payments team"),
    }));
    assert_eq!(confirmed.status, 200, "{}", confirmed.body);
    assert!(store.list_held_facts().unwrap().is_empty());
    assert!(list_fact_ids(&store).contains(&"billing-api-owns-payments-team".to_owned()));
    vg_build::settle_facts(&store).unwrap();
    assert!(store.list_held_facts().unwrap().is_empty());
}

#[test]
fn a_kind_a_person_names_waits_in_the_review_list_until_it_is_approved() {
    let (dir, store) = make_project();
    let review = Review::open(dir.path());

    let refused = review.correct(&json!({ "action": "set_kind", "term": "pg", "value": "store" }));
    assert_eq!(refused.status, 400, "{}", refused.body);

    let named =
        review.correct(&json!({ "action": "propose_kind", "term": "pg", "value": "store" }));
    assert_eq!(named.status, 200, "{}", named.body);
    assert_eq!(find_kind_of(&store, "pg"), None);
    let list = run_vg(dir.path(), &["review"]);
    assert!(
        list.contains("1. kind store") && list.contains("pg"),
        "{list}"
    );
    assert!(
        read_judgments(&store)
            .iter()
            .any(|entry| entry == "viewer propose_kind store")
    );

    let taken_back = review.take_back(1);
    assert_eq!(taken_back.status, 200, "{}", taken_back.body);
    assert!(store.list_proposals().unwrap().is_empty());

    let again =
        review.correct(&json!({ "action": "propose_kind", "term": "pg", "value": "store" }));
    assert_eq!(again.status, 200, "{}", again.body);
    review.close();
    run_vg(dir.path(), &["review"]);
    run_vg(dir.path(), &["review", "approve", "--all"]);
    assert_eq!(find_kind_of(&store, "pg").as_deref(), Some("store"));
}

fn find_definitions(store: &Store) -> Vec<String> {
    store
        .load()
        .unwrap()
        .relation_schemas
        .iter()
        .map(|definition| {
            format!(
                "{} {} {} [{}]",
                definition.from, definition.predicate, definition.to, definition.description
            )
        })
        .collect()
}

#[test]
fn a_kind_and_a_relation_definition_are_renamed_described_and_removed_in_the_viewer() {
    let (dir, store) = make_project();
    add_fact(&store, "billing-api", "owns", "payments team");
    vg_build::settle_facts(&store).unwrap();
    assert_eq!(store.list_held_facts().unwrap().len(), 1);
    let review = Review::open(dir.path());

    let taken =
        review.correct(&json!({ "action": "rename_kind", "kind": "service", "value": "team" }));
    assert_eq!(taken.status, 400, "{}", taken.body);

    let renamed = review
        .correct(&json!({ "action": "rename_kind", "kind": "service", "value": "Web Service" }));
    assert_eq!(renamed.status, 200, "{}", renamed.body);
    assert_eq!(
        find_kind_of(&store, "billing-api").as_deref(),
        Some("web-service")
    );
    assert_eq!(find_definitions(&store), vec!["team owns web-service []"]);
    let ontology = store.load().unwrap();
    assert!(
        !ontology
            .kinds
            .iter()
            .any(|kind| kind.id.read_text() == "service")
    );
    assert!(
        ontology
            .kinds
            .iter()
            .any(|kind| kind.label == "Web Service")
    );
    assert_eq!(store.list_held_facts().unwrap().len(), 1);

    let described = review.correct(&json!({
        "action": "describe_kind", "kind": "Web Service", "value": "A program that answers requests.",
    }));
    assert_eq!(described.status, 200, "{}", described.body);
    let page = described.parse_json();
    assert!(
        page["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|kind| kind["description"] == "A program that answers requests.")
    );

    let relation = json!({ "predicate": "owns", "from": "team", "to": "Web Service" });
    let renamed = review.correct(
        &json!({ "action": "rename_relation", "relation": relation, "value": "maintains" }),
    );
    assert_eq!(renamed.status, 200, "{}", renamed.body);
    assert_eq!(
        find_definitions(&store),
        vec!["team maintains web-service []"]
    );
    let ids = list_fact_ids(&store);
    assert!(
        ids.contains(&"payments-team-maintains-billing-api".to_owned()),
        "{ids:?}"
    );
    assert!(!ids.contains(&"payments-team-owns-billing-api".to_owned()));
    let held = store.list_held_facts().unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(
        held[0].fact.statement,
        "billing-api maintains payments team"
    );
    assert!(held[0].reversed);

    let relation = json!({ "predicate": "maintains", "from": "team", "to": "Web Service" });
    let described = review.correct(&json!({
        "action": "describe_relation", "relation": relation, "value": "The team answers for the service.",
    }));
    assert_eq!(described.status, 200, "{}", described.body);
    assert_eq!(
        find_definitions(&store),
        vec!["team maintains web-service [The team answers for the service.]"]
    );
    assert_eq!(
        described.parse_json()["relation_definitions"][0]["description"],
        "The team answers for the service."
    );

    let removed = review.correct(&json!({ "action": "remove_relation", "relation": relation }));
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert!(find_definitions(&store).is_empty());
    assert!(
        vg_build::replay_rejections(&store)
            .unwrap()
            .relations
            .contains("maintains-from-team-to-web-service")
    );
    assert!(store.list_held_facts().unwrap().is_empty());

    let back = review.take_back(5);
    assert_eq!(back.status, 200, "{}", back.body);
    assert_eq!(find_definitions(&store).len(), 1);
    assert_eq!(store.list_held_facts().unwrap().len(), 1);
    assert!(
        vg_build::replay_rejections(&store)
            .unwrap()
            .relations
            .is_empty()
    );

    let removed = review.correct(&json!({ "action": "remove_kind", "kind": "team" }));
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert_eq!(find_kind_of(&store, "payments team"), None);
    assert!(find_definitions(&store).is_empty());
    assert!(
        vg_build::replay_rejections(&store)
            .unwrap()
            .kinds
            .contains("team")
    );

    let first = review.take_back(1);
    assert_eq!(first.status, 409, "{}", first.body);
    let back = review.take_back(6);
    assert_eq!(back.status, 200, "{}", back.body);
    assert_eq!(
        find_kind_of(&store, "payments team").as_deref(),
        Some("team")
    );
    assert_eq!(find_definitions(&store).len(), 1);

    let log = read_judgments(&store);
    for line in [
        "viewer rename_kind service",
        "viewer describe_kind web-service",
        "viewer rename_relation owns-from-team-to-web-service",
        "viewer describe_relation maintains-from-team-to-web-service",
        "viewer remove_relation maintains-from-team-to-web-service",
        "viewer remove_kind team",
        "viewer undo team",
    ] {
        assert!(
            log.iter().any(|entry| entry == line),
            "{line} is not in {log:#?}"
        );
    }
    let shown = run_vg(dir.path(), &["frame"]);
    assert!(
        shown
            .contains("relation maintains: team -> web-service. The team answers for the service."),
        "{shown}"
    );
}

#[test]
fn a_fact_is_marked_as_replacing_another_in_the_viewer_and_that_is_taken_back() {
    let (dir, store) = make_project();
    add_term(&store, "mysql", None, "billing-api uses mysql.");
    add_fact(&store, "billing-api", "uses", "mysql");
    let review = Review::open(dir.path());
    let new = make_edge("billing-api", "uses", "postgres");
    let old = make_edge("billing-api", "uses", "mysql");

    let itself = review.correct(&json!({ "action": "replace_fact", "fact": new, "replaces": new }));
    assert_eq!(itself.status, 400, "{}", itself.body);

    let replaced =
        review.correct(&json!({ "action": "replace_fact", "fact": new, "replaces": old }));
    assert_eq!(replaced.status, 200, "{}", replaced.body);
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology
            .list_superseded()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        vec!["billing-api-uses-mysql"]
    );
    let facts = replaced.parse_json()["facts"].clone();
    let shown_old = facts
        .as_array()
        .unwrap()
        .iter()
        .find(|fact| fact["id"] == "billing-api-uses-mysql")
        .unwrap();
    assert_eq!(shown_old["superseded"], true);

    let the_other_way =
        review.correct(&json!({ "action": "replace_fact", "fact": old, "replaces": new }));
    assert_eq!(the_other_way.status, 400, "{}", the_other_way.body);
    assert!(
        read_judgments(&store)
            .iter()
            .any(|entry| entry == "viewer replace_fact billing-api-uses-postgres")
    );

    let back = review.take_back(1);
    assert_eq!(back.status, 200, "{}", back.body);
    assert!(store.load().unwrap().list_superseded().is_empty());
}

#[test]
fn corrections_of_an_earlier_review_can_be_taken_back_until_the_files_change_elsewhere() {
    let (dir, store) = make_project();
    let review = Review::open(dir.path());
    let kind =
        review.correct(&json!({ "action": "set_kind", "term": "postgres", "value": "database" }));
    assert_eq!(kind.status, 200, "{}", kind.body);
    let renamed =
        review.correct(&json!({ "action": "rename_term", "term": "pg", "value": "pgbouncer" }));
    assert_eq!(renamed.status, 200, "{}", renamed.body);
    review.close();
    assert!(dir.path().join(".vg/cache/review.json").is_file());

    let review = Review::open(dir.path());
    let page = review.send(
        "GET",
        &format!("/?t={}", review.token),
        &review.format_host(),
        None,
        "",
    );
    assert!(
        page.body.contains("\"action\":\"set_kind\""),
        "the earlier corrections are listed"
    );
    let back = review.take_back(1);
    assert_eq!(back.status, 200, "{}", back.body);
    assert_eq!(find_kind_of(&store, "postgres"), None);
    assert_eq!(
        store
            .load()
            .unwrap()
            .label_of(&EntityId::make("pg").unwrap()),
        "pgbouncer"
    );
    let closed = review.close();
    assert!(
        closed.contains("1 correction(s) are saved, 1 of them from before"),
        "{closed}"
    );

    run_vg(dir.path(), &["facts", "retire", "invoice-service-reads-pg"]);
    let review = Review::open(dir.path());
    let gone = review.take_back(2);
    assert_eq!(gone.status, 404, "{}", gone.body);
    assert_eq!(
        store
            .load()
            .unwrap()
            .label_of(&EntityId::make("pg").unwrap()),
        "pgbouncer"
    );
}

fn run_git(project: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(project)
        .args(["-c", "user.name=vg", "-c", "user.email=vg@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "change"]);
}

fn make_linked_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(vg_store::Sharing::Team).unwrap();
    let service = KindId::make("service").unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: service.clone(),
            label: "service".into(),
            description: "A service.".into(),
            parent: None,
        }))
        .unwrap();
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("uses", &service, &service).unwrap(),
        ))
        .unwrap();
    for name in ["환불", "결제", "주문"] {
        store
            .publish_entity(&Published::wrap_original(Entity {
                id: EntityId::make(name).unwrap(),
                label: name.into(),
                aliases: vec![],
                kinds: vec![service.clone()],
                anchors: vec![],
                evidence: Evidence {
                    source: Source::Document {
                        path: "docs/design.md".into(),
                    },
                    quote: format!("{name} is a service"),
                },
                merged_into: None,
            }))
            .unwrap();
    }
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: src/refund.rs\n결제: src/payment.rs\n주문: src/order.rs\n알림: src/notice.rs\n",
    );
    write_file(root, "src/refund.rs", "pub fn validate() {}\n");
    write_file(root, "src/payment.rs", "pub struct Payment;\n");
    write_file(root, "src/order.rs", "pub struct Order;\n");
    write_file(root, "src/notice.rs", "pub fn send() {}\n");
    commit_all(root);
    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund.rs",
        "use crate::payment::Payment;\n\npub fn validate() {}\n",
    );
    write_file(
        root,
        "src/notice.rs",
        "use crate::order::Order;\n\npub fn send() {}\n",
    );
    commit_all(root);
    dir
}

fn read_page_json(page: &str) -> Value {
    let start = "<script type=\"application/json\" id=\"graph-input\">";
    let rest = &page[page.find(start).unwrap() + start.len()..];
    serde_json::from_str(&rest[..rest.find("</script>").unwrap()]).unwrap()
}

fn list_listed_pairs(new_links: &Value) -> Vec<String> {
    new_links["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["lines"].as_array().unwrap())
        .map(|line| {
            format!(
                "{} -> {}",
                line["from"].as_str().unwrap(),
                line["to"].as_str().unwrap()
            )
        })
        .collect()
}

fn list_pairs_in(new_links: &Value, key: &str) -> Vec<String> {
    new_links[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| {
            format!(
                "{} -> {}",
                pair["from"].as_str().unwrap(),
                pair["to"].as_str().unwrap()
            )
        })
        .collect()
}

fn assert_unnumbered_listing(new_links: &Value, pair: &str) {
    let lines: Vec<&Value> = new_links["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["lines"].as_array().unwrap())
        .collect();
    assert!(
        lines.iter().all(|line| line.get("number").is_none()),
        "{new_links}"
    );
    assert!(
        lines.iter().any(|line| line["pair"] == json!(pair)),
        "{pair} is not listed: {new_links}"
    );
}

fn read_judgment_lines(project: &Path) -> String {
    std::fs::read_to_string(project.join(".vg/ontology/judgments.jsonl")).unwrap_or_default()
}

#[test]
fn a11_the_view_lists_new_links_in_a_new_links_tab_and_writes_nothing_else() {
    let dir = make_linked_project();
    run_vg(dir.path(), &["new-links"]);
    run_vg(dir.path(), &["new-links", "settle", "--detail", "2"]);
    std::fs::remove_file(dir.path().join(".vg/cache/new-links.json")).unwrap();
    let judgments = read_judgment_lines(dir.path());
    assert!(judgments.contains("new_link_detail"), "{judgments}");

    run_vg(dir.path(), &["view"]);
    let page = std::fs::read_to_string(dir.path().join(".vg/cache/graph.html")).unwrap();
    assert!(
        page.contains("<button data-v=\"links\">새 연결</button>"),
        "no new links tab"
    );
    let data = read_page_json(&page);
    let new_links = &data["new_links"];
    assert_eq!(new_links["checked"], json!(true), "{new_links}");
    let listed = list_listed_pairs(new_links);
    assert_eq!(listed.len(), 1, "{new_links}");
    assert!(new_links["waiting"].as_array().unwrap().is_empty());
    let hidden = list_pairs_in(new_links, "hidden");
    assert_eq!(hidden.len(), 1, "{new_links}");
    assert!(!listed.contains(&hidden[0]));
    assert!(!page.contains("\"edit\":"));

    assert!(!dir.path().join(".vg/cache/new-links.json").exists());
    assert_eq!(read_judgment_lines(dir.path()), judgments);
}

#[test]
fn a11_the_view_says_why_new_links_were_not_checked_outside_git() {
    let (dir, _store) = make_project();
    run_vg(dir.path(), &["view"]);
    let page = std::fs::read_to_string(dir.path().join(".vg/cache/graph.html")).unwrap();
    let new_links = &read_page_json(&page)["new_links"];
    assert_eq!(new_links["checked"], json!(false), "{new_links}");
    assert!(new_links["reason"].as_str().unwrap().contains("git"));
}

impl Review {
    fn post(&self, path: &str, body: &Value) -> Answer {
        self.send(
            "POST",
            path,
            &self.format_host(),
            Some(&self.token),
            &body.to_string(),
        )
    }

    fn read_new_links(&self) -> Value {
        let page = self.send(
            "GET",
            &format!("/?t={}", self.token),
            &self.format_host(),
            None,
            "",
        );
        assert_eq!(page.status, 200);
        read_page_json(&page.body)["new_links"].clone()
    }
}

#[test]
fn a11_review_buttons_settle_a_new_link_as_the_viewer_and_take_it_back() {
    let dir = make_linked_project();
    let review = Review::open(dir.path());
    let new_links = review.read_new_links();
    assert_eq!(new_links["edit"], json!(true), "{new_links}");
    let pair = "환불 -> 결제";
    assert_unnumbered_listing(&new_links, pair);
    assert!(!dir.path().join(".vg/cache/new-links.json").exists());

    let refused = review.send(
        "POST",
        "/new-links",
        &review.format_host(),
        None,
        &json!({ "answer": "detail", "pair": pair }).to_string(),
    );
    assert_eq!(refused.status, 403);
    let wrong = review.post(
        "/new-links",
        &json!({ "answer": "detail", "pair": "주문 -> 결제" }),
    );
    assert_eq!(wrong.status, 409, "{}", wrong.body);
    assert!(read_judgment_lines(dir.path()).is_empty());

    let settled = review.post("/new-links", &json!({ "answer": "detail", "pair": pair }));
    assert_eq!(settled.status, 200, "{}", settled.body);
    let after = &settled.parse_json()["new_links"];
    assert!(
        !list_listed_pairs(after).contains(&pair.to_owned()),
        "{after}"
    );
    assert!(
        list_pairs_in(after, "hidden").contains(&pair.to_owned()),
        "{after}"
    );
    let store = Store::open(dir.path());
    assert_eq!(
        read_judgments(&store),
        [format!("viewer new_link_detail {pair}")]
    );

    let reopened = review.post("/new-links/reopen", &json!({ "pair": pair }));
    assert_eq!(reopened.status, 200, "{}", reopened.body);
    let again = &reopened.parse_json()["new_links"];
    assert!(
        list_listed_pairs(again).contains(&pair.to_owned()),
        "{again}"
    );
    assert!(list_pairs_in(again, "hidden").is_empty(), "{again}");
    let lines = read_judgments(&store);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[1], format!("viewer undo {pair}"));
    review.close();
}

#[test]
fn a11_adding_a_new_link_to_the_spec_shows_its_draft() {
    let dir = make_linked_project();
    let review = Review::open(dir.path());
    let pair = "환불 -> 결제";
    assert_unnumbered_listing(&review.read_new_links(), pair);
    let added = review.post("/new-links", &json!({ "answer": "spec", "pair": pair }));
    assert_eq!(added.status, 200, "{}", added.body);
    let after = &added.parse_json()["new_links"];
    assert!(
        list_pairs_in(after, "waiting").contains(&pair.to_owned()),
        "{after}"
    );
    let drafts = after["drafts"].as_array().unwrap();
    assert_eq!(drafts.len(), 1, "{after}");
    assert_eq!(drafts[0]["pair"], json!(pair));
    let text = drafts[0]["text"].as_str().unwrap();
    let blocks: Value = serde_json::from_str(text).unwrap();
    let blocks = blocks.as_array().unwrap();
    assert_eq!(blocks.len(), 1, "{text}");
    assert_eq!(blocks[0]["kind"], json!("M"), "{text}");
    assert!(text.contains("src/refund.rs"), "{text}");
    assert_eq!(
        read_judgments(&Store::open(dir.path())),
        [format!("viewer new_link_to_spec {pair}")]
    );
    let page = review.send(
        "GET",
        &format!("/?t={}", review.token),
        &review.format_host(),
        None,
        "",
    );
    assert!(
        page.body.contains("class: \"draft\""),
        "no draft box in the page"
    );
    review.close();
}

#[test]
fn a7_the_view_groups_each_frame_group_under_from_concepts_without_numbers() {
    let dir = make_linked_project();
    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::payment::Payment;\nuse crate::order::Order;\n\npub fn validate() {}\n",
    );
    commit_all(dir.path());
    run_vg(dir.path(), &["view"]);
    let page = std::fs::read_to_string(dir.path().join(".vg/cache/graph.html")).unwrap();
    let new_links = &read_page_json(&page)["new_links"];
    let mut grouped = Vec::new();
    for group in new_links["groups"].as_array().unwrap() {
        let concepts = group["concepts"].as_array().unwrap();
        let mut in_concepts = Vec::new();
        for concept in concepts {
            let from = concept["from"].as_str().unwrap();
            let lines = concept["lines"].as_array().unwrap();
            assert!(!lines.is_empty(), "{new_links}");
            for line in lines {
                assert_eq!(line["from"], json!(from), "{new_links}");
                assert!(line.get("number").is_none(), "{new_links}");
                in_concepts.push(line.clone());
            }
            grouped.push((from.to_owned(), lines.len()));
        }
        assert_eq!(
            &in_concepts,
            group["lines"].as_array().unwrap(),
            "{new_links}"
        );
    }
    assert!(grouped.contains(&("환불".to_owned(), 2)), "{new_links}");
    assert!(
        page.contains("group.concepts"),
        "the page does not draw the headings"
    );
}

#[test]
fn viewer_renders_developer_schema_labels_hierarchy_and_forbidden_relations() {
    let (dir, store) = make_project();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: KindId::make("core-service").unwrap(),
            label: "core-service".into(),
            description: "Internal service.".into(),
            parent: Some(KindId::make("service").unwrap()),
        }))
        .unwrap();
    let mut forbidden = RelationSchema::make(
        "depends on",
        &KindId::make("database").unwrap(),
        &KindId::make("service").unwrap(),
    )
    .unwrap();
    forbidden.forbidden = true;
    forbidden.description = "Database must not depend on service.".into();
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();

    run_vg(dir.path(), &["view"]);
    let page = std::fs::read_to_string(dir.path().join(".vg/cache/graph.html")).unwrap();
    assert!(
        page.contains("<button data-v=\"terms\">개체</button>"),
        "missing entity tab"
    );
    assert!(
        page.contains("<button data-v=\"frame\">스키마</button>"),
        "missing schema tab"
    );
    assert!(
        page.contains("buildSchemaDiagram") && page.contains("drawSchemaArrows"),
        "missing nested schema diagram renderer"
    );
    assert!(
        !page.contains(">틀</button>"),
        "legacy frame tab label should not appear"
    );
    let payload = read_page_json(&page);
    let kinds = payload["kinds"].as_array().unwrap();
    assert!(
        kinds
            .iter()
            .any(|kind| kind["name"] == json!("core-service") && kind["parent"] == json!("service")),
        "missing parent kind in payload: {kinds:?}"
    );
    let relations = payload["relation_definitions"].as_array().unwrap();
    assert!(
        relations.iter().any(|relation| {
            relation["predicate"] == json!("depends on")
                && relation["from"] == json!("database")
                && relation["to"] == json!("service")
                && relation["forbidden"] == json!(true)
        }),
        "missing forbidden relation in payload: {relations:?}"
    );
}

#[test]
fn viewer_group_button_settles_non_forbidden_new_link_group_as_detail() {
    let dir = make_linked_project();
    let review = Review::open(dir.path());
    let before = review.read_new_links();
    let group_frame = before["groups"][0]["frame"].as_str().unwrap().to_owned();
    assert!(!list_listed_pairs(&before).is_empty(), "{before}");

    let bad = review.post(
        "/new-links/group",
        &json!({ "frame": group_frame, "answer": "spec" }),
    );
    assert_eq!(bad.status, 400, "{}", bad.body);

    let settled = review.post(
        "/new-links/group",
        &json!({ "frame": group_frame, "answer": "detail" }),
    );
    assert_eq!(settled.status, 200, "{}", settled.body);
    let after = &settled.parse_json()["new_links"];
    assert!(
        !after["groups"]
            .as_array()
            .unwrap()
            .iter()
            .any(|group| group["frame"] == json!(group_frame)),
        "{after}"
    );
    assert!(!list_pairs_in(after, "hidden").is_empty(), "{after}");

    let page = review.send(
        "GET",
        &format!("/?t={}", review.token),
        &review.format_host(),
        None,
        "",
    );
    assert!(
        page.body.contains("이 그룹 모두 구현 세부"),
        "missing group bulk settle button"
    );
    review.close();
}

#[test]
fn view_with_source_filters_initial_document_on_the_single_graph() {
    let (dir, store) = make_project();
    add_term(
        &store,
        "Gateway",
        Some("service"),
        "Gateway handles traffic.",
    );
    add_term(&store, "Ledger", Some("database"), "Ledger stores entries.");
    add_fact(&store, "Gateway", "owns", "Ledger");
    let out = dir.path().join("filtered.html");
    run_vg(
        dir.path(),
        &[
            "view",
            "--out",
            out.to_str().unwrap(),
            "--source",
            "docs/services.md",
        ],
    );
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(
        html.contains("\"initial_document\":\"docs/services.md\""),
        "{html}"
    );
    assert!(html.contains("\"name\":\"Gateway\""), "{html}");
    assert!(html.contains("\"name\":\"Ledger\""), "{html}");
}
