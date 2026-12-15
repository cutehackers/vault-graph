#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    ActionDefinition, ActionId, Approver, Basis, Constraint, Entity, EntityId, Evidence, Fact,
    FactId, Judgment, Kind, KindId, Published, RelationSchema, Rule, RuleId, Source, Triple,
};
use vg_store::{GraphIndex as _, Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-09-refund";
const INTENT_FILE: &str = ".vg/ontology/intent/2026-12-09-refund.json";
const REVERSED_LINE: &str =
    "reversed: M13 main host runsOn payment service: the frame has runs on from service to host";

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

fn make_evidence() -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/deploy.md".into(),
        },
        quote: "the payment service runs on the main host".into(),
    }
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

fn publish_entity(store: &Store, name: &str, kind: &KindId) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: Vec::new(),
            kinds: vec![kind.clone()],
            anchors: Vec::new(),
            evidence: make_evidence(),
            merged_into: None,
        }))
        .unwrap();
}

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    let service = publish_kind(&store, "service");
    let host = publish_kind(&store, "host");
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("runs on", &service, &host).unwrap(),
        ))
        .unwrap();
    publish_entity(&store, "payment service", &service);
    publish_entity(&store, "main host", &host);
    dir
}

fn read_fixture() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("spec-export.json"),
    )
    .unwrap()
}

fn read_fixture_value() -> Value {
    serde_json::from_str(&read_fixture()).unwrap()
}

fn write_input(project: &Path, name: &str, value: &Value) -> String {
    let path = project.join(name);
    fs::write(&path, value.to_string()).unwrap();
    path.display().to_string()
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

fn make_export(spec: &str, blocks: Vec<Value>) -> Value {
    json!({
        "format": 1,
        "spec": spec,
        "file": format!("docs/specs/{spec}/spec.html"),
        "blocks": blocks,
    })
}

fn read_folder(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn import(project: &Path, value: &Value) -> Run {
    let run = run_vg(project, &["intent", "import", "-"], &value.to_string());
    assert_eq!(run.code, Some(0), "{}", run.err);
    run
}

fn read_intent(project: &Path, spec: &str) -> String {
    fs::read_to_string(
        project
            .join(".vg/ontology/intent")
            .join(format!("{spec}.json")),
    )
    .unwrap()
}

#[test]
fn check_reports_a_mismatch_ends_with_zero_and_writes_nothing() {
    let dir = make_project();
    let before = read_folder(&dir.path().join(".vg"));
    let fixture = write_input(dir.path(), "export.json", &read_fixture_value());
    let run = run_vg(dir.path(), &["intent", "check", &fixture], "");
    assert_eq!(run.code, Some(0), "{}", run.err);
    assert_eq!(run.out, format!("{REVERSED_LINE}\nfits: 1\n"));
    assert_eq!(read_folder(&dir.path().join(".vg")), before);
    assert!(!dir.path().join(INTENT_FILE).exists());
}

#[test]
fn import_prints_the_check_report_and_one_path_line_from_a_file_or_standard_input() {
    let dir = make_project();
    let fixture = write_input(dir.path(), "export.json", &read_fixture_value());
    let from_file = run_vg(dir.path(), &["intent", "check", &fixture], "");
    let from_stdin = run_vg(dir.path(), &["intent", "check", "-"], &read_fixture());
    assert_eq!(from_stdin.code, Some(0), "{}", from_stdin.err);
    assert_eq!(from_stdin.out, from_file.out);
    let imported = run_vg(dir.path(), &["intent", "import", "-"], &read_fixture());
    assert_eq!(imported.code, Some(0), "{}", imported.err);
    assert_eq!(
        imported.out,
        format!("{}wrote {INTENT_FILE}\n", from_file.out)
    );
    let again = run_vg(dir.path(), &["intent", "import", &fixture], "");
    assert_eq!(again.out, imported.out);
}

#[test]
fn importing_twice_or_in_another_order_gives_the_same_bytes_with_all_eight_kinds() {
    let dir = make_project();
    import(dir.path(), &read_fixture_value());
    let first = fs::read(dir.path().join(INTENT_FILE)).unwrap();
    import(dir.path(), &read_fixture_value());
    assert_eq!(fs::read(dir.path().join(INTENT_FILE)).unwrap(), first);
    let mut shuffled = read_fixture_value();
    let blocks = shuffled["blocks"].as_array_mut().unwrap();
    blocks.reverse();
    blocks.swap(1, 6);
    import(dir.path(), &shuffled);
    assert_eq!(fs::read(dir.path().join(INTENT_FILE)).unwrap(), first);
    let text = String::from_utf8(first).unwrap();
    for kind in ["D", "I", "A", "F", "R", "X", "O", "M"] {
        assert!(
            text.contains(&format!("\"kind\": \"{kind}\"")),
            "no item of kind {kind}"
        );
    }
}

#[test]
fn a_block_id_finds_the_source_place_and_at_and_two_specs_keep_their_own_items() {
    let dir = make_project();
    import(dir.path(), &read_fixture_value());
    import(
        dir.path(),
        &make_export("2026-12-10-later", vec![make_block("M12", &[])]),
    );
    let text = read_intent(dir.path(), SPEC);
    let parsed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["spec"], "2026-12-09-refund");
    let m12 = parsed["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["id"] == "M12")
        .unwrap();
    assert_eq!(m12["file"], "docs/specs/2026-12-09-refund/spec.html");
    assert_eq!(m12["line"], 76);
    assert_eq!(m12["hash"], "92a3b4c5");
    assert!(text.contains("src/refund.rs#refund"));
    assert!(text.contains("no/such/file.rs"));
    assert!(text.contains("src/refund.rs#pay_once"));
    let x1 = parsed["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["id"] == "X1")
        .unwrap();
    assert_eq!(x1["file"], "docs/specs/2026-12-09-refund/research/today.md");
    let layer = Store::open(dir.path()).read_intent_layer().unwrap();
    assert!(
        layer
            .items
            .iter()
            .any(|item| item.iri == "urn:vg:intent:2026-12-10-later-m12")
    );
    assert!(
        layer
            .items
            .iter()
            .any(|item| item.iri == "urn:vg:intent:2026-12-09-refund-m12")
    );
}

#[test]
fn replaces_becomes_a_supersedes_link_and_a_missing_target_is_reported() {
    let dir = make_project();
    let export = make_export(
        SPEC,
        vec![
            make_block("D1", &[("replaces", "D2, 2026-12-01-old:D3")]),
            make_block("D2", &[]),
        ],
    );
    let run = import(dir.path(), &export);
    let layer = Store::open(dir.path()).read_intent_layer().unwrap();
    let d1 = layer
        .items
        .iter()
        .find(|item| item.iri == "urn:vg:intent:2026-12-09-refund-d1")
        .unwrap();
    assert!(
        d1.supersedes
            .contains(&"urn:vg:intent:2026-12-09-refund-d2".to_owned())
    );
    assert!(
        d1.supersedes
            .contains(&"urn:vg:intent:2026-12-01-old-d3".to_owned())
    );
    let missing: Vec<&str> = run
        .out
        .lines()
        .filter(|line| line.starts_with("replaced item not found: "))
        .collect();
    assert_eq!(
        missing,
        ["replaced item not found: 2026-12-09-refund:D1 replaces 2026-12-01-old:D3"]
    );
    import(
        dir.path(),
        &make_export("2026-12-01-old", vec![make_block("D3", &[])]),
    );
    let again = import(dir.path(), &export);
    assert!(!again.out.contains("replaced item not found"));
}

#[test]
fn broken_exports_end_with_one_name_the_field_and_change_nothing() {
    let dir = make_project();
    import(dir.path(), &read_fixture_value());
    let before = read_folder(&dir.path().join(".vg"));
    let mut no_kind = read_fixture_value();
    no_kind["blocks"][2].as_object_mut().unwrap().remove("kind");
    let mut format_two = read_fixture_value();
    format_two["format"] = json!(2);
    let mut same_id = read_fixture_value();
    same_id["blocks"][1]["id"] = json!("D1");
    let mut bad_spec = read_fixture_value();
    bad_spec["spec"] = json!("../x");
    let cases = [
        (String::from("{ \"format\": 1,"), "not JSON"),
        (no_kind.to_string(), "blocks[2].kind: missing"),
        (format_two.to_string(), "format: found 2"),
        (same_id.to_string(), "blocks[1].id: \"D1\" appears twice"),
        (bad_spec.to_string(), "spec: \"../x\""),
    ];
    for (input, field) in cases {
        for action in ["check", "import"] {
            let run = run_vg(dir.path(), &["intent", action, "-"], &input);
            assert_eq!(run.code, Some(1), "{action} {field}: {}", run.out);
            assert!(
                run.err.contains(field),
                "{action}: {} lacks {field}",
                run.err
            );
            assert_eq!(read_folder(&dir.path().join(".vg")), before);
        }
    }
}

fn publish_rule(store: &Store) {
    let action = ActionDefinition {
        id: ActionId::make("force push").unwrap(),
        label: "force push".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = Rule {
        id: RuleId::make("no force push to main").unwrap(),
        statement: "Never force push to main".into(),
        action: action.id.clone(),
        constraint: Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec!["main".into()],
        },
        evidence: Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: "never force push to main".into(),
        },
        basis: Basis::AgentProposed,
        blocked_example: "git push --force origin main".into(),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: "Open a pull request instead.".into(),
    };
    store
        .publish_rule(
            &Published::wrap_original(rule),
            &Published::wrap_original(action),
        )
        .unwrap();
}

#[test]
fn import_changes_no_file_outside_the_intent_folder() {
    let dir = make_project();
    let store = Store::open(dir.path());
    store
        .publish_fact(&Published::wrap_original(Fact {
            id: FactId::make("payment service runs on main host").unwrap(),
            statement: "The payment service runs on the main host.".into(),
            evidence: make_evidence(),
            triple: Some(Triple {
                subject: EntityId::make("payment service").unwrap(),
                predicate: "runs on".into(),
                object: EntityId::make("main host").unwrap(),
            }),
            valid_from: None,
            supersedes: None,
            confirmed: false,
        }))
        .unwrap();
    publish_rule(&store);
    store
        .record_judgment(&Judgment {
            at: 1,
            by: Approver::Terminal,
            action: "approve".into(),
            target: "kind:service".into(),
            details: BTreeMap::new(),
        })
        .unwrap();
    let ontology = dir.path().join(".vg/ontology");
    for name in ["entities.jsonl", "facts.jsonl", "frame.toml", "rules.jsonl"] {
        assert!(ontology.join(name).is_file(), "{name} is missing");
    }
    let before = read_folder(&dir.path().join(".vg"));
    assert!(before.keys().any(|path| path.ends_with("judgments.jsonl")));
    import(dir.path(), &read_fixture_value());
    let mut after = read_folder(&dir.path().join(".vg"));
    assert!(after.remove(&dir.path().join(INTENT_FILE)).is_some());
    assert!(
        after
            .remove(&dir.path().join(".vg/cache/graph.idx"))
            .is_some()
    );
    assert!(
        after
            .remove(&dir.path().join(".vg/ontology/entities.jsonl"))
            .is_some()
    );
    let mut expected_before = before;
    expected_before.remove(&dir.path().join(".vg/ontology/entities.jsonl"));
    assert_eq!(after, expected_before);

    let ontology = store.load().unwrap();
    let payment = ontology.find_named_entity("payment service").unwrap();
    assert_eq!(
        payment.anchors,
        vec!["src/refund.rs#refund", "no/such/file.rs"]
    );
    assert!(dir.path().join(".vg/cache/graph.idx").is_file());
    let gate = store.open_graph_index().read_gate().unwrap().unwrap();
    assert!(
        gate.resolve_anchor("src/refund.rs#refund")
            .is_some_and(|id| *id == payment.id)
    );
}

#[test]
fn importing_again_without_a_block_warns_about_it_and_the_link_to_it() {
    let dir = make_project();
    import(
        dir.path(),
        &make_export(SPEC, vec![make_block("D1", &[]), make_block("D2", &[])]),
    );
    import(
        dir.path(),
        &make_export(
            "2026-12-10-later",
            vec![make_block("D1", &[("basis", "2026-12-09-refund:D2")])],
        ),
    );
    let run = import(dir.path(), &make_export(SPEC, vec![make_block("D1", &[])]));
    let warnings: Vec<&str> = run
        .out
        .lines()
        .filter(|line| line.starts_with("warning: "))
        .collect();
    assert_eq!(
        warnings,
        [
            "warning: removed block 2026-12-09-refund:D2",
            "warning: 2026-12-10-later:D1 points to the removed block 2026-12-09-refund:D2",
        ]
    );
    assert!(!read_intent(dir.path(), SPEC).contains("\"id\": \"D2\""));
}

#[test]
fn a_held_lock_ends_import_with_one_and_leaves_the_file() {
    let dir = make_project();
    import(dir.path(), &read_fixture_value());
    let before = fs::read(dir.path().join(INTENT_FILE)).unwrap();
    let holder = OpenOptions::new()
        .write(true)
        .open(dir.path().join(".vg/.lock"))
        .unwrap();
    holder.try_lock().unwrap();
    let run = run_vg(
        dir.path(),
        &["intent", "import", "-"],
        &make_export(SPEC, vec![make_block("D1", &[])]).to_string(),
    );
    assert_eq!(run.code, Some(1), "{}", run.out);
    assert!(run.err.contains("another vg process"), "{}", run.err);
    assert_eq!(fs::read(dir.path().join(INTENT_FILE)).unwrap(), before);
}

#[test]
fn without_vg_both_commands_end_with_one_and_point_to_vg_init() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().display().to_string();
    for action in ["check", "import"] {
        let run = run_vg(
            dir.path(),
            &["--project", &project, "intent", action, "-"],
            &read_fixture(),
        );
        assert_eq!(run.code, Some(1), "{action}: {}", run.out);
        assert!(run.err.contains("vg init"), "{action}: {}", run.err);
        assert!(!dir.path().join(".vg").exists());
    }
}

fn call_mcp(project: &Path, tool: &str, arguments: &Value) -> String {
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
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        },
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

#[test]
fn put_cli_flags_auto_assign_ids_upsert_sync_entities_and_reject_mismatches() {
    let dir = make_project();
    let spec = "2026-12-14-ledger";

    let first_d = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            spec,
            "--kind",
            "D",
            "--title",
            "Append-only ledger",
            "--text",
            "Entries are immutable.",
            "--by",
            "사람",
        ],
        "",
    );
    assert_eq!(first_d.code, Some(0), "{}", first_d.err);
    assert!(
        first_d
            .out
            .contains("wrote .vg/ontology/intent/2026-12-14-ledger.json")
    );
    assert!(first_d.out.contains("compiled .vg/cache/graph.idx:"));

    let first_m = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            spec,
            "--kind",
            "M",
            "--from",
            "payment service",
            "--rel",
            "runsOn",
            "--to",
            "main host",
            "--at",
            "src/pay.rs#charge",
        ],
        "",
    );
    assert_eq!(first_m.code, Some(0), "{}", first_m.err);
    assert!(first_m.out.contains("fits: 1"), "{}", first_m.out);
    assert!(
        first_m
            .out
            .contains("entities: 0 created (-), 1 enriched (payment-service)"),
        "{}",
        first_m.out
    );

    let second_m = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            spec,
            "--kind",
            "M",
            "--from",
            "ledger writer",
            "--rel",
            "writesTo",
            "--to",
            "audit log",
            "--at",
            "src/ledger.rs#append,src/ledger.rs",
        ],
        "",
    );
    assert_eq!(second_m.code, Some(0), "{}", second_m.err);
    assert!(
        second_m
            .out
            .contains("entities: 2 created (ledger-writer, audit-log)"),
        "{}",
        second_m.out
    );

    let parsed: Value = serde_json::from_str(&read_intent(dir.path(), spec)).unwrap();
    let ids: Vec<&str> = parsed["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["D1", "M1", "M2"]);

    let upsert_d1 = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            spec,
            "--id",
            "D1",
            "--title",
            "Append-only ledger v2",
        ],
        "",
    );
    assert_eq!(upsert_d1.code, Some(0), "{}", upsert_d1.err);
    let parsed_after: Value = serde_json::from_str(&read_intent(dir.path(), spec)).unwrap();
    let d1 = parsed_after["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["id"] == "D1")
        .unwrap();
    assert_eq!(d1["title"], "Append-only ledger v2");
    assert_eq!(parsed_after["blocks"].as_array().unwrap().len(), 3);

    let before_invalid = read_intent(dir.path(), spec);
    let mismatch = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            spec,
            "--kind",
            "M",
            "--id",
            "I1",
            "--title",
            "Wrong prefix",
        ],
        "",
    );
    assert_eq!(mismatch.code, Some(1));
    assert!(
        mismatch.err.contains("does not match --kind M"),
        "{}",
        mismatch.err
    );
    assert_eq!(read_intent(dir.path(), spec), before_invalid);

    let missing_title = run_vg(
        dir.path(),
        &["intent", "put", "--spec", spec, "--kind", "I"],
        "",
    );
    assert_eq!(missing_title.code, Some(1));
    assert!(
        missing_title.err.contains("--title is required"),
        "{}",
        missing_title.err
    );
}

#[test]
fn put_json_stdin_and_file_upserts_and_accepts_full_spec_export() {
    let dir = make_project();
    let spec = "2026-12-14-billing";

    let initial = json!({
        "spec": spec,
        "blocks": [
            {
                "id": "I1",
                "kind": "I",
                "title": "Never double bill",
                "text": "Charge at most once.",
                "at": ["src/bill.rs#charge"]
            },
            {
                "id": "M1",
                "kind": "M",
                "from": "billing service",
                "rel": "runsOn",
                "to": "main host",
                "at": ["src/bill.rs#charge"]
            }
        ],
        "work": [
            { "items": ["I1"], "files": ["src/bill.rs"] }
        ]
    });
    let put_stdin = run_vg(dir.path(), &["intent", "put", "-"], &initial.to_string());
    assert_eq!(put_stdin.code, Some(0), "{}", put_stdin.err);
    assert!(put_stdin.out.contains("fits: 0"), "{}", put_stdin.out);

    let update = json!({
        "spec": spec,
        "blocks": [
            {
                "id": "A1",
                "kind": "A",
                "title": "Duplicate charge rejected",
                "covers": ["I1"],
                "check": ["tests/bill.rs"]
            }
        ]
    });
    let put_update = run_vg(dir.path(), &["intent", "put", "-"], &update.to_string());
    assert_eq!(put_update.code, Some(0), "{}", put_update.err);

    let parsed: Value = serde_json::from_str(&read_intent(dir.path(), spec)).unwrap();
    let ids: Vec<&str> = parsed["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["I1", "A1", "M1"]);
    assert_eq!(parsed["work"][0]["items"], json!(["I1"]));

    let fixture = write_input(dir.path(), "export.json", &read_fixture_value());
    let put_export = run_vg(dir.path(), &["intent", "put", &fixture], "");
    assert_eq!(put_export.code, Some(0), "{}", put_export.err);
    assert!(put_export.out.contains(REVERSED_LINE), "{}", put_export.out);
    assert!(dir.path().join(INTENT_FILE).is_file());
}

#[test]
fn mcp_vg_intent_put_creates_entities_enriches_anchors_and_compiles_graph_for_vg_query() {
    let dir = make_project();
    let submission = json!({
        "spec": "2026-12-14-payout",
        "blocks": [
            {
                "id": "D1",
                "kind": "D",
                "title": "Payouts settle in batches",
                "by": "사람",
                "at": ["src/payout.rs#settle"]
            },
            {
                "id": "M1",
                "kind": "M",
                "from": "payout worker",
                "rel": "runsOn",
                "to": "main host",
                "at": ["src/payout.rs#settle"]
            },
            {
                "id": "M2",
                "kind": "M",
                "from": "payment service",
                "rel": "triggers",
                "to": "payout worker",
                "at": ["src/pay.rs#trigger_payout"]
            }
        ]
    });
    let answer = call_mcp(dir.path(), "vg_intent_put", &submission);
    assert!(
        answer.contains("wrote .vg/ontology/intent/2026-12-14-payout.json"),
        "{answer}"
    );
    assert!(answer.contains("payout-worker"), "{answer}");
    assert!(answer.contains("payment-service"), "{answer}");
    assert!(answer.contains("compiled .vg/cache/graph.idx:"), "{answer}");

    let queried = call_mcp(dir.path(), "vg_query", &json!({ "file": "src/payout.rs" }));
    assert!(queried.contains("payout worker"), "{queried}");
    assert!(queried.contains("Payouts settle in batches"), "{queried}");

    let store = Store::open(dir.path());
    let ontology = store.load().unwrap();
    let payment = ontology.find_named_entity("payment service").unwrap();
    assert!(
        payment
            .anchors
            .contains(&"src/pay.rs#trigger_payout".to_owned())
    );
    let worker = ontology.find_named_entity("payout worker").unwrap();
    assert_eq!(worker.anchors, vec!["src/payout.rs#settle"]);
}

#[test]
fn check_import_and_put_report_forbidden_relations_clearly() {
    let dir = make_project();
    let store = Store::open(dir.path());
    let ui = publish_kind(&store, "ui");
    let db = publish_kind(&store, "db");
    let web_ui = KindId::make("web-ui").unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: web_ui.clone(),
            label: "web-ui".into(),
            description: "Frontend".into(),
            parent: Some(ui),
        }))
        .unwrap();
    let mut forbidden = RelationSchema::make("calls", &KindId::make("ui").unwrap(), &db).unwrap();
    forbidden.forbidden = true;
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();
    publish_entity(&store, "checkout ui", &web_ui);
    publish_entity(&store, "ledger db", &db);

    let export = make_export(
        "2026-12-14-boundary",
        vec![make_block(
            "M1",
            &[
                ("from", "checkout ui"),
                ("rel", "calls"),
                ("to", "ledger db"),
                ("at", "src/ui.ts"),
            ],
        )],
    );
    let checked = run_vg(dir.path(), &["intent", "check", "-"], &export.to_string());
    assert_eq!(checked.code, Some(0), "{}", checked.err);
    assert!(
        checked.out.contains(
            "forbidden: M1 checkout ui calls ledger db: the frame forbids calls from ui to db"
        ),
        "{}",
        checked.out
    );

    let imported = run_vg(dir.path(), &["intent", "import", "-"], &export.to_string());
    assert_eq!(imported.code, Some(0), "{}", imported.err);
    assert!(
        imported.out.contains(
            "forbidden: M1 checkout ui calls ledger db: the frame forbids calls from ui to db"
        ),
        "{}",
        imported.out
    );

    let put = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            "2026-12-14-boundary-put",
            "--kind",
            "M",
            "--from",
            "checkout ui",
            "--rel",
            "calls",
            "--to",
            "ledger db",
        ],
        "",
    );
    assert_eq!(put.code, Some(0), "{}", put.err);
    assert!(
        put.out.contains(
            "forbidden: M1 checkout ui calls ledger db: the frame forbids calls from ui to db"
        ),
        "{}",
        put.out
    );
}
