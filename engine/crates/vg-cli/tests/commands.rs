//! The terminal commands, driven through the real binary.
//!
//! Covers what a user does after installing: setup, doctor, trying and fixing
//! rules, and the three failure cases the engine must survive: several
//! processes writing at once, a broken original file, and a model server
//! that is not running.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    ActionDef, ActionId, Basis, Constraint, Evidence, Proposal, ProposalId, ProposalItem, Rule,
    RuleId, Source,
};
use vg_store::Store;

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vg"))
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
        ok: output.status.success(),
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(vg(dir.path(), &["setup"], "").ok);
    dir
}

/// A pending rule: no force push to the branch `name`.
fn propose(project: &Path, name: &str) {
    let action = ActionDef {
        id: ActionId::new(&format!("push {name}")).unwrap(),
        label: format!("push {name}"),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
    };
    let rule = Rule {
        id: RuleId::new(&format!("no force push to {name}")).unwrap(),
        statement: format!("Never force push to {name}"),
        action: action.id.clone(),
        constraint: Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec![name.into()],
        },
        evidence: Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: format!("never force push to {name}"),
        },
        basis: Basis::ModelExtracted,
        blocked_example: format!("git push --force origin {name}"),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    };
    Store::open(project)
        .save_proposal(&Proposal {
            id: ProposalId::new(rule.id.as_str()).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
}

fn pre_tool(project: &Path, command: &str) -> Run {
    let input = json!({
        "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": command },
    });
    vg(project, &["hook", "pre-tool"], &input.to_string())
}

#[test]
fn setup_keeps_existing_settings_and_can_run_twice() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".claude")).unwrap();
    std::fs::write(
        dir.path().join(".claude/settings.json"),
        json!({
            "permissions": { "allow": ["Bash(ls:*)"] },
            "hooks": {
                "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "other-tool check" }] }],
                "Stop": [{ "hooks": [{ "type": "command", "command": "/old/place/vg hook stop" }] }]
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".mcp.json"),
        json!({ "mcpServers": { "other": { "command": "other", "args": [] } } }).to_string(),
    )
    .unwrap();

    assert!(vg(dir.path(), &["setup"], "").ok);
    let first = std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap();
    assert!(vg(dir.path(), &["setup"], "").ok);
    let second = std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap();
    assert_eq!(first, second, "a second setup must change nothing");

    let settings: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(settings["permissions"]["allow"][0], "Bash(ls:*)");
    let pre = settings["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 2);
    assert_eq!(pre[0]["hooks"][0]["command"], "other-tool check");
    assert_eq!(pre[1]["matcher"], "*");
    assert!(
        pre[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("vg hook pre-tool")
    );
    // The old vg hook now points at this binary instead of being added twice.
    let stop = settings["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 1);
    assert_ne!(stop[0]["hooks"][0]["command"], "/old/place/vg hook stop");
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(".mcp.json")).unwrap())
            .unwrap();
    assert_eq!(mcp["mcpServers"]["other"]["command"], "other");
    assert_eq!(mcp["mcpServers"]["vg"]["args"][0], "mcp");
    assert!(dir.path().join(".vg/ontology/rules.ttl").is_file());
}

#[test]
fn setup_leaves_a_broken_settings_file_untouched() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".claude")).unwrap();
    std::fs::write(dir.path().join(".claude/settings.json"), "{ broken").unwrap();
    let run = vg(dir.path(), &["setup"], "");
    assert!(!run.ok);
    assert!(run.err.contains("not valid JSON"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap(),
        "{ broken"
    );
    assert!(!dir.path().join(".mcp.json").exists());
}

#[test]
fn doctor_passes_after_setup_and_names_the_fix_when_something_is_missing() {
    let dir = project();
    let run = vg(dir.path(), &["doctor"], "");
    assert!(run.ok, "{}{}", run.out, run.err);
    assert!(run.out.contains("ok    PreToolUse hook is set"));
    assert!(run.out.contains("ok    MCP server is set"));

    std::fs::remove_file(dir.path().join(".mcp.json")).unwrap();
    let run = vg(dir.path(), &["doctor"], "");
    assert!(!run.ok);
    assert!(run.out.contains("FAIL  the `vg` MCP server is not in"));
    assert!(run.out.contains("fix: run `vg setup`"));

    let empty = tempfile::tempdir().unwrap();
    let run = vg(empty.path(), &["doctor"], "");
    assert!(!run.ok);
    assert!(run.out.contains("no ontology folder"));
}

#[test]
fn a_pending_rule_can_be_tried_fixed_and_approved_from_the_terminal() {
    let dir = project();
    propose(dir.path(), "main");
    let id = "no-force-push-to-main";

    let list = vg(dir.path(), &["review"], "").out;
    assert!(list.contains("quote: \"never force push to main\""));
    assert!(list.contains("must block: `git push --force origin main` -> blocked now"));
    assert!(list.contains("must allow: `git push --force origin feature/x` -> allowed now"));

    assert_eq!(
        vg(
            dir.path(),
            &["review", "test", id, "git push -f origin main"],
            ""
        )
        .out
        .trim(),
        "blocked"
    );
    assert_eq!(
        vg(
            dir.path(),
            &["review", "test", id, "git push -f origin dev"],
            ""
        )
        .out
        .trim(),
        "allowed"
    );

    // A pattern that misses the rule's own example is refused.
    let bad = vg(
        dir.path(),
        &[
            "review",
            "edit",
            id,
            "--pattern",
            r"git\s+pull\s+(?P<branch>\S+)",
        ],
        "",
    );
    assert!(!bad.ok);
    assert!(bad.err.contains("does not block its own example"));

    let good = vg(
        dir.path(),
        &["review", "edit", id, "--values", "main,release"],
        "",
    );
    assert!(good.ok, "{}", good.err);
    assert!(
        pre_tool(dir.path(), "git push -f origin release")
            .out
            .is_empty(),
        "not approved yet"
    );
    assert!(vg(dir.path(), &["review", "approve", id], "").ok);
    assert!(
        pre_tool(dir.path(), "git push -f origin release")
            .out
            .contains("\"deny\"")
    );
}

#[test]
fn a_published_rule_can_be_listed_tried_fixed_and_retired() {
    let dir = project();
    propose(dir.path(), "main");
    let id = "no-force-push-to-main";
    assert!(vg(dir.path(), &["review", "approve", id], "").ok);

    let list = vg(dir.path(), &["rules"], "").out;
    assert!(list.contains("[no-force-push-to-main] Never force push to main"));
    assert!(list.contains("-> blocked now"));
    assert_eq!(
        vg(
            dir.path(),
            &["rules", "test", id, "git push -f origin main"],
            ""
        )
        .out
        .trim(),
        "blocked"
    );

    assert!(
        vg(
            dir.path(),
            &[
                "rules",
                "edit",
                id,
                "--values",
                "release",
                "--blocked-example",
                "git push -f origin release"
            ],
            ""
        )
        .ok
    );
    assert!(
        pre_tool(dir.path(), "git push -f origin main")
            .out
            .is_empty()
    );
    assert!(
        pre_tool(dir.path(), "git push -f origin release")
            .out
            .contains("\"deny\"")
    );

    assert!(vg(dir.path(), &["rules", "retire", id], "").ok);
    assert!(
        pre_tool(dir.path(), "git push -f origin release")
            .out
            .is_empty()
    );
    assert!(
        vg(dir.path(), &["rules"], "")
            .out
            .contains("No rule is published.")
    );
    let changes =
        std::fs::read_to_string(dir.path().join(".vg/ontology/log/changes.jsonl")).unwrap();
    assert!(changes.contains("\"edited\"") && changes.contains("\"retired\""));
}

#[test]
fn a_broken_original_never_blocks_claude_and_the_user_is_told() {
    let dir = project();
    propose(dir.path(), "main");
    assert!(
        vg(
            dir.path(),
            &["review", "approve", "no-force-push-to-main"],
            ""
        )
        .ok
    );
    let rules = dir.path().join(".vg/ontology/rules.ttl");
    let mut text = std::fs::read_to_string(&rules).unwrap();
    text.push_str("\n<urn:vg:rule:half a sh:NodeShape ;\n");
    std::fs::write(&rules, text).unwrap();

    let run = pre_tool(dir.path(), "git push -f origin main");
    assert!(run.ok, "the hook must exit with 0");
    let output: Value = serde_json::from_str(&run.out).unwrap();
    assert!(
        output.get("hookSpecificOutput").is_none(),
        "nothing may be denied"
    );
    let message = output["systemMessage"].as_str().unwrap();
    assert!(message.contains("rules.ttl"));
    assert!(message.contains("vg doctor"));

    // The same session is told once, not on every call.
    assert_eq!(pre_tool(dir.path(), "git push -f origin main").out, "");

    let prompt = json!({ "session_id": "s2", "prompt": "push to main" });
    let run = vg(dir.path(), &["hook", "prompt"], &prompt.to_string());
    assert!(run.ok);
    let output: Value = serde_json::from_str(&run.out).unwrap();
    assert!(
        output["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("rules.ttl")
    );
    // The prompt is still on record.
    assert!(
        std::fs::read_to_string(dir.path().join(".vg/sessions/s2.jsonl"))
            .unwrap()
            .contains("push to main")
    );

    let stop = json!({ "session_id": "s1", "stop_hook_active": false });
    assert!(vg(dir.path(), &["hook", "stop"], &stop.to_string()).ok);

    let doctor = vg(dir.path(), &["doctor"], "");
    assert!(!doctor.ok);
    assert!(doctor.out.contains("FAIL  the ontology cannot be read"));
}

#[test]
fn processes_that_write_at_the_same_time_lose_nothing() {
    const WRITERS: usize = 12;
    let dir = project();
    for i in 0..WRITERS {
        propose(dir.path(), &format!("branch{i}"));
    }
    // Every process approves a different rule and records a prompt and a verdict,
    // all at the same moment.
    let handles: Vec<_> = (0..WRITERS)
        .map(|i| {
            let path = dir.path().to_owned();
            std::thread::spawn(move || {
                let id = format!("no-force-push-to-branch{i}");
                let approved = vg(&path, &["review", "approve", &id], "");
                assert!(approved.ok, "{}", approved.err);
                let prompt = json!({ "session_id": "shared", "prompt": format!("prompt {i}") });
                assert!(vg(&path, &["hook", "prompt"], &prompt.to_string()).ok);
                assert!(pre_tool(&path, &format!("echo {i}")).ok);
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }

    let store = Store::open(dir.path());
    let ontology = store
        .load()
        .expect("the originals must still be valid Turtle");
    assert_eq!(ontology.rules.len(), WRITERS);
    assert_eq!(ontology.actions.len(), WRITERS);
    assert!(store.proposals().unwrap().is_empty());
    assert_eq!(store.prompts().unwrap().len(), WRITERS);
    assert_eq!(store.verdicts().unwrap().len(), WRITERS);
    assert_eq!(store.changes().unwrap().len(), WRITERS);
    for i in 0..WRITERS {
        let run = pre_tool(dir.path(), &format!("git push -f origin branch{i}"));
        assert!(run.out.contains("\"deny\""), "rule {i} must block");
    }
}

#[test]
fn build_says_how_to_start_the_model_server_when_it_is_down() {
    let dir = project();
    // Port 9 (discard) has no model server.
    let config = dir.path().join(".vg/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        text.replace("http://127.0.0.1:10240", "http://127.0.0.1:9"),
    )
    .unwrap();
    std::fs::write(dir.path().join("rules.md"), "Never force push to main.\n").unwrap();

    let run = vg(dir.path(), &["build", "rules.md"], "");
    assert!(!run.ok);
    assert!(run.err.contains("vg models start"), "{}", run.err);
    let store = Store::open(dir.path());
    assert!(store.proposals().unwrap().is_empty());
    assert!(store.built_hashes().unwrap().is_empty());
    // The hooks keep working without the model server.
    assert!(pre_tool(dir.path(), "ls").ok);

    let doctor = vg(dir.path(), &["doctor"], "");
    assert!(
        doctor.ok,
        "a missing model server is a warning, not a failure"
    );
    assert!(
        doctor
            .out
            .contains("warn  the model server does not answer")
    );
}

#[test]
fn an_id_can_be_shortened_to_its_start() {
    let dir = project();
    propose(dir.path(), "main");
    propose(dir.path(), "release");
    let ambiguous = vg(dir.path(), &["review", "approve", "no-force"], "");
    assert!(!ambiguous.ok);
    assert!(ambiguous.err.contains("is the start of 2 ids"));
    assert!(vg(dir.path(), &["review", "approve", "no-force-push-to-m"], "").ok);
    assert!(vg(dir.path(), &["rules", "retire", "no"], "").ok);
    assert!(!vg(dir.path(), &["rules", "retire", "zzz"], "").ok);
}
