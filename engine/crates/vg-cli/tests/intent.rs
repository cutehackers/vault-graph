#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    ActionDefinition, ActionId, Approver, Basis, Constraint, Entity, EntityId, Evidence, Fact,
    FactId, Judgment, Kind, KindId, Published, RelationSchema, Rule, RuleId, Source, Triple,
};
use vg_store::{Sharing, Store};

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
    assert_eq!(after, before);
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
