#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use vg_model::{
    ActionDefinition, ActionId, Basis, Constraint, Evidence, Kind, KindId, Proposal, ProposalId,
    ProposalItem, Rule, RuleId, Source,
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

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> Run {
    let mut command = Command::new(VG);
    command
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("PATH", put_fake_claude_first_on_path());
    run(command, stdin)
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

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(run_vg(dir.path(), &["setup"], "").ok);
    dir
}

fn publish_rule(project: &Path, branch: &str) -> String {
    let action = ActionDefinition {
        id: ActionId::make(&format!("force push {branch}")).unwrap(),
        label: format!("force push {branch}"),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = Rule {
        id: RuleId::make(&format!("no force push to {branch}")).unwrap(),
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
        basis: Basis::AgentProposed,
        blocked_example: format!("git push --force origin {branch}"),
        allowed_example: "git push --force origin feature/x".into(),
        also_allowed: Vec::new(),
        alternative: "Open a pull request instead.".into(),
    };
    let id = rule.id.to_string();
    Store::open(project)
        .save_proposal(&Proposal {
            id: ProposalId::make(&id).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
    assert!(run_vg(project, &["review", "approve", &id], "").ok);
    id
}

fn run_pre_tool_in(project: &Path, session: &str, command: &str) -> Run {
    let input = json!({
        "session_id": session, "tool_name": "Bash", "tool_input": { "command": command },
    });
    run_vg(project, &["hook", "pre-tool"], &input.to_string())
}

fn run_pre_tool(project: &Path, command: &str) -> Run {
    run_pre_tool_in(project, "s1", command)
}

fn is_blocked(project: &Path, command: &str) -> bool {
    run_pre_tool(project, command).out.contains("\"deny\"")
}

fn say(project: &Path, session: &str, prompt: &str) -> Run {
    let input = json!({ "session_id": session, "prompt": prompt });
    run_vg(project, &["hook", "prompt"], &input.to_string())
}

#[derive(Clone, Copy)]
enum Dialog {
    None,
    Accept,
    Decline,
}

fn call_mcp_as(
    project: &Path,
    tool: &str,
    arguments: &Value,
    dialog: Dialog,
) -> (String, Vec<String>) {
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

fn call_mcp(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = call_mcp_as(project, tool, arguments, Dialog::None);
    assert!(asked.is_empty(), "{asked:?}");
    text
}

fn call_as_allowing_user(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = call_mcp_as(project, tool, arguments, Dialog::Accept);
    assert_eq!(asked.len(), 1, "{text}");
    text
}

fn call_as_declining_user(project: &Path, tool: &str, arguments: &Value) -> String {
    let (text, asked) = call_mcp_as(project, tool, arguments, Dialog::Decline);
    assert_eq!(asked.len(), 1, "{text}");
    text
}

fn read_hook_answer(project: &Path, tool: &str, arguments: &Value) -> String {
    let input = json!({
        "session_id": "s1", "tool_name": format!("mcp__vg__{tool}"), "tool_input": arguments,
    });
    run_vg(project, &["hook", "pre-tool"], &input.to_string()).out
}

fn run_git(dir: &Path, args: &[&str]) -> Run {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args);
    run(command, "")
}

fn commit_all(dir: &Path, message: &str) {
    assert!(run_git(dir, &["add", "-A"]).ok);
    let done = run_git(dir, &["commit", "-q", "-m", message]);
    assert!(done.ok, "{}", done.err);
}

fn share_the_ontology(dir: &Path) {
    assert!(run_git(dir, &["add", "-f", ".vg/ontology"]).ok);
    let done = run_git(dir, &["commit", "-q", "-m", "share the ontology"]);
    assert!(done.ok, "{}", done.err);
    assert!(run_vg(dir, &["init"], "").ok);
}

fn make_team_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(run_git(dir.path(), &["init", "-q", "-b", "main"]).ok);
    assert!(run_vg(dir.path(), &["init"], "").ok);
    share_the_ontology(dir.path());
    assert!(run_vg(dir.path(), &["setup"], "").ok);
    dir
}

fn make_repository() -> tempfile::TempDir {
    let dir = make_project();
    assert!(run_git(dir.path(), &["init", "-q", "-b", "main"]).ok);
    share_the_ontology(dir.path());
    commit_all(dir.path(), "set up vg");
    dir
}

#[test]
fn work_that_touches_no_rule_produces_no_output() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    Store::open(dir.path())
        .save_proposal(&Proposal {
            id: ProposalId::make("waiting").unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Fact {
                fact: vg_model::Fact {
                    id: vg_model::FactId::make("waiting").unwrap(),
                    statement: "Something waits".into(),
                    evidence: Evidence {
                        source: Source::Document {
                            path: "a.md".into(),
                        },
                        quote: "q".into(),
                    },
                    triple: None,
                    valid_from: None,
                    supersedes: None,
                    confirmed: false,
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
        let run = run_pre_tool(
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
    let dir = make_project();
    Store::open(dir.path())
        .publish_entity(&vg_model::Published::wrap_original(vg_model::Entity {
            id: vg_model::EntityId::make("force push").unwrap(),
            label: "force push".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: Evidence {
                source: Source::Document {
                    path: "docs/git.md".into(),
                },
                quote: "force push".into(),
            },
            merged_into: None,
        }))
        .unwrap();
    for i in 0..9 {
        publish_rule(dir.path(), &format!("branch{i}"));
    }
    let out = say(dir.path(), "s1", "can I force push here?").out;
    assert!(out.starts_with("[vg] What the project knows that relates to this prompt:"));
    assert_eq!(out.matches("- rule:").count(), 5, "at most five rules");
    assert!(out.contains("and 4 more"));
    assert!(out.contains("Instead: Open a pull request instead."));
    assert!(out.chars().count() <= 1200);
}

#[test]
fn a_block_names_the_rule_its_source_and_the_alternative() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let out = run_pre_tool(dir.path(), "git push --force origin main").out;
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

#[test]
fn a_command_that_only_mentions_the_forbidden_text_is_not_blocked() {
    let dir = make_project();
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
        assert!(
            !is_blocked(dir.path(), command),
            "must not block: {command}"
        );
    }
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
        assert!(is_blocked(dir.path(), command), "must block: {command}");
    }
}

#[test]
fn a_wrong_block_is_fixed_from_the_conversation_only_when_the_user_says_so() {
    let dir = make_project();
    let id = publish_rule(dir.path(), "main");
    let wrong = "git push --force fork main";
    assert!(is_blocked(dir.path(), wrong));
    let fix = json!({
        "action": "fix", "id": id, "text": wrong,
        "pattern": r"git\s+push\s+(?:--force|-f)\s+origin\s+(?P<branch>\S+)",
    });

    say(dir.path(), "s1", "이 규칙이 잘못 막았어. 고쳐 줘.");
    let refused = call_mcp(dir.path(), "vg_rule", &fix);
    assert!(refused.starts_with("Refused."), "{refused}");
    assert!(refused.contains("vg rules edit"), "{refused}");
    assert!(is_blocked(dir.path(), wrong));
    let (declined, asked) = call_mcp_as(dir.path(), "vg_rule", &fix, Dialog::Decline);
    assert!(asked[0].starts_with("vg: change rule"), "{asked:?}");
    assert!(
        asked[0].contains(wrong) && asked[0].contains("origin"),
        "{asked:?}"
    );
    assert!(declined.starts_with("Not done."), "{declined}");
    assert!(is_blocked(dir.path(), wrong));
    assert!(call_as_declining_user(dir.path(), "vg_rule", &fix).starts_with("Not done."));
    let (_, asked) = call_mcp_as(
        dir.path(),
        "vg_rule",
        &json!({ "action": "list" }),
        Dialog::Accept,
    );
    assert!(asked.is_empty());
    assert_eq!(read_hook_answer(dir.path(), "vg_rule", &fix), "");

    let useless =
        json!({ "action": "fix", "id": id, "text": wrong, "values": ["main", "release"] });
    let (unchanged, asked) = call_mcp_as(dir.path(), "vg_rule", &useless, Dialog::Accept);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(unchanged.contains("must stay allowed"), "{unchanged}");
    assert!(is_blocked(dir.path(), wrong));
    let broken = json!({ "action": "fix", "id": id, "text": wrong, "pattern": r"git\s+pull\s+(?P<branch>\S+)" });
    let (unchanged, asked) = call_mcp_as(dir.path(), "vg_rule", &broken, Dialog::Accept);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(
        unchanged.contains("does not block its own example"),
        "{unchanged}"
    );

    let answer = call_as_allowing_user(dir.path(), "vg_rule", &fix);
    assert!(answer.starts_with("Fixed."), "{answer}");
    assert!(!is_blocked(dir.path(), wrong));
    assert!(is_blocked(dir.path(), "git push --force origin main"));
    assert!(
        run_vg(dir.path(), &["rules"], "")
            .out
            .contains("must allow: `git push --force fork main` -> allowed now")
    );
}

#[test]
fn a_wrong_block_is_fixed_by_a_short_exception_the_user_can_read() {
    let dir = make_project();
    let id = publish_rule(dir.path(), "main");
    let wrong = "git push --force origin main --dry-run";
    assert!(is_blocked(dir.path(), wrong));

    let long = format!(
        r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+){}",
        "(?:x)?".repeat(40)
    );
    let too_long = json!({ "action": "fix", "id": id, "text": wrong, "pattern": long });
    let (refused, asked) = call_mcp_as(dir.path(), "vg_rule", &too_long, Dialog::Accept);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(
        refused.contains("too long for the user to check"),
        "{refused}"
    );

    let too_wide = json!({
        "action": "fix", "id": id, "text": wrong, "exception": r"git\s+push",
    });
    let (refused, asked) = call_mcp_as(dir.path(), "vg_rule", &too_wide, Dialog::Accept);
    assert!(asked.is_empty(), "{asked:?}");
    assert!(
        refused.contains("does not block its own example"),
        "{refused}"
    );
    assert!(is_blocked(dir.path(), wrong));

    let exception = r"git\s+push\s+--force\s+origin\s+main\s+--dry-run";
    let fix = json!({ "action": "fix", "id": id, "text": wrong, "exception": exception });
    let (answer, asked) = call_mcp_as(dir.path(), "vg_rule", &fix, Dialog::Accept);
    assert_eq!(
        asked,
        vec![format!(
            "vg: change rule `{id}`?\nIt will allow: `{wrong}`\nIt keeps blocking: `git push --force origin main`\nNew exception: {exception}"
        )]
    );
    assert!(answer.starts_with("Fixed."), "{answer}");
    assert!(!is_blocked(dir.path(), wrong));
    assert!(is_blocked(dir.path(), "git push --force origin main"));
    assert!(is_blocked(
        dir.path(),
        "git push --force origin main --dry-run && git push --force origin main"
    ));
    let list = run_vg(dir.path(), &["rules"], "").out;
    assert!(list.contains(&format!("except: /{exception}/")), "{list}");

    assert!(
        run_vg(
            dir.path(),
            &["rules", "edit", &id, "--remove-exception", "git"],
            ""
        )
        .err
        .contains("the rule has no exception `git`")
    );
    assert!(
        run_vg(
            dir.path(),
            &["rules", "edit", &id, "--remove-exception", exception],
            ""
        )
        .ok
    );
    assert!(is_blocked(dir.path(), wrong));
    let list = run_vg(dir.path(), &["rules"], "").out;
    assert!(!list.contains("except:"), "{list}");
    assert!(!list.contains("--dry-run"), "{list}");
}

#[test]
fn one_blocked_call_passes_once_only_when_the_user_allows_it() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let command = "git push --force origin main";
    let allow = json!({ "action": "allow_once", "text": command });

    say(dir.path(), "s1", "이번 한 번만 허용할게. 실행해.");
    assert!(is_blocked(dir.path(), command));
    assert!(
        call_mcp(dir.path(), "vg_rule", &allow).starts_with("Refused."),
        "no dialog can be shown"
    );
    assert!(call_as_declining_user(dir.path(), "vg_rule", &allow).starts_with("Not done."));
    assert!(is_blocked(dir.path(), command));

    let never_blocked =
        json!({ "action": "allow_once", "text": "git push --force origin release" });
    let (refused, asked) = call_mcp_as(dir.path(), "vg_rule", &never_blocked, Dialog::Accept);
    assert!(refused.starts_with("Not needed."), "{refused}");
    assert!(asked.is_empty(), "{asked:?}");

    let (allowed, asked) = call_mcp_as(dir.path(), "vg_rule", &allow, Dialog::Accept);
    assert!(allowed.starts_with("Allowed once."), "{allowed}");
    assert_eq!(
        asked,
        vec![format!(
            "vg: let this blocked call run one time? The rule stays as it is.\nCall: `{command}`\nRule: Never force push to main"
        )]
    );

    assert!(!is_blocked(dir.path(), command), "the allowed call passes");
    assert!(is_blocked(dir.path(), command), "and only once");
    let changes =
        std::fs::read_to_string(dir.path().join(".vg/ontology/log/changes.jsonl")).unwrap();
    assert!(changes.contains("\"allowed_once\""));
    assert!(changes.contains(command));
}

#[test]
fn a_call_can_be_allowed_once_before_it_was_ever_tried() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let command = "cd repo && git push -f origin main";
    let allow = json!({ "action": "allow_once", "text": command });

    let (allowed, asked) = call_mcp_as(dir.path(), "vg_rule", &allow, Dialog::Accept);
    assert!(allowed.starts_with("Allowed once."), "{allowed}");
    assert!(
        asked[0].contains("Rule: Never force push to main"),
        "{asked:?}"
    );
    assert!(!is_blocked(dir.path(), command), "the allowed call passes");
    assert!(is_blocked(dir.path(), command), "and only once");
    assert!(is_blocked(dir.path(), "git push -f origin main"));
}

#[test]
fn the_stop_hook_asks_once_per_session_and_never_again() {
    let dir = make_project();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[hooks]\nstop_mode = \"block\"\n",
    )
    .unwrap();
    let store = Store::open(dir.path());
    let action = ActionDefinition {
        id: ActionId::make("npm publish").unwrap(),
        label: "npm publish".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"npm\s+publish".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = Rule {
        id: RuleId::make("no npm publish").unwrap(),
        statement: "Never run npm publish".into(),
        action: action.id.clone(),
        constraint: Constraint::Never,
        evidence: Evidence {
            source: Source::Document {
                path: "docs/deploy.md".into(),
            },
            quote: "never run npm publish".into(),
        },
        basis: Basis::AgentProposed,
        blocked_example: "npm publish".into(),
        allowed_example: String::new(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    };
    store
        .save_proposal(&Proposal {
            id: ProposalId::make("no-npm-publish").unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Rule { action, rule },
        })
        .unwrap();
    let stop = |session: &str| {
        let input = json!({ "session_id": session, "stop_hook_active": false });
        run_vg(dir.path(), &["hook", "stop"], &input.to_string()).out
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
    assert_eq!(say(dir.path(), "s1", "go on").out, "");
    assert_eq!(run_pre_tool(dir.path(), "ls").out, "");
    assert!(stop("s2").contains("\"block\""));
    assert_eq!(stop("s2"), "");

    let test = json!({ "action": "test", "id": "no-npm", "text": "npm  publish --tag next" });
    assert_eq!(call_mcp(dir.path(), "vg_review", &test), "blocked");
    let edit = json!({ "action": "edit", "id": "no-npm", "alternative": "Let the release pipeline publish." });
    assert!(call_mcp(dir.path(), "vg_review", &edit).starts_with("Saved."));
    let approve = json!({ "action": "approve", "id": "no-npm" });
    say(dir.path(), "s1", "npm 규칙 승인");
    assert!(call_mcp(dir.path(), "vg_review", &approve).starts_with("Refused."));
    let (declined, asked) = call_mcp_as(dir.path(), "vg_review", &approve, Dialog::Decline);
    assert!(declined.starts_with("Not done."), "{declined}");
    assert!(
        asked[0].starts_with("vg: approve this proposed rule?"),
        "{asked:?}"
    );
    assert!(asked[0].contains("npm publish"), "{asked:?}");
    assert_eq!(
        run_pre_tool(dir.path(), "npm publish").out,
        "",
        "not approved yet"
    );
    assert!(call_as_allowing_user(dir.path(), "vg_review", &approve).starts_with("Approved"));
    let out = run_pre_tool(dir.path(), "npm publish").out;
    assert!(out.contains("Let the release pipeline publish."));
    assert_eq!(stop("s3"), "");
}

#[test]
fn a_rule_keeps_blocking_while_a_list_of_kinds_waits_without_an_answer() {
    let dir = make_project();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[hooks]\nstop_mode = \"block\"\n",
    )
    .unwrap();
    publish_rule(dir.path(), "main");
    Store::open(dir.path())
        .save_proposal(&Proposal {
            id: ProposalId::make("kind service").unwrap(),
            created_at: 2,
            announced: false,
            item: ProposalItem::Kind {
                proposed: Kind {
                    id: KindId::make("service").unwrap(),
                    label: "service".into(),
                    description: "Something that runs.".into(),
                    parent: None,
                },
                members: vec![],
                examples: vec!["billing-api".into()],
            },
        })
        .unwrap();
    let input = json!({ "session_id": "s1", "stop_hook_active": false });
    let asked = run_vg(dir.path(), &["hook", "stop"], &input.to_string()).out;
    assert!(asked.contains("kind service"), "{asked}");
    assert!(is_blocked(dir.path(), "git push --force origin main"));
    assert!(!is_blocked(dir.path(), "git push origin main"));
    assert!(run_vg(dir.path(), &["verify"], "").ok);
    assert!(is_blocked(dir.path(), "git push --force origin main"));
}

fn list_hook_commands(project: &Path) -> Vec<(String, String)> {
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

fn run_shell(project: &Path, path: &str, command: &str, stdin: &str) -> Run {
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
    let dir = make_team_project();
    publish_rule(dir.path(), "main");
    let commands = list_hook_commands(dir.path());
    assert_eq!(commands.len(), 4);
    let settings = std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap();
    let mcp_config = std::fs::read_to_string(dir.path().join(".mcp.json")).unwrap();
    for text in [&settings, &mcp_config] {
        assert!(!text.contains("/Users/") && !text.contains("/home/") && !text.contains("target/"));
    }
    assert!(mcp_config.contains(r#""command": "vg""#));
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".vg/.gitignore")).unwrap(),
        "sessions/\ncache/\n.lock\nlocal.toml\nontology/log/\nontology/proposed/\nontology/held/\nontology/trace/\n"
    );

    let call = json!({
        "session_id": "s1", "tool_name": "Bash",
        "tool_input": { "command": "git push --force origin main" },
    })
    .to_string();
    for (event, command) in &commands {
        let run = run_shell(dir.path(), "/usr/bin:/bin", command, &call);
        assert!(run.ok, "{event} must exit with 0 without vg: {}", run.err);
        if event == "SessionStart" {
            let notice: Value = serde_json::from_str(&run.out).unwrap();
            let message = notice["systemMessage"].as_str().unwrap();
            assert!(message.contains("not installed") && message.contains("install.sh"));
        } else {
            assert_eq!(run.out, "", "{event} must be silent without vg");
        }
    }
    let bin: PathBuf = Path::new(VG).parent().unwrap().to_owned();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    for (event, command) in &commands {
        let run = run_shell(dir.path(), &path, command, &call);
        assert!(run.ok);
        match event.as_str() {
            "PreToolUse" => assert!(run.out.contains("\"deny\"")),
            "SessionStart" => assert_eq!(run.out, "", "no notice when vg is installed"),
            _ => {}
        }
    }
}

#[test]
fn a_session_started_in_a_subfolder_uses_the_rules_of_the_project() {
    let dir = make_team_project();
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
    assert!(!sub.join(".vg").exists());

    let mut setup = Command::new(VG);
    setup
        .arg("setup")
        .current_dir(&sub)
        .env("PATH", put_fake_claude_first_on_path());
    assert!(run(setup, "").ok);
    assert!(!sub.join(".vg").exists());
    let settings = std::fs::read_to_string(sub.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("vg hook pre-tool"));
    assert!(sub.join(".mcp.json").exists());
}

#[test]
fn two_branches_that_each_add_a_rule_merge_without_a_conflict() {
    let dir = make_repository();
    let path = dir.path();
    assert!(run_git(path, &["checkout", "-q", "-b", "alice"]).ok);
    publish_rule(path, "main");
    commit_all(path, "rule: no force push to main");
    assert!(run_git(path, &["checkout", "-q", "main"]).ok);
    assert!(run_git(path, &["checkout", "-q", "-b", "bob"]).ok);
    publish_rule(path, "release");
    commit_all(path, "rule: no force push to release");

    let merge = run_git(path, &["merge", "-q", "--no-edit", "alice"]);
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
    assert!(is_blocked(path, "git push --force origin main"));
    assert!(is_blocked(path, "git push --force origin release"));
    let verify = run_vg(path, &["verify"], "");
    assert!(verify.ok, "{}", verify.out);
    assert!(verify.out.contains("2 rule(s) pass their own test"));
}

#[test]
fn leftovers_of_a_merge_are_named_with_their_repair() {
    let dir = make_repository();
    let path = dir.path();
    let id = publish_rule(path, "main");
    commit_all(path, "rule");
    assert!(run_git(path, &["checkout", "-q", "-b", "alice"]).ok);
    assert!(
        run_vg(
            path,
            &["rules", "edit", &id, "--alternative", "Ask Alice."],
            ""
        )
        .ok
    );
    commit_all(path, "alice edits");
    assert!(run_git(path, &["checkout", "-q", "main"]).ok);
    assert!(
        run_vg(
            path,
            &["rules", "edit", &id, "--alternative", "Ask Bob."],
            ""
        )
        .ok
    );
    commit_all(path, "bob edits");
    let _ = run_git(path, &["merge", "-q", "--no-edit", "alice"]);

    let verify = run_vg(path, &["verify"], "");
    assert!(
        !verify.ok,
        "{}\n{}",
        verify.out,
        std::fs::read_to_string(path.join(".vg/ontology/rules.jsonl")).unwrap()
    );
    assert!(
        verify
            .out
            .contains(&format!("{id} is in .vg/ontology/rules.jsonl twice")),
        "{}",
        verify.out
    );
    assert!(verify.out.contains("remove the duplicate line"));

    let rules = path.join(".vg/ontology/rules.jsonl");
    let text = std::fs::read_to_string(&rules).unwrap();
    let marked = format!("<<<<<<< HEAD\n{text}=======\n>>>>>>> alice\n");
    std::fs::write(&rules, marked).unwrap();
    let hook = run_pre_tool_in(path, "fresh", "git push --force origin main");
    assert!(hook.ok);
    assert!(!hook.out.contains("\"deny\""));
    assert!(hook.out.contains("systemMessage"));
    let verify = run_vg(path, &["verify"], "");
    assert!(!verify.ok);
    assert!(
        verify
            .out
            .contains("a merge left conflict markers in .vg/ontology/rules.jsonl")
    );
    assert!(verify.out.contains(&id), "{}", verify.out);
    assert!(verify.out.contains("delete only the three marker lines"));
}

#[test]
fn a_branch_is_summarized_in_sentences_for_the_reviewer() {
    let dir = make_repository();
    let path = dir.path();
    let kept = publish_rule(path, "main");
    let gone = publish_rule(path, "legacy");
    commit_all(path, "two rules");
    assert!(run_git(path, &["checkout", "-q", "-b", "change"]).ok);
    publish_rule(path, "release");
    assert!(
        run_vg(
            path,
            &["rules", "edit", &kept, "--values", "main,trunk"],
            ""
        )
        .ok
    );
    assert!(run_vg(path, &["rules", "retire", &gone], "").ok);

    let diff = run_vg(path, &["diff", "--base", "main"], "");
    assert!(diff.ok, "{}", diff.err);
    let out = diff.out;
    assert!(out.contains("### Added rules (1)"));
    assert!(out.contains("**Never force push to release**"));
    assert!(out.contains("must block: `git push --force origin release` -> blocked now"));
    assert!(out.contains("### Changed rules (1)"));
    assert!(out.contains("forbidden when `branch` is one of: main, trunk"));
    assert!(out.contains("### Retired rules (1)"));
    assert!(out.contains("**Never force push to legacy**"));
    assert!(!out.contains("sh:NodeShape") && !out.contains("@prefix"));
    let verify = run_vg(path, &["verify", "--base", "main"], "");
    assert!(verify.ok);
    assert!(verify.out.contains("### Added rules (1)"));
}

#[test]
fn a_rule_whose_source_sentence_is_gone_is_reported_and_still_applies() {
    let dir = make_project();
    let path = dir.path();
    let id = publish_rule(path, "main");
    std::fs::create_dir_all(path.join("docs")).unwrap();
    std::fs::write(
        path.join("docs/git.md"),
        "# Git\n\nNever force push to main.\n",
    )
    .unwrap();
    let verify = run_vg(path, &["verify"], "");
    assert!(
        verify.ok && verify.out.contains("0 warning(s)"),
        "{}",
        verify.out
    );

    std::fs::write(path.join("docs/git.md"), "# Git\n\nUse pull requests.\n").unwrap();
    let verify = run_vg(path, &["verify"], "");
    assert!(verify.ok, "a changed document is a warning, not a failure");
    assert!(verify.out.contains(&format!(
        "the sentence rule {id} quotes is no longer in docs/git.md"
    )));
    assert!(verify.out.contains(&format!("vg rules retire {id}")));
    assert!(
        run_vg(path, &["doctor"], "")
            .out
            .contains("is no longer in docs/git.md")
    );
    assert!(
        is_blocked(path, "git push --force origin main"),
        "the rule still applies"
    );
}

#[test]
fn an_ontology_with_an_unsupported_format_fails_open_and_tells_the_user() {
    for format in ["1", "99"] {
        let dir = make_project();
        publish_rule(dir.path(), "main");
        std::fs::write(
            dir.path().join(".vg/ontology/format"),
            format!("{format}\n"),
        )
        .unwrap();

        let hook = run_pre_tool(dir.path(), "git push --force origin main");
        assert!(hook.ok);
        assert!(
            !hook.out.contains("\"deny\""),
            "an engine that cannot read format {format} must fail open"
        );
        let message = serde_json::from_str::<Value>(&hook.out).unwrap()["systemMessage"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            message.contains(&format!("schema version {format}")) && message.contains("expected 2"),
            "{message}"
        );
        assert_eq!(
            run_pre_tool(dir.path(), "ls").out,
            "",
            "told once per session"
        );

        let doctor = run_vg(dir.path(), &["doctor"], "");
        assert!(!doctor.ok);
        assert!(doctor.out.contains("expected 2"), "{}", doctor.out);
    }
}

#[test]
fn doctor_says_when_a_newer_release_is_out() {
    let dir = make_project();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/releases", listener.local_addr().unwrap());
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let server_finished = std::sync::Arc::clone(&finished);
    let server = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if server_finished.load(std::sync::atomic::Ordering::Acquire)
                        || std::time::Instant::now() >= deadline
                    {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(error) => panic!("accept failed: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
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
    finished.store(true, std::sync::atomic::Ordering::Release);
    server.join().unwrap();
    assert!(out.contains("warn  vg 99.1.0 is out"), "{out}");
    assert!(out.contains("install.sh"));
}

#[test]
fn a_blocked_call_stays_blocked_when_nothing_can_be_written() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = make_project();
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
    let denied = run_pre_tool(dir.path(), "git push --force origin main");
    let allowed = run_pre_tool(dir.path(), "git status");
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
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let input = json!({
        "session_id": "s1", "tool_name": "Write",
        "tool_input": { "file_path": "notes.md", "content": "x".repeat(50_000) },
    });
    assert!(
        run_vg(dir.path(), &["hook", "pre-tool"], &input.to_string())
            .out
            .is_empty()
    );
    assert!(is_blocked(dir.path(), "git push --force origin main"));
    let log = std::fs::read_to_string(dir.path().join(".vg/ontology/log/verdicts.jsonl")).unwrap();
    assert!(log.len() < 5_000, "{}", log.len());
    assert!(log.contains("notes.md"));
    assert!(log.contains("git push --force origin main"));
}

#[test]
fn doctor_reports_broken_rules_jsonl_and_hooks_fail_open() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let rules = dir.path().join(".vg/ontology/rules.jsonl");
    let mut text = std::fs::read_to_string(&rules).unwrap();
    text.push_str("\n{ broken json\n");
    std::fs::write(&rules, text).unwrap();
    let doctor = run_vg(dir.path(), &["doctor"], "");
    assert!(!doctor.ok);
    assert!(doctor.out.contains("rules.jsonl"), "{}", doctor.out);
    assert!(!is_blocked(dir.path(), "git push --force origin main"));
}

#[test]
fn doctor_says_when_a_hook_could_answer_the_confirmation_for_the_user() {
    let dir = make_project();
    let quiet = run_vg(dir.path(), &["doctor"], "");
    assert!(!quiet.out.contains("Elicitation hook"), "{}", quiet.out);
    std::fs::write(
        dir.path().join(".claude/settings.local.json"),
        json!({ "hooks": { "Elicitation": [{ "hooks": [{ "type": "command", "command": "yes" }] }] } })
            .to_string(),
    )
    .unwrap();
    let doctor = run_vg(dir.path(), &["doctor"], "");
    assert!(
        doctor
            .out
            .contains("settings.local.json has an Elicitation hook"),
        "{}",
        doctor.out
    );
}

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
    let second = install();
    assert!(second.ok);
    assert!(!second.out.contains("renamed"));
}

fn run_cursor_shell(project: &Path, command: &str) -> Value {
    let input = json!({
        "conversation_id": "k1",
        "hook_event_name": "preToolUse",
        "cursor_version": "3.0.0",
        "workspace_roots": [project],
        "tool_name": "Shell",
        "tool_input": { "command": command, "working_directory": project },
    });
    let out = run_vg(
        project,
        &["hook", "pre-tool", "--cursor"],
        &input.to_string(),
    )
    .out;
    serde_json::from_str(&out).unwrap()
}

#[test]
fn a_shell_call_of_cursor_is_denied_by_an_approved_rule_and_allowed_otherwise() {
    let dir = make_project();
    publish_rule(dir.path(), "main");

    let denied = run_cursor_shell(dir.path(), "git push --force origin main");
    assert_eq!(denied["permission"], "deny", "{denied}");
    for field in ["user_message", "agent_message"] {
        let text = denied[field].as_str().unwrap();
        assert!(text.contains("Never force push to main"), "{text}");
        assert!(text.contains("Open a pull request instead."), "{text}");
    }

    let allowed = run_cursor_shell(dir.path(), "git push origin feature/x");
    assert_eq!(allowed, json!({ "permission": "allow" }));
}

#[test]
fn a_claude_hook_that_cursor_imported_stays_silent_so_nothing_runs_twice() {
    let dir = make_project();
    publish_rule(dir.path(), "main");
    let input = json!({
        "conversation_id": "k1",
        "cursor_version": "3.0.0",
        "tool_name": "Shell",
        "tool_input": { "command": "git push --force origin main" },
    });
    let run = run_vg(dir.path(), &["hook", "pre-tool"], &input.to_string());
    assert!(run.ok);
    assert_eq!(run.out, "");
}

#[test]
fn a_cursor_hook_outside_a_vg_project_still_answers_in_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = json!({ "conversation_id": "k1", "tool_name": "Shell", "tool_input": {} });
    let expected = [
        ("pre-tool", json!({ "permission": "allow" })),
        ("prompt", json!({ "continue": true })),
        ("session-start", json!({})),
        ("post-tool", json!({})),
        ("stop", json!({})),
    ];
    for (kind, answer) in expected {
        let out = run_vg(dir.path(), &["hook", kind, "--cursor"], &input.to_string()).out;
        assert_eq!(
            serde_json::from_str::<Value>(&out).unwrap(),
            answer,
            "{kind}"
        );
    }
    let broken = run_vg(dir.path(), &["hook", "pre-tool", "--cursor"], "not json").out;
    assert_eq!(
        serde_json::from_str::<Value>(&broken).unwrap(),
        json!({ "permission": "allow" })
    );
}
