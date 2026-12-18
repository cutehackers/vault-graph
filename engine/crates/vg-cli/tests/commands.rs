#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::trace::write_trace_lines;
use vg_model::{
    ActionDefinition, ActionId, Basis, Constraint, Evidence, IntentId, Proposal, ProposalId,
    ProposalItem, Rule, RuleId, Source, TraceLink,
};
use vg_store::Store;

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn put_built_vg_first_on_path() -> std::ffi::OsString {
    let built = Path::new(env!("CARGO_BIN_EXE_vg"))
        .parent()
        .unwrap()
        .to_owned();
    let rest = put_fake_claude_first_on_path();
    std::env::join_paths(std::iter::once(built).chain(std::env::split_paths(&rest))).unwrap()
}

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

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("PATH", put_built_vg_first_on_path())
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

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(run_vg(dir.path(), &["setup"], "").ok);
    dir
}

fn run_git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn make_shared_repository(dir: &Path) {
    run_git(dir, &["init", "-q"]);
    assert!(run_vg(dir, &["init"], "").ok);
    run_git(dir, &["add", "-f", ".vg/ontology"]);
    run_git(dir, &["commit", "-q", "-m", "share the ontology"]);
}

fn make_team_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    make_shared_repository(dir.path());
    assert!(run_vg(dir.path(), &["setup"], "").ok);
    dir
}

fn propose(project: &Path, name: &str) {
    let action = ActionDefinition {
        id: ActionId::make(&format!("push {name}")).unwrap(),
        label: format!("push {name}"),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = Rule {
        id: RuleId::make(&format!("no force push to {name}")).unwrap(),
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
        basis: Basis::AgentProposed,
        blocked_example: format!("git push --force origin {name}"),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    };
    Store::open(project)
        .save_proposal(&Proposal {
            id: ProposalId::make(rule.id.read_text()).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
}

fn run_pre_tool(project: &Path, command: &str) -> Run {
    let input = json!({
        "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": command },
    });
    run_vg(project, &["hook", "pre-tool"], &input.to_string())
}

#[test]
fn setup_keeps_existing_settings_and_can_run_twice() {
    let dir = tempfile::tempdir().unwrap();
    make_shared_repository(dir.path());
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

    assert!(run_vg(dir.path(), &["setup"], "").ok);
    let first = std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap();
    assert!(run_vg(dir.path(), &["setup"], "").ok);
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
    assert!(dir.path().join(".vg/ontology/rules.jsonl").is_file());
}

#[test]
fn setup_leaves_a_broken_settings_file_untouched() {
    let dir = tempfile::tempdir().unwrap();
    make_shared_repository(dir.path());
    std::fs::create_dir_all(dir.path().join(".claude")).unwrap();
    std::fs::write(dir.path().join(".claude/settings.json"), "{ broken").unwrap();
    let run = run_vg(dir.path(), &["setup"], "");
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
    let dir = make_team_project();
    let run = run_vg(dir.path(), &["doctor"], "");
    assert!(run.ok, "{}{}", run.out, run.err);
    assert!(run.out.contains("ok    PreToolUse hook is set"));
    assert!(run.out.contains("ok    MCP server is set"));

    std::fs::remove_file(dir.path().join(".mcp.json")).unwrap();
    let run = run_vg(dir.path(), &["doctor"], "");
    assert!(!run.ok);
    assert!(run.out.contains("FAIL  the `vg` MCP server is not in"));
    assert!(run.out.contains("fix: run `vg setup`"));

    let empty = tempfile::tempdir().unwrap();
    let run = run_vg(empty.path(), &["doctor"], "");
    assert!(!run.ok);
    assert!(run.out.contains("no ontology folder"));
}

#[test]
fn a_pending_rule_can_be_tried_fixed_and_approved_from_the_terminal() {
    let dir = make_project();
    propose(dir.path(), "main");
    let id = "no-force-push-to-main";

    let list = run_vg(dir.path(), &["review"], "").out;
    assert!(list.contains("quote: \"never force push to main\""));
    assert!(list.contains("must block: `git push --force origin main` -> blocked now"));
    assert!(list.contains("must allow: `git push --force origin feature/x` -> allowed now"));

    assert_eq!(
        run_vg(
            dir.path(),
            &["review", "test", id, "git push -f origin main"],
            ""
        )
        .out
        .trim(),
        "blocked"
    );
    assert_eq!(
        run_vg(
            dir.path(),
            &["review", "test", id, "git push -f origin dev"],
            ""
        )
        .out
        .trim(),
        "allowed"
    );

    let bad = run_vg(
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

    let good = run_vg(
        dir.path(),
        &["review", "edit", id, "--values", "main,release"],
        "",
    );
    assert!(good.ok, "{}", good.err);
    assert!(
        run_pre_tool(dir.path(), "git push -f origin release")
            .out
            .is_empty(),
        "not approved yet"
    );
    assert!(run_vg(dir.path(), &["review", "approve", id], "").ok);
    assert!(
        run_pre_tool(dir.path(), "git push -f origin release")
            .out
            .contains("\"deny\"")
    );
}

#[test]
fn a_published_rule_can_be_listed_tried_fixed_and_retired() {
    let dir = make_project();
    propose(dir.path(), "main");
    let id = "no-force-push-to-main";
    assert!(run_vg(dir.path(), &["review", "approve", id], "").ok);

    let list = run_vg(dir.path(), &["rules"], "").out;
    assert!(list.contains("[no-force-push-to-main] Never force push to main"));
    assert!(list.contains("-> blocked now"));
    assert_eq!(
        run_vg(
            dir.path(),
            &["rules", "test", id, "git push -f origin main"],
            ""
        )
        .out
        .trim(),
        "blocked"
    );

    assert!(
        run_vg(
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
        run_pre_tool(dir.path(), "git push -f origin main")
            .out
            .is_empty()
    );
    assert!(
        run_pre_tool(dir.path(), "git push -f origin release")
            .out
            .contains("\"deny\"")
    );

    assert!(run_vg(dir.path(), &["rules", "retire", id], "").ok);
    assert!(
        run_pre_tool(dir.path(), "git push -f origin release")
            .out
            .is_empty()
    );
    assert!(
        run_vg(dir.path(), &["rules"], "")
            .out
            .contains("No rule is published.")
    );
    let changes =
        std::fs::read_to_string(dir.path().join(".vg/ontology/log/changes.jsonl")).unwrap();
    assert!(changes.contains("\"edited\"") && changes.contains("\"retired\""));
}

#[test]
fn a_broken_original_never_blocks_claude_and_the_user_is_told() {
    let dir = make_project();
    propose(dir.path(), "main");
    assert!(
        run_vg(
            dir.path(),
            &["review", "approve", "no-force-push-to-main"],
            ""
        )
        .ok
    );
    let rules = dir.path().join(".vg/ontology/rules.jsonl");
    let mut text = std::fs::read_to_string(&rules).unwrap();
    text.push_str("\n{ broken json line\n");
    std::fs::write(&rules, text).unwrap();

    let run = run_pre_tool(dir.path(), "git push -f origin main");
    assert!(run.ok, "the hook must exit with 0");
    let output: Value = serde_json::from_str(&run.out).unwrap();
    assert!(
        output.get("hookSpecificOutput").is_none(),
        "nothing may be denied"
    );
    let message = output["systemMessage"].as_str().unwrap();
    assert!(message.contains("rules.jsonl"));
    assert!(message.contains("vg doctor"));

    assert_eq!(run_pre_tool(dir.path(), "git push -f origin main").out, "");

    let prompt = json!({ "session_id": "s2", "prompt": "push to main" });
    let run = run_vg(dir.path(), &["hook", "prompt"], &prompt.to_string());
    assert!(run.ok);
    let output: Value = serde_json::from_str(&run.out).unwrap();
    assert!(
        output["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("rules.jsonl")
    );
    assert!(
        std::fs::read_to_string(dir.path().join(".vg/sessions/s2.jsonl"))
            .unwrap()
            .contains("push to main")
    );

    let stop = json!({ "session_id": "s1", "stop_hook_active": false });
    assert!(run_vg(dir.path(), &["hook", "stop"], &stop.to_string()).ok);

    let doctor = run_vg(dir.path(), &["doctor"], "");
    assert!(!doctor.ok);
    assert!(doctor.out.contains("FAIL  the ontology cannot be read"));
}

#[test]
fn processes_that_write_at_the_same_time_lose_nothing() {
    const WRITERS: usize = 12;
    let dir = make_project();
    for i in 0..WRITERS {
        propose(dir.path(), &format!("branch{i}"));
    }
    let handles: Vec<_> = (0..WRITERS)
        .map(|i| {
            let path = dir.path().to_owned();
            std::thread::spawn(move || {
                let id = format!("no-force-push-to-branch{i}");
                let approved = run_vg(&path, &["review", "approve", &id], "");
                assert!(approved.ok, "{}", approved.err);
                let prompt = json!({ "session_id": "shared", "prompt": format!("prompt {i}") });
                assert!(run_vg(&path, &["hook", "prompt"], &prompt.to_string()).ok);
                assert!(run_pre_tool(&path, &format!("echo {i}")).ok);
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
    assert!(store.list_proposals().unwrap().is_empty());
    assert_eq!(store.read_prompts().unwrap().len(), WRITERS);
    assert_eq!(store.read_verdicts().unwrap().len(), WRITERS);
    assert_eq!(store.read_changes().unwrap().len(), WRITERS);
    for i in 0..WRITERS {
        let run = run_pre_tool(dir.path(), &format!("git push -f origin branch{i}"));
        assert!(run.out.contains("\"deny\""), "rule {i} must block");
    }
}

#[test]
fn doctor_succeeds_without_any_model_server_and_propose_rejects_ungrounded_quotes() {
    let dir = make_team_project();
    std::fs::write(
        dir.path().join("rules.md"),
        "Always review before deploying.\n",
    )
    .unwrap();
    let payload = json!({
        "facts": [{
            "statement": "Deploy directly to production.",
            "source_path": "rules.md",
            "quote": "this quote is not in rules.md"
        }]
    });
    let run = run_vg(dir.path(), &["propose", "-"], &payload.to_string());
    assert!(run.ok, "{}", run.err);
    assert!(run.out.contains("Queued for review: 0"), "{}", run.out);
    assert!(run.out.contains("Refused: 1"), "{}", run.out);
    let store = Store::open(dir.path());
    assert!(store.list_proposals().unwrap().is_empty());
    assert!(run_pre_tool(dir.path(), "ls").ok);

    let doctor = run_vg(dir.path(), &["doctor"], "");
    assert!(doctor.ok, "{}{}", doctor.out, doctor.err);
    assert!(doctor.out.contains("configuration loads"), "{}", doctor.out);
}

#[test]
fn an_id_can_be_shortened_to_its_start() {
    let dir = make_project();
    propose(dir.path(), "main");
    propose(dir.path(), "release");
    let ambiguous = run_vg(dir.path(), &["review", "approve", "no-force"], "");
    assert!(!ambiguous.ok);
    assert!(ambiguous.err.contains("is the start of 2 ids"));
    assert!(run_vg(dir.path(), &["review", "approve", "no-force-push-to-m"], "").ok);
    assert!(run_vg(dir.path(), &["rules", "retire", "no"], "").ok);
    assert!(!run_vg(dir.path(), &["rules", "retire", "zzz"], "").ok);
}

#[test]
fn doctor_names_the_record_branch_and_shows_the_trace_status() {
    let dir = make_team_project();
    let run = run_vg(dir.path(), &["doctor"], "");
    assert!(run.ok, "{}{}", run.out, run.err);
    assert!(run.out.contains("ok    record branch is "), "{}", run.out);
    assert!(
        run.out.contains("ok    trace record: not recorded yet"),
        "{}",
        run.out
    );

    let commit = "0123456789abcdef0123456789abcdef01234567";
    std::fs::create_dir_all(dir.path().join(".vg/cache")).unwrap();
    std::fs::write(
        dir.path().join(".vg/cache/trace-status"),
        format!(
            "vg-trace-status 1\nstate failed\ncommit {commit}\ncount 3\nerror the disk is full\n"
        ),
    )
    .unwrap();
    let run = run_vg(dir.path(), &["doctor"], "");
    assert!(
        run.ok,
        "a failed record is a warning: {}{}",
        run.out, run.err
    );
    assert!(
        run.out.contains(&format!(
            "warn  trace record: failed, last commit {commit}, 3 commits recorded, error: the disk is full"
        )),
        "{}",
        run.out
    );
    assert!(
        run.out.contains("fix: run `vg trace record`"),
        "{}",
        run.out
    );
    let status = run_vg(dir.path(), &["trace", "status"], "");
    assert!(status.ok, "{}", status.err);
    assert!(
        status.out.contains("error: the disk is full"),
        "{}",
        status.out
    );

    let alone = make_project();
    let run = run_vg(alone.path(), &["doctor"], "");
    assert!(
        run.out
            .contains("warn  not in a git repository, so vg records no trace"),
        "{}",
        run.out
    );
}

fn read_head(dir: &Path) -> String {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(done.status.success());
    String::from_utf8(done.stdout).unwrap().trim().to_owned()
}

fn import_places(project: &Path, spec: &str, names: &[&str]) {
    let blocks: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            json!({
                "id": format!("M{}", index + 1),
                "kind": "M",
                "title": format!("title of {name}"),
                "text": format!("body of {name}"),
                "file": "docs/specs/spec.html",
                "line": 5,
                "hash": "0a1b2c3d",
                "fields": [{ "name": "at", "value": format!("src/{name}.rs#{name}"), "line": 6 }],
            })
        })
        .collect();
    let export = json!({
        "format": 1,
        "spec": spec,
        "file": format!("docs/specs/{spec}/spec.html"),
        "blocks": blocks,
    });
    let input = project.join("export.json");
    std::fs::write(&input, export.to_string()).unwrap();
    let run = run_vg(
        project,
        &["intent", "import", &input.display().to_string()],
        "",
    );
    std::fs::remove_file(&input).unwrap();
    assert!(run.ok, "{}{}", run.out, run.err);
}

fn read_trace_folder(project: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(project.join(".vg/ontology/trace"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&path).unwrap(),
            )
        })
        .collect()
}

fn find_summary(out: &str) -> (String, String) {
    let line = out
        .lines()
        .rev()
        .find(|line| line.contains(" failed, ") && line.ends_with(" warning(s)"))
        .unwrap();
    let (failed, warned) = line.split_once(" failed, ").unwrap();
    (failed.to_owned(), warned.to_owned())
}

#[test]
fn doctor_tells_drift_in_one_warning_with_the_first_three_and_fails_nothing_more() {
    let spec = "2026-12-09-refund";
    let names = ["one", "two", "three", "four", "five"];
    let dir = make_team_project();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    for name in names {
        std::fs::write(
            dir.path().join(format!("src/{name}.rs")),
            format!("pub fn {name}() {{}}\n"),
        )
        .unwrap();
    }
    import_places(dir.path(), spec, &names);
    let without = run_vg(dir.path(), &["doctor"], "");
    assert!(!without.out.contains("Trace"), "{}", without.out);
    assert!(!without.out.contains("Drift"), "{}", without.out);

    let commit = read_head(dir.path());
    let links: Vec<TraceLink> = names
        .iter()
        .enumerate()
        .map(|(index, name)| TraceLink {
            item: IntentId::make(spec, &format!("M{}", index + 1)).unwrap(),
            place: format!("src/{name}.rs#{name}"),
            file: format!("src/{name}.rs"),
            evidence_line: format!("pub fn {name}() {{}}"),
            commit: commit.clone(),
            target_hash: String::new(),
        })
        .collect();
    std::fs::create_dir_all(dir.path().join(".vg/ontology/trace")).unwrap();
    std::fs::write(
        dir.path().join(format!(".vg/ontology/trace/{spec}.jsonl")),
        write_trace_lines(&links),
    )
    .unwrap();
    let before = read_trace_folder(dir.path());
    let alive = run_vg(dir.path(), &["doctor"], "");
    assert_eq!(alive.out, without.out);

    for name in ["one", "two", "three", "four"] {
        std::fs::write(
            dir.path().join(format!("src/{name}.rs")),
            format!("pub fn {name}_v2() {{}}\n"),
        )
        .unwrap();
    }
    let run = run_vg(dir.path(), &["doctor"], "");
    assert_eq!(run.ok, without.ok, "{}{}", run.out, run.err);
    let warnings: Vec<&str> = run
        .out
        .lines()
        .filter(|line| line.contains("Drift"))
        .collect();
    assert_eq!(warnings.len(), 1, "{}", run.out);
    assert!(
        warnings[0].starts_with("warn  4 trace link(s) are Drift"),
        "{}",
        warnings[0]
    );
    assert!(
        warnings[0].contains(&format!(
            ": {spec}:M1 src/one.rs; {spec}:M2 src/two.rs; {spec}:M3 src/three.rs and 1 more. The links stay"
        )),
        "{}",
        warnings[0]
    );
    assert!(!warnings[0].contains("src/four.rs"), "{}", warnings[0]);
    assert!(run.out.contains("`vg verify`"), "{}", run.out);
    let (failed, warned) = find_summary(&run.out);
    let (failed_before, warned_before) = find_summary(&without.out);
    assert_eq!(failed, failed_before, "{}", run.out);
    assert_ne!(warned, warned_before, "{}", run.out);
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn setup_git_hooks_installs_idempotent_pre_push_hook_preserving_existing_hook() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let status = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success());

    let hook = root.join(".git/hooks/pre-push");
    std::fs::write(&hook, "#!/bin/sh\necho existing-hook\n").unwrap();

    let first = run_vg(root, &["setup", "--git-hooks"], "");
    assert!(first.ok, "{}{}", first.out, first.err);
    assert!(first.out.contains("git hook:"), "{}", first.out);
    let content_first = std::fs::read_to_string(&hook).unwrap();
    assert!(
        content_first.contains("echo existing-hook"),
        "{content_first}"
    );
    assert!(
        content_first.contains("vg verify || exit 1"),
        "{content_first}"
    );

    let second = run_vg(root, &["setup", "--git-hooks"], "");
    assert!(second.ok, "{}{}", second.out, second.err);
    let content_second = std::fs::read_to_string(&hook).unwrap();
    assert_eq!(content_second, content_first);
}

#[test]
fn setup_accepts_explicit_claude_flag_with_git_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let status = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success());

    let result = run_vg(root, &["setup", "--claude", "--git-hooks"], "");
    assert!(result.ok, "{}{}", result.out, result.err);
    assert!(root.join(".claude/settings.local.json").exists());
    assert!(root.join(".git/hooks/pre-push").exists());
}

#[test]
fn extract_command_supports_proposals_and_onto_without_mutating_originals() {
    let dir = make_project();
    let root = dir.path();
    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(src_dir.join("refund.rs"), "pub fn refund() {}\n").unwrap();
    let docs_dir = root.join("docs");
    std::fs::create_dir_all(&docs_dir).unwrap();
    std::fs::write(
        docs_dir.join("spec.md"),
        "RefundService lives in `src/refund.rs`.\nUnanchoredIdea has no code link.\n",
    )
    .unwrap();

    let proposals_file = root.join("draft.json");
    std::fs::write(
        &proposals_file,
        json!({
            "entities": [
                {
                    "label": "RefundService",
                    "kinds": ["concept"],
                    "anchors": ["src/refund.rs"],
                    "source_path": "docs/spec.md",
                    "quote": "RefundService lives in `src/refund.rs`."
                },
                {
                    "label": "UnanchoredIdea",
                    "kinds": ["concept"],
                    "anchors": [],
                    "source_path": "docs/spec.md",
                    "quote": "UnanchoredIdea has no code link."
                }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let from_proposals = run_vg(
        root,
        &[
            "extract",
            "--from-proposals",
            proposals_file.to_str().unwrap(),
        ],
        "",
    );
    assert!(
        from_proposals.ok,
        "{}{}",
        from_proposals.out, from_proposals.err
    );
    assert!(
        from_proposals
            .out
            .contains("Outside verifiable scope (skipped): 1 entity(ies)"),
        "{}",
        from_proposals.out
    );
    assert!(
        !from_proposals.out.contains("UnanchoredIdea"),
        "{}",
        from_proposals.out
    );
    assert!(Store::open(root).load().unwrap().entities.is_empty());
    assert!(!Store::open(root).list_proposals().unwrap().is_empty());

    let onto_file = root.join("ontology.json");
    std::fs::write(
        &onto_file,
        json!({
            "entities": [{
                "name": "RefundService",
                "kind": "concept",
                "evidence": [{
                    "document": "docs/spec.md",
                    "chunk": 0,
                    "quote": "RefundService lives in `src/refund.rs`.",
                    "verified": true
                }]
            }],
            "relationships": []
        })
        .to_string(),
    )
    .unwrap();
    let from_onto = run_vg(
        root,
        &["extract", "--from-onto", onto_file.to_str().unwrap()],
        "",
    );
    assert!(from_onto.ok, "{}{}", from_onto.out, from_onto.err);
    assert!(Store::open(root).load().unwrap().entities.is_empty());
}
