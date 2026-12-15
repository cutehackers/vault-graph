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
const WORDS: &str = "1번은 결제의 다른 표기야";

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> Run {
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
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_ok(project: &Path, args: &[&str]) -> String {
    let run = run_vg(project, args, "");
    assert_eq!(run.code, Some(0), "{args:?}\n{}{}", run.out, run.err);
    run.out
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

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "change"]);
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn publish_entity(store: &Store, name: &str, kind: Option<&KindId>) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: Vec::new(),
            kinds: kind.cloned().into_iter().collect(),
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

fn make_project(payment_has_a_kind: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git(root, &["init", "-q", "-b", "main"]);
    let store = Store::open(root);
    store.init(Sharing::Team).unwrap();
    let service = KindId::make("service").unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: service.clone(),
            label: "service".into(),
            description: "Things of service.".into(),
            parent: None,
        }))
        .unwrap();
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("uses", &service, &service).unwrap(),
        ))
        .unwrap();
    publish_entity(&store, "결제", payment_has_a_kind.then_some(&service));
    publish_entity(&store, "주문", Some(&service));
    publish_entity(&store, "배송", Some(&service));
    write_file(
        root,
        ".vg/ontology/concepts",
        "Payment: src/payment.rs\n주문: src/order.rs\n배송: src/ship.rs\n",
    );
    write_file(root, "src/payment.rs", "pub struct Payment;\n");
    write_file(root, "src/order.rs", "pub struct Order;\n");
    write_file(root, "src/ship.rs", "pub fn ship() {}\n");
    commit_all(root);
    run_git(root, &["checkout", "-q", "-b", "feature"]);
    write_file(
        root,
        "src/order.rs",
        "use crate::payment::Payment;\n\npub struct Order;\n",
    );
    commit_all(root);
    dir
}

fn check_the_m_block(project: &Path) -> String {
    let export = json!({
        "format": 1,
        "spec": "2026-12-11-pay",
        "file": "docs/specs/2026-12-11-pay/spec.html",
        "blocks": [{
            "id": "M1",
            "kind": "M",
            "title": "payment uses shipping",
            "text": "Payment uses 배송.",
            "file": "docs/specs/spec.html",
            "line": 5,
            "hash": "0a1b2c3d",
            "fields": [
                { "name": "from", "value": "Payment", "line": 6 },
                { "name": "rel", "value": "uses", "line": 6 },
                { "name": "to", "value": "배송", "line": 6 },
            ],
        }],
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let out = run_ok(project, &["intent", "check", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
    out
}

fn say(project: &Path, prompt: &str) {
    let input = json!({ "session_id": "s1", "prompt": prompt });
    run_vg(project, &["hook", "prompt"], &input.to_string());
}

fn stop(project: &Path, session: &str) -> String {
    let input = json!({ "session_id": session, "stop_hook_active": false });
    run_vg(project, &["hook", "stop"], &input.to_string()).out
}

fn call_mcp(project: &Path, arguments: &Value) -> String {
    let mut child = Command::new(VG)
        .arg("mcp")
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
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
        "params": { "name": "vg_review", "arguments": arguments },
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

fn read_aliases(project: &Path, name: &str) -> Vec<String> {
    Store::open(project)
        .load()
        .unwrap()
        .find_named_entity(name)
        .unwrap()
        .aliases
        .clone()
}

fn list_actions(project: &Path) -> Vec<String> {
    Store::open(project)
        .read_judgments()
        .unwrap()
        .into_iter()
        .map(|judgment| judgment.action)
        .collect()
}

fn find_group_of<'a>(list: &'a str, pair: &str) -> &'a str {
    let mut group = "";
    for line in list.lines() {
        if line.ends_with(':') && !line.contains(". ") {
            group = line;
        }
        if line.contains(pair) {
            return group;
        }
    }
    panic!("{pair} is not in\n{list}")
}

#[test]
fn a2_one_sentence_binds_the_concept_and_the_frame_checks_work_until_unbind() {
    let dir = make_project(true);
    let root = dir.path();
    let links = run_ok(root, &["new-links"]);
    assert_eq!(
        find_group_of(&links, "주문 -> Payment"),
        "Frame not checked:"
    );
    assert!(links.contains("no entity is named Payment"), "{links}");
    let m_block = check_the_m_block(root);
    assert!(m_block.contains("unchecked: M1"), "{m_block}");

    say(root, "what waits for review?");
    let list = call_mcp(root, &json!({ "action": "list" }));
    assert!(
        list.contains("  1. concept Payment: no entity matches, files src/payment.rs"),
        "{list}"
    );
    assert!(list.contains("entity:"), "{list}");
    let invented = call_mcp(
        root,
        &json!({ "action": "approve_batch", "words": WORDS, "choose": ["1=term:결제"] }),
    );
    assert!(invented.starts_with("Refused."), "{invented}");
    std::thread::sleep(Duration::from_millis(1100));
    say(root, WORDS);
    let other = call_mcp(
        root,
        &json!({ "action": "approve_batch", "words": "Payment is 결제", "choose": ["1=term:결제"] }),
    );
    assert!(other.starts_with("Refused."), "{other}");
    assert!(read_aliases(root, "결제").is_empty());
    assert!(list_actions(root).is_empty());

    let done = call_mcp(
        root,
        &json!({ "action": "approve_batch", "words": WORDS, "choose": ["1=term:결제"] }),
    );
    assert!(done.starts_with("Approved 1, rejected 0."), "{done}");
    assert_eq!(read_aliases(root, "결제"), vec!["Payment"]);
    assert_eq!(list_actions(root), vec!["bind_concept"]);
    let bound = &Store::open(root).read_judgments().unwrap()[0];
    assert_eq!(bound.details["words"], WORDS);

    let links = run_ok(root, &["new-links"]);
    assert_eq!(find_group_of(&links, "주문 -> Payment"), "In the frame:");
    let m_block = check_the_m_block(root);
    assert!(!m_block.contains("unchecked"), "{m_block}");
    assert!(m_block.contains("fits: 1"), "{m_block}");

    let unbound = run_ok(root, &["review", "unbind", "Payment"]);
    assert!(unbound.contains("Payment"), "{unbound}");
    assert!(read_aliases(root, "결제").is_empty());
    assert_eq!(list_actions(root), vec!["bind_concept", "undo"]);
    let links = run_ok(root, &["new-links"]);
    assert_eq!(
        find_group_of(&links, "주문 -> Payment"),
        "Frame not checked:"
    );
    let again = run_vg(root, &["review", "unbind", "Payment"], "");
    assert_ne!(again.code, Some(0), "{}", again.out);
}

#[test]
fn f1_a_term_without_a_kind_gives_the_reason_has_no_kind_after_the_terminal_binds_it() {
    let dir = make_project(false);
    let root = dir.path();
    let list = run_ok(root, &["review"]);
    assert!(
        list.contains("  1. concept Payment: no entity matches, files src/payment.rs"),
        "{list}"
    );
    let done = run_ok(
        root,
        &["review", "approve", "--all", "--choose", "1=entity:결제"],
    );
    assert!(done.starts_with("Approved 1, rejected 0."), "{done}");
    assert_eq!(read_aliases(root, "결제"), vec!["Payment"]);
    let links = run_ok(root, &["new-links"]);
    assert_eq!(
        find_group_of(&links, "주문 -> Payment"),
        "Frame not checked:"
    );
    assert!(links.contains("has no kind"), "{links}");
    assert!(!links.contains("no entity is named Payment"), "{links}");
    let m_block = check_the_m_block(root);
    assert!(m_block.contains("has no kind"), "{m_block}");
    assert!(run_ok(root, &["review"]).contains("Nothing is waiting"));
}

#[test]
fn d4_the_stop_hook_shows_a_list_of_only_concept_lines_once_a_session() {
    let dir = make_project(true);
    let root = dir.path();
    std::fs::write(
        root.join(".vg/config.toml"),
        "[hooks]\nstop_mode = \"block\"\n",
    )
    .unwrap();
    run_ok(root, &["new-links"]);
    let first = stop(root, "s1");
    assert!(
        first.contains("1. concept Payment: no entity matches, files src/payment.rs"),
        "{first}"
    );
    assert!(first.contains("entity:"), "{first}");
    assert!(stop(root, "s1").is_empty());
}
