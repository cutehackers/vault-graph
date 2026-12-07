#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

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
