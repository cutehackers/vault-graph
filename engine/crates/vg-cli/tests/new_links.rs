#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};
use vg_model::{Entity, EntityId, Evidence, Kind, KindId, Published, RelationSchema, Source};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-09-refund";
const JUDGMENTS: &str = ".vg/ontology/judgments.jsonl";
const SHOWN: &str = ".vg/cache/new-links.json";

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

fn run_vg(project: &Path, args: &[&str]) -> Run {
    let output = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_ok(project: &Path, args: &[&str]) -> String {
    let run = run_vg(project, args);
    assert_eq!(run.code, Some(0), "{args:?}\n{}{}", run.out, run.err);
    run.out
}

fn run_git(project: &Path, args: &[&str]) -> String {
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
    String::from_utf8(output.stdout).unwrap()
}

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "change"]);
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn publish_kind(store: &Store, name: &str) -> KindId {
    let id = KindId::make(name).unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: id.clone(),
            label: name.into(),
            description: format!("Things of {name}."),
            parent: None,
        }))
        .unwrap();
    id
}

fn publish_term(store: &Store, name: &str, kind: &KindId) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: Vec::new(),
            kinds: vec![kind.clone()],
            anchors: Vec::new(),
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

fn publish_definition(store: &Store, name: &str, from: &KindId, to: &KindId) {
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make(name, from, to).unwrap(),
        ))
        .unwrap();
}

fn make_block(id: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": format!("title of {id}"),
        "text": format!("body of {id}"),
        "file": "docs/specs/spec.html",
        "line": 5,
        "hash": "0a1b2c3d",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn import(project: &Path, blocks: Vec<Value>) {
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": blocks,
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    run_ok(project, &["intent", "import", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
}

const MAP: &str = "환불: src/refund.rs\n결제: src/payment.rs\n주문: src/order.rs\n알림: src/notice.rs\n배송: src/ship.rs\n";

fn make_project(with_spec: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    write_file(root, ".vg/config.toml", "[hooks]\nstop_mode = \"block\"\n");
    let service = publish_kind(&store, "service");
    publish_definition(&store, "uses", &service, &service);
    for name in ["환불", "결제", "주문", "배송"] {
        publish_term(&store, name, &service);
    }
    write_file(root, ".vg/ontology/concepts", MAP);
    write_file(root, "src/refund.rs", "pub fn validate() {}\n");
    write_file(root, "src/payment.rs", "pub struct Payment;\n");
    write_file(root, "src/order.rs", "pub struct Order;\n");
    write_file(root, "src/notice.rs", "pub fn send() {}\n");
    write_file(root, "src/ship.rs", "pub fn ship() {}\n");
    if with_spec {
        import(root, vec![make_block("M1", &[("at", "src/refund.rs")])]);
    }
    commit_all(root);
    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund.rs",
        "use crate::payment::Payment;\n\npub fn validate() {}\n",
    );
    write_file(
        root,
        "src/order.rs",
        "use crate::payment::Payment;\n\npub struct Order;\n",
    );
    write_file(
        root,
        "src/notice.rs",
        "use crate::order::Order;\n\npub fn send() {}\n",
    );
    commit_all(root);
    dir
}

fn read_judgments(project: &Path) -> Vec<Value> {
    fs::read_to_string(project.join(JUDGMENTS))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn list_numbered(out: &str) -> Vec<String> {
    out.lines()
        .filter(|line| {
            line.split_once(". ")
                .is_some_and(|(number, _)| number.parse::<usize>().is_ok())
        })
        .map(|line| line.split(" in ").next().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a12_list_shows_numbers_and_remembers_the_pairs_time_and_fingerprint() {
    let dir = make_project(false);
    let out = run_ok(dir.path(), &["new-links"]);
    assert_eq!(
        list_numbered(&out),
        vec!["1. 알림 -> 주문", "2. 주문 -> 결제", "3. 환불 -> 결제"],
        "{out}"
    );
    assert!(out.contains("no entity is named 알림"), "{out}");
    assert!(
        out.contains("1. 알림 -> 주문 in src/notice.rs: use crate::order::Order;"),
        "{out}"
    );
    let shown: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(SHOWN)).unwrap()).unwrap();
    let pairs: Vec<(String, String)> = shown["shown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| {
            (
                link["from"].as_str().unwrap().to_owned(),
                link["to"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("알림".to_owned(), "주문".to_owned()),
            ("주문".to_owned(), "결제".to_owned()),
            ("환불".to_owned(), "결제".to_owned()),
        ]
    );
    assert!(shown["shown_at"].as_u64().unwrap() > 0, "{shown}");
    assert!(
        !shown["fingerprint"].as_str().unwrap().is_empty(),
        "{shown}"
    );
}

#[test]
fn a12_settle_spec_and_detail_rest_writes_three_terminal_judgments() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    let out = run_ok(
        dir.path(),
        &["new-links", "settle", "--spec", "3", "--detail", "rest"],
    );
    assert!(out.contains("3. 환불 -> 결제: add to the spec"), "{out}");
    assert!(
        out.contains("1. 알림 -> 주문: implementation detail"),
        "{out}"
    );
    let judgments = read_judgments(dir.path());
    let written: Vec<(String, String, String)> = judgments
        .iter()
        .map(|judgment| {
            (
                judgment["action"].as_str().unwrap().to_owned(),
                judgment["target"].as_str().unwrap().to_owned(),
                judgment["by"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(written.len(), 3, "{written:?}");
    assert!(written.contains(&(
        "new_link_to_spec".to_owned(),
        "환불 -> 결제".to_owned(),
        "terminal".to_owned()
    )));
    assert!(written.contains(&(
        "new_link_detail".to_owned(),
        "알림 -> 주문".to_owned(),
        "terminal".to_owned()
    )));
    assert!(written.contains(&(
        "new_link_detail".to_owned(),
        "주문 -> 결제".to_owned(),
        "terminal".to_owned()
    )));
    let again = run_vg(dir.path(), &["new-links", "settle", "--detail", "1"]);
    assert_ne!(again.code, Some(0), "{}{}", again.out, again.err);
    assert_eq!(read_judgments(dir.path()).len(), 3);
}

#[test]
fn a5_missing_number_or_one_number_in_two_choices_writes_nothing() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    let missing = run_vg(dir.path(), &["new-links", "settle", "--detail", "1,4"]);
    assert_ne!(missing.code, Some(0), "{}", missing.out);
    assert!(missing.err.contains("4"), "{}", missing.err);
    let both = run_vg(
        dir.path(),
        &["new-links", "settle", "--spec", "1", "--detail", "1,2"],
    );
    assert_ne!(both.code, Some(0), "{}", both.out);
    assert!(both.err.contains("1"), "{}", both.err);
    assert!(read_judgments(dir.path()).is_empty());
    run_ok(dir.path(), &["new-links", "settle", "--detail", "2"]);
    assert_eq!(read_judgments(dir.path()).len(), 1);
}

#[test]
fn a5_settle_before_any_list_is_refused() {
    let dir = make_project(false);
    let run = run_vg(dir.path(), &["new-links", "settle", "--detail", "rest"]);
    assert_ne!(run.code, Some(0), "{}", run.out);
    assert!(read_judgments(dir.path()).is_empty());
}

#[test]
fn a5_link_made_after_the_list_is_not_settled_and_a_gone_pair_is_recorded_with_a_note() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    write_file(
        dir.path(),
        "src/ship.rs",
        "use crate::payment::Payment;\n\npub fn ship() {}\n",
    );
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let out = run_ok(dir.path(), &["new-links", "settle", "--detail", "rest"]);
    assert!(
        out.contains("3. 환불 -> 결제: implementation detail, not a new link now"),
        "{out}"
    );
    assert!(
        !out.contains("2. 주문 -> 결제: implementation detail, not"),
        "{out}"
    );
    let targets: Vec<String> = read_judgments(dir.path())
        .iter()
        .map(|judgment| judgment["target"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(targets.len(), 3, "{targets:?}");
    assert!(!targets.iter().any(|target| target.contains("배송")));
    let next = run_ok(dir.path(), &["new-links"]);
    assert_eq!(list_numbered(&next), vec!["1. 배송 -> 결제"], "{next}");
}

#[test]
fn a8_to_spec_gives_a_draft_waits_and_ends_when_the_same_spec_is_imported_again() {
    let dir = make_project(true);
    run_ok(dir.path(), &["new-links"]);
    let out = run_ok(dir.path(), &["new-links", "settle", "--spec", "3"]);
    assert!(out.contains("vg new-links draft"), "{out}");
    assert!(out.contains("bake spec amend"), "{out}");
    assert!(!out.contains("M block draft"), "{out}");
    let drafts = read_drafts(dir.path(), &[]);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert_eq!(
        read_fields(&drafts[0]),
        vec![
            ("from".to_owned(), "환불".to_owned()),
            ("rel".to_owned(), "uses".to_owned()),
            ("to".to_owned(), "결제".to_owned()),
            ("at".to_owned(), "src/refund.rs".to_owned()),
            (
                "by".to_owned(),
                format!(
                    "사람 (vg new-links {}: \"vg new-links settle\")",
                    read_settled_date(dir.path())
                )
            ),
        ]
    );
    let waiting = run_ok(dir.path(), &["new-links"]);
    assert_eq!(
        list_numbered(&waiting),
        vec!["1. 알림 -> 주문", "2. 주문 -> 결제"],
        "{waiting}"
    );
    assert!(
        waiting.contains("Waiting for a spec change:\n- 환불 -> 결제"),
        "{waiting}"
    );
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/refund.rs")]),
            make_block(
                "M2",
                &[
                    ("from", "환불"),
                    ("rel", "uses"),
                    ("to", "결제"),
                    ("at", "src/refund.rs"),
                ],
            ),
        ],
    );
    let after = run_ok(dir.path(), &["new-links"]);
    assert!(!after.contains("환불 -> 결제"), "{after}");
    let verify = run_vg(dir.path(), &["verify"]);
    assert!(
        !verify.out.contains("Divergence\tconcepts:환불 -> 결제"),
        "{}",
        verify.out
    );
}

#[test]
fn a8_without_a_spec_the_draft_still_comes_and_reopen_numbers_the_pair_again() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    let out = run_ok(dir.path(), &["new-links", "settle", "--spec", "3"]);
    assert!(out.contains("vg new-links draft"), "{out}");
    let drafts = read_drafts(dir.path(), &[]);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert_eq!(drafts[0]["title"], "환불 uses 결제");
    let waiting = run_ok(dir.path(), &["new-links"]);
    assert!(waiting.contains("- 환불 -> 결제"), "{waiting}");
    run_ok(dir.path(), &["new-links", "reopen", "환불 -> 결제"]);
    let reopened = run_ok(dir.path(), &["new-links"]);
    assert!(
        list_numbered(&reopened).contains(&"3. 환불 -> 결제".to_owned()),
        "{reopened}"
    );
    assert!(!reopened.contains("- 환불 -> 결제"), "{reopened}");
}

#[test]
fn a8_rel_stays_empty_when_two_relation_definitions_join_the_kinds() {
    let dir = make_project(false);
    let store = Store::open(dir.path());
    let service = KindId::make("service").unwrap();
    publish_definition(&store, "calls", &service, &service);
    run_ok(dir.path(), &["new-links"]);
    let out = run_ok(dir.path(), &["new-links", "settle", "--spec", "3"]);
    assert!(out.contains("fill rel"), "{out}");
    let drafts = read_drafts(dir.path(), &[]);
    assert_eq!(drafts[0]["title"], "");
    let fields = read_fields(&drafts[0]);
    assert_eq!(fields[0], ("from".to_owned(), "환불".to_owned()));
    assert_eq!(fields[1], ("rel".to_owned(), String::new()));
    assert_eq!(fields[2], ("to".to_owned(), "결제".to_owned()));
    assert_eq!(fields[3], ("at".to_owned(), "src/refund.rs".to_owned()));
}

const SPEC_BLOCK_KEYS: [&str; 8] = [
    "id", "kind", "title", "text", "file", "line", "hash", "fields",
];

fn read_drafts(project: &Path, pair: &[&str]) -> Vec<Value> {
    let mut args = vec!["new-links", "draft"];
    args.extend_from_slice(pair);
    let out = run_ok(project, &args);
    let drafts: Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("not JSON: {out}"));
    let drafts = drafts.as_array().unwrap().clone();
    for block in &drafts {
        let keys: Vec<&str> = block
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, SPEC_BLOCK_KEYS, "{block}");
        assert_eq!(block["id"], "", "{block}");
        assert_eq!(block["kind"], "M", "{block}");
        assert!(block["line"].is_u64(), "{block}");
        for field in block["fields"].as_array().unwrap() {
            assert!(field["name"].is_string(), "{field}");
            assert!(field["value"].is_string(), "{field}");
            assert!(field["line"].is_u64(), "{field}");
        }
        let names: Vec<String> = read_fields(block)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["from", "rel", "to", "at", "by"], "{block}");
    }
    drafts
}

fn read_fields(block: &Value) -> Vec<(String, String)> {
    block["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| {
            (
                field["name"].as_str().unwrap().to_owned(),
                field["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn read_field(block: &Value, name: &str) -> String {
    read_fields(block)
        .into_iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
        .unwrap_or_default()
}

fn read_settled_date(project: &Path) -> String {
    let at = read_judgments(project)
        .iter()
        .rev()
        .find(|judgment| judgment["action"] == "new_link_to_spec")
        .and_then(|judgment| judgment["at"].as_u64())
        .unwrap();
    vg_store::format_date(at)
}

#[test]
fn a8_the_draft_carries_the_words_said_in_the_conversation() {
    let dir = make_project(false);
    let list = call_mcp(dir.path(), "vg_review", &json!({ "action": "list" }));
    assert!(list.contains("3. 환불 -> 결제"), "{list}");
    wait_for_the_clock();
    say(dir.path(), "s1", "3번은 스펙에 추가");
    let done = settle_in_conversation(dir.path(), "3번은 스펙에 추가", &[3], &[]);
    assert!(done.contains("3. 환불 -> 결제: add to the spec"), "{done}");
    assert!(done.contains("vg new-links draft"), "{done}");
    let judgments = read_judgments(dir.path());
    assert_eq!(judgments[0]["details"]["words"], "3번은 스펙에 추가");
    let drafts = read_drafts(dir.path(), &[]);
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    assert_eq!(
        read_field(&drafts[0], "by"),
        format!(
            "사람 (vg new-links {}: \"3번은 스펙에 추가\")",
            read_settled_date(dir.path())
        )
    );
}

#[test]
fn a8_a_named_pair_gives_only_that_block_in_either_direction() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    run_ok(dir.path(), &["new-links", "settle", "--spec", "2,3"]);
    assert_eq!(read_drafts(dir.path(), &[]).len(), 2);
    let one = read_drafts(dir.path(), &["결제 -> 환불"]);
    assert_eq!(one.len(), 1, "{one:?}");
    assert_eq!(read_field(&one[0], "from"), "환불");
    assert_eq!(read_field(&one[0], "to"), "결제");
    let other = read_drafts(dir.path(), &["주문 -> 결제"]);
    assert_eq!(read_field(&other[0], "from"), "주문");
    let none = run_vg(dir.path(), &["new-links", "draft", "알림 -> 주문"]);
    assert_ne!(none.code, Some(0), "{}", none.out);
    assert!(none.err.contains("알림 -> 주문"), "{}", none.err);
}

#[test]
fn a8_an_old_judgment_line_without_words_gives_only_the_date() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    run_ok(dir.path(), &["new-links", "settle", "--spec", "3"]);
    let path = dir.path().join(JUDGMENTS);
    let lines: Vec<String> = read_judgments(dir.path())
        .into_iter()
        .map(|mut judgment| {
            judgment["details"].as_object_mut().unwrap().remove("words");
            judgment.to_string()
        })
        .collect();
    fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
    let drafts = read_drafts(dir.path(), &[]);
    assert_eq!(
        read_field(&drafts[0], "by"),
        format!("사람 (vg new-links {})", read_settled_date(dir.path()))
    );
}

#[test]
fn a8_nothing_waiting_gives_an_empty_array() {
    let dir = make_project(false);
    assert!(read_drafts(dir.path(), &[]).is_empty());
}

#[test]
fn a8_vg_cli_runs_no_bake_command() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![source];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(
                fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        for line in text.lines() {
            assert!(
                !(line.contains("Command::new") && line.contains("bake")),
                "{}: {line}",
                path.display()
            );
        }
    }
}

#[test]
fn a12_reopen_undoes_the_answer_and_a_pair_without_one_writes_nothing() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    run_ok(dir.path(), &["new-links", "settle", "--detail", "rest"]);
    let hidden = run_ok(dir.path(), &["new-links"]);
    assert!(list_numbered(&hidden).is_empty(), "{hidden}");
    run_ok(dir.path(), &["new-links", "reopen", "결제 -> 환불"]);
    let judgments = read_judgments(dir.path());
    let last = judgments.last().unwrap();
    assert_eq!(last["action"], "undo");
    assert_eq!(last["target"], "환불 -> 결제");
    assert_eq!(last["details"]["undoes"], "new_link_detail");
    let again = run_ok(dir.path(), &["new-links"]);
    assert_eq!(list_numbered(&again), vec!["1. 환불 -> 결제"], "{again}");
    let count = read_judgments(dir.path()).len();
    let none = run_vg(dir.path(), &["new-links", "reopen", "배송 -> 결제"]);
    assert_ne!(none.code, Some(0), "{}", none.out);
    assert!(none.err.contains("배송 -> 결제"), "{}", none.err);
    assert_eq!(read_judgments(dir.path()).len(), count);
}

#[test]
fn a6_renamed_concept_asks_again_and_names_the_unmapped_answer() {
    let dir = make_project(false);
    run_ok(dir.path(), &["new-links"]);
    run_ok(dir.path(), &["new-links", "settle", "--detail", "3"]);
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        &MAP.replace("환불:", "반환:"),
    );
    let out = run_ok(dir.path(), &["new-links"]);
    assert!(
        list_numbered(&out)
            .iter()
            .any(|line| line.ends_with("반환 -> 결제")),
        "{out}"
    );
    let unmapped: Vec<&str> = out
        .lines()
        .filter(|line| line.starts_with("Settled link not in the concept map: "))
        .collect();
    assert_eq!(
        unmapped,
        vec!["Settled link not in the concept map: 환불 -> 결제"],
        "{out}"
    );
}

#[test]
fn f6_outside_git_prints_one_reason_line_and_no_list() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    let service = publish_kind(&store, "service");
    for name in ["환불", "결제", "주문", "알림", "배송"] {
        publish_term(&store, name, &service);
    }
    write_file(dir.path(), ".vg/ontology/concepts", MAP);
    let out = run_ok(dir.path(), &["new-links"]);
    let lines: Vec<&str> = out.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(
        lines,
        vec!["New links not checked: this folder is not in a git repository"],
        "{out}"
    );
    assert!(!dir.path().join(SHOWN).exists());
}

#[test]
fn f6_without_a_base_commit_prints_one_reason_line() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "trunk"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    commit_all(dir.path());
    let out = run_ok(dir.path(), &["new-links"]);
    let lines: Vec<&str> = out.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "{out}");
    assert!(
        lines[0].starts_with("New links not checked: cannot find a base commit"),
        "{out}"
    );
}

fn run_with_input(project: &Path, args: &[&str], input: &Value) -> Run {
    let mut child = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn stop(project: &Path, session: &str) -> String {
    let run = run_with_input(
        project,
        &["hook", "stop"],
        &json!({ "session_id": session, "stop_hook_active": false }),
    );
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    run.out
}

fn read_stop_reason(out: &str) -> String {
    let answer: Value = serde_json::from_str(out).unwrap_or_else(|_| panic!("not JSON: {out}"));
    assert_eq!(answer["decision"], "block", "{out}");
    answer["reason"].as_str().unwrap().to_owned()
}

fn say(project: &Path, session: &str, prompt: &str) {
    let run = run_with_input(
        project,
        &["hook", "prompt"],
        &json!({ "session_id": session, "prompt": prompt }),
    );
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
}

fn call_mcp(project: &Path, tool: &str, arguments: &Value) -> String {
    let mut child = Command::new(VG)
        .arg("mcp")
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut send = |message: Value| writeln!(stdin, "{message}").unwrap();
    send(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-11-25", "capabilities": {},
                    "clientInfo": { "name": "test", "version": "0" } },
    }));
    let _ = lines.next().unwrap().unwrap();
    send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    send(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }));
    let answer = loop {
        let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        if line["id"] == 2 {
            break line;
        }
    };
    drop(stdin);
    let _ = child.wait();
    answer["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {answer}"))
        .to_owned()
}

fn settle_in_conversation(
    project: &Path,
    words: &str,
    to_spec: &[usize],
    detail: &[usize],
) -> String {
    call_mcp(
        project,
        "vg_review",
        &json!({
            "action": "settle_new_links",
            "words": words,
            "to_spec": to_spec,
            "detail": detail,
        }),
    )
}

fn wait_for_the_clock() {
    std::thread::sleep(Duration::from_millis(1100));
}

const VERIFIED: &str = ".vg/cache/verified-commit";
const ASKS_FOR_NEW_LINKS: &str = "links between concepts that no spec names";

fn verify(project: &Path) {
    let run = run_vg(project, &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(project.join(VERIFIED).exists(), "{}{}", run.out, run.err);
}

fn make_verified_project(with_spec: bool) -> tempfile::TempDir {
    let dir = make_project(with_spec);
    verify(dir.path());
    dir
}

fn stop_without_new_links(project: &Path, session: &str) {
    let out = stop(project, session);
    assert!(!out.contains(ASKS_FOR_NEW_LINKS), "{out}");
    assert!(!out.contains("알림 -> 주문"), "{out}");
    assert!(!out.contains("vg doctor"), "{out}");
}

#[test]
fn a6_before_verify_the_stop_says_nothing_and_after_a_pass_the_next_stop_shows_the_list() {
    let dir = make_project(false);
    stop_without_new_links(dir.path(), "s1");
    assert_eq!(stop(dir.path(), "s1"), "");
    assert!(!dir.path().join(SHOWN).exists());
    verify(dir.path());
    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(reason.contains(ASKS_FOR_NEW_LINKS), "{reason}");
    assert!(reason.contains("1. 알림 -> 주문"), "{reason}");
    assert_eq!(stop(dir.path(), "s1"), "");
}

#[test]
fn a6_changed_code_or_a_new_commit_hides_the_list_until_the_next_pass() {
    let dir = make_verified_project(false);
    write_file(
        dir.path(),
        "src/ship.rs",
        "use crate::payment::Payment;\n\npub fn ship() {}\n",
    );
    stop_without_new_links(dir.path(), "s1");
    assert_eq!(stop(dir.path(), "s1"), "");

    commit_all(dir.path());
    assert_eq!(stop(dir.path(), "s1"), "");
    stop_without_new_links(dir.path(), "s2");

    verify(dir.path());
    write_file(dir.path(), "src/extra.rs", "pub fn extra() {}\n");
    stop_without_new_links(dir.path(), "s3");
    fs::remove_file(dir.path().join("src/extra.rs")).unwrap();

    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(reason.contains("배송 -> 결제"), "{reason}");
}

#[test]
fn a6_a_change_only_inside_vg_still_shows_the_list() {
    let dir = make_verified_project(false);
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        &format!("{MAP}기타: src/other.rs\n"),
    );
    write_a_proposal(dir.path());
    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(reason.contains(ASKS_FOR_NEW_LINKS), "{reason}");
    assert!(reason.contains("1. 알림 -> 주문"), "{reason}");
}

#[test]
fn a6_a_broken_or_strange_record_says_nothing_and_names_no_doctor() {
    let dir = make_project(false);
    fs::create_dir_all(dir.path().join(VERIFIED)).unwrap();
    stop_without_new_links(dir.path(), "s1");
    assert_eq!(stop(dir.path(), "s1"), "");
    fs::remove_dir(dir.path().join(VERIFIED)).unwrap();

    write_file(dir.path(), VERIFIED, "not a commit\n");
    stop_without_new_links(dir.path(), "s2");
    write_file(dir.path(), VERIFIED, "");
    stop_without_new_links(dir.path(), "s3");
    assert!(!dir.path().join(SHOWN).exists());

    let head = run_git(dir.path(), &["rev-parse", "HEAD"]);
    write_file(dir.path(), VERIFIED, &format!("  {}  \n", head.trim()));
    let reason = read_stop_reason(&stop(dir.path(), "s4"));
    assert!(reason.contains("1. 알림 -> 주문"), "{reason}");
}

#[test]
fn a6_new_links_still_lists_without_a_verified_commit() {
    let dir = make_project(false);
    write_file(dir.path(), "src/extra.rs", "pub fn extra() {}\n");
    let listed = run_ok(dir.path(), &["new-links"]);
    assert!(listed.contains("1. 알림 -> 주문"), "{listed}");
    let diff = run_ok(dir.path(), &["diff"]);
    assert!(diff.contains("알림 -> 주문"), "{diff}");
}

#[test]
fn a9_the_first_stop_shows_the_list_once_and_a_second_session_uses_the_recorded_fingerprint() {
    let dir = make_verified_project(false);
    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(
        reason.contains("1. 알림 -> 주문 in src/notice.rs"),
        "{reason}"
    );
    assert!(reason.contains("3. 환불 -> 결제"), "{reason}");
    assert!(reason.contains("settle_new_links"), "{reason}");
    assert!(!reason.contains("vg new-links settle"), "{reason}");
    assert_eq!(stop(dir.path(), "s1"), "");

    let path = dir.path().join(SHOWN);
    let mut shown: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        !shown["fingerprint"].as_str().unwrap().is_empty(),
        "{shown}"
    );
    shown["links"] = json!([{
        "from": "배송", "to": "결제", "file": "src/ship.rs",
        "evidence": "use crate::payment::Payment;",
    }]);
    fs::write(&path, shown.to_string()).unwrap();
    let again = read_stop_reason(&stop(dir.path(), "s2"));
    assert!(again.contains("1. 배송 -> 결제 in src/ship.rs"), "{again}");
    assert!(!again.contains("알림 -> 주문"), "{again}");
}

fn write_a_proposal(project: &Path) {
    let proposal = json!({
        "id": "fridays", "created_at": 1, "announced": false,
        "item": { "kind": "fact", "fact": {
            "id": "fridays", "statement": "No deploys on Fridays",
            "evidence": { "source": { "kind": "document", "path": "ops.md" }, "quote": "no deploys on Fridays" }
        } }
    });
    write_file(
        project,
        ".vg/ontology/proposed/fridays.json",
        &proposal.to_string(),
    );
}

#[test]
fn a9_proposals_and_new_links_come_in_one_text() {
    let dir = make_verified_project(false);
    write_a_proposal(dir.path());
    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(reason.contains("No deploys on Fridays"), "{reason}");
    assert!(reason.contains("1. 알림 -> 주문"), "{reason}");
    assert!(
        reason.find("No deploys on Fridays") < reason.find("1. 알림 -> 주문"),
        "{reason}"
    );
    assert_eq!(stop(dir.path(), "s1"), "");
}

#[test]
fn a9_outside_git_the_stop_hook_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    let service = publish_kind(&store, "service");
    for name in ["환불", "결제", "주문", "알림", "배송"] {
        publish_term(&store, name, &service);
    }
    write_file(dir.path(), ".vg/ontology/concepts", MAP);
    assert_eq!(stop(dir.path(), "s1"), "");
    assert!(!dir.path().join(SHOWN).exists());
}

#[test]
fn a9_a_broken_judgment_record_blocks_nothing_and_names_vg_doctor_once() {
    let dir = make_verified_project(false);
    fs::create_dir_all(dir.path().join(JUDGMENTS)).unwrap();
    let out = stop(dir.path(), "s1");
    assert!(out.contains("vg doctor"), "{out}");
    assert!(!out.contains("\"block\""), "{out}");
    assert_eq!(stop(dir.path(), "s1"), "");
}

#[test]
fn a3_the_conversation_settles_only_with_words_said_after_the_list() {
    let dir = make_project(false);
    let unseen = settle_in_conversation(dir.path(), "1번은 스펙에", &[1], &[]);
    assert!(unseen.starts_with("Refused."), "{unseen}");
    assert!(unseen.contains("list"), "{unseen}");
    assert!(read_judgments(dir.path()).is_empty());

    say(dir.path(), "s1", "1번과 2번은 구현 세부로");
    wait_for_the_clock();
    let list = call_mcp(dir.path(), "vg_review", &json!({ "action": "list" }));
    assert!(list.contains("1. 알림 -> 주문 in src/notice.rs"), "{list}");
    assert!(list.contains("settle_new_links"), "{list}");
    assert!(dir.path().join(SHOWN).exists());

    let earlier = settle_in_conversation(dir.path(), "1번과 2번은 구현 세부로", &[], &[1, 2]);
    assert!(earlier.starts_with("Refused."), "{earlier}");
    assert!(earlier.contains("vg new-links settle"), "{earlier}");
    assert!(read_judgments(dir.path()).is_empty());

    wait_for_the_clock();
    say(dir.path(), "s1", "3번은 스펙에 추가, 1번과 2번은 구현 세부");
    let invented = settle_in_conversation(dir.path(), "settle everything", &[3], &[1, 2]);
    assert!(invented.starts_with("Refused."), "{invented}");
    assert!(invented.contains("vg new-links settle"), "{invented}");
    assert!(read_judgments(dir.path()).is_empty());

    let done = settle_in_conversation(
        dir.path(),
        "3번은 스펙에 추가, 1번과 2번은 구현 세부",
        &[3],
        &[1, 2],
    );
    assert!(done.contains("3. 환불 -> 결제: add to the spec"), "{done}");
    assert!(
        done.contains("1. 알림 -> 주문: implementation detail"),
        "{done}"
    );
    assert!(
        done.contains("2. 주문 -> 결제: implementation detail"),
        "{done}"
    );
    let judgments = read_judgments(dir.path());
    assert_eq!(judgments.len(), 3, "{judgments:?}");
    assert!(
        judgments
            .iter()
            .all(|judgment| judgment["by"] == "conversation"),
        "{judgments:?}"
    );
}

#[test]
fn f7_a_broken_judgment_record_still_lets_the_proposals_through_with_vg_doctor() {
    let dir = make_verified_project(false);
    write_a_proposal(dir.path());
    fs::create_dir_all(dir.path().join(JUDGMENTS)).unwrap();
    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert!(reason.contains("No deploys on Fridays"), "{reason}");
    assert!(reason.contains("vg doctor"), "{reason}");
    assert!(!reason.contains("1. 알림 -> 주문"), "{reason}");
    assert_eq!(stop(dir.path(), "s1"), "");
}

fn read_view_new_links(project: &Path) -> Value {
    run_ok(project, &["view"]);
    let page = fs::read_to_string(project.join(".vg/cache/graph.html")).unwrap();
    let start = "<script type=\"application/json\" id=\"graph-input\">";
    let rest = &page[page.find(start).unwrap() + start.len()..];
    let data: Value = serde_json::from_str(&rest[..rest.find("</script>").unwrap()]).unwrap();
    data["new_links"].clone()
}

fn list_view_pairs(lines: &[Value]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            format!(
                "{} -> {}",
                line["from"].as_str().unwrap(),
                line["to"].as_str().unwrap()
            )
        })
        .collect()
}

fn list_view_numbered(new_links: &Value) -> Vec<String> {
    let lines: Vec<Value> = new_links["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["lines"].as_array().unwrap().clone())
        .collect();
    list_view_pairs(&lines)
}

fn assert_no_line_for_the_details(out: &str) {
    for pair in ["주문 -> 결제", "환불 -> 결제"] {
        assert!(
            !out.lines().any(|line| line.contains(pair)),
            "{pair} is shown:\n{out}"
        );
    }
}

const ONE_SENTENCE: &str = "1번은 스펙에 추가, 나머지는 구현 세부";

#[test]
fn a4_one_sentence_settles_the_whole_list_and_the_details_stay_out_of_all_five_places() {
    let dir = make_verified_project(true);
    let first = read_stop_reason(&stop(dir.path(), "s1"));
    assert_eq!(
        list_numbered(&first),
        vec!["1. 알림 -> 주문", "2. 주문 -> 결제", "3. 환불 -> 결제"],
        "{first}"
    );
    wait_for_the_clock();
    say(dir.path(), "s1", ONE_SENTENCE);
    let done = settle_in_conversation(dir.path(), ONE_SENTENCE, &[1], &[2, 3]);
    assert!(done.contains("1. 알림 -> 주문: add to the spec"), "{done}");
    let written: Vec<(String, String)> = read_judgments(dir.path())
        .iter()
        .map(|judgment| {
            (
                judgment["action"].as_str().unwrap().to_owned(),
                judgment["target"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(written.len(), 3, "{written:?}");
    for expected in [
        ("new_link_to_spec", "알림 -> 주문"),
        ("new_link_detail", "주문 -> 결제"),
        ("new_link_detail", "환불 -> 결제"),
    ] {
        assert!(
            written.contains(&(expected.0.to_owned(), expected.1.to_owned())),
            "{written:?}"
        );
    }

    write_file(
        dir.path(),
        "src/ship.rs",
        "use crate::payment::Payment;\n\npub fn ship() {}\n",
    );
    commit_all(dir.path());

    let verify = run_vg(dir.path(), &["verify"]);
    assert_eq!(verify.code, Some(0), "{}{}", verify.out, verify.err);
    assert_no_line_for_the_details(&verify.out);
    assert!(
        verify.out.lines().any(|line| line
            == "New links: 1 to settle, 1 waiting for a spec change, 2 hidden as implementation detail. Settle them with vg new-links"),
        "{}",
        verify.out
    );

    let reason = read_stop_reason(&stop(dir.path(), "s2"));
    assert_eq!(list_numbered(&reason), vec!["1. 배송 -> 결제"], "{reason}");
    assert_no_line_for_the_details(&reason);
    assert!(
        reason.contains("Settled as implementation detail and not shown: 2"),
        "{reason}"
    );

    let listed = run_ok(dir.path(), &["new-links"]);
    assert_eq!(list_numbered(&listed), vec!["1. 배송 -> 결제"], "{listed}");
    assert_no_line_for_the_details(&listed);
    assert!(
        listed.contains("Settled as implementation detail and not shown: 2"),
        "{listed}"
    );

    let diff = run_ok(dir.path(), &["diff"]);
    let section = diff
        .split("### New links outside the specs")
        .nth(1)
        .unwrap_or_else(|| panic!("{diff}"));
    assert!(section.contains("- 배송 -> 결제 in src/ship.rs"), "{diff}");
    assert_no_line_for_the_details(&diff);
    assert!(
        section.contains("Hidden as implementation detail: 2."),
        "{diff}"
    );

    let view = read_view_new_links(dir.path());
    assert_eq!(list_view_numbered(&view), vec!["배송 -> 결제"], "{view}");
    let hidden = list_view_pairs(view["hidden"].as_array().unwrap());
    assert_eq!(hidden.len(), 2, "{view}");
    for pair in ["주문 -> 결제", "환불 -> 결제"] {
        assert!(hidden.contains(&pair.to_owned()), "{view}");
    }
}

#[test]
fn a4_numbers_left_out_of_the_sentence_are_not_recorded_and_come_back_next_session() {
    let dir = make_verified_project(true);
    let first = read_stop_reason(&stop(dir.path(), "s1"));
    assert_eq!(list_numbered(&first).len(), 3, "{first}");
    wait_for_the_clock();
    say(dir.path(), "s1", "2번만 스펙에 추가");
    let done = settle_in_conversation(dir.path(), "2번만 스펙에 추가", &[2], &[]);
    assert!(done.contains("2. 주문 -> 결제: add to the spec"), "{done}");
    let judgments = read_judgments(dir.path());
    assert_eq!(judgments.len(), 1, "{judgments:?}");
    assert_eq!(judgments[0]["action"], "new_link_to_spec");
    assert_eq!(judgments[0]["target"], "주문 -> 결제");

    let next = read_stop_reason(&stop(dir.path(), "s2"));
    assert_eq!(
        list_numbered(&next),
        vec!["1. 알림 -> 주문", "2. 환불 -> 결제"],
        "{next}"
    );
    assert!(
        next.contains("Waiting for a spec change:\n- 주문 -> 결제"),
        "{next}"
    );
    assert_eq!(read_judgments(dir.path()).len(), 1);
}

fn make_two_concepts_project() -> tempfile::TempDir {
    let dir = make_project(false);
    write_file(dir.path(), "src/notice.rs", "pub fn send() {}\n");
    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::payment::Payment;\nuse crate::ship::ship;\n\npub fn validate() {}\n",
    );
    commit_all(dir.path());
    verify(dir.path());
    dir
}

type ConceptGroups = Vec<(String, Vec<(String, String)>)>;

fn read_concept_groups(text: &str) -> ConceptGroups {
    let mut groups: ConceptGroups = Vec::new();
    for line in text.lines() {
        if let Some(from) = line.strip_prefix("From ") {
            groups.push((from.to_owned(), Vec::new()));
            continue;
        }
        let listed = line.strip_prefix("- ").or_else(|| {
            line.split_once(". ")
                .filter(|(number, _)| number.parse::<usize>().is_ok())
                .map(|(_, rest)| rest)
        });
        let Some((from, to)) = listed
            .and_then(|listed| listed.split_once(" in "))
            .and_then(|(pair, _)| pair.split_once(" -> "))
        else {
            continue;
        };
        groups
            .last_mut()
            .unwrap_or_else(|| panic!("a line before any heading:\n{text}"))
            .1
            .push((from.to_owned(), to.to_owned()));
    }
    groups
}

fn read_view_concept_groups(new_links: &Value) -> ConceptGroups {
    new_links["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["concepts"].as_array().unwrap())
        .map(|concept| {
            let lines = concept["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| {
                    (
                        line["from"].as_str().unwrap().to_owned(),
                        line["to"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            (concept["from"].as_str().unwrap().to_owned(), lines)
        })
        .collect()
}

#[test]
fn a7_the_four_places_group_lines_under_from_concepts_with_running_numbers() {
    let dir = make_two_concepts_project();
    let pair = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    let expected: ConceptGroups = vec![
        ("주문".to_owned(), vec![pair("주문", "결제")]),
        (
            "환불".to_owned(),
            vec![pair("환불", "결제"), pair("환불", "배송")],
        ),
    ];

    let reason = read_stop_reason(&stop(dir.path(), "s1"));
    assert_eq!(read_concept_groups(&reason), expected, "{reason}");
    assert!(
        reason.contains(
            "In the frame:\nFrom 주문\n1. 주문 -> 결제 in src/order.rs: use crate::payment::Payment;\nFrom 환불\n2. 환불 -> 결제 in src/refund.rs"
        ),
        "{reason}"
    );
    assert!(
        reason.contains("\n3. 환불 -> 배송 in src/refund.rs"),
        "{reason}"
    );

    let listed = run_ok(dir.path(), &["new-links"]);
    assert_eq!(read_concept_groups(&listed), expected, "{listed}");
    assert!(
        reason.contains(listed.split_once("\nSettle:").unwrap().0.trim_end()),
        "{listed}\n---\n{reason}"
    );

    let diff = run_ok(dir.path(), &["diff"]);
    let section = diff
        .split("### New links outside the specs")
        .nth(1)
        .unwrap_or_else(|| panic!("{diff}"));
    assert_eq!(read_concept_groups(section), expected, "{diff}");

    let view = read_view_new_links(dir.path());
    assert_eq!(read_view_concept_groups(&view), expected, "{view}");
}

#[test]
fn spec_places_without_a_concept_map_give_new_links() {
    let dir = make_project(false);
    fs::remove_file(dir.path().join(".vg/ontology/concepts")).unwrap();
    import(
        dir.path(),
        vec![
            make_block("M1", &[("from", "환불"), ("at", "src/refund.rs#validate")]),
            make_block("M2", &[("from", "결제"), ("at", "src/payment.rs#Payment")]),
        ],
    );
    let out = run_ok(dir.path(), &["new-links"]);
    assert_eq!(list_numbered(&out), vec!["1. 환불 -> 결제"], "{out}");
    assert!(
        out.contains("1. 환불 -> 결제 in src/refund.rs: use crate::payment::Payment;"),
        "{out}"
    );
    run_ok(dir.path(), &["new-links", "settle", "--detail", "1"]);
    let again = run_ok(dir.path(), &["new-links"]);
    assert!(list_numbered(&again).is_empty(), "{again}");
    assert!(!again.contains("concept map"), "{again}");
}

#[test]
fn internal_count_is_cached_and_low_priority_and_forbidden_show_in_new_links_diff_and_view() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    write_file(
        root,
        ".vg/config.toml",
        "[new_links]\nauto_detail_low_priority = false\n",
    );
    let service = publish_kind(&store, "service");
    let ui = publish_kind(&store, "ui");
    let db = publish_kind(&store, "db");
    let utility = publish_kind(&store, "utility");
    publish_definition(&store, "uses", &service, &service);
    let mut forbidden = RelationSchema::make("calls", &ui, &db).unwrap();
    forbidden.forbidden = true;
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();
    publish_term(&store, "환불", &service);
    publish_term(&store, "화면", &ui);
    publish_term(&store, "저장소", &db);
    publish_term(&store, "도구", &utility);
    write_file(
        root,
        ".vg/ontology/concepts",
        "환불: src/refund/api.rs\n화면: src/ui/\n저장소: src/db/\n도구: src/util/\n",
    );
    write_file(
        root,
        "src/lib.rs",
        "pub mod db;\npub mod refund;\npub mod ui;\npub mod util;\n",
    );
    write_file(root, "src/refund/mod.rs", "pub mod api;\npub mod part;\n");
    write_file(root, "src/ui/mod.rs", "pub mod page;\n");
    write_file(root, "src/db/mod.rs", "pub mod pool;\n");
    write_file(root, "src/util/mod.rs", "pub mod fmt;\n");
    write_file(root, "src/refund/api.rs", "pub fn refund() {}\n");
    write_file(root, "src/refund/part.rs", "pub fn part() {}\n");
    write_file(root, "src/ui/page.rs", "pub fn render() {}\n");
    write_file(root, "src/db/pool.rs", "pub fn query() {}\n");
    write_file(root, "src/util/fmt.rs", "pub fn format_money() {}\n");
    commit_all(root);

    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/refund/api.rs",
        "use crate::refund::part::part;\nuse crate::util::fmt::format_money;\npub fn refund() {}\n",
    );
    write_file(
        root,
        "src/ui/page.rs",
        "use crate::db::pool::query;\npub fn render() {}\n",
    );
    commit_all(root);

    let first = run_ok(root, &["new-links"]);
    assert!(first.contains("Low priority (utility/shared):"), "{first}");
    assert!(first.contains("1. 환불 -> 도구"), "{first}");
    assert!(first.contains("Forbidden by the frame (1):"), "{first}");
    assert!(
        first.contains("화면 -> 저장소 in src/ui/page.rs"),
        "{first}"
    );
    assert!(first.contains("Internal (hidden): 1"), "{first}");

    let shown: Value =
        serde_json::from_str(&fs::read_to_string(root.join(SHOWN)).unwrap()).unwrap();
    assert_eq!(shown["internal"], 1, "{shown}");

    let second = run_ok(root, &["new-links"]);
    assert!(second.contains("Internal (hidden): 1"), "{second}");

    let diff = run_ok(root, &["diff"]);
    assert!(diff.contains("Forbidden by the frame:"), "{diff}");
    assert!(diff.contains("화면 -> 저장소 in src/ui/page.rs"), "{diff}");
    assert!(diff.contains("Low priority (utility/shared):"), "{diff}");
    assert!(diff.contains("Internal (hidden): 1."), "{diff}");

    let view = read_view_new_links(root);
    assert_eq!(view["groups"][0]["frame"], "low_priority", "{view}");
    assert_eq!(view["internal"], 1, "{view}");
    let forbidden_pairs = list_view_pairs(view["forbidden"].as_array().unwrap());
    assert_eq!(forbidden_pairs, vec!["화면 -> 저장소"], "{view}");
}
