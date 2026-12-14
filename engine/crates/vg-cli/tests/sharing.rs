#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const PERSONAL: [&str; 8] = [
    "sessions/",
    "cache/",
    ".lock",
    "local.toml",
    "ontology/log/",
    "ontology/proposed/",
    "ontology/held/",
    "ontology/trace/",
];

fn run_vg(project: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=vg", "-c", "user.email=vg@example.com"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn read_ignore(project: &Path) -> String {
    std::fs::read_to_string(project.join(".vg/.gitignore")).unwrap()
}

fn assert_solo(project: &Path) {
    let text = read_ignore(project);
    assert_eq!(text.lines().next(), Some("*"), "{text}");
}

fn assert_team(project: &Path) {
    let text = read_ignore(project);
    assert!(!text.lines().any(|line| line.trim() == "*"), "{text}");
    for line in PERSONAL {
        assert!(text.lines().any(|have| have == line), "{line} is missing");
    }
}

fn make_repository_with_ontology(dir: &Path) {
    run_git(dir, &["init", "-q"]);
    run_vg(dir, &["init"]);
    run_git(dir, &["add", "-f", ".vg/ontology/entities.jsonl"]);
    run_git(dir, &["commit", "-q", "-m", "share the ontology"]);
}

#[test]
fn a_folder_that_is_not_a_repository_is_solo() {
    let dir = tempfile::tempdir().unwrap();
    run_vg(dir.path(), &["init"]);
    assert_solo(dir.path());
}

#[test]
fn a_repository_that_does_not_track_the_ontology_is_solo_and_git_sees_nothing() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    run_vg(dir.path(), &["init"]);
    assert_solo(dir.path());
    assert_eq!(run_git(dir.path(), &["status", "--porcelain"]), "");
}

#[test]
fn tracking_the_ontology_turns_the_next_init_into_team_and_drops_the_star() {
    let dir = tempfile::tempdir().unwrap();
    make_repository_with_ontology(dir.path());
    assert_solo(dir.path());
    run_vg(dir.path(), &["init"]);
    assert_team(dir.path());
}

#[test]
fn a_clone_of_a_shared_repository_is_team_from_the_start() {
    let origin = tempfile::tempdir().unwrap();
    make_repository_with_ontology(origin.path());
    let place = tempfile::tempdir().unwrap();
    let clone = place.path().join("clone");
    run_git(
        place.path(),
        &["clone", "-q", origin.path().to_str().unwrap(), "clone"],
    );
    run_vg(&clone, &["init"]);
    assert_team(&clone);
}

struct Machine {
    place: tempfile::TempDir,
    path: OsString,
    global: PathBuf,
}

impl Machine {
    fn make(has_claude: bool, ignores_local_settings: bool) -> Self {
        let place = tempfile::tempdir().unwrap();
        let bin = place.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let others = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .filter(|dir| !dir.join("claude").exists())
            .collect::<Vec<_>>();
        let mut dirs = Vec::new();
        if has_claude {
            let script = bin.join("claude");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\necho \"$(pwd -P) $*\" >> '{}'\n",
                    place.path().join("claude.log").display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            dirs.push(bin);
        }
        dirs.extend(others);
        let path = std::env::join_paths(dirs).unwrap();
        let excludes = place.path().join("ignore");
        let line = if ignores_local_settings {
            "**/.claude/settings.local.json\n"
        } else {
            ""
        };
        std::fs::write(&excludes, line).unwrap();
        let global = place.path().join("gitconfig");
        std::fs::write(
            &global,
            format!("[core]\n\texcludesfile = {}\n", excludes.display()),
        )
        .unwrap();
        Self {
            place,
            path,
            global,
        }
    }

    fn read_claude_calls(&self) -> String {
        std::fs::read_to_string(self.place.path().join("claude.log")).unwrap_or_default()
    }

    fn run_vg(&self, dir: &Path, args: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_vg"))
            .args(args)
            .current_dir(dir)
            .env("PATH", &self.path)
            .env("HOME", self.place.path())
            .env("XDG_CONFIG_HOME", self.place.path().join("config"))
            .env("VG_PERSONAL_DIR", self.place.path().join("no-personal"))
            .env("VG_NO_UPDATE_CHECK", "1")
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        let out = String::from_utf8(output.stdout).unwrap();
        assert!(
            output.status.success(),
            "{out}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        out
    }

    fn read_status(&self, dir: &Path) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["status", "--porcelain", "--untracked-files=all"])
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn has_vg_hooks(path: &Path) -> bool {
    let settings = read_json(path);
    ["SessionStart", "UserPromptSubmit", "PreToolUse", "Stop"]
        .iter()
        .all(|event| settings["hooks"][event].to_string().contains("vg hook"))
}

fn read_exclude(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".git/info/exclude")).unwrap_or_default()
}

fn assert_no_ignore_files(dir: &Path) {
    for place in [
        ".gitignore",
        ".claude/.gitignore",
        ".codex/.gitignore",
        ".cursor/.gitignore",
    ] {
        assert!(!dir.join(place).exists(), "{place} was created");
    }
}

#[test]
fn setup_in_a_solo_repository_leaves_git_status_empty() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    let exclude = read_exclude(dir.path());
    let out = machine.run_vg(dir.path(), &["setup"]);
    assert_eq!(machine.read_status(dir.path()), "", "{out}");
    assert_solo(dir.path());
    assert!(has_vg_hooks(
        &dir.path().join(".claude/settings.local.json")
    ));
    assert!(!dir.path().join(".claude/settings.json").exists());
    assert!(!dir.path().join(".mcp.json").exists());
    let calls = machine.read_claude_calls();
    let root = dir.path().canonicalize().unwrap();
    assert!(
        calls.contains(&format!(
            "{} mcp add --scope local vg -- vg mcp",
            root.display()
        )),
        "{calls}"
    );
    assert_eq!(read_exclude(dir.path()), exclude);
    assert_no_ignore_files(dir.path());
    assert!(out.contains("vg share"), "{out}");
    assert!(!out.contains("commit `.vg/`"), "{out}");
}

#[test]
fn setup_without_claude_ends_well_and_prints_the_commands() {
    let machine = Machine::make(false, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    let out = machine.run_vg(dir.path(), &["setup"]);
    assert!(
        out.contains("claude mcp add --scope local vg -- vg mcp"),
        "{out}"
    );
    assert!(has_vg_hooks(
        &dir.path().join(".claude/settings.local.json")
    ));
}

#[test]
fn setup_outside_a_repository_is_solo() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    machine.run_vg(dir.path(), &["setup"]);
    assert_solo(dir.path());
    assert!(has_vg_hooks(
        &dir.path().join(".claude/settings.local.json")
    ));
    assert!(!dir.path().join(".claude/settings.json").exists());
    assert!(!dir.path().join(".mcp.json").exists());
}

#[test]
fn setup_in_a_clone_of_a_shared_repository_writes_the_team_files() {
    let machine = Machine::make(true, true);
    let origin = tempfile::tempdir().unwrap();
    make_repository_with_ontology(origin.path());
    let place = tempfile::tempdir().unwrap();
    let clone = place.path().join("clone");
    run_git(
        place.path(),
        &["clone", "-q", origin.path().to_str().unwrap(), "clone"],
    );
    let out = machine.run_vg(&clone, &["setup"]);
    assert_team(&clone);
    assert!(has_vg_hooks(&clone.join(".claude/settings.json")));
    assert!(!clone.join(".claude/settings.local.json").exists());
    assert_eq!(
        read_json(&clone.join(".mcp.json"))["mcpServers"]["vg"]["args"][0],
        "mcp"
    );
    assert!(!machine.read_claude_calls().contains("add"));
    assert!(out.contains("commit `.vg/`"), "{out}");
}

fn write_old_entries(dir: &Path) -> (String, String) {
    std::fs::create_dir_all(dir.join(".claude")).unwrap();
    let settings = json!({
        "hooks": { "PreToolUse": [{ "matcher": "*", "hooks": [{ "type": "command", "command": "vg hook pre-tool" }] }] }
    })
    .to_string();
    let mcp = json!({ "mcpServers": { "vg": { "command": "vg", "args": ["mcp"] } } }).to_string();
    std::fs::write(dir.join(".claude/settings.json"), &settings).unwrap();
    std::fs::write(dir.join(".mcp.json"), &mcp).unwrap();
    (settings, mcp)
}

fn assert_old_entries_kept_with_a_warning(dir: &Path, out: &str, before: &(String, String)) {
    assert_eq!(
        std::fs::read_to_string(dir.join(".claude/settings.json")).unwrap(),
        before.0
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(".mcp.json")).unwrap(),
        before.1
    );
    let warnings: Vec<&str> = out.lines().filter(|line| line.contains("twice")).collect();
    assert!(
        warnings.iter().any(|line| line.contains("settings.json")),
        "{out}"
    );
    assert!(
        warnings.iter().any(|line| line.contains(".mcp.json")),
        "{out}"
    );
}

#[test]
fn solo_setup_keeps_old_vg_entries_of_team_files_and_warns() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    let before = write_old_entries(dir.path());
    let out = machine.run_vg(dir.path(), &["setup"]);
    assert_old_entries_kept_with_a_warning(dir.path(), &out, &before);

    let tracked = tempfile::tempdir().unwrap();
    run_git(tracked.path(), &["init", "-q"]);
    let before = write_old_entries(tracked.path());
    run_git(
        tracked.path(),
        &["add", ".claude/settings.json", ".mcp.json"],
    );
    run_git(tracked.path(), &["commit", "-q", "-m", "old vg"]);
    let out = machine.run_vg(tracked.path(), &["setup"]);
    assert_old_entries_kept_with_a_warning(tracked.path(), &out, &before);
    assert_eq!(machine.read_status(tracked.path()), "");
}

#[test]
fn solo_setup_in_a_subfolder_registers_only_for_that_folder() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    machine.run_vg(dir.path(), &["init"]);
    let sub = dir.path().join("packages/api");
    std::fs::create_dir_all(&sub).unwrap();
    machine.run_vg(&sub, &["setup"]);
    assert!(has_vg_hooks(&sub.join(".claude/settings.local.json")));
    assert!(!sub.join(".claude/settings.json").exists());
    assert!(!sub.join(".mcp.json").exists());
    assert!(!dir.path().join(".claude/settings.json").exists());
    assert!(!dir.path().join(".mcp.json").exists());
    let calls = machine.read_claude_calls();
    let here = sub.canonicalize().unwrap();
    assert!(
        calls.contains(&format!(
            "{} mcp add --scope local vg -- vg mcp",
            here.display()
        )),
        "{calls}"
    );
    assert_eq!(machine.read_status(dir.path()), "");
}

fn read_agent_files(dir: &Path) -> Vec<String> {
    [
        ".codex/hooks.json",
        ".codex/config.toml",
        ".cursor/hooks.json",
        ".cursor/mcp.json",
    ]
    .iter()
    .map(|place| std::fs::read_to_string(dir.join(place)).unwrap())
    .collect()
}

#[test]
fn solo_setup_for_codex_and_cursor_writes_as_before_and_says_git_shows_them() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    let out = machine.run_vg(dir.path(), &["setup", "--codex", "--cursor"]);
    let solo = read_agent_files(dir.path());
    assert!(
        out.lines()
            .any(|line| line.contains(".codex") && line.contains("git status")),
        "{out}"
    );
    assert!(
        out.lines()
            .any(|line| line.contains(".cursor") && line.contains("git status")),
        "{out}"
    );
    assert_no_ignore_files(dir.path());

    let origin = tempfile::tempdir().unwrap();
    make_repository_with_ontology(origin.path());
    let team_out = machine.run_vg(origin.path(), &["setup", "--codex", "--cursor"]);
    assert_eq!(read_agent_files(origin.path()), solo);
    assert!(!team_out.contains("git status"), "{team_out}");
}

#[test]
fn solo_setup_prints_how_to_ignore_local_settings_when_git_does_not() {
    let machine = Machine::make(true, false);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    let exclude = read_exclude(dir.path());
    let out = machine.run_vg(dir.path(), &["setup"]);
    assert!(out.contains("**/.claude/settings.local.json"), "{out}");
    assert_eq!(read_exclude(dir.path()), exclude);
    assert_no_ignore_files(dir.path());

    let ignoring = Machine::make(true, true);
    let quiet = tempfile::tempdir().unwrap();
    run_git(quiet.path(), &["init", "-q"]);
    let out = ignoring.run_vg(quiet.path(), &["setup"]);
    assert!(!out.contains("**/.claude/settings.local.json"), "{out}");
}

impl Machine {
    fn run_vg_failing(&self, dir: &Path, args: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_vg"))
            .args(args)
            .current_dir(dir)
            .env("PATH", &self.path)
            .env("HOME", self.place.path())
            .env("XDG_CONFIG_HOME", self.place.path().join("config"))
            .env("VG_PERSONAL_DIR", self.place.path().join("no-personal"))
            .env("VG_NO_UPDATE_CHECK", "1")
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(!output.status.success());
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }
}

fn read_tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut waiting = vec![dir.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                waiting.push(path);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

fn count_vg_entries(settings: &Value, event: &str, kind: &str) -> usize {
    settings["hooks"][event]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|group| group["hooks"].as_array())
        .flatten()
        .filter(|entry| {
            entry["command"]
                .as_str()
                .is_some_and(|command| command.contains(&format!("vg hook {kind}")))
        })
        .count()
}

const KINDS: [(&str, &str); 4] = [
    ("SessionStart", "session-start"),
    ("UserPromptSubmit", "prompt"),
    ("PreToolUse", "pre-tool"),
    ("Stop", "stop"),
];

#[test]
fn share_after_solo_setup_moves_vg_to_the_team_files_and_commits_nothing() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    std::fs::write(dir.path().join("README.md"), "project\n").unwrap();
    run_git(dir.path(), &["add", "README.md"]);
    run_git(dir.path(), &["commit", "-q", "-m", "start"]);
    machine.run_vg(dir.path(), &["setup", "--codex", "--cursor"]);
    let local_path = dir.path().join(".claude/settings.local.json");
    let mut local = read_json(&local_path);
    local["permissions"] = json!({ "allow": ["Bash(ls)"] });
    local["hooks"]["Stop"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "hooks": [{ "type": "command", "command": "echo mine" }] }));
    std::fs::write(&local_path, local.to_string()).unwrap();
    let agents = read_agent_files(dir.path());
    let head = run_git(dir.path(), &["rev-parse", "HEAD"]);
    let index = run_git(dir.path(), &["ls-files", "--stage"]);

    let out = machine.run_vg(dir.path(), &["share"]);

    let settings = read_json(&dir.path().join(".claude/settings.json"));
    let local = read_json(&local_path);
    for (event, kind) in KINDS {
        assert_eq!(count_vg_entries(&settings, event, kind), 1, "{event}");
        assert_eq!(count_vg_entries(&local, event, kind), 0, "{event}");
    }
    assert_eq!(local["permissions"]["allow"][0], "Bash(ls)");
    assert!(local["hooks"]["Stop"].to_string().contains("echo mine"));
    assert_eq!(
        read_json(&dir.path().join(".mcp.json"))["mcpServers"]["vg"]["args"][0],
        "mcp"
    );
    let calls = machine.read_claude_calls();
    let root = dir.path().canonicalize().unwrap();
    assert!(
        calls.contains(&format!("{} mcp remove --scope local vg", root.display())),
        "{calls}"
    );
    assert_team(dir.path());
    assert_eq!(run_git(dir.path(), &["rev-parse", "HEAD"]), head);
    assert_eq!(run_git(dir.path(), &["ls-files", "--stage"]), index);
    assert_eq!(read_agent_files(dir.path()), agents);
    for name in [".vg/", ".claude/settings.json", ".mcp.json"] {
        assert!(out.contains(name), "{out}");
    }
    assert!(out.contains("vg setup"), "{out}");
}

#[test]
fn share_outside_a_repository_fails_and_changes_nothing() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    machine.run_vg(dir.path(), &["setup"]);
    let before = read_tree(dir.path());
    let calls = machine.read_claude_calls();
    let out = machine.run_vg_failing(dir.path(), &["share"]);
    assert!(out.contains("git repository"), "{out}");
    assert_eq!(read_tree(dir.path()), before);
    assert_eq!(machine.read_claude_calls(), calls);
}

#[test]
fn share_twice_in_a_team_repository_changes_no_file() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    make_repository_with_ontology(dir.path());
    machine.run_vg(dir.path(), &["setup"]);
    machine.run_vg(dir.path(), &["share"]);
    let before = read_tree(dir.path());
    machine.run_vg(dir.path(), &["share"]);
    assert_eq!(read_tree(dir.path()), before);
}

#[test]
fn share_without_claude_prints_the_command_to_remove_the_local_server() {
    let machine = Machine::make(false, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    machine.run_vg(dir.path(), &["setup"]);
    let out = machine.run_vg(dir.path(), &["share"]);
    assert!(out.contains("claude mcp remove --scope local vg"), "{out}");
    assert_team(dir.path());
}

impl Machine {
    fn run_doctor(&self, dir: &Path) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_vg"))
            .arg("doctor")
            .current_dir(dir)
            .env("PATH", &self.path)
            .env("HOME", self.place.path())
            .env("XDG_CONFIG_HOME", self.place.path().join("config"))
            .env("VG_PERSONAL_DIR", self.place.path().join("no-personal"))
            .env("VG_NO_UPDATE_CHECK", "1")
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    fn register_local_server(&self, project: &Path, command: &str) {
        let config = json!({
            "projects": {
                project.canonicalize().unwrap().display().to_string(): {
                    "mcpServers": {
                        "vg": { "type": "stdio", "command": command, "args": ["mcp"] }
                    }
                }
            }
        });
        std::fs::write(self.place.path().join(".claude.json"), config.to_string()).unwrap();
    }
}

fn copy_vg_hooks(from: &Path, to: &Path) {
    let source = read_json(from);
    let mut target = if to.exists() {
        read_json(to)
    } else {
        json!({})
    };
    target["hooks"] = source["hooks"].clone();
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, target.to_string()).unwrap();
}

#[test]
fn doctor_after_solo_setup_finds_the_local_hooks_and_the_local_server() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    machine.run_vg(dir.path(), &["setup"]);
    let before = machine.run_doctor(dir.path());
    assert!(before.contains("FAIL  the `vg` MCP server"), "{before}");
    machine.register_local_server(dir.path(), env!("CARGO_BIN_EXE_vg"));
    let out = machine.run_doctor(dir.path());
    for (event, _) in KINDS {
        assert!(out.contains(&format!("ok    {event} hook is set")), "{out}");
    }
    assert!(out.contains("ok    MCP server is set"), "{out}");
    assert!(!out.contains("FAIL  the"), "{out}");
    assert!(!out.contains("twice"), "{out}");
}

#[test]
fn doctor_in_solo_mode_names_a_local_server_whose_program_is_gone() {
    let machine = Machine::make(true, true);
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    machine.run_vg(dir.path(), &["setup"]);
    machine.register_local_server(dir.path(), "/no/such/vg");
    let out = machine.run_doctor(dir.path());
    assert!(out.contains("/no/such/vg"), "{out}");
    assert!(out.contains("vg setup"), "{out}");
}

#[test]
fn doctor_warns_when_a_hook_is_in_both_settings_files() {
    let machine = Machine::make(true, true);
    let solo = tempfile::tempdir().unwrap();
    run_git(solo.path(), &["init", "-q"]);
    machine.run_vg(solo.path(), &["setup"]);
    copy_vg_hooks(
        &solo.path().join(".claude/settings.local.json"),
        &solo.path().join(".claude/settings.json"),
    );
    let out = machine.run_doctor(solo.path());
    let warning = out
        .lines()
        .find(|line| line.contains("twice"))
        .unwrap_or_else(|| panic!("{out}"));
    assert!(warning.contains("settings.json"), "{out}");
    assert!(warning.contains("settings.local.json"), "{out}");
    assert!(out.contains("ok    PreToolUse hook is set"), "{out}");

    let team = tempfile::tempdir().unwrap();
    make_repository_with_ontology(team.path());
    machine.run_vg(team.path(), &["setup"]);
    let quiet = machine.run_doctor(team.path());
    assert!(!quiet.contains("twice"), "{quiet}");
    assert!(quiet.contains("ok    PreToolUse hook is set"), "{quiet}");
    copy_vg_hooks(
        &team.path().join(".claude/settings.json"),
        &team.path().join(".claude/settings.local.json"),
    );
    let out = machine.run_doctor(team.path());
    assert!(out.contains("twice"), "{out}");
    assert!(out.contains("vg share"), "{out}");
}
