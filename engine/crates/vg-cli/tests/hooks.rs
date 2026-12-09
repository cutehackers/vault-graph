#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{CodeVerified, Evidence, Fact, KindId, Published, Source, Term, TermId, Triple};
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

const RULE: &str = r#"
<urn:vg:action:git-force-push> a vg:Action ;
    rdfs:label "git force push" ; vg:tool "Bash" ; vg:field "command" ;
    vg:pattern "git\\s+push\\s+(?:--force|-f)\\s+\\S+\\s+(?P<branch>\\S+)" .
"#;

const SHAPE: &str = r#"
<urn:vg:rule:no-force-push-to-main> a sh:NodeShape, vg:Rule ;
    vg:statement "Never force push to main" ;
    vg:source "docs/git.md" ; vg:quote "never force push to main" ;
    sh:targetClass <urn:vg:action:git-force-push> ;
    sh:not [ sh:property [ sh:path <urn:vg:param:branch> ; sh:minCount 1 ; sh:in ( "main" ) ] ] .
"#;

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let (_, ok) = run_vg(dir.path(), &["init"], "");
    assert!(ok);
    for (file, text) in [("actions.ttl", RULE), ("rules.ttl", SHAPE)] {
        let path = dir.path().join(".vg/ontology").join(file);
        let mut all = std::fs::read_to_string(&path).unwrap();
        all.push_str(text);
        std::fs::write(&path, all).unwrap();
    }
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
    let terms = dir.path().join(".vg/ontology/terms.ttl");
    let mut all = std::fs::read_to_string(&terms).unwrap();
    all.push_str("<urn:vg:term:force-push> a vg:Term ; rdfs:label \"force push\" ; vg:alias \"강제 푸시\" .\n");
    std::fs::write(&terms, all).unwrap();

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
        .publish_term(&Published::wrap_verified(
            Term {
                id: TermId::make(name).unwrap(),
                label: name.into(),
                aliases: vec![],
                parent: None,
                kind: Some(KindId::make(kind).unwrap()),
                evidence: make_evidence("docs/services.md", &format!("{name} exists.")),
            },
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
}

fn add_fact(store: &Store, subject: &str, predicate: &str, object: &str, document: &str) {
    let statement = format!("{subject} {predicate} {object}");
    let fact = Fact::make_from_triple(
        Triple {
            subject: TermId::make(subject).unwrap(),
            predicate: predicate.into(),
            object: TermId::make(object).unwrap(),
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

fn locate_index(project: &Path) -> std::path::PathBuf {
    project.join(".vg/cache/file-index")
}

fn read_index(project: &Path) -> String {
    std::fs::read_to_string(locate_index(project)).unwrap_or_default()
}

fn tell_with_a_full_read(project: &Path, session: &str, path: &str) -> String {
    let _ = std::fs::remove_file(locate_index(project));
    let out = open_file(project, session, path);
    assert!(read_index(project).starts_with("vg-file-index "));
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

    let half: String = rebuilt.chars().take(rebuilt.chars().count() / 2).collect();
    std::fs::write(locate_index(dir.path()), half).unwrap();
    assert_eq!(open_file(dir.path(), "c1", BILLING), changed);
    assert_eq!(read_index(dir.path()), rebuilt);

    let other = rebuilt.replacen("vg-file-index 1\n", "vg-file-index 999\n", 1);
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
    assert!(first.starts_with("vg-file-index "), "{first}");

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
    assert!(second.contains("ledger-api uses postgres"));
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
    let originals = ["terms.ttl", "facts.ttl"].map(|name| ontology.join(name));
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
    assert!(read_index(dir.path()).starts_with("vg-file-index "));
    assert_eq!(open_file(dir.path(), "s1", quiet), "");
    assert_eq!(list_file_marks(dir.path()), Vec::<String>::new());
    assert!(open_file(dir.path(), "s1", BILLING).contains("billing-api uses mysql"));
    assert_eq!(list_file_marks(dir.path()).len(), 1);
}
