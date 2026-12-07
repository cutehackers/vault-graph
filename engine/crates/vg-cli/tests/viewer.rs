#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    CodeVerified, Evidence, Fact, Kind, KindId, Published, RelationDefinition, Source, Term,
    TermId, Triple,
};
use vg_store::Store;

const VG: &str = env!("CARGO_BIN_EXE_vg");

fn vg(project: &Path, args: &[&str]) -> String {
    let output = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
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

fn evidence(quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/services.md".into(),
        },
        quote: quote.into(),
    }
}

fn term(store: &Store, name: &str, kind: Option<&str>, quote: &str) {
    store
        .publish_term(&Published::verified(
            Term {
                id: TermId::new(name).unwrap(),
                label: name.into(),
                aliases: vec![],
                parent: None,
                kind: kind.map(|kind| KindId::new(kind).unwrap()),
                evidence: evidence(quote),
            },
            CodeVerified::by_filter(),
        ))
        .unwrap();
}

fn fact(store: &Store, subject: &str, predicate: &str, object: &str) {
    let statement = format!("{subject} {predicate} {object}");
    let fact = Fact::of_triple(
        Triple {
            subject: TermId::new(subject).unwrap(),
            predicate: predicate.into(),
            object: TermId::new(object).unwrap(),
        },
        statement.clone(),
        evidence(&format!("{statement}.")),
    )
    .unwrap();
    store
        .publish_fact(&Published::verified(fact, CodeVerified::by_filter()))
        .unwrap();
}

fn project() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    vg(dir.path(), &["setup"]);
    let store = Store::open(dir.path());
    for kind in ["service", "team", "database"] {
        store
            .publish_kind(&Published::from_original(Kind {
                id: KindId::new(kind).unwrap(),
                label: kind.into(),
                description: format!("A {kind}."),
            }))
            .unwrap();
    }
    store
        .publish_relation_definition(&Published::from_original(
            RelationDefinition::new(
                "owns",
                &KindId::new("team").unwrap(),
                &KindId::new("service").unwrap(),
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
    term(
        &store,
        "billing-api",
        Some("service"),
        "payments team owns billing-api.",
    );
    term(
        &store,
        "invoice service",
        None,
        "The invoice service reads pg.",
    );
    term(
        &store,
        "payments team",
        Some("team"),
        "payments team owns billing-api.",
    );
    term(&store, "postgres", None, "billing-api uses postgres.");
    term(&store, "pg", None, "The invoice service reads pg.");
    fact(&store, "payments team", "owns", "billing-api");
    fact(&store, "billing-api", "uses", "postgres");
    fact(&store, "invoice service", "reads", "pg");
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
    fn json(&self) -> Value {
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

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn correct(&self, body: &Value) -> Answer {
        self.send(
            "POST",
            "/corrections",
            &self.host(),
            Some(&self.token),
            &body.to_string(),
        )
    }

    fn take_back(&self, id: u64) -> Answer {
        self.send(
            "DELETE",
            &format!("/corrections/{id}"),
            &self.host(),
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

fn edge(source: &str, predicate: &str, target: &str) -> Value {
    json!({ "subject": source, "predicate": predicate, "object": target })
}

fn fact_ids(store: &Store) -> Vec<String> {
    store
        .load()
        .unwrap()
        .facts
        .iter()
        .map(|fact| fact.id.to_string())
        .collect()
}

fn kind_of(store: &Store, name: &str) -> Option<String> {
    let ontology = store.load().unwrap();
    ontology
        .kind_of(&TermId::new(name).unwrap())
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
                judgment.by.as_str(),
                judgment.action,
                judgment.target
            )
        })
        .collect()
}

#[test]
fn the_file_to_read_is_one_page_that_loads_nothing_and_cannot_edit() {
    let (dir, _store) = project();
    let out = vg(dir.path(), &["view"]);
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
    let (dir, store) = project();
    let review = Review::open(dir.path());
    let host = review.host();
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
            .find_term(&TermId::new("pg").unwrap())
            .is_some()
    );
    assert!(read_judgments(&store).is_empty());
    assert!(review.close().contains("0 correction(s) were saved"));
}

#[test]
fn every_correction_changes_the_originals_is_recorded_and_can_be_taken_back() {
    let (dir, store) = project();
    let review = Review::open(dir.path());

    let kind =
        review.correct(&json!({ "action": "set_kind", "term": "postgres", "value": "database" }));
    assert_eq!(kind.status, 200, "{}", kind.body);
    assert_eq!(kind_of(&store, "postgres").as_deref(), Some("database"));
    assert_eq!(kind.json()["corrections"][0]["id"], 1);

    let renamed = review
        .correct(&json!({ "action": "rename_term", "term": "postgres", "value": "PostgreSQL" }));
    assert_eq!(renamed.status, 200, "{}", renamed.body);
    let ontology = store.load().unwrap();
    let postgres = ontology
        .find_term(&TermId::new("postgres").unwrap())
        .unwrap();
    assert_eq!(postgres.label, "PostgreSQL");
    assert_eq!(postgres.aliases, vec!["postgres".to_owned()]);

    let merged = review.correct(
        &json!({ "action": "merge_terms", "term": "invoice service", "into": "billing-api" }),
    );
    assert_eq!(merged.status, 200, "{}", merged.body);
    let ontology = store.load().unwrap();
    assert!(
        ontology
            .find_term(&TermId::new("invoice service").unwrap())
            .is_none()
    );
    let kept = ontology
        .find_term(&TermId::new("billing-api").unwrap())
        .unwrap();
    assert_eq!(kept.aliases, vec!["invoice service".to_owned()]);
    assert!(fact_ids(&store).contains(&"billing-api-reads-pg".to_owned()));

    let merged_twice =
        review.correct(&json!({ "action": "merge_terms", "term": "pg", "into": "PostgreSQL" }));
    assert_eq!(merged_twice.status, 200, "{}", merged_twice.body);
    assert!(fact_ids(&store).contains(&"billing-api-reads-postgres".to_owned()));

    let confirmed = review.correct(&json!({
        "action": "confirm_fact", "fact": edge("billing-api", "uses", "PostgreSQL"),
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
        "fact": edge("billing-api", "reads", "PostgreSQL"),
        "to": edge("billing-api", "writes to", "PostgreSQL"),
    }));
    assert_eq!(changed.status, 200, "{}", changed.body);
    let ids = fact_ids(&store);
    assert!(
        ids.contains(&"billing-api-writes-to-postgres".to_owned()),
        "{ids:?}"
    );
    assert!(!ids.contains(&"billing-api-reads-postgres".to_owned()));

    let no_quote = review.correct(&json!({
        "action": "add_fact", "fact": edge("payments team", "pages", "PostgreSQL"),
    }));
    assert_eq!(no_quote.status, 400);
    assert!(
        no_quote.json()["error"]
            .as_str()
            .unwrap()
            .contains("evidence")
    );
    let added = review.correct(&json!({
        "action": "add_fact",
        "fact": edge("payments team", "pages", "PostgreSQL"),
        "quote": { "document": "docs/services.md", "quote": "billing-api uses postgres." },
    }));
    assert_eq!(added.status, 200, "{}", added.body);
    assert!(fact_ids(&store).contains(&"payments-team-pages-postgres".to_owned()));

    let rejected = review.correct(&json!({
        "action": "reject_fact", "fact": edge("payments team", "owns", "billing-api"),
    }));
    assert_eq!(rejected.status, 200, "{}", rejected.body);
    assert!(!fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));
    assert!(
        vg_build::replay_rejections(&store)
            .unwrap()
            .facts
            .contains("payments-team-owns-billing-api")
    );

    let too_early = review.take_back(1);
    assert_eq!(too_early.status, 409);
    assert_eq!(too_early.json()["refused"], true);

    let back = review.take_back(8);
    assert_eq!(back.status, 200, "{}", back.body);
    assert!(fact_ids(&store).contains(&"payments-team-owns-billing-api".to_owned()));
    assert!(
        !vg_build::replay_rejections(&store)
            .unwrap()
            .facts
            .contains("payments-team-owns-billing-api")
    );
    assert_eq!(back.json()["corrections"].as_array().unwrap().len(), 7);

    let gone = review.correct(&json!({ "action": "reject_term", "term": "payments team" }));
    assert_eq!(gone.status, 200, "{}", gone.body);
    assert!(
        store
            .load()
            .unwrap()
            .find_term(&TermId::new("payments team").unwrap())
            .is_none()
    );
    assert!(
        !fact_ids(&store)
            .iter()
            .any(|id| id.starts_with("payments-team"))
    );

    let log = read_judgments(&store);
    for line in [
        "viewer set_kind postgres",
        "viewer rename_term postgres",
        "viewer merge_terms invoice-service",
        "viewer confirm_fact billing-api-uses-postgres",
        "viewer add_fact billing-api-writes-to-postgres",
        "viewer reject_fact payments-team-owns-billing-api",
        "viewer undo payments-team-owns-billing-api",
        "viewer reject_term payments-team",
    ] {
        assert!(
            log.iter().any(|entry| entry == line),
            "{line} is not in {log:#?}"
        );
    }
    assert!(review.close().contains("8 correction(s) were saved"));
}

#[test]
fn a_held_fact_is_shown_with_its_reason_and_a_person_can_publish_it() {
    let (dir, store) = project();
    fact(&store, "billing-api", "owns", "payments team");
    vg_build::settle_facts(&store).unwrap();
    let review = Review::open(dir.path());
    let page = review.send(
        "GET",
        &format!("/?t={}", review.token),
        &review.host(),
        None,
        "",
    );
    assert!(page.body.contains("\"state\":\"held\""));
    assert!(page.body.contains("the direction is reversed"));
    assert!(page.body.contains("\"direction\":false"));

    let confirmed = review.correct(&json!({
        "action": "confirm_fact", "fact": edge("billing-api", "owns", "payments team"),
    }));
    assert_eq!(confirmed.status, 200, "{}", confirmed.body);
    assert!(store.list_held_facts().unwrap().is_empty());
    assert!(fact_ids(&store).contains(&"billing-api-owns-payments-team".to_owned()));
    vg_build::settle_facts(&store).unwrap();
    assert!(store.list_held_facts().unwrap().is_empty());
}

#[test]
fn a_kind_a_person_names_waits_in_the_review_list_until_it_is_approved() {
    let (dir, store) = project();
    let review = Review::open(dir.path());

    let refused = review.correct(&json!({ "action": "set_kind", "term": "pg", "value": "store" }));
    assert_eq!(refused.status, 400, "{}", refused.body);

    let named =
        review.correct(&json!({ "action": "propose_kind", "term": "pg", "value": "store" }));
    assert_eq!(named.status, 200, "{}", named.body);
    assert_eq!(kind_of(&store, "pg"), None);
    let list = vg(dir.path(), &["review"]);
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
    vg(dir.path(), &["review"]);
    vg(dir.path(), &["review", "approve", "--all"]);
    assert_eq!(kind_of(&store, "pg").as_deref(), Some("store"));
}
