#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{CodeVerified, Entity, EntityId, Evidence, Fact, KindId, Published, Source, Triple};
use vg_store::Store;

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> (String, bool) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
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
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.success(),
    )
}

fn run_hook(project: &Path, kind: &str, input: &Value) -> String {
    let (out, ok) = run_vg(project, &["hook", kind], &input.to_string());
    assert!(ok, "a hook must always exit with 0");
    out
}

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let (_, ok) = run_vg(dir.path(), &["init"], "");
    assert!(ok);
    let action = vg_model::ActionDefinition {
        id: vg_model::ActionId::make("git force push").unwrap(),
        label: "git force push".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = vg_model::Rule {
        id: vg_model::RuleId::make("no force push to main").unwrap(),
        statement: "Never force push to main".into(),
        action: action.id.clone(),
        constraint: vg_model::Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec!["main".into()],
        },
        evidence: Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: "never force push to main".into(),
        },
        basis: vg_model::Basis::AgentProposed,
        blocked_example: "git push --force origin main".into(),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    };
    Store::open(dir.path())
        .publish_rule(
            &Published::wrap_original(rule),
            &Published::wrap_original(action),
        )
        .unwrap();
    dir
}

#[test]
fn pre_tool_denies_a_violating_call_with_the_rule_and_logs_it() {
    let dir = make_project();
    let sub = dir.path().join("src/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let out = run_hook(
        dir.path(),
        "pre-tool",
        &json!({
            "session_id": "s1",
            "cwd": sub,
            "tool_name": "Bash",
            "tool_input": { "command": "git push -f origin main" },
        }),
    );
    let decision: Value = serde_json::from_str(&out).unwrap();
    let specific = &decision["hookSpecificOutput"];
    assert_eq!(specific["hookEventName"], "PreToolUse");
    assert_eq!(specific["permissionDecision"], "deny");
    let reason = specific["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.contains("Never force push to main"));
    assert!(reason.contains("docs/git.md"));

    let log = std::fs::read_to_string(dir.path().join(".vg/ontology/log/verdicts.jsonl")).unwrap();
    let line: Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!(line["session_id"], "s1");
    assert_eq!(line["verdict"]["verdict"], "deny");
}

#[test]
fn pre_tool_is_silent_for_an_allowed_call() {
    let dir = make_project();
    let out = run_hook(
        dir.path(),
        "pre-tool",
        &json!({ "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": "git push origin main" } }),
    );
    assert_eq!(out, "");
}

#[test]
fn hooks_do_nothing_without_an_ontology_and_never_fail_on_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let out = run_hook(
        dir.path(),
        "pre-tool",
        &json!({ "tool_name": "Bash", "tool_input": { "command": "git push -f origin main" } }),
    );
    assert_eq!(out, "");
    let (out, ok) = run_vg(dir.path(), &["hook", "pre-tool"], "not json");
    assert!(ok);
    assert_eq!(out, "");
}

#[test]
fn prompt_records_the_prompt_and_reports_related_rules() {
    let dir = make_project();
    Store::open(dir.path())
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make("force push").unwrap(),
            label: "force push".into(),
            aliases: vec!["강제 푸시".into()],
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: make_evidence("docs/git.md", "force push"),
            merged_into: None,
        }))
        .unwrap();

    let out = run_hook(
        dir.path(),
        "prompt",
        &json!({ "session_id": "s1", "prompt": "main에 강제 푸시 해 줘" }),
    );

    assert!(out.contains("rule: Never force push to main"));
    let record = std::fs::read_to_string(dir.path().join(".vg/sessions/s1.jsonl")).unwrap();
    assert!(record.contains("main에 강제 푸시 해 줘"));

    assert_eq!(
        run_hook(
            dir.path(),
            "prompt",
            &json!({ "session_id": "s1", "prompt": "안녕" })
        ),
        ""
    );
}

#[test]
fn stop_announces_a_pending_proposal_once() {
    let dir = make_project();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[hooks]\nstop_mode = \"block\"\n",
    )
    .unwrap();
    let proposal = json!({
        "id": "fridays", "created_at": 1, "announced": false,
        "item": { "kind": "fact", "fact": {
            "id": "fridays", "statement": "No deploys on Fridays",
            "evidence": { "source": { "kind": "document", "path": "ops.md" }, "quote": "no deploys on Fridays" }
        } }
    });
    std::fs::write(
        dir.path().join(".vg/ontology/proposed/fridays.json"),
        proposal.to_string(),
    )
    .unwrap();

    let input = json!({ "session_id": "s1", "stop_hook_active": false });
    let first: Value = serde_json::from_str(&run_hook(dir.path(), "stop", &input)).unwrap();
    assert_eq!(first["decision"], "block");
    assert!(
        first["reason"]
            .as_str()
            .unwrap()
            .contains("No deploys on Fridays")
    );
    assert_eq!(run_hook(dir.path(), "stop", &input), "");
}

#[test]
fn check_command_prints_the_verdict() {
    let dir = make_project();
    let (out, ok) = run_vg(
        dir.path(),
        &[
            "check",
            "--tool",
            "Bash",
            "--input",
            r#"{"command":"git push --force origin main"}"#,
        ],
        "",
    );
    assert!(ok);
    assert!(out.contains("Never force push to main"));
    let (out, _) = run_vg(
        dir.path(),
        &["check", "--tool", "Bash", "--input", r#"{"command":"ls"}"#],
        "",
    );
    assert_eq!(out.trim(), "allow");
}

fn make_evidence(path: &str, quote: &str) -> Evidence {
    Evidence {
        source: Source::Document { path: path.into() },
        quote: quote.into(),
    }
}

fn add_term(store: &Store, name: &str, kind: &str) {
    store
        .publish_entity(&Published::wrap_verified(
            Entity {
                id: EntityId::make(name).unwrap(),
                label: name.into(),
                aliases: vec![],
                kinds: vec![KindId::make(kind).unwrap()],
                anchors: vec![],
                evidence: make_evidence("docs/services.md", &format!("{name} exists.")),
                merged_into: None,
            },
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn add_fact(store: &Store, subject: &str, predicate: &str, object: &str, document: &str) {
    let statement = format!("{subject} {predicate} {object}");
    let fact = Fact::make_from_triple(
        Triple {
            subject: EntityId::make(subject).unwrap(),
            predicate: predicate.into(),
            object: EntityId::make(object).unwrap(),
        },
        statement.clone(),
        make_evidence(document, &format!("{statement}.")),
    )
    .unwrap();
    store
        .publish_fact(&Published::wrap_verified(
            fact,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn make_services() -> tempfile::TempDir {
    let dir = make_project();
    let store = Store::open(dir.path());
    for name in ["billing-api", "ledger-api", "quiet-api"] {
        add_term(&store, name, "service");
    }
    for name in ["mysql", "postgres"] {
        add_term(&store, name, "database");
    }
    add_fact(&store, "billing-api", "uses", "mysql", "docs/old.md");
    add_fact(&store, "billing-api", "uses", "postgres", "docs/new.md");
    dir
}

fn open_file(project: &Path, session: &str, path: &str) -> String {
    run_hook(
        project,
        "pre-tool",
        &json!({
            "session_id": session,
            "tool_name": "Edit",
            "tool_input": { "file_path": path, "old_string": "a", "new_string": "b" },
        }),
    )
}

fn use_tool(project: &Path, session: &str, tool: &str, input: &Value) -> String {
    run_hook(
        project,
        "pre-tool",
        &json!({ "session_id": session, "tool_name": tool, "tool_input": input }),
    )
}

fn read_file(project: &Path, session: &str, path: &str) -> String {
    use_tool(project, session, "Read", &json!({ "file_path": path }))
}

fn locate_index(project: &Path) -> std::path::PathBuf {
    project.join(".vg/cache/graph.idx")
}

fn read_index(project: &Path) -> Vec<u8> {
    std::fs::read(locate_index(project)).unwrap_or_default()
}

fn tell_with_a_full_read(project: &Path, session: &str, path: &str) -> String {
    let _ = std::fs::remove_file(locate_index(project));
    let out = open_file(project, session, path);
    assert!(read_index(project).starts_with(b"VGX2"));
    out
}

const BILLING: &str = "services/billing-api/src/main.rs";

#[test]
fn the_file_hook_answers_the_same_from_the_index_and_from_a_full_read() {
    let dir = make_services();
    let full = tell_with_a_full_read(dir.path(), "a1", BILLING);
    assert!(full.contains("billing-api uses mysql"), "{full}");
    assert!(full.contains("two answers"), "{full}");
    let fresh = read_index(dir.path());
    assert_eq!(open_file(dir.path(), "a2", BILLING), full);
    assert_eq!(read_index(dir.path()), fresh);

    add_fact(
        &Store::open(dir.path()),
        "billing-api",
        "reports to",
        "ledger-api",
        "docs/team.md",
    );
    let changed = tell_with_a_full_read(dir.path(), "b1", BILLING);
    assert_ne!(changed, full);
    assert!(
        changed.contains("billing-api reports to ledger-api"),
        "{changed}"
    );
    let rebuilt = read_index(dir.path());
    std::fs::write(locate_index(dir.path()), &fresh).unwrap();
    assert_eq!(open_file(dir.path(), "b2", BILLING), changed);
    assert_eq!(read_index(dir.path()), rebuilt);

    let half = rebuilt[..rebuilt.len() / 2].to_vec();
    std::fs::write(locate_index(dir.path()), half).unwrap();
    assert_eq!(open_file(dir.path(), "c1", BILLING), changed);
    assert_eq!(read_index(dir.path()), rebuilt);

    let mut other = rebuilt.clone();
    other[4..8].copy_from_slice(&999u32.to_le_bytes());
    assert_ne!(other, rebuilt);
    std::fs::write(locate_index(dir.path()), other).unwrap();
    assert_eq!(open_file(dir.path(), "d1", BILLING), changed);
    assert_eq!(read_index(dir.path()), rebuilt);
    assert_eq!(open_file(dir.path(), "d2", BILLING), changed);
}

#[test]
fn the_file_hook_answers_the_same_while_another_process_holds_the_lock() {
    let dir = make_services();
    let full = tell_with_a_full_read(dir.path(), "a1", BILLING);
    std::fs::remove_file(locate_index(dir.path())).unwrap();
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.path().join(".vg/.lock"))
        .unwrap();
    lock.lock().unwrap();
    assert_eq!(open_file(dir.path(), "a2", BILLING), full);
    assert!(!locate_index(dir.path()).exists());
    lock.unlock().unwrap();
    assert_eq!(open_file(dir.path(), "a3", BILLING), full);
    assert!(locate_index(dir.path()).exists());
}

#[test]
fn session_start_writes_the_file_index_again_after_the_originals_change() {
    let dir = make_services();
    let start = json!({ "session_id": "s1" });
    assert_eq!(run_hook(dir.path(), "session-start", &start), "");
    let first = read_index(dir.path());
    assert!(first.starts_with(b"VGX2"));

    add_fact(
        &Store::open(dir.path()),
        "ledger-api",
        "uses",
        "postgres",
        "docs/team.md",
    );
    assert_eq!(run_hook(dir.path(), "session-start", &start), "");
    let second = read_index(dir.path());
    assert_ne!(second, first);
    assert!(String::from_utf8_lossy(&second).contains("ledger-api uses postgres"));
}

#[cfg(unix)]
fn forbid_reading(path: &Path, forbidden: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = if forbidden { 0o000 } else { 0o644 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_term_group_already_told_ends_without_reading_the_originals() {
    let dir = make_services();
    let first = open_file(dir.path(), "s1", BILLING);
    assert!(first.contains("billing-api uses mysql"), "{first}");
    let ontology = dir.path().join(".vg/ontology");
    let originals = ["entities.jsonl", "facts.jsonl"].map(|name| ontology.join(name));
    for path in &originals {
        forbid_reading(path, true);
    }
    assert!(std::fs::read_to_string(&originals[0]).is_err());
    let (again, ok) = run_vg(
        dir.path(),
        &["hook", "pre-tool"],
        &json!({
            "session_id": "s1",
            "tool_name": "Edit",
            "tool_input": { "file_path": "services/billing-api/src/lib.rs", "old_string": "a", "new_string": "b" },
        })
        .to_string(),
    );
    for path in &originals {
        forbid_reading(path, false);
    }
    assert!(ok);
    assert_eq!(again, "");
}

fn list_file_marks(project: &Path) -> Vec<String> {
    std::fs::read_dir(project.join(".vg/sessions"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.contains("file-"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_path_whose_terms_have_nothing_to_show_leaves_no_mark() {
    let dir = make_services();
    let quiet = "services/quiet-api/src/main.rs";
    assert_eq!(open_file(dir.path(), "s1", quiet), "");
    assert!(read_index(dir.path()).starts_with(b"VGX2"));
    assert_eq!(open_file(dir.path(), "s1", quiet), "");
    assert_eq!(list_file_marks(dir.path()), Vec::<String>::new());
    assert!(open_file(dir.path(), "s1", BILLING).contains("billing-api uses mysql"));
    assert_eq!(list_file_marks(dir.path()).len(), 1);
}

fn make_spec_block(id: &str, title: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": title,
        "text": "body",
        "file": "docs/specs/2026-12-10-refund/spec.html",
        "line": 5,
        "hash": "aa",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn import_spec(project: &Path, blocks: Vec<Value>, work: Value) {
    let export = json!({
        "format": 1,
        "spec": "2026-12-10-refund",
        "file": "docs/specs/2026-12-10-refund/spec.html",
        "blocks": blocks,
        "work": work,
    });
    let (out, ok) = run_vg(project, &["intent", "import", "-"], &export.to_string());
    assert!(ok, "{out}");
}

fn make_refund_project() -> tempfile::TempDir {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/refund.rs"), "fn validate() {}\n").unwrap();
    import_spec(
        dir.path(),
        vec![
            make_spec_block(
                "M12",
                "Order has refund requests",
                &[
                    ("from", "Order"),
                    ("rel", "has"),
                    ("to", "Refund request"),
                    ("at", "src/refund.rs#validate"),
                ],
            ),
            make_spec_block(
                "I3",
                "Refund never exceeds the payment",
                &[("at", "./src/refund.rs")],
            ),
        ],
        json!([]),
    );
    dir
}

fn tell_intent(out: &str) -> bool {
    out.contains("Approved spec items")
}

#[test]
fn a_file_with_spec_items_tells_them_once_by_any_path() {
    let dir = make_refund_project();
    let real = dir.path().canonicalize().unwrap();
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("project");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let paths = [
        real.join("src/refund.rs").display().to_string(),
        dir.path().join("src/refund.rs").display().to_string(),
        link.join("src/refund.rs").display().to_string(),
        "src/refund.rs".to_owned(),
    ];
    for (at, path) in paths.iter().enumerate() {
        let session = format!("p{at}");
        let first = open_file(dir.path(), &session, path);
        assert!(tell_intent(&first), "{path}: {first}");
        assert!(
            first.contains("Approved spec items that src/refund.rs implements."),
            "{first}"
        );
        let invariant =
            first.find("invariant I3 (2026-12-10-refund): Refund never exceeds the payment");
        let relation =
            first.find("design relation M12 (2026-12-10-refund): Order has refund requests");
        assert!(invariant.is_some() && relation.is_some(), "{first}");
        assert!(invariant < relation, "{first}");
        let again = open_file(dir.path(), &session, path);
        assert!(!tell_intent(&again), "{again}");
    }
}

#[test]
fn each_spec_item_is_told_once_per_session_across_files() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let mut blocks = vec![make_spec_block(
        "I3",
        "Refund never exceeds the payment",
        &[("at", "src/refund.rs, src/pay.rs")],
    )];
    for n in 1..=6 {
        blocks.push(make_spec_block(
            &format!("D{n}"),
            &format!("Pay decision {n}"),
            &[("at", "src/pay.rs")],
        ));
    }
    import_spec(dir.path(), blocks, json!([]));
    let refund = read_file(dir.path(), "e1", "src/refund.rs");
    assert!(refund.contains("invariant I3"), "{refund}");
    let pay = read_file(dir.path(), "e1", "src/pay.rs");
    assert!(!pay.contains("invariant I3"), "{pay}");
    for n in 1..=5 {
        assert!(pay.contains(&format!("decision D{n} ")), "{pay}");
    }
    assert!(!pay.contains("decision D6 "), "{pay}");
    let again = read_file(dir.path(), "e1", "src/pay.rs");
    assert!(again.contains("decision D6 "), "{again}");
    assert!(!again.contains("decision D1 "), "{again}");
    assert!(!tell_intent(&read_file(dir.path(), "e1", "src/pay.rs")));
}

#[test]
fn a_file_without_spec_items_and_a_replaced_item_tell_nothing() {
    let dir = make_refund_project();
    assert!(!tell_intent(&open_file(dir.path(), "n1", "src/other.rs")));
    assert!(!tell_intent(&open_file(
        dir.path(),
        "n1",
        "/elsewhere/src/refund.rs"
    )));
    import_spec(
        dir.path(),
        vec![
            make_spec_block(
                "I3",
                "Refund never exceeds the payment",
                &[("at", "src/refund.rs")],
            ),
            make_spec_block(
                "I4",
                "Refund never exceeds what is left",
                &[("at", "src/refund.rs"), ("replaces", "I3")],
            ),
        ],
        json!([]),
    );
    let out = open_file(dir.path(), "n2", "src/refund.rs");
    assert!(out.contains("invariant I4"), "{out}");
    assert!(!out.contains("invariant I3"), "{out}");
}

#[test]
fn an_import_makes_the_index_stale_and_a_missing_index_gives_the_same_answer() {
    let dir = make_project();
    let start = json!({ "session_id": "s0", "cwd": dir.path() });
    run_hook(dir.path(), "session-start", &start);
    assert!(!tell_intent(&open_file(dir.path(), "i0", "src/refund.rs")));
    let memory = read_index(dir.path());
    import_spec(
        dir.path(),
        vec![make_spec_block(
            "I3",
            "Refund never exceeds the payment",
            &[("at", "src/refund.rs")],
        )],
        json!([]),
    );
    let fresh = open_file(dir.path(), "i1", "src/refund.rs");
    assert!(tell_intent(&fresh), "{fresh}");
    assert_ne!(read_index(dir.path()), memory);
    std::fs::remove_dir_all(dir.path().join(".vg/cache")).unwrap();
    assert_eq!(open_file(dir.path(), "i2", "src/refund.rs"), fresh);
}

const REFUND_SPEC: &str = "2026-12-10-refund";
const TRACE_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const IMPORT_LINE: &str = "use crate::refund::Request;";
const NO_LONGER: &str = "recorded line is no longer in this file";
const RECORDED_LINE: &str = "recorded line";

fn make_trace_link(block: &str, place: &str, file: &str, line: &str) -> vg_model::TraceLink {
    vg_model::TraceLink {
        item: vg_model::IntentId::make(REFUND_SPEC, block).unwrap(),
        place: place.to_owned(),
        file: file.to_owned(),
        evidence_line: line.to_owned(),
        commit: TRACE_COMMIT.to_owned(),
        target_hash: String::new(),
    }
}

fn write_trace(project: &Path, links: &[vg_model::TraceLink]) {
    let folder = project.join(".vg/ontology/trace");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(format!("{REFUND_SPEC}.jsonl")),
        vg_model::trace::write_trace_lines(links),
    )
    .unwrap();
}

fn read_trace_folder(project: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(project.join(".vg/ontology/trace"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

fn make_order_project(order_text: &str) -> tempfile::TempDir {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/order.rs"), order_text).unwrap();
    import_spec(
        dir.path(),
        vec![make_spec_block(
            "M12",
            "Order has refund requests",
            &[("from", "Order"), ("rel", "has"), ("to", "Refund request")],
        )],
        json!([]),
    );
    write_trace(
        dir.path(),
        &[make_trace_link(
            "M12",
            "Order has Refund request",
            "src/order.rs",
            IMPORT_LINE,
        )],
    );
    dir
}

#[test]
fn a6_a_file_with_only_a_trace_link_tells_the_item_once_without_a_living_recorded_line() {
    let dir = make_order_project("mod order {\n    use crate::refund::Request;\n}\n");
    let before = read_trace_folder(dir.path());
    let first = open_file(dir.path(), "t1", "src/order.rs");
    assert!(
        first.contains("design relation M12 (2026-12-10-refund): Order has refund requests"),
        "{first}"
    );
    assert!(!first.contains(RECORDED_LINE), "{first}");
    assert!(!tell_intent(&open_file(dir.path(), "t1", "src/order.rs")));
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn a6_a_recorded_line_that_left_the_file_is_said_to_be_gone_with_the_line() {
    let dir = make_order_project("use crate::refund::Other;\n");
    let before = read_trace_folder(dir.path());
    let out = find_additional_context(&open_file(dir.path(), "t2", "src/order.rs"));
    assert!(
        out.contains(&format!("\n  {NO_LONGER}: {IMPORT_LINE}")),
        "{out}"
    );
    assert_eq!(out.matches(RECORDED_LINE).count(), 1, "{out}");
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn a6_a_file_the_hook_cannot_read_gets_the_item_without_a_recorded_line() {
    let missing = make_order_project("");
    std::fs::remove_file(missing.path().join("src/order.rs")).unwrap();
    let out = open_file(missing.path(), "t3", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
    assert!(!out.contains(RECORDED_LINE), "{out}");
    let large = make_order_project(&"x".repeat(1024 * 1024 + 1));
    let out = open_file(large.path(), "t3", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
    assert!(!out.contains(RECORDED_LINE), "{out}");
}

#[test]
fn a_replaced_item_with_a_trace_link_tells_nothing() {
    let dir = make_order_project("use crate::refund::Request;\n");
    import_spec(
        dir.path(),
        vec![
            make_spec_block(
                "M12",
                "Order has refund requests",
                &[("from", "Order"), ("rel", "has"), ("to", "Refund request")],
            ),
            make_spec_block(
                "M13",
                "Order owns refund requests",
                &[
                    ("from", "Order"),
                    ("rel", "owns"),
                    ("to", "Refund request"),
                    ("replaces", "M12"),
                ],
            ),
        ],
        json!([]),
    );
    assert!(!tell_intent(&open_file(dir.path(), "t4", "src/order.rs")));
}

#[test]
fn trace_drift_long_memory_i5_trace_items_keep_the_limits_and_a_long_gone_line_is_cut() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let long_line = format!("fn decide() {{ {} }}", "a".repeat(400));
    std::fs::write(dir.path().join("src/pay.rs"), "fn other() {}\n").unwrap();
    let mut blocks = Vec::new();
    let mut links = Vec::new();
    for n in 1..=7 {
        blocks.push(make_spec_block(
            &format!("D{n}"),
            &format!("Pay decision {n} {}", "t".repeat(150)),
            &[("at", "src/pay.rs#decide")],
        ));
        links.push(make_trace_link(
            &format!("D{n}"),
            "src/pay.rs#decide",
            "src/pay.rs",
            &long_line,
        ));
    }
    import_spec(dir.path(), blocks, json!([]));
    write_trace(dir.path(), &links);
    let out = open_file(dir.path(), "t5", "src/pay.rs");
    let context = find_additional_context(&out);
    assert!(tell_intent(&context), "{context}");
    assert!(context.chars().count() <= 1200, "{context}");
    let told = context.matches("\n- decision D").count();
    assert!((1..=5).contains(&told), "{context}");
    assert_eq!(context.matches(NO_LONGER).count(), told, "{context}");
    assert_eq!(
        context.matches(&format!("{} (", "t".repeat(150))).count()
            + context.matches(&format!("{}\n", "t".repeat(150))).count(),
        told,
        "{context}"
    );
    let cut = format!("{NO_LONGER}: fn decide() {{ {}…", "a".repeat(105));
    assert_eq!(context.matches(&cut).count(), told, "{context}");
    assert!(!context.contains(&"a".repeat(106)), "{context}");
    assert!(
        context.ends_with(&format!("\n- {} more: vg why src/pay.rs", 7 - told)),
        "{context}"
    );
    assert!(!context.contains("more come"), "{context}");
}

fn list_told(context: &str, kind: &str) -> Vec<String> {
    context
        .lines()
        .filter_map(|line| line.strip_prefix(&format!("- {kind} ")))
        .filter_map(|rest| rest.split(' ').next())
        .map(str::to_owned)
        .collect()
}

fn make_long_project(titles: &[String]) -> tempfile::TempDir {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/pay.rs"), "fn decide() {}\n").unwrap();
    let blocks = titles
        .iter()
        .enumerate()
        .map(|(at, title)| make_spec_block(&format!("D{}", at + 1), title, &[("at", "src/pay.rs")]))
        .collect();
    import_spec(dir.path(), blocks, json!([]));
    dir
}

#[test]
fn a4_items_that_do_not_fit_come_at_the_next_open_and_the_last_line_points_to_vg_why() {
    let titles: Vec<String> = (1..=5)
        .map(|n| format!("Pay decision {n} {} end{n}", "w".repeat(300)))
        .collect();
    let dir = make_long_project(&titles);
    let absolute = dir.path().join("src/pay.rs").display().to_string();
    let first = find_additional_context(&read_file(dir.path(), "a4", &absolute));
    assert!(tell_intent(&first), "{first}");
    assert!(first.chars().count() <= 1200, "{first}");
    let told = list_told(&first, "decision");
    assert_eq!(told, ["D1", "D2", "D3"], "{first}");
    for n in 1..=3 {
        assert!(first.contains(&format!(" end{n}\n")), "{first}");
    }
    assert!(!first.contains('…'), "{first}");
    assert_eq!(first.lines().last(), Some("- 2 more: vg why src/pay.rs"));
    let second = find_additional_context(&read_file(dir.path(), "a4", &absolute));
    assert_eq!(list_told(&second, "decision"), ["D4", "D5"], "{second}");
    assert!(second.ends_with(" end5"), "{second}");
    assert!(!second.contains("vg why"), "{second}");
    assert_eq!(read_file(dir.path(), "a4", &absolute), "");
}

#[test]
fn a4_f2_a_first_item_that_is_too_long_is_carried_with_a_cut_title() {
    let titles = vec![
        format!("Huge decision {}", "h".repeat(2000)),
        "Small decision".to_owned(),
    ];
    let dir = make_long_project(&titles);
    let first = find_additional_context(&read_file(dir.path(), "f2", "src/pay.rs"));
    assert!(first.chars().count() <= 1200, "{first}");
    assert_eq!(list_told(&first, "decision"), ["D1"], "{first}");
    assert!(first.contains("Huge decision hhh"), "{first}");
    assert!(
        first.ends_with("h…\n- 1 more: vg why src/pay.rs"),
        "{first}"
    );
    let second = find_additional_context(&read_file(dir.path(), "f2", "src/pay.rs"));
    assert_eq!(list_told(&second, "decision"), ["D2"], "{second}");
    assert!(second.ends_with("Small decision"), "{second}");
}

fn make_edit_project(invariants: usize) -> tempfile::TempDir {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/pay.rs"), "fn decide() {}\n").unwrap();
    let mut blocks: Vec<Value> = (1..=invariants)
        .map(|n| {
            make_spec_block(
                &format!("I{n}"),
                &format!("Pay invariant {n}"),
                &[("at", "src/pay.rs")],
            )
        })
        .collect();
    blocks.push(make_spec_block(
        "D1",
        "Pay decision",
        &[("at", "src/pay.rs")],
    ));
    blocks.push(make_spec_block(
        "M1",
        "Order has payments",
        &[
            ("from", "Order"),
            ("rel", "has"),
            ("to", "Payment"),
            ("at", "src/pay.rs#decide"),
        ],
    ));
    import_spec(dir.path(), blocks, json!([]));
    dir
}

fn list_edit_calls() -> Vec<(&'static str, Value)> {
    vec![
        (
            "Edit",
            json!({ "file_path": "src/pay.rs", "old_string": "a", "new_string": "b" }),
        ),
        (
            "Write",
            json!({ "file_path": "src/pay.rs", "content": "fn decide() {}\n" }),
        ),
        (
            "MultiEdit",
            json!({ "file_path": "src/pay.rs", "edits": [] }),
        ),
        (
            "NotebookEdit",
            json!({ "notebook_path": "src/pay.rs", "new_source": "x" }),
        ),
        (
            "apply_patch",
            json!({ "command": "*** Begin Patch\n*** Update File: src/pay.rs\n*** End Patch" }),
        ),
    ]
}

#[test]
fn a5_the_first_edit_of_a_read_file_tells_only_the_invariants_again() {
    let dir = make_edit_project(1);
    for (tool, input) in list_edit_calls() {
        let read = find_additional_context(&read_file(dir.path(), tool, "src/pay.rs"));
        assert_eq!(list_told(&read, "invariant"), ["I1"], "{tool}: {read}");
        assert_eq!(list_told(&read, "decision"), ["D1"], "{tool}: {read}");
        assert_eq!(list_told(&read, "design"), ["relation"], "{tool}: {read}");
        assert_eq!(read_file(dir.path(), tool, "src/pay.rs"), "");
        let first = use_tool(dir.path(), tool, tool, &input);
        assert!(!first.contains("permissionDecision"), "{tool}: {first}");
        let first = find_additional_context(&first);
        assert_eq!(list_told(&first, "invariant"), ["I1"], "{tool}: {first}");
        assert!(!first.contains("decision D1"), "{tool}: {first}");
        assert!(!first.contains("design relation"), "{tool}: {first}");
        assert!(!first.contains("vg why"), "{tool}: {first}");
        assert_eq!(use_tool(dir.path(), tool, tool, &input), "", "{tool}");
        assert_eq!(read_file(dir.path(), tool, "src/pay.rs"), "", "{tool}");
    }
}

#[test]
fn a5_an_edit_without_a_read_tells_everything_once_and_sessions_count_apart() {
    let dir = make_edit_project(1);
    let (tool, input) = list_edit_calls().remove(0);
    for session in ["one", "two"] {
        let first = find_additional_context(&use_tool(dir.path(), session, tool, &input));
        assert_eq!(list_told(&first, "invariant"), ["I1"], "{first}");
        assert_eq!(list_told(&first, "decision"), ["D1"], "{first}");
        assert_eq!(list_told(&first, "design"), ["relation"], "{first}");
        assert_eq!(first.matches("invariant I1").count(), 1, "{first}");
        assert_eq!(use_tool(dir.path(), session, tool, &input), "");
    }
}

#[test]
fn a5_f3_six_invariants_give_five_and_the_last_line_at_the_first_edit() {
    let dir = make_edit_project(6);
    let (tool, input) = list_edit_calls().remove(0);
    let read = find_additional_context(&read_file(dir.path(), "six", "src/pay.rs"));
    assert_eq!(
        list_told(&read, "invariant"),
        ["I1", "I2", "I3", "I4", "I5"],
        "{read}"
    );
    assert!(read.ends_with("\n- 3 more: vg why src/pay.rs"), "{read}");
    let rest = find_additional_context(&read_file(dir.path(), "six", "src/pay.rs"));
    assert_eq!(list_told(&rest, "invariant"), ["I6"], "{rest}");
    assert_eq!(list_told(&rest, "decision"), ["D1"], "{rest}");
    let first = use_tool(dir.path(), "six", tool, &input);
    assert!(!first.contains("permissionDecision"), "{first}");
    let first = find_additional_context(&first);
    assert_eq!(
        list_told(&first, "invariant"),
        ["I1", "I2", "I3", "I4", "I5"],
        "{first}"
    );
    assert!(!first.contains("decision D1"), "{first}");
    assert!(first.ends_with("\n- 1 more: vg why src/pay.rs"), "{first}");
    assert_eq!(use_tool(dir.path(), "six", tool, &input), "");
}

#[test]
fn a5_f3_a_mark_that_cannot_be_written_gives_nothing_and_never_blocks() {
    let dir = make_edit_project(1);
    let sessions = dir.path().join(".vg/sessions");
    let _ = std::fs::remove_dir_all(&sessions);
    std::fs::write(&sessions, "not a folder").unwrap();
    let (tool, input) = list_edit_calls().remove(0);
    let edit = use_tool(dir.path(), "f3", tool, &input);
    assert!(!tell_intent(&edit), "{edit}");
    assert!(!edit.contains("permissionDecision"), "{edit}");
    let read = read_file(dir.path(), "f3", "src/pay.rs");
    assert!(!tell_intent(&read), "{read}");
    assert!(!read.contains("permissionDecision"), "{read}");
}

#[test]
fn a_changed_trace_file_remakes_the_table_and_a_broken_one_is_skipped() {
    let dir = make_order_project("use crate::refund::Request;\n");
    let trace = dir
        .path()
        .join(format!(".vg/ontology/trace/{REFUND_SPEC}.jsonl"));
    let written = std::fs::read(&trace).unwrap();
    std::fs::write(&trace, "{ not json").unwrap();
    assert!(!tell_intent(&open_file(dir.path(), "t6", "src/order.rs")));
    std::fs::write(&trace, &written).unwrap();
    let out = open_file(dir.path(), "t6", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
    std::fs::write(locate_index(dir.path()), b"VGX2bad").unwrap();
    let out = open_file(dir.path(), "t7", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
}

fn commit_project(project: &Path) -> String {
    run_git(project, &["init", "-q", "-b", "work"]);
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "-m", "work"]);
    run_git(project, &["rev-parse", "HEAD"]).trim().to_owned()
}

#[test]
fn a6_a_link_of_a_commit_the_branch_has_not_received_is_not_said_to_be_gone() {
    let dir = make_order_project("use crate::refund::Other;\n");
    let head = commit_project(dir.path());
    let out = open_file(dir.path(), "u1", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
    assert!(!out.contains(RECORDED_LINE), "{out}");
    let mut link = make_trace_link(
        "M12",
        "Order has Refund request",
        "src/order.rs",
        IMPORT_LINE,
    );
    link.commit = head;
    write_trace(dir.path(), &[link]);
    let out = open_file(dir.path(), "u2", "src/order.rs");
    assert!(out.contains(NO_LONGER), "{out}");
}

#[test]
fn a6_a_line_that_moved_to_another_file_is_not_said_to_be_gone() {
    let dir = make_order_project("fn order() {}\n");
    std::fs::write(dir.path().join("src/cart.rs"), "use crate::refund::Cart;\n").unwrap();
    let place = "Order has Refund request";
    write_trace(
        dir.path(),
        &[
            make_trace_link("M12", place, "src/order.rs", IMPORT_LINE),
            make_trace_link("M12", place, "src/cart.rs", "use crate::refund::Cart;"),
        ],
    );
    let before = read_trace_folder(dir.path());
    let out = open_file(dir.path(), "v1", "src/order.rs");
    assert!(out.contains("design relation M12"), "{out}");
    assert!(!out.contains(RECORDED_LINE), "{out}");
    std::fs::write(dir.path().join("src/cart.rs"), "fn cart() {}\n").unwrap();
    let out = open_file(dir.path(), "v2", "src/order.rs");
    assert!(out.contains(NO_LONGER), "{out}");
    std::fs::write(dir.path().join("src/cart.rs"), "x".repeat(1024 * 1024 + 1)).unwrap();
    let out = open_file(dir.path(), "v3", "src/order.rs");
    assert!(!out.contains(NO_LONGER), "{out}");
    std::fs::remove_file(dir.path().join("src/cart.rs")).unwrap();
    let out = open_file(dir.path(), "v4", "src/order.rs");
    assert!(out.contains(NO_LONGER), "{out}");
    assert_eq!(read_trace_folder(dir.path()), before);
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_new_commit_on_the_default_branch_is_told_at_the_next_file_open() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    let (_, ok) = run_vg(dir.path(), &["init"], "");
    assert!(ok);
    std::fs::write(dir.path().join("README.md"), "refunds\n").unwrap();
    run_git(dir.path(), &["add", "README.md"]);
    run_git(dir.path(), &["commit", "-q", "-m", "start"]);
    import_spec(
        dir.path(),
        vec![make_spec_block(
            "I3",
            "Refund never exceeds the payment",
            &[],
        )],
        json!([]),
    );
    run_hook(
        dir.path(),
        "session-start",
        &json!({ "session_id": "s0", "cwd": dir.path() }),
    );
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/refund.rs"), "fn validate() {}\n").unwrap();
    assert!(!tell_intent(&open_file(dir.path(), "g1", "src/refund.rs")));
    let memory = read_index(dir.path());
    run_git(dir.path(), &["add", "src/refund.rs"]);
    run_git(
        dir.path(),
        &[
            "commit",
            "-q",
            "-m",
            "refunds\n\nImplements: 2026-12-10-refund:I3",
        ],
    );
    let out = open_file(dir.path(), "g2", "src/refund.rs");
    assert!(out.contains("invariant I3"), "{out}");
    assert_ne!(read_index(dir.path()), memory);
    assert_eq!(run_git(dir.path(), &["status", "--short"]), "");
}

#[test]
fn a_new_file_in_a_new_folder_is_matched_by_its_code_location() {
    let dir = make_project();
    import_spec(
        dir.path(),
        vec![make_spec_block(
            "I7",
            "New refunds keep a ledger line",
            &[("at", "src/new/deep.rs")],
        )],
        json!([]),
    );
    let absolute = dir.path().join("src/new/deep.rs").display().to_string();
    let out = open_file(dir.path(), "f1", &absolute);
    assert!(out.contains("invariant I7"), "{out}");
}

const TRACE_SPEC: &str = "2026-12-11-refund";

fn run_vg_with_path(project: &Path, args: &[&str], stdin: &str, path: &str) -> (String, bool) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("PATH", path)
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
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.success(),
    )
}

fn start_session(project: &Path, path: &str) -> String {
    let input = json!({ "session_id": "t0", "cwd": project });
    let (out, ok) = run_vg_with_path(
        project,
        &["hook", "session-start"],
        &input.to_string(),
        path,
    );
    assert!(ok, "a hook must always exit with 0");
    out
}

fn read_trace_cache(project: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(project.join(".vg/cache").join(name)).ok()
}

fn locate_trace_file(project: &Path) -> std::path::PathBuf {
    project
        .join(".vg/ontology/trace")
        .join(format!("{TRACE_SPEC}.jsonl"))
}

fn make_trace_project(branch: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", branch]);
    Store::open(dir.path())
        .init(vg_store::Sharing::Solo)
        .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "pub fn validate() {}\n").unwrap();
    run_git(dir.path(), &["add", "-A"]);
    run_git(dir.path(), &["commit", "-q", "-m", "first"]);
    let export = json!({
        "format": 1,
        "spec": TRACE_SPEC,
        "file": format!("docs/specs/{TRACE_SPEC}/spec.html"),
        "blocks": [make_spec_block("M1", "Refund validates", &[("at", "src/a.rs#validate")])],
    });
    let (out, ok) = run_vg(dir.path(), &["intent", "import", "-"], &export.to_string());
    assert!(ok, "{out}");
    dir
}

fn find_real_git() -> String {
    let output = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn make_slow_git(seconds: u32) -> (tempfile::TempDir, String) {
    let bin = tempfile::tempdir().unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *ls-tree*) sleep {seconds};; esac\nexec {} \"$@\"\n",
        find_real_git()
    );
    let shim = bin.path().join("git");
    std::fs::write(&shim, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    (bin, path)
}

fn wait_for_state(project: &Path, state: &str) -> String {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let status = read_trace_cache(project, "trace-status").unwrap_or_default();
        if status.contains(&format!("state {state}\n")) {
            return status;
        }
        assert!(
            std::time::Instant::now() < until,
            "the status never became {state}: {status}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[test]
fn a22_a10_session_start_returns_before_a_slow_recording_that_then_writes_the_trace() {
    let dir = make_trace_project("main");
    let (_bin, path) = make_slow_git(3);
    let started = std::time::Instant::now();
    let out = start_session(dir.path(), &path);
    let took = started.elapsed();
    assert_eq!(out, "");
    assert!(took < std::time::Duration::from_secs(3), "{took:?}");
    let status = read_trace_cache(dir.path(), "trace-status").unwrap();
    assert!(status.contains("state running\n"), "{status}");
    assert!(!locate_trace_file(dir.path()).exists());
    let status = wait_for_state(dir.path(), "done");
    assert!(status.contains("count 1\n"), "{status}");
    let trace = std::fs::read_to_string(locate_trace_file(dir.path())).unwrap();
    assert!(trace.contains("pub fn validate() {}"), "{trace}");
}

#[cfg(unix)]
#[test]
fn a22_an_unmoved_tip_starts_no_recorder_and_keeps_the_status() {
    let dir = make_trace_project("main");
    let path = std::env::var("PATH").unwrap_or_default();
    assert_eq!(start_session(dir.path(), &path), "");
    wait_for_state(dir.path(), "done");
    let status = read_trace_cache(dir.path(), "trace-status").unwrap();
    let tip = read_trace_cache(dir.path(), "trace-tip").unwrap();
    let (_bin, slow) = make_slow_git(3);
    assert_eq!(start_session(dir.path(), &slow), "");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        read_trace_cache(dir.path(), "trace-status").unwrap(),
        status
    );
    assert_eq!(read_trace_cache(dir.path(), "trace-tip").unwrap(), tip);

    std::fs::write(dir.path().join("src/b.rs"), "pub fn check() {}\n").unwrap();
    run_git(dir.path(), &["add", "-A"]);
    run_git(dir.path(), &["commit", "-q", "-m", "second"]);
    assert_eq!(start_session(dir.path(), &slow), "");
    let moved = read_trace_cache(dir.path(), "trace-status").unwrap();
    assert!(moved.contains("state running\n"), "{moved}");
    let done = wait_for_state(dir.path(), "done");
    assert!(done.contains("count 1\n"), "{done}");
}

#[test]
fn f1_without_a_record_branch_session_start_starts_no_recorder() {
    let dir = make_trace_project("work");
    let path = std::env::var("PATH").unwrap_or_default();
    assert_eq!(start_session(dir.path(), &path), "");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(read_trace_cache(dir.path(), "trace-status"), None);

    let dir = make_trace_project("main");
    let config = dir.path().join(".vg/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    text.push_str("\n[trace]\nbranch = \"release\"\n");
    std::fs::write(&config, text).unwrap();
    assert_eq!(start_session(dir.path(), &path), "");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(read_trace_cache(dir.path(), "trace-status"), None);
}

fn write_trace_status(project: &Path, text: &str) {
    std::fs::create_dir_all(project.join(".vg/cache")).unwrap();
    std::fs::write(project.join(".vg/cache/trace-status"), text).unwrap();
}

fn find_additional_context(out: &str) -> String {
    serde_json::from_str::<Value>(out)
        .ok()
        .and_then(|value| {
            value["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

#[test]
fn a23_a_finished_recording_is_told_once_at_the_next_prompt() {
    let dir = make_project();
    write_trace_status(
        dir.path(),
        "vg-trace-status 1\nstate done\ncommit 0123456789abcdef0123456789abcdef01234567\ncount 3\n",
    );
    let prompt = |session: &str| {
        run_hook(
            dir.path(),
            "prompt",
            &json!({ "session_id": session, "prompt": "hello", "cwd": dir.path() }),
        )
    };
    let first = prompt("n1");
    assert!(first.contains("trace recording finished"), "{first}");
    assert!(first.contains("3 commits"), "{first}");
    let second = prompt("n1");
    assert!(!second.contains("trace recording"), "{second}");
    assert!(!prompt("n2").contains("trace recording"));
}

#[test]
fn a23_f15_a_failure_and_a_stopped_recorder_are_told_once_at_the_next_tool_call() {
    let dir = make_project();
    let call = |session: &str| {
        let out = run_hook(
            dir.path(),
            "pre-tool",
            &json!({
                "session_id": session,
                "tool_name": "Bash",
                "tool_input": { "command": "ls" },
                "cwd": dir.path(),
            }),
        );
        find_additional_context(&out)
    };
    write_trace_status(
        dir.path(),
        "vg-trace-status 1\nstate failed\ncount 0\nerror the record branch release set in config.toml is not in this repository\n",
    );
    let first = call("p1");
    assert!(first.contains("trace recording failed"), "{first}");
    assert!(first.contains("release set in config.toml"), "{first}");
    assert_eq!(call("p1"), "");

    let mut ended = Command::new("true").spawn().unwrap();
    let process = ended.id();
    ended.wait().unwrap();
    write_trace_status(
        dir.path(),
        &format!("vg-trace-status 1\nstate running\nprocess {process}\ncount 0\n"),
    );
    let stopped = call("p2");
    assert!(stopped.contains("trace recording failed"), "{stopped}");
    assert!(stopped.contains("stopped before it finished"), "{stopped}");
    assert_eq!(call("p2"), "");
}

#[test]
fn a23_a_running_recorder_is_not_told() {
    let dir = make_project();
    write_trace_status(
        dir.path(),
        &format!(
            "vg-trace-status 1\nstate running\nprocess {}\ncount 0\n",
            std::process::id()
        ),
    );
    let out = run_hook(
        dir.path(),
        "prompt",
        &json!({ "session_id": "r1", "prompt": "hello", "cwd": dir.path() }),
    );
    assert!(!out.contains("trace recording"), "{out}");
}

#[test]
fn opening_and_editing_a_test_file_injects_acceptance_criteria_and_naming_rules() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("tests")).unwrap();
    std::fs::write(dir.path().join("tests/refund.rs"), "").unwrap();
    import_spec(
        dir.path(),
        vec![
            make_spec_block(
                "I3",
                "Refund never exceeds payment",
                &[("at", "tests/refund.rs")],
            ),
            make_spec_block(
                "A4",
                "Verify refund cap boundaries",
                &[("covers", "I3"), ("check", "tests/refund.rs")],
            ),
        ],
        json!([]),
    );

    let read_out = find_additional_context(&read_file(dir.path(), "acc1", "tests/refund.rs"));
    assert!(
        read_out.contains("Acceptance criteria checked by tests/refund.rs"),
        "{read_out}"
    );
    assert!(
        read_out
            .contains("acceptance criterion A4 (2026-12-10-refund): Verify refund cap boundaries"),
        "{read_out}"
    );
    assert!(
        read_out.contains("covers: I3 Refund never exceeds payment"),
        "{read_out}"
    );
    assert!(
        read_out.contains("bind: A4 check as <path>#<test_name>"),
        "{read_out}"
    );
    assert!(read_out.contains("// vg:I3"), "{read_out}");
    assert!(read_out.contains("invariant I3"), "{read_out}");

    assert_eq!(read_file(dir.path(), "acc1", "tests/refund.rs"), "");

    let first_edit = find_additional_context(&open_file(dir.path(), "acc1", "tests/refund.rs"));
    assert!(
        first_edit
            .contains("acceptance criterion A4 (2026-12-10-refund): Verify refund cap boundaries"),
        "{first_edit}"
    );
    assert!(
        first_edit.contains("covers: I3 Refund never exceeds payment"),
        "{first_edit}"
    );
    assert!(first_edit.contains("invariant I3"), "{first_edit}");

    assert_eq!(open_file(dir.path(), "acc1", "tests/refund.rs"), "");

    let (why_out, ok) = run_vg(dir.path(), &["why", "tests/refund.rs"], "");
    assert!(ok);
    assert!(why_out.contains("Acceptance criteria"), "{why_out}");
    assert!(
        why_out.contains("- A4 (2026-12-10-refund): Verify refund cap boundaries"),
        "{why_out}"
    );
    assert!(
        why_out.contains("covers: I3 Refund never exceeds payment"),
        "{why_out}"
    );
    assert!(
        why_out.contains("bind: A4 check as <path>#<test_name> (or // vg:I3)"),
        "{why_out}"
    );
}

#[test]
fn writing_a_brand_new_test_file_resolves_acceptance_criteria_and_respects_budget() {
    let dir = make_project();
    let mut blocks = vec![make_spec_block("I3", "Refund never exceeds payment", &[])];
    for n in 1..=6 {
        blocks.push(make_spec_block(
            &format!("A{n}"),
            &format!("Verify refund case {n}"),
            &[("covers", "I3"), ("check", "tests/new_dir/refund_test.rs")],
        ));
    }
    import_spec(dir.path(), blocks, json!([]));

    let write_input = json!({
        "file_path": "./tests/new_dir/refund_test.rs",
        "content": "#[test]\nfn i3_refund_caps() {}\n",
    });
    let first = find_additional_context(&use_tool(dir.path(), "new1", "Write", &write_input));
    assert!(
        first.contains("Acceptance criteria checked by tests/new_dir/refund_test.rs"),
        "{first}"
    );
    assert!(first.chars().count() <= 1200, "{first}");
    assert_eq!(
        first.matches("- acceptance criterion A").count(),
        5,
        "{first}"
    );
    assert!(
        first.contains("covers: I3 Refund never exceeds payment"),
        "{first}"
    );
    assert!(
        first.contains("bind: A1 check as <path>#<test_name>"),
        "{first}"
    );
    assert!(first.contains("// vg:I3"), "{first}");
    assert!(
        first.ends_with("\n- 1 more: vg why tests/new_dir/refund_test.rs"),
        "{first}"
    );

    let second = find_additional_context(&use_tool(dir.path(), "new1", "Write", &write_input));
    assert!(
        second.contains("- acceptance criterion A6 (2026-12-10-refund): Verify refund case 6"),
        "{second}"
    );
    assert!(!second.contains("acceptance criterion A1"), "{second}");
    assert_eq!(use_tool(dir.path(), "new1", "Write", &write_input), "");

    let (why_out, ok) = run_vg(dir.path(), &["why", "tests/new_dir/refund_test.rs"], "");
    assert!(ok);
    assert!(
        !why_out.contains("No approved spec item is tied to"),
        "{why_out}"
    );
    assert!(why_out.contains("Acceptance criteria"), "{why_out}");
    assert!(
        why_out.contains("- A1 (2026-12-10-refund): Verify refund case 1"),
        "{why_out}"
    );
}

#[test]
fn formatting_a_traced_symbol_keeps_pre_tool_hook_free_of_false_drift() {
    let dir = make_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("src/pay.rs"),
        "pub fn decide(\n    amount: u64,\n) -> bool {\n    amount > 0\n}\n",
    )
    .unwrap();
    import_spec(
        dir.path(),
        vec![make_spec_block(
            "D1",
            "Pay decision",
            &[("at", "src/pay.rs#decide")],
        )],
        json!([]),
    );
    write_trace(
        dir.path(),
        &[make_trace_link(
            "D1",
            "src/pay.rs#decide",
            "src/pay.rs",
            "pub fn decide(limit: u64) -> bool {",
        )],
    );
    let out = find_additional_context(&open_file(dir.path(), "ast1", "src/pay.rs"));
    assert!(out.contains("decision D1"), "{out}");
    assert!(!out.contains(RECORDED_LINE), "{out}");
}

#[test]
fn stop_mode_digest_is_default_non_blocking_and_off_stays_silent() {
    let dir = make_project();
    let proposal = json!({
        "id": "fridays", "created_at": 1, "announced": false,
        "item": { "kind": "fact", "fact": {
            "id": "fridays", "statement": "No deploys on Fridays",
            "evidence": { "source": { "kind": "document", "path": "ops.md" }, "quote": "no deploys on Fridays" }
        } }
    });
    std::fs::write(
        dir.path().join(".vg/ontology/proposed/fridays.json"),
        proposal.to_string(),
    )
    .unwrap();

    let input = json!({ "session_id": "s1", "stop_hook_active": false });
    let digest: Value = serde_json::from_str(&run_hook(dir.path(), "stop", &input)).unwrap();
    assert!(digest.get("decision").is_none(), "{digest}");
    let notice = digest["systemMessage"].as_str().unwrap();
    assert!(notice.contains("1 proposal(s)"), "{notice}");
    assert!(notice.contains("vg review open"), "{notice}");

    assert!(run_hook(dir.path(), "stop", &input).trim().is_empty());

    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[hooks]\nstop_mode = \"off\"\n",
    )
    .unwrap();
    let off_input = json!({ "session_id": "s2", "stop_hook_active": false });
    assert!(run_hook(dir.path(), "stop", &off_input).trim().is_empty());
}
