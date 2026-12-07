//! The scenes of a developer's day, driven through the real binary.
//!
//! Each test is one promise of the engine to someone who uses it inside a
//! normal development flow: it stays out of the way, it blocks without
//! stopping the work, a wrong block is repaired from the conversation, and
//! rules travel through git like code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    ActionDef, ActionId, Basis, Constraint, Evidence, Proposal, ProposalId, ProposalItem, Rule,
    RuleId, Source,
};
use vg_store::Store;

const VG: &str = env!("CARGO_BIN_EXE_vg");

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn run(mut command: Command, stdin: &str) -> Run {
    let mut child = command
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

fn vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut command = Command::new(VG);
    command
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1");
    run(command, stdin)
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(vg(dir.path(), &["setup"], "").ok);
    dir
}

/// Publishes the rule "never force push to `branch`", with an alternative.
fn publish_rule(project: &Path, branch: &str) -> String {
    let action = ActionDef {
        id: ActionId::new(&format!("force push {branch}")).unwrap(),
        label: format!("force push {branch}"),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
    };
    let rule = Rule {
        id: RuleId::new(&format!("no force push to {branch}")).unwrap(),
        statement: format!("Never force push to {branch}"),
        action: action.id.clone(),
        constraint: Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec![branch.into()],
        },
        evidence: Evidence {
            source: Source::Document {
                path: "docs/git.md".into(),
            },
            quote: format!("never force push to {branch}"),
        },
        basis: Basis::ModelExtracted,
        blocked_example: format!("git push --force origin {branch}"),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: "Open a pull request instead.".into(),
    };
    let id = rule.id.to_string();
    Store::open(project)
        .save_proposal(&Proposal {
            id: ProposalId::new(&id).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
    assert!(vg(project, &["review", "approve", &id], "").ok);
    id
}

fn pre_tool_in(project: &Path, session: &str, command: &str) -> Run {
    let input = json!({
        "session_id": session, "tool_name": "Bash", "tool_input": { "command": command },
    });
    vg(project, &["hook", "pre-tool"], &input.to_string())
}

fn pre_tool(project: &Path, command: &str) -> Run {
    pre_tool_in(project, "s1", command)
}

fn blocked(project: &Path, command: &str) -> bool {
    pre_tool(project, command).out.contains("\"deny\"")
}

fn say(project: &Path, session: &str, prompt: &str) -> Run {
    let input = json!({ "session_id": session, "prompt": prompt });
    vg(project, &["hook", "prompt"], &input.to_string())
}

/// What the client does when vg asks the user to confirm in a dialog.
#[derive(Clone, Copy)]
enum Dialog {
    /// The client cannot show dialogs, like an old or headless Claude Code.
    None,
    /// The user presses accept.
    Accept,
    /// The user presses decline.
    Decline,
}

/// Calls one MCP tool of `vg mcp` the way Claude Code does. Returns the text
/// of the answer and every dialog the server asked the user to confirm.
fn mcp_as(project: &Path, tool: &str, arguments: &Value, dialog: Dialog) -> (String, Vec<String>) {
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
    let capabilities = match dialog {
        Dialog::None => json!({}),
        Dialog::Accept | Dialog::Decline => json!({ "elicitation": { "form": {} } }),
    };
    // Claude Code offers the newest protocol first. The server must answer
    // with the one in which it may still ask the user.
    send(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-11-25", "capabilities": capabilities,
                    "clientInfo": { "name": "test", "version": "0" } },
    }));
    let _ = lines.next().unwrap().unwrap();
    send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    send(json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments },
    }));
    let mut asked = Vec::new();
    let answer = loop {
        let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        if line["method"] == "elicitation/create" {
            asked.push(line["params"]["message"].as_str().unwrap().to_owned());
            let action = match dialog {
                Dialog::Accept => "accept",
                Dialog::Decline | Dialog::None => "decline",
            };
            let mut result = json!({ "action": action });
            if matches!(dialog, Dialog::Accept) {
                result["content"] = json!({});
            }
            send(json!({ "jsonrpc": "2.0", "id": line["id"], "result": result }));
        } else if line["id"] == 2 {
            break line;
        }
    };
    drop(stdin);
    let _ = child.wait();
    let text = answer["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {answer}"))
        .to_owned();
    (text, asked)
}

/// A call in a session that cannot show dialogs.
fn mcp(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = mcp_as(project, tool, arguments, Dialog::None);
    assert!(asked.is_empty(), "{asked:?}");
    text
}

/// The user sees the dialog for this call and accepts it.
fn user_allows(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = mcp_as(project, tool, arguments, Dialog::Accept);
    assert_eq!(asked.len(), 1, "{text}");
    text
}

/// The user sees the dialog for this call and declines it.
fn user_declines(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = mcp_as(project, tool, arguments, Dialog::Decline);
    assert_eq!(asked.len(), 1, "{text}");
    text
}

/// What the PreToolUse hook prints when Claude calls a vg MCP tool.
fn hook_answer(project: &Path, tool: &str, arguments: &Value) -> String {
    let input = json!({
        "session_id": "s1", "tool_name": format!("mcp__vg__{tool}"), "tool_input": arguments,
    });
    vg(project, &["hook", "pre-tool"], &input.to_string()).out
}

fn git(dir: &Path, args: &[&str]) -> Run {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args);
    run(command, "")
}

fn commit_all(dir: &Path, message: &str) {
    assert!(git(dir, &["add", "-A"]).ok);
    let done = git(dir, &["commit", "-q", "-m", message]);
    assert!(done.ok, "{}", done.err);
}

fn repository() -> tempfile::TempDir {
    let dir = project();
    assert!(git(dir.path(), &["init", "-q", "-b", "main"]).ok);
    commit_all(dir.path(), "set up vg");
    dir
}

// ---- Scene 2: ordinary work is silent.

#[test]
fn work_that_touches_no_rule_produces_no_output() {
    let dir = project();
    publish_rule(dir.path(), "main");
    // Something waits for review as well. It must not leak into ordinary work.
    Store::open(dir.path())
        .save_proposal(&Proposal {
            id: ProposalId::new("waiting").unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Fact {
                fact: vg_model::Fact {
                    id: vg_model::FactId::new("waiting").unwrap(),
                    statement: "Something waits".into(),
                    evidence: Evidence {
                        source: Source::Document {
                            path: "a.md".into(),
                        },
                        quote: "q".into(),
                    },
                },
            },
        })
        .unwrap();

    let commands = [
        "ls -la",
        "cargo test",
        "git status",
        "git push origin feature/x",
        "npm run build",
    ];
    for i in 0..100 {
        let run = pre_tool(
            dir.path(),
            &format!("{} # {i}", commands[i % commands.len()]),
        );
        assert!(run.ok);
        assert_eq!(run.out, "", "call {i} printed something");
        assert_eq!(run.err, "", "call {i} wrote to standard error");
    }
    let prompts = [
        "테스트를 고쳐 줘",
        "add a login page",
        "왜 빌드가 느려?",
        "refactor the parser",
    ];
    for i in 0..20 {
        let run = say(
            dir.path(),
            "s1",
            &format!("{} ({i})", prompts[i % prompts.len()]),
        );
        assert!(run.ok);
        assert_eq!(run.out, "", "prompt {i} printed something");
        assert_eq!(run.err, "");
    }
}

#[test]
fn the_prompt_note_is_short_and_only_about_related_rules() {
    let dir = project();
    let terms = dir.path().join(".vg/ontology/terms.ttl");
    let mut text = std::fs::read_to_string(&terms).unwrap();
    text.push_str("<urn:vg:concept:force-push> a vg:Concept ; rdfs:label \"force push\" .\n");
    std::fs::write(&terms, text).unwrap();
    for i in 0..9 {
        publish_rule(dir.path(), &format!("branch{i}"));
    }
    let out = say(dir.path(), "s1", "can I force push here?").out;
    assert!(out.starts_with("[vg] Project rules that relate to this prompt:"));
    assert_eq!(out.matches("- rule:").count(), 5, "at most five rules");
    assert!(out.contains("and 4 more"));
    assert!(out.contains("Instead: Open a pull request instead."));
    assert!(out.chars().count() <= 1300);
}

// ---- Scene 3: a block says what to do instead.

#[test]
fn a_block_names_the_rule_its_source_and_the_alternative() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let out = pre_tool(dir.path(), "git push --force origin main").out;
    let reason = serde_json::from_str::<Value>(&out).unwrap()["hookSpecificOutput"]
        ["permissionDecisionReason"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(reason.contains("Rule: Never force push to main"));
    assert!(reason.contains("never force push to main"));
    assert!(reason.contains("docs/git.md"));
    assert!(reason.contains("Instead: Open a pull request instead."));
    assert!(reason.contains("Do not run it again"));
}

// ---- Scene 4: wrong blocks.

#[test]
fn a_command_that_only_mentions_the_forbidden_text_is_not_blocked() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let mentions = [
        r#"echo "git push --force origin main""#,
        r#"grep -rn "git push --force origin main" docs/"#,
        "ls # git push --force origin main",
        r#"git commit -m "docs: never run git push --force origin main""#,
        r#"printf '%s\n' 'git push -f origin main' >> notes.txt"#,
        r#"rg 'git push --force origin main' ."#,
        r#"python3 -c 'print("git push --force origin main")'"#,
    ];
    for command in mentions {
        assert!(!blocked(dir.path(), command), "must not block: {command}");
    }
    // The command itself is blocked wherever a command can start.
    let real = [
        "git push --force origin main",
        "cd repo && git push -f origin main",
        "git fetch; git push --force origin main",
        "sudo git push --force origin main",
        "GIT_TRACE=1 git push --force origin main",
        "(git push --force origin main)",
        "true || git push --force origin main",
        "git status\ngit push --force origin main",
    ];
    for command in real {
        assert!(blocked(dir.path(), command), "must block: {command}");
    }
}

#[test]
fn a_wrong_block_is_fixed_from_the_conversation_only_when_the_user_says_so() {
    let dir = project();
    let id = publish_rule(dir.path(), "main");
    // The rule is too wide for this team: pushing to a fork is fine.
    let wrong = "git push --force fork main";
    assert!(blocked(dir.path(), wrong));
    let fix = json!({
        "action": "fix", "id": id, "text": wrong,
        "pattern": r"git\s+push\s+(?:--force|-f)\s+origin\s+(?P<branch>\S+)",
    });

    // Claude cannot weaken a rule on its own. Where no dialog can be shown
    // the engine refuses, whatever the user's last message says, and names
    // the terminal command.
    say(dir.path(), "s1", "이 규칙이 잘못 막았어. 고쳐 줘.");
    let refused = mcp(dir.path(), "vg_rule", &fix);
    assert!(refused.starts_with("Refused."), "{refused}");
    assert!(refused.contains("vg rules edit"), "{refused}");
    assert!(blocked(dir.path(), wrong));
    // The engine asks the user itself. The dialog says what would change.
    let (declined, asked) = mcp_as(dir.path(), "vg_rule", &fix, Dialog::Decline);
    assert!(asked[0].starts_with("vg: change rule"), "{asked:?}");
    assert!(
        asked[0].contains(wrong) && asked[0].contains("origin"),
        "{asked:?}"
    );
    // A declined dialog changes nothing, and Claude is told not to insist.
    assert!(declined.starts_with("Not done."), "{declined}");
    assert!(blocked(dir.path(), wrong));
    // An earlier answer does not carry over: every call asks again.
    assert!(user_declines(dir.path(), "vg_rule", &fix).starts_with("Not done."));
    // Reading and trying rules asks nothing.
    let (_, asked) = mcp_as(
        dir.path(),
        "vg_rule",
        &json!({ "action": "list" }),
        Dialog::Accept,
    );
    assert!(asked.is_empty());
    // The hook leaves these calls to the engine.
    assert_eq!(hook_answer(dir.path(), "vg_rule", &fix), "");

    // A change that does not let the wrongly blocked call pass is not saved.
    let useless =
        json!({ "action": "fix", "id": id, "text": wrong, "values": ["main", "release"] });
    assert!(user_allows(dir.path(), "vg_rule", &useless).contains("must stay allowed"));
    assert!(blocked(dir.path(), wrong));
    // A change that breaks the rule's own example is not saved either.
    let broken = json!({ "action": "fix", "id": id, "text": wrong, "pattern": r"git\s+pull\s+(?P<branch>\S+)" });
    assert!(user_allows(dir.path(), "vg_rule", &broken).contains("does not block its own example"));

    let answer = user_allows(dir.path(), "vg_rule", &fix);
    assert!(answer.starts_with("Fixed."), "{answer}");
    assert!(!blocked(dir.path(), wrong));
    assert!(blocked(dir.path(), "git push --force origin main"));
    // The wrongly blocked call is now part of the rule's own test.
    assert!(
        vg(dir.path(), &["rules"], "")
            .out
            .contains("must allow: `git push --force fork main` -> allowed now")
    );
}

#[test]
fn one_blocked_call_passes_once_only_when_the_user_allows_it() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let command = "git push --force origin main";
    let allow = json!({ "action": "allow_once", "text": command });

    say(dir.path(), "s1", "이번 한 번만 허용할게. 실행해.");
    assert!(blocked(dir.path(), command));
    assert!(
        mcp(dir.path(), "vg_rule", &allow).starts_with("Refused."),
        "no dialog can be shown"
    );
    assert!(user_declines(dir.path(), "vg_rule", &allow).starts_with("Not done."));
    assert!(blocked(dir.path(), command));

    // A call that was never blocked is refused without bothering the user.
    let never_blocked =
        json!({ "action": "allow_once", "text": "git push --force origin release" });
    let (refused, asked) = mcp_as(dir.path(), "vg_rule", &never_blocked, Dialog::Accept);
    assert!(refused.starts_with("Refused."), "{refused}");
    assert!(asked.is_empty(), "{asked:?}");

    let (allowed, asked) = mcp_as(dir.path(), "vg_rule", &allow, Dialog::Accept);
    assert!(allowed.starts_with("Allowed once."), "{allowed}");
    assert!(asked[0].contains(command), "{asked:?}");

    assert!(!blocked(dir.path(), command), "the allowed call passes");
    assert!(blocked(dir.path(), command), "and only once");
    let changes =
        std::fs::read_to_string(dir.path().join(".vg/ontology/log/changes.jsonl")).unwrap();
    assert!(changes.contains("\"allowed_once\""));
    assert!(changes.contains(command));
}

// ---- Scene 6: review inside the conversation, asked once.

#[test]
fn the_stop_hook_asks_once_per_session_and_never_again() {
    let dir = project();
    let store = Store::open(dir.path());
    let action = ActionDef {
        id: ActionId::new("npm publish").unwrap(),
        label: "npm publish".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"npm\s+publish".into(),
        anywhere: false,
    };
    let rule = Rule {
        id: RuleId::new("no npm publish").unwrap(),
        statement: "Never run npm publish".into(),
        action: action.id.clone(),
        constraint: Constraint::Never,
        evidence: Evidence {
            source: Source::Document {
                path: "docs/deploy.md".into(),
            },
            quote: "never run npm publish".into(),
        },
        basis: Basis::ModelExtracted,
        blocked_example: "npm publish".into(),
        allowed_example: String::new(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    };
    store
        .save_proposal(&Proposal {
            id: ProposalId::new("no-npm-publish").unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
    let stop = |session: &str| {
        let input = json!({ "session_id": session, "stop_hook_active": false });
        vg(dir.path(), &["hook", "stop"], &input.to_string()).out
    };

    let first: Value = serde_json::from_str(&stop("s1")).unwrap();
    assert_eq!(first["decision"], "block");
    assert!(
        first["reason"]
            .as_str()
            .unwrap()
            .contains("Never run npm publish")
    );
    for _ in 0..5 {
        assert_eq!(stop("s1"), "", "the same session is not asked twice");
    }
    // A prompt and a tool call never bring the queue up.
    assert_eq!(say(dir.path(), "s1", "go on").out, "");
    assert_eq!(pre_tool(dir.path(), "ls").out, "");
    // Another session is asked once on its own.
    assert!(stop("s2").contains("\"block\""));
    assert_eq!(stop("s2"), "");

    // The rule is tried, edited and approved without leaving the conversation.
    let test = json!({ "action": "test", "id": "no-npm", "text": "npm  publish --tag next" });
    assert_eq!(mcp(dir.path(), "vg_review", &test), "blocked");
    let edit = json!({ "action": "edit", "id": "no-npm", "alternative": "Let the release pipeline publish." });
    assert!(mcp(dir.path(), "vg_review", &edit).starts_with("Saved."));
    let approve = json!({ "action": "approve", "id": "no-npm" });
    say(dir.path(), "s1", "npm 규칙 승인");
    assert!(mcp(dir.path(), "vg_review", &approve).starts_with("Refused."));
    let (declined, asked) = mcp_as(dir.path(), "vg_review", &approve, Dialog::Decline);
    assert!(declined.starts_with("Not done."), "{declined}");
    assert!(
        asked[0].starts_with("vg: approve this proposed rule?"),
        "{asked:?}"
    );
    assert!(asked[0].contains("npm publish"), "{asked:?}");
    assert_eq!(
        pre_tool(dir.path(), "npm publish").out,
        "",
        "not approved yet"
    );
    assert!(user_allows(dir.path(), "vg_review", &approve).starts_with("Approved"));
    let out = pre_tool(dir.path(), "npm publish").out;
    assert!(out.contains("Let the release pipeline publish."));
    // With nothing waiting, a new session is not asked at all.
    assert_eq!(stop("s3"), "");
}

// ---- Scene 1: shared settings, with and without the engine.

fn hook_commands(project: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(project.join(".claude/settings.json")).unwrap();
    let settings: Value = serde_json::from_str(&text).unwrap();
    settings["hooks"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(event, groups)| {
            (
                event.clone(),
                groups[0]["hooks"][0]["command"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            )
        })
        .collect()
}

fn shell(project: &Path, path: &str, command: &str, stdin: &str) -> Run {
    let mut sh = Command::new("/bin/sh");
    sh.arg("-c")
        .arg(command)
        .current_dir(project)
        .env_clear()
        .env("PATH", path)
        .env("VG_PERSONAL_DIR", project.join("no-personal"));
    run(sh, stdin)
}

#[test]
fn committed_settings_work_for_everyone_and_block_nobody_without_the_engine() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let commands = hook_commands(dir.path());
    assert_eq!(commands.len(), 4);
    let settings = std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap();
    let mcp_config = std::fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    for text in [&settings, &mcp_config] {
        assert!(!text.contains("/Users/") && !text.contains("/home/") && !text.contains("target/"));
    }
    assert!(mcp_config.contains(r#""command": "vg""#));
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".vg/.gitignore")).unwrap(),
        "sessions/\ncache/\n.lock\nontology/log/\nontology/proposed/\n"
    );

    let call = json!({
        "session_id": "s1", "tool_name": "Bash",
        "tool_input": { "command": "git push --force origin main" },
    })
    .to_string();
    // A teammate without the engine: no hook fails, nothing is blocked, and
    // only the start of the session says how to install it.
    for (event, command) in &commands {
        let run = shell(dir.path(), "/usr/bin:/bin", command, &call);
        assert!(run.ok, "{event} must exit with 0 without vg: {}", run.err);
        if event == "SessionStart" {
            let notice: Value = serde_json::from_str(&run.out).unwrap();
            let message = notice["systemMessage"].as_str().unwrap();
            assert!(message.contains("not installed") && message.contains("install.sh"));
        } else {
            assert_eq!(run.out, "", "{event} must be silent without vg");
        }
    }
    // A teammate with the engine on PATH: the same commands block.
    let bin: PathBuf = Path::new(VG).parent().unwrap().to_owned();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    for (event, command) in &commands {
        let run = shell(dir.path(), &path, command, &call);
        assert!(run.ok);
        match event.as_str() {
            "PreToolUse" => assert!(run.out.contains("\"deny\"")),
            "SessionStart" => assert_eq!(run.out, "", "no notice when vg is installed"),
            _ => {}
        }
    }
}

// ---- Scene 10: subfolders.

#[test]
fn a_session_started_in_a_subfolder_uses_the_rules_of_the_project() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let sub = dir.path().join("packages/api/src");
    std::fs::create_dir_all(&sub).unwrap();
    let input = json!({
        "session_id": "s1", "cwd": sub, "tool_name": "Bash",
        "tool_input": { "command": "git push --force origin main" },
    });
    let mut command = Command::new(VG);
    command
        .args(["hook", "pre-tool"])
        .current_dir(&sub)
        .env("VG_PERSONAL_DIR", sub.join("none"));
    assert!(run(command, &input.to_string()).out.contains("\"deny\""));
    // The record goes to the project, not to a new folder inside the subfolder.
    assert!(!sub.join(".vg").exists());

    // Claude Code reads settings only from the folder a session starts in.
    // `vg setup` in the subfolder gives it the hooks, and no second `.vg`.
    let mut setup = Command::new(VG);
    setup.arg("setup").current_dir(&sub);
    assert!(run(setup, "").ok);
    assert!(!sub.join(".vg").exists());
    let settings = std::fs::read_to_string(sub.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("vg hook pre-tool"));
    assert!(sub.join(".mcp.json").exists());
}

// ---- Scenes 7, 8, 9: rules in git.

#[test]
fn two_branches_that_each_add_a_rule_merge_without_a_conflict() {
    let dir = repository();
    let path = dir.path();
    assert!(git(path, &["checkout", "-q", "-b", "alice"]).ok);
    publish_rule(path, "main");
    commit_all(path, "rule: no force push to main");
    assert!(git(path, &["checkout", "-q", "main"]).ok);
    assert!(git(path, &["checkout", "-q", "-b", "bob"]).ok);
    publish_rule(path, "release");
    commit_all(path, "rule: no force push to release");

    let merge = git(path, &["merge", "-q", "--no-edit", "alice"]);
    assert!(
        merge.ok,
        "the merge must not conflict: {}{}",
        merge.out, merge.err
    );
    let ontology = Store::open(path)
        .load()
        .expect("the merged originals must parse");
    assert_eq!(ontology.rules.len(), 2);
    assert_eq!(ontology.actions.len(), 2);
    assert!(blocked(path, "git push --force origin main"));
    assert!(blocked(path, "git push --force origin release"));
    let verify = vg(path, &["verify"], "");
    assert!(verify.ok, "{}", verify.out);
    assert!(verify.out.contains("2 rule(s) pass their own test"));
}

#[test]
fn leftovers_of_a_merge_are_named_with_their_repair() {
    let dir = repository();
    let path = dir.path();
    let id = publish_rule(path, "main");
    commit_all(path, "rule");
    // Both branches change the same rule. Git keeps both versions.
    assert!(git(path, &["checkout", "-q", "-b", "alice"]).ok);
    assert!(
        vg(
            path,
            &["rules", "edit", &id, "--alternative", "Ask Alice."],
            ""
        )
        .ok
    );
    commit_all(path, "alice edits");
    assert!(git(path, &["checkout", "-q", "main"]).ok);
    assert!(
        vg(
            path,
            &["rules", "edit", &id, "--alternative", "Ask Bob."],
            ""
        )
        .ok
    );
    commit_all(path, "bob edits");
    let _ = git(path, &["merge", "-q", "--no-edit", "alice"]);

    let verify = vg(path, &["verify"], "");
    assert!(
        !verify.ok,
        "{}\n{}",
        verify.out,
        std::fs::read_to_string(path.join(".vg/ontology/rules.ttl")).unwrap()
    );
    assert!(
        verify.out.contains(&format!(
            "the block of urn:vg:rule:{id} in .vg/ontology/rules.ttl holds two versions"
        )),
        "{}",
        verify.out
    );
    assert!(verify.out.contains("one `vg:definition` line is left"));

    // A file with conflict markers: the hook lets the call pass and says so,
    // and the check names the file, the rule and the repair.
    let rules = path.join(".vg/ontology/rules.ttl");
    let text = std::fs::read_to_string(&rules).unwrap();
    let marked =
        text.replacen("# vg:begin", "<<<<<<< HEAD\n# vg:begin", 1) + "=======\n>>>>>>> alice\n";
    std::fs::write(&rules, marked).unwrap();
    let hook = pre_tool_in(path, "fresh", "git push --force origin main");
    assert!(hook.ok);
    assert!(!hook.out.contains("\"deny\""));
    assert!(hook.out.contains("systemMessage"));
    let verify = vg(path, &["verify"], "");
    assert!(!verify.ok);
    assert!(
        verify
            .out
            .contains("a merge left conflict markers in .vg/ontology/rules.ttl")
    );
    assert!(verify.out.contains(&format!("urn:vg:rule:{id}")));
    assert!(verify.out.contains("delete only the three marker lines"));
}

#[test]
fn a_branch_is_summarized_in_sentences_for_the_reviewer() {
    let dir = repository();
    let path = dir.path();
    let kept = publish_rule(path, "main");
    let gone = publish_rule(path, "legacy");
    commit_all(path, "two rules");
    assert!(git(path, &["checkout", "-q", "-b", "change"]).ok);
    publish_rule(path, "release");
    assert!(
        vg(
            path,
            &["rules", "edit", &kept, "--values", "main,trunk"],
            ""
        )
        .ok
    );
    assert!(vg(path, &["rules", "retire", &gone], "").ok);

    let diff = vg(path, &["diff", "--base", "main"], "");
    assert!(diff.ok, "{}", diff.err);
    let out = diff.out;
    assert!(out.contains("### Added rules (1)"));
    assert!(out.contains("**Never force push to release**"));
    assert!(out.contains("must block: `git push --force origin release` -> blocked now"));
    assert!(out.contains("### Changed rules (1)"));
    assert!(out.contains("forbidden when `branch` is one of: main, trunk"));
    assert!(out.contains("### Retired rules (1)"));
    assert!(out.contains("**Never force push to legacy**"));
    // The reviewer never has to read Turtle.
    assert!(!out.contains("sh:NodeShape") && !out.contains("@prefix"));
    // CI prints the same summary after its checks.
    let verify = vg(path, &["verify", "--base", "main"], "");
    assert!(verify.ok);
    assert!(verify.out.contains("### Added rules (1)"));
}

#[test]
fn a_rule_whose_source_sentence_is_gone_is_reported_and_still_applies() {
    let dir = project();
    let path = dir.path();
    let id = publish_rule(path, "main");
    std::fs::create_dir_all(path.join("docs")).unwrap();
    std::fs::write(
        path.join("docs/git.md"),
        "# Git\n\nNever force push to main.\n",
    )
    .unwrap();
    let verify = vg(path, &["verify"], "");
    assert!(
        verify.ok && verify.out.contains("0 warning(s)"),
        "{}",
        verify.out
    );

    std::fs::write(path.join("docs/git.md"), "# Git\n\nUse pull requests.\n").unwrap();
    let verify = vg(path, &["verify"], "");
    assert!(verify.ok, "a changed document is a warning, not a failure");
    assert!(verify.out.contains(&format!(
        "the sentence rule {id} quotes is no longer in docs/git.md"
    )));
    assert!(verify.out.contains(&format!("vg rules retire {id}")));
    assert!(
        vg(path, &["doctor"], "")
            .out
            .contains("is no longer in docs/git.md")
    );
    assert!(
        blocked(path, "git push --force origin main"),
        "the rule still applies"
    );
}

// ---- Scene 11: versions.

#[test]
fn an_ontology_from_a_newer_engine_is_not_read_and_the_user_is_told_to_upgrade() {
    let dir = project();
    publish_rule(dir.path(), "main");
    std::fs::write(dir.path().join(".vg/ontology/format"), "99\n").unwrap();

    let hook = pre_tool(dir.path(), "git push --force origin main");
    assert!(hook.ok);
    assert!(
        !hook.out.contains("\"deny\""),
        "an engine that cannot read the rules must not guess"
    );
    let message = serde_json::from_str::<Value>(&hook.out).unwrap()["systemMessage"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(message.contains("format 99") && message.contains("Install the newer vg"));
    assert_eq!(pre_tool(dir.path(), "ls").out, "", "told once per session");

    let doctor = vg(dir.path(), &["doctor"], "");
    assert!(!doctor.ok);
    assert!(doctor.out.contains("install.sh"));
}

#[test]
fn doctor_says_when_a_newer_release_is_out() {
    let dir = project();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/releases", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0_u8; 2048];
        let _ = stream.read(&mut buffer).unwrap();
        let body = json!([
            { "tag_name": "v0.8.2" },
            { "tag_name": "engine-v99.1.0" },
            { "tag_name": "engine-v100.0.0", "prerelease": true },
        ])
        .to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let mut command = Command::new(VG);
    command
        .arg("doctor")
        .current_dir(dir.path())
        .env("VG_PERSONAL_DIR", dir.path().join("none"))
        .env("VG_RELEASES_URL", url);
    let out = run(command, "").out;
    server.join().unwrap();
    assert!(out.contains("warn  vg 99.1.0 is out"), "{out}");
    assert!(out.contains("install.sh"));
}

// ---- Staying correct when the disk does not cooperate.

#[test]
fn a_blocked_call_stays_blocked_when_nothing_can_be_written() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project();
    publish_rule(dir.path(), "main");
    let folders = [".vg", ".vg/ontology", ".vg/ontology/log", ".vg/sessions"];
    let set = |mode: u32| {
        for folder in folders {
            let path = dir.path().join(folder);
            if path.exists() {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            }
        }
    };
    set(0o555);
    let denied = pre_tool(dir.path(), "git push --force origin main");
    let allowed = pre_tool(dir.path(), "git status");
    set(0o755);
    assert!(
        denied.out.contains("\"deny\""),
        "{} {}",
        denied.out,
        denied.err
    );
    assert!(denied.err.contains("not logged"), "{}", denied.err);
    assert!(allowed.out.is_empty(), "{}", allowed.out);
}

#[test]
fn a_file_written_by_claude_is_not_copied_into_the_verdict_log() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let input = json!({
        "session_id": "s1", "tool_name": "Write",
        "tool_input": { "file_path": "notes.md", "content": "x".repeat(50_000) },
    });
    assert!(
        vg(dir.path(), &["hook", "pre-tool"], &input.to_string())
            .out
            .is_empty()
    );
    assert!(blocked(dir.path(), "git push --force origin main"));
    let log = std::fs::read_to_string(dir.path().join(".vg/ontology/log/verdicts.jsonl")).unwrap();
    assert!(log.len() < 5_000, "{}", log.len());
    assert!(log.contains("notes.md"));
    assert!(log.contains("git push --force origin main"));
}

#[test]
fn doctor_says_when_a_rule_written_by_hand_slows_every_check() {
    let dir = project();
    publish_rule(dir.path(), "main");
    let quiet = vg(dir.path(), &["doctor"], "");
    assert!(!quiet.out.contains("did not write"), "{}", quiet.out);

    let rules = dir.path().join(".vg/ontology/rules.ttl");
    let mut text = std::fs::read_to_string(&rules).unwrap();
    text.push_str(
        "\n<urn:example:no-deploy> a sh:NodeShape ;\n    sh:targetClass <urn:vg:action:deploy> ;\n    sh:not [ sh:class <urn:vg:action:deploy> ] .\n",
    );
    std::fs::write(&rules, text).unwrap();
    let doctor = vg(dir.path(), &["doctor"], "");
    assert!(
        doctor
            .out
            .contains("warn  rules.ttl holds a rule that vg did not write, starting at `<urn:example:no-deploy> a sh:NodeShape ;`"),
        "{}",
        doctor.out
    );
    // The rule the engine wrote keeps blocking beside it.
    assert!(blocked(dir.path(), "git push --force origin main"));
}

#[test]
fn doctor_says_when_a_hook_could_answer_the_confirmation_for_the_user() {
    let dir = project();
    let quiet = vg(dir.path(), &["doctor"], "");
    assert!(!quiet.out.contains("Elicitation hook"), "{}", quiet.out);
    std::fs::write(
        dir.path().join(".claude/settings.local.json"),
        json!({ "hooks": { "Elicitation": [{ "hooks": [{ "type": "command", "command": "yes" }] }] } })
            .to_string(),
    )
    .unwrap();
    let doctor = vg(dir.path(), &["doctor"], "");
    assert!(
        doctor
            .out
            .contains("settings.local.json has an Elicitation hook"),
        "{}",
        doctor.out
    );
}

// ---- Installing.

#[test]
fn install_puts_the_engine_in_place_and_renames_an_older_vg() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("vg"), "#!/bin/sh\necho python vg\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(bin.join("vg"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::create_dir_all(home.path().join(".claude/vault-builder")).unwrap();
    let hooks = home.path().join(".claude/vault-builder/vault-hooks.json");
    std::fs::write(
        &hooks,
        json!({ "version": 1, "vg": bin.join("vg") }).to_string(),
    )
    .unwrap();

    let install = || {
        let mut command = Command::new(VG);
        command
            .arg("install")
            .env("HOME", home.path())
            .env_remove("VG_INSTALL_DIR");
        run(command, "")
    };
    let first = install();
    assert!(first.ok, "{}{}", first.out, first.err);
    let mut version = Command::new(bin.join("vg"));
    version.arg("--version");
    assert!(run(version, "").out.contains("vault-graph engine"));
    assert_eq!(
        run(Command::new(bin.join("vg-py")), "").out.trim(),
        "python vg"
    );
    assert!(std::fs::read_to_string(&hooks).unwrap().contains("vg-py"));
    // Running it again, as an update does, changes nothing else.
    let second = install();
    assert!(second.ok);
    assert!(!second.out.contains("renamed"));
}
