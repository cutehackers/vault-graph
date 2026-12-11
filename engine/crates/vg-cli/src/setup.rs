use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use serde_json::{Map, Value, json};
use vg_build::RuleTester as _;
use vg_model::Published;
use vg_store::{OriginalProblem, Sharing, Store};

use crate::project;
use crate::tester::GateTester;
use crate::trace::{TraceFolder, judge_trace_folder, list_drifts};
use crate::trace_git::find_record_branch;
use crate::trace_status::{State, TraceStatus, read_status};

pub(crate) const INSTALL_LINE: &str = "curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh";

const RELEASES_URL: &str =
    "https://api.github.com/repos/cutehackers/vault-graph/releases?per_page=30";
const TAG_PREFIX: &str = "engine-v";

pub(crate) const HOOKS: [(&str, &str, bool); 4] = [
    ("SessionStart", "session-start", false),
    ("UserPromptSubmit", "prompt", false),
    ("PreToolUse", "pre-tool", true),
    ("Stop", "stop", false),
];

pub(crate) fn find_project_dir(explicit: Option<&Path>) -> anyhow::Result<PathBuf> {
    match explicit {
        Some(dir) => Ok(dir.to_owned()),
        None => {
            let here = std::env::current_dir().context("cannot read the current folder")?;
            Ok(project::find_project(&here))
        }
    }
}

fn find_this_binary() -> anyhow::Result<PathBuf> {
    std::env::current_exe().context("cannot find the path of the running vg")
}

fn format_hook_command(kind: &str, absolute: Option<&Path>) -> String {
    if let Some(binary) = absolute {
        let text = binary.display().to_string();
        let program = if text.contains(' ') {
            format!("\"{text}\"")
        } else {
            text
        };
        return format!("{program} hook {kind}");
    }
    let present = "command -v vg >/dev/null 2>&1";
    if kind == "session-start" {
        let notice = json!({
            "systemMessage": format!(
                "[vg] This project checks the commands of Claude against team rules with vg. vg is not installed on this machine or not on PATH, so nothing is checked. Install it with: {INSTALL_LINE}"
            )
        });
        format!("{present} && vg hook {kind} || echo '{notice}'")
    } else {
        format!("{present} && vg hook {kind} || true")
    }
}

pub(crate) fn is_vg_hook(command: &str, kind: &str) -> bool {
    let wanted = format!("vg hook {kind}");
    command.match_indices(&wanted).any(|(at, _)| {
        let before = command[..at].chars().next_back();
        let after = command[at + wanted.len()..].chars().next();
        before.is_none_or(|ch| ch == ' ' || ch == '/') && after.is_none_or(|ch| ch == ' ')
    })
}

pub(crate) fn read_json(path: &Path) -> anyhow::Result<Map<String, Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(err) => return Err(err).with_context(|| format!("cannot read {}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => anyhow::bail!(
            "{} is not a JSON object. Fix it, then run `vg setup` again.",
            path.display()
        ),
        Err(err) => anyhow::bail!(
            "{} is not valid JSON ({err}). It was left untouched. Fix it, then run `vg setup` again.",
            path.display()
        ),
    }
}

pub(crate) fn write_json(path: &Path, map: Map<String, Value>) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(map))?;
    text.push('\n');
    let temp = path.with_extension("json.vg-tmp");
    std::fs::write(&temp, text).with_context(|| format!("cannot write {}", temp.display()))?;
    std::fs::rename(&temp, path).with_context(|| format!("cannot write {}", path.display()))
}

fn find_object<'a>(
    map: &'a mut Map<String, Value>,
    key: &str,
    file: &Path,
) -> anyhow::Result<&'a mut Map<String, Value>> {
    map.entry(key.to_owned())
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("`{key}` in {} is not an object", file.display()))
}

pub(crate) fn merge_hooks(
    settings: &mut Map<String, Value>,
    absolute: Option<&Path>,
    file: &Path,
) -> anyhow::Result<()> {
    let hooks = find_object(settings, "hooks", file)?;
    for (event, kind, needs_matcher) in HOOKS {
        let command = format_hook_command(kind, absolute);
        let groups = hooks
            .entry(event.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("`hooks.{event}` in {} is not a list", file.display()))?;
        let mut found = false;
        for group in groups.iter_mut() {
            let Some(entries) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                continue;
            };
            for entry in entries {
                let is_ours = entry
                    .get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|text| is_vg_hook(text, kind));
                if is_ours {
                    entry["command"] = json!(command);
                    found = true;
                }
            }
        }
        if !found {
            let hook = json!({ "type": "command", "command": command });
            groups.push(if needs_matcher {
                json!({ "matcher": "*", "hooks": [hook] })
            } else {
                json!({ "hooks": [hook] })
            });
        }
    }
    Ok(())
}

pub(crate) fn merge_mcp(
    config: &mut Map<String, Value>,
    absolute: Option<&Path>,
    file: &Path,
) -> anyhow::Result<()> {
    let command = absolute.map_or_else(|| "vg".to_owned(), |binary| binary.display().to_string());
    find_object(config, "mcpServers", file)?.insert(
        "vg".to_owned(),
        json!({ "command": command, "args": ["mcp"] }),
    );
    Ok(())
}

const CURSOR_HOOKS: [(&str, &str); 5] = [
    ("sessionStart", "session-start"),
    ("beforeSubmitPrompt", "prompt"),
    ("preToolUse", "pre-tool"),
    ("postToolUse", "post-tool"),
    ("stop", "stop"),
];

fn format_cursor_hook_command(kind: &str, absolute: Option<&Path>) -> String {
    if let Some(binary) = absolute {
        let text = binary.display().to_string();
        let program = if text.contains(' ') {
            format!("\"{text}\"")
        } else {
            text
        };
        return format!("{program} hook {kind} --cursor");
    }
    let without_vg = match kind {
        "session-start" => json!({
            "additional_context": format!(
                "[vg] This project checks the commands of the agent against team rules with vg. vg is not installed on this machine or not on PATH, so nothing is checked. Install it with: {INSTALL_LINE}"
            )
        }),
        "pre-tool" => json!({ "permission": "allow" }),
        "prompt" => json!({ "continue": true }),
        _ => json!({}),
    };
    format!("command -v vg >/dev/null 2>&1 && vg hook {kind} --cursor || echo '{without_vg}'")
}

fn merge_cursor_hooks(
    settings: &mut Map<String, Value>,
    absolute: Option<&Path>,
    file: &Path,
) -> anyhow::Result<()> {
    settings.entry("version".to_owned()).or_insert(json!(1));
    let hooks = find_object(settings, "hooks", file)?;
    for (event, kind) in CURSOR_HOOKS {
        let command = format_cursor_hook_command(kind, absolute);
        let entries = hooks
            .entry(event.to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("`hooks.{event}` in {} is not a list", file.display()))?;
        let mut found = false;
        for entry in entries.iter_mut() {
            let is_ours = entry
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(|text| is_vg_hook(text, kind));
            if is_ours {
                entry["command"] = json!(command);
                found = true;
            }
        }
        if !found {
            entries.push(json!({ "command": command }));
        }
    }
    Ok(())
}

fn set_up_cursor(dir: &Path, binary: Option<&Path>) -> anyhow::Result<()> {
    let hooks_path = dir.join(".cursor").join("hooks.json");
    let mcp_path = dir.join(".cursor").join("mcp.json");
    let mut hooks = read_json(&hooks_path)?;
    let mut mcp = read_json(&mcp_path)?;
    merge_cursor_hooks(&mut hooks, binary, &hooks_path)?;
    let command = binary.map_or_else(|| "vg".to_owned(), |binary| binary.display().to_string());
    find_object(&mut mcp, "mcpServers", &mcp_path)?.insert(
        "vg".to_owned(),
        json!({ "type": "stdio", "command": command, "args": ["mcp"] }),
    );
    write_json(&hooks_path, hooks)?;
    println!("Cursor hooks: {}", hooks_path.display());
    write_json(&mcp_path, mcp)?;
    println!("Cursor MCP server: {}", mcp_path.display());
    println!(
        "Cursor runs project hooks only in a workspace it trusts. It gives the facts for a prompt after the first tool call of that turn, because its prompt hook cannot add text for the model."
    );
    Ok(())
}

const CODEX_SERVER: &str = "[mcp_servers.vg]";

fn set_up_codex(dir: &Path, binary: Option<&Path>) -> anyhow::Result<()> {
    let hooks_path = dir.join(".codex").join("hooks.json");
    let config_path = dir.join(".codex").join("config.toml");
    let mut hooks = read_json(&hooks_path)?;
    merge_hooks(&mut hooks, binary, &hooks_path)?;
    write_json(&hooks_path, hooks)?;
    println!("Codex hooks: {}", hooks_path.display());

    let before = match std::fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return Err(err).with_context(|| format!("cannot read {}", config_path.display()));
        }
    };
    if before.lines().any(|line| line.trim() == CODEX_SERVER) {
        println!(
            "Codex MCP server: {} already names vg, left as it is",
            config_path.display()
        );
    } else {
        let command = binary.map_or_else(|| "vg".to_owned(), |binary| binary.display().to_string());
        let mut text = before;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&format!(
            "{CODEX_SERVER}\ncommand = {}\nargs = [\"mcp\"]\n",
            json!(command)
        ));
        std::fs::write(&config_path, text)
            .with_context(|| format!("cannot write {}", config_path.display()))?;
        println!("Codex MCP server: {}", config_path.display());
    }
    println!(
        "Codex reads `.codex/` only in a project it trusts, and runs a new or changed hook only after you review it with `/hooks` in Codex."
    );
    Ok(())
}

fn format_program(binary: Option<&Path>) -> String {
    binary.map_or_else(|| "vg".to_owned(), |binary| binary.display().to_string())
}

fn register_local_mcp(folder: &Path, binary: Option<&Path>) {
    let program = format_program(binary);
    let remove = ["mcp", "remove", "--scope", "local", "vg"];
    let add = [
        "mcp",
        "add",
        "--scope",
        "local",
        "vg",
        "--",
        program.as_str(),
        "mcp",
    ];
    let _ = std::process::Command::new("claude")
        .args(remove)
        .current_dir(folder)
        .output();
    let added = std::process::Command::new("claude")
        .args(add)
        .current_dir(folder)
        .output()
        .is_ok_and(|output| output.status.success());
    if added {
        println!(
            "MCP server: registered with Claude Code for {} only (claude mcp add --scope local)",
            folder.display()
        );
    } else {
        let shown = if program.contains(' ') {
            format!("\"{program}\"")
        } else {
            program.clone()
        };
        println!(
            "could not register the MCP server with Claude Code. Run in {}:\n  claude mcp remove --scope local vg\n  claude mcp add --scope local vg -- {shown} mcp",
            folder.display()
        );
    }
}

fn has_old_hooks(settings: &Map<String, Value>) -> bool {
    HOOKS.iter().any(|(event, kind, _)| {
        settings
            .get("hooks")
            .and_then(|hooks| hooks.get(*event))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .filter_map(|entry| entry.get("command").and_then(Value::as_str))
            .any(|command| is_vg_hook(command, kind))
    })
}

fn warn_old_entries(folder: &Path) {
    let settings_path = folder.join(".claude").join("settings.json");
    let mcp_path = folder.join(".mcp.json");
    if read_json(&settings_path).is_ok_and(|settings| has_old_hooks(&settings)) {
        println!(
            "warning: {} still holds vg hooks from an earlier setup. vg left it untouched, and the hooks may run twice. Run `vg share` to give vg to the team, or delete the vg entries there by hand.",
            settings_path.display()
        );
    }
    let has_old_server = read_json(&mcp_path).is_ok_and(|config| {
        config
            .get("mcpServers")
            .and_then(|servers| servers.get("vg"))
            .is_some()
    });
    if has_old_server {
        println!(
            "warning: {} still names the vg MCP server from an earlier setup. vg left it untouched, and vg may run twice. Run `vg share` to give vg to the team, or delete the vg entry there by hand.",
            mcp_path.display()
        );
    }
}

fn hint_local_settings_ignore(folder: &Path, local_path: &Path) {
    if !crate::sharing::is_shown_by_git(folder, ".claude/settings.local.json") {
        return;
    }
    println!(
        "git does not ignore {}, so git status shows it. To ignore it in every repository on this machine, add this line to your global git ignore file (the file `git config --global core.excludesfile` names, or ~/.config/git/ignore):\n  **/.claude/settings.local.json",
        local_path.display()
    );
}

fn set_up_solo_claude(
    folder: &Path,
    binary: Option<&Path>,
    settings: Map<String, Value>,
) -> anyhow::Result<PathBuf> {
    let local_path = folder.join(".claude").join("settings.local.json");
    write_json(&local_path, settings)?;
    register_local_mcp(folder, binary);
    warn_old_entries(folder);
    hint_local_settings_ignore(folder, &local_path);
    Ok(local_path)
}

fn set_up_record_branch(store: &Store, dir: &Path, named: Option<&str>) -> anyhow::Result<()> {
    let kept = match named {
        Some(_) => None,
        None => store.read_config()?.trace.branch,
    };
    if let Some(branch) = kept {
        println!("record branch: {branch} (kept; change it with `vg setup --branch <name>`)");
        return Ok(());
    }
    let Some(branch) = named
        .map(str::to_owned)
        .or_else(|| crate::links::find_default_branch(dir))
    else {
        println!(
            "record branch: none found (no origin/HEAD, origin/main, origin/master, main or master). Run `vg setup --branch <name>` to choose one"
        );
        return Ok(());
    };
    store.write_record_branch(&branch)?;
    println!(
        "record branch: {branch} ({})",
        store.locate_config().display()
    );
    if crate::links::find_default_tip(dir, Some(&branch)).is_none() {
        println!(
            "git has no branch {branch} yet, so spec links are not read until it does. Fetch it or run `vg setup --branch <name>`"
        );
    }
    Ok(())
}

pub(crate) fn set_up(
    explicit: Option<&Path>,
    absolute: bool,
    codex: bool,
    cursor: bool,
    branch: Option<&str>,
) -> anyhow::Result<()> {
    let dir = find_project_dir(explicit)?;
    let binary = if absolute {
        Some(find_this_binary()?)
    } else {
        None
    };
    let sharing = crate::sharing::find_sharing(&dir);
    let settings_path = match sharing {
        Sharing::Team => dir.join(".claude").join("settings.json"),
        Sharing::Solo => dir.join(".claude").join("settings.local.json"),
    };
    let mcp_path = dir.join(".mcp.json");

    let mut settings = read_json(&settings_path)?;
    merge_hooks(&mut settings, binary.as_deref(), &settings_path)?;
    let mcp = match sharing {
        Sharing::Team => {
            let mut mcp = read_json(&mcp_path)?;
            merge_mcp(&mut mcp, binary.as_deref(), &mcp_path)?;
            mcp
        }
        Sharing::Solo => Map::new(),
    };

    let store = Store::open(&dir);
    store.init(sharing)?;
    println!("ontology folder: {}", store.locate_root().display());
    set_up_record_branch(&store, &dir, branch)?;
    match sharing {
        Sharing::Team => {
            write_json(&settings_path, settings)?;
            println!("hooks: {}", settings_path.display());
            write_json(&mcp_path, mcp)?;
            println!("MCP server: {}", mcp_path.display());
        }
        Sharing::Solo => {
            println!("hooks: {}", settings_path.display());
            set_up_solo_claude(&dir, binary.as_deref(), settings)?;
        }
    }
    set_up_subfolder(explicit, &dir, binary.as_deref(), sharing)?;
    if codex {
        set_up_codex(&dir, binary.as_deref())?;
        if sharing == Sharing::Solo {
            println!(
                "{} and {} show in git status. vg does not hide them: commit them or ignore them yourself.",
                dir.join(".codex").join("hooks.json").display(),
                dir.join(".codex").join("config.toml").display()
            );
        }
    }
    if cursor {
        set_up_cursor(&dir, binary.as_deref())?;
        if sharing == Sharing::Solo {
            println!(
                "{} and {} show in git status. vg does not hide them: commit them or ignore them yourself.",
                dir.join(".cursor").join("hooks.json").display(),
                dir.join(".cursor").join("mcp.json").display()
            );
        }
    }
    match sharing {
        Sharing::Solo => println!(
            "\nOnly you use vg in this project, so there is nothing to commit. Run `vg share` when your team should get it."
        ),
        Sharing::Team if absolute => {
            println!(
                "\nThese settings name the vg of this machine. Do not commit them for a team."
            );
        }
        Sharing::Team => println!(
            "\nTo share with your team, commit `.vg/`, `.claude/settings.json` and `.mcp.json`. \
Teammates then only install vg."
        ),
    }
    println!(
        "\nNext:\n  1. Restart Claude Code in this folder and allow the `vg` MCP server when it asks.\n  \
2. Tell Claude a rule in your own words.\n  \
3. Run `vg doctor` when something does not work."
    );
    Ok(())
}

fn set_up_subfolder(
    explicit: Option<&Path>,
    project: &Path,
    binary: Option<&Path>,
    sharing: Sharing,
) -> anyhow::Result<()> {
    if explicit.is_some() {
        return Ok(());
    }
    let here = std::env::current_dir().context("cannot read the current folder")?;
    let same = match (here.canonicalize(), project.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => here == project,
    };
    if same {
        return Ok(());
    }
    if sharing == Sharing::Solo {
        let local_path = here.join(".claude").join("settings.local.json");
        let mut settings = read_json(&local_path)?;
        merge_hooks(&mut settings, binary, &local_path)?;
        println!(
            "this subfolder: {}\n  Claude Code reads settings only from the folder it starts in, so sessions opened here now use the project rules too.",
            local_path.display()
        );
        set_up_solo_claude(&here, binary, settings)?;
        return Ok(());
    }
    let settings_path = here.join(".claude").join("settings.json");
    let mcp_path = here.join(".mcp.json");
    let mut settings = read_json(&settings_path)?;
    let mut mcp = read_json(&mcp_path)?;
    merge_hooks(&mut settings, binary, &settings_path)?;
    merge_mcp(&mut mcp, binary, &mcp_path)?;
    write_json(&settings_path, settings)?;
    write_json(&mcp_path, mcp)?;
    println!(
        "this subfolder: {} and {}\n  Claude Code reads settings only from the folder it starts in, so sessions opened here now use the project rules too.",
        settings_path.display(),
        mcp_path.display()
    );
    Ok(())
}

#[derive(Default)]
pub(crate) struct Report {
    pub(crate) failed: usize,
    pub(crate) warned: usize,
}

impl Report {
    #[allow(clippy::unused_self)]
    pub(crate) fn note_ok(&self, what: &str) {
        println!("ok    {what}");
    }

    pub(crate) fn warn(&mut self, what: &str, fix: &str) {
        self.warned += 1;
        println!("warn  {what}\n      fix: {fix}");
    }

    pub(crate) fn fail(&mut self, what: &str, fix: &str) {
        self.failed += 1;
        println!("FAIL  {what}\n      fix: {fix}");
    }
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn find_program_of(command: &str) -> &str {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => command.split(' ').next().unwrap_or(command),
    }
}

fn is_runnable(program: &str) -> bool {
    if program.contains('/') {
        Path::new(program).is_file()
    } else {
        find_on_path(program).is_some()
    }
}

fn check_binary(report: &mut Report) {
    let Ok(binary) = find_this_binary() else {
        report.warn(
            "cannot find the path of the running vg",
            "run vg by its full path",
        );
        return;
    };
    match find_on_path("vg") {
        Some(found) if is_same_file(&found, &binary) => {
            report.note_ok(&format!("`vg` on PATH is this engine ({})", found.display()));
        }
        Some(found) => report.warn(
            &format!(
                "`vg` on PATH is {}, not this engine ({})",
                found.display(),
                binary.display()
            ),
            &format!("install again: {INSTALL_LINE}. It renames the old Python `vg` to `vg-py`."),
        ),
        None => report.warn(
            "`vg` is not on PATH",
            &format!("install it: {INSTALL_LINE}. Then put ~/.local/bin on PATH. Until then the shared hooks do nothing."),
        ),
    }
}

fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn check_merge_leftovers(report: &mut Report, store: &Store) {
    let problems = match store.find_original_problems() {
        Ok(problems) => problems,
        Err(err) => {
            report.fail(
                &format!("the original files cannot be read: {err}"),
                "check the file permissions",
            );
            return;
        }
    };
    for problem in problems {
        match problem {
            OriginalProblem::Conflict { file, items } => {
                let names = if items.is_empty() {
                    String::new()
                } else {
                    format!(" It involves: {}.", items.join(", "))
                };
                report.fail(
                    &format!("a merge left conflict markers in .vg/ontology/{file}.{names}"),
                    &format!(
                        "open .vg/ontology/{file}. To keep the rules of both sides, delete only the three marker lines \
(<<<<<<<, =======, >>>>>>>). Then run `vg verify`. Commit `.vg/ontology/.gitattributes` so git joins both sides by itself next time."
                    ),
                );
            }
            OriginalProblem::Duplicate { file, item } => report.fail(
                &format!(
                    "{item} is in .vg/ontology/{file} twice, because two branches changed the same item"
                ),
                &format!(
                                        "open .vg/ontology/{file} and delete one of the two blocks from `# vg:begin <{item}>` to `# vg:end <{item}>`. Then run `vg verify`."
                ),
            ),
            OriginalProblem::Mixed { file, item } => report.fail(
                &format!(
                    "the block of {item} in .vg/ontology/{file} holds two versions, because two branches changed the same item"
                ),
                &format!(
                    "open .vg/ontology/{file}. Between `# vg:begin <{item}>` and `# vg:end <{item}>` some lines appear twice, once per branch. Delete the lines of the version you do not want, so that one `vg:definition` line is left. Then run `vg verify`."
                ),
            ),
        }
    }
}

const RETIRED_NAMES: [&str; 3] = ["vg:Concept", "urn:vg:concept:", "vg:RelationDef "];

fn list_files_with_retired_names(store: &Store) -> Vec<String> {
    let folder = store.locate_root().join("ontology");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "ttl"))
        .filter(|entry| {
            std::fs::read_to_string(entry.path())
                .is_ok_and(|text| RETIRED_NAMES.iter().any(|name| text.contains(name)))
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

fn check_retired_names(report: &mut Report, store: &Store) {
    let files = list_files_with_retired_names(store);
    if files.is_empty() {
        return;
    }
    report.warn(
        &format!(
            "{} in .vg/ontology was written before terms were renamed (`vg:Concept` is now `vg:Term`), so vg does not read its terms and relation definitions",
            files.join(", ")
        ),
        "run `vg build <documents>` again. Rules are not affected",
    );
}

pub(crate) fn check_ontology(report: &mut Report, store: &Store, dir: &Path) {
    if !store.has_ontology() {
        report.fail(
            &format!("no ontology folder at {}", store.locate_root().display()),
            "run `vg setup` in the project folder",
        );
        return;
    }
    let failed_before = report.failed;
    check_merge_leftovers(report, store);
    let ontology = match store.load() {
        Ok(ontology) => ontology,
        Err(err @ vg_store::StoreError::NewerFormat { .. }) => {
            report.fail(
                &format!("{err}, so no rule blocks anything here"),
                &format!("install the newest vg: {INSTALL_LINE}"),
            );
            return;
        }
        Err(_) if report.failed > failed_before => return,
        Err(err) => {
            report.fail(
                &format!("the ontology cannot be read, so no rule blocks anything: {err}"),
                "repair the named file (it is Turtle text), or restore it with `git checkout -- <file>`",
            );
            return;
        }
    };
    report.note_ok(&format!(
        "ontology loads: {} terms, {} kinds, {} relation definitions, {} facts, {} rules",
        ontology.terms.len(),
        ontology.kinds.len(),
        ontology.relation_definitions.len(),
        ontology.facts.len(),
        ontology.rules.len()
    ));
    crate::graph::check_facts(report, store, &ontology, dir);
    check_retired_names(report, store);
    if let Some(line) = vg_verify::find_hand_written_rule(&ontology.rules_ttl) {
        let shown: String = line.chars().take(80).collect();
        report.warn(
            &format!(
                "rules.ttl holds a rule that vg did not write, starting at `{shown}`. It still blocks, but because of it every check reads all rules and terms instead of only the rules of the command, which is slower with many rules"
            ),
            "tell Claude the rule in one sentence so that vg writes it, then delete the hand-written lines. Keep them if vg cannot express the rule",
        );
    }
    let mut tested = 0;
    for (id, info) in &ontology.rules {
        let Some(rule) = &info.rule else { continue };
        let Some(action) = ontology
            .actions
            .iter()
            .map(Published::get)
            .find(|action| action.id == rule.action)
        else {
            report.fail(
                &format!("rule {id} has no action in actions.ttl, so it blocks nothing"),
                &format!("run `vg rules retire {id}` and state the rule again"),
            );
            continue;
        };
        let fix = format!("run `vg rules edit {id} --pattern '<regex>'`");
        let failed_here = report.failed;
        if !rule.blocked_example.trim().is_empty() {
            match GateTester.is_blocking(action, rule, &rule.blocked_example) {
                Ok(true) => {}
                Ok(false) => report.fail(
                    &format!(
                        "rule {id} does not block its own example `{}`",
                        rule.blocked_example
                    ),
                    &fix,
                ),
                Err(err) => report.fail(&format!("rule {id} cannot be tried: {err}"), &fix),
            }
        }
        let allowed = std::iter::once(&rule.allowed_example).chain(&rule.also_allowed);
        for example in allowed.filter(|example| !example.trim().is_empty()) {
            if GateTester.is_blocking(action, rule, example) == Ok(true) {
                report.fail(
                    &format!("rule {id} blocks `{example}`, which must stay allowed"),
                    &fix,
                );
            }
        }
        if report.failed == failed_here {
            tested += 1;
        }
        if let vg_model::Source::Document { path } = &rule.evidence.source {
            let gone = match std::fs::read_to_string(dir.join(path)) {
                Ok(text) => (!squash(&text).contains(&squash(&rule.evidence.quote)))
                    .then(|| format!("the sentence rule {id} quotes is no longer in {path}")),
                Err(_) => Some(format!("{path}, the source of rule {id}, is gone")),
            };
            if let Some(what) = gone {
                report.warn(
                    &format!("{what}. The rule still applies"),
                    &format!(
                        "if the rule still holds, leave it. If the document changed its mind, run `vg rules edit {id} ...` or `vg rules retire {id}`"
                    ),
                );
            }
        }
    }
    if tested > 0 {
        report.note_ok(&format!("{tested} rule(s) pass their own test"));
    }
}

fn check_queue(report: &mut Report, store: &Store) {
    if !store.has_ontology() {
        return;
    }
    match store.list_proposals() {
        Ok(pending) if pending.is_empty() => report.note_ok("nothing waits for review"),
        Ok(pending) => report.warn(
            &format!("{} proposal(s) wait for review", pending.len()),
            "run `vg review`, or decide in Claude Code when it asks",
        ),
        Err(err) => report.fail(
            &format!("the review queue cannot be read: {err}"),
            "delete the broken file in .vg/ontology/proposed",
        ),
    }
}

fn parse_version_numbers(text: &str) -> Vec<u64> {
    text.split('.')
        .map(|part| part.trim().parse().unwrap_or(0))
        .collect()
}

fn check_update(report: &mut Report) {
    if std::env::var_os("VG_NO_UPDATE_CHECK").is_some() {
        return;
    }
    let url = std::env::var("VG_RELEASES_URL").unwrap_or_else(|_| RELEASES_URL.to_owned());
    let Ok(answer) = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "3", "-A", "vg", "--"])
        .arg(&url)
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return;
    };
    if !answer.status.success() {
        return;
    }
    let Ok(releases) = serde_json::from_slice::<Value>(&answer.stdout) else {
        return;
    };
    let current = env!("CARGO_PKG_VERSION");
    let newest = releases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|release| release["draft"] != json!(true) && release["prerelease"] != json!(true))
        .filter_map(|release| release["tag_name"].as_str()?.strip_prefix(TAG_PREFIX))
        .max_by_key(|version| parse_version_numbers(version));
    match newest {
        Some(newest) if parse_version_numbers(newest) > parse_version_numbers(current) => report
            .warn(
                &format!("vg {newest} is out, and this is {current}"),
                &format!("update with: {INSTALL_LINE}"),
            ),
        Some(_) => report.note_ok(&format!("vg {current} is the newest release")),
        None => {}
    }
}

fn list_vg_hook_commands<'a>(
    settings: &'a Map<String, Value>,
    event: &str,
    kind: &str,
) -> Vec<&'a str> {
    settings
        .get("hooks")
        .and_then(|hooks| hooks.get(event))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|group| group.get("hooks").and_then(Value::as_array))
        .flatten()
        .filter_map(|entry| entry.get("command").and_then(Value::as_str))
        .filter(|command| is_vg_hook(command, kind))
        .collect()
}

fn find_hook_settings(dir: &Path, sharing: Sharing) -> PathBuf {
    match sharing {
        Sharing::Team => dir.join(".claude").join("settings.json"),
        Sharing::Solo => dir.join(".claude").join("settings.local.json"),
    }
}

fn check_hooks(report: &mut Report, dir: &Path, sharing: Sharing) {
    let path = find_hook_settings(dir, sharing);
    let settings = match read_json(&path) {
        Ok(settings) => settings,
        Err(err) => {
            report.fail(&format!("{err:#}"), "repair the JSON, then run `vg setup`");
            return;
        }
    };
    for (event, kind, _) in HOOKS {
        let commands = list_vg_hook_commands(&settings, event, kind);
        match commands.first() {
            None => report.fail(
                &format!("the {event} hook is not in {}", path.display()),
                "run `vg setup` in the project folder",
            ),
            Some(command)
                if !command.contains("command -v vg") && !is_runnable(find_program_of(command)) =>
            {
                report.fail(
                    &format!(
                        "the {event} hook runs `{}`, which does not exist",
                        find_program_of(command)
                    ),
                    "run `vg setup` in the project folder",
                );
            }
            Some(_) => report.note_ok(&format!("{event} hook is set")),
        }
    }
}

fn check_hooks_running_twice(report: &mut Report, dir: &Path, sharing: Sharing) {
    let team_path = dir.join(".claude").join("settings.json");
    let local_path = dir.join(".claude").join("settings.local.json");
    let (Ok(team), Ok(local)) = (read_json(&team_path), read_json(&local_path)) else {
        return;
    };
    let doubled: Vec<&str> = HOOKS
        .iter()
        .filter(|(event, kind, _)| {
            !list_vg_hook_commands(&team, event, kind).is_empty()
                && !list_vg_hook_commands(&local, event, kind).is_empty()
        })
        .map(|(event, _, _)| *event)
        .collect();
    if doubled.is_empty() {
        return;
    }
    let fix = match sharing {
        Sharing::Team => format!(
            "run `vg share`. It removes the vg hooks from {}",
            local_path.display()
        ),
        Sharing::Solo => format!(
            "delete the vg hooks from {} by hand. Only you use vg here, so they belong in {}",
            team_path.display(),
            local_path.display()
        ),
    };
    report.warn(
        &format!(
            "the vg {} hook(s) are in both {} and {}, so each hook runs twice",
            doubled.join(", "),
            team_path.display(),
            local_path.display()
        ),
        &fix,
    );
}

fn check_dialog_hooks(report: &mut Report, dir: &Path) {
    let mut files = vec![
        dir.join(".claude").join("settings.json"),
        dir.join(".claude").join("settings.local.json"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        files.push(Path::new(&home).join(".claude").join("settings.json"));
    }
    for path in files {
        let answers = read_json(&path).ok().is_some_and(|settings| {
            settings
                .get("hooks")
                .and_then(|hooks| hooks.get("Elicitation"))
                .and_then(Value::as_array)
                .is_some_and(|groups| !groups.is_empty())
        });
        if answers {
            report.warn(
                &format!(
                    "{} has an Elicitation hook. Such a hook can answer the dialog in which vg asks you to confirm approving a rule, changing a rule or allowing a blocked call once, and then you never see the question",
                    path.display()
                ),
                "make sure the hook does not answer for the MCP server `vg`, or remove it",
            );
        }
    }
}

fn check_mcp(report: &mut Report, dir: &Path, sharing: Sharing) {
    match sharing {
        Sharing::Team => check_team_mcp(report, dir),
        Sharing::Solo => check_local_mcp(report, dir),
    }
}

fn judge_mcp_command(report: &mut Report, command: Option<&str>, missing: &str) {
    match command {
        None => report.fail(missing, "run `vg setup` in the project folder"),
        Some(command) if !is_runnable(command) => report.fail(
            &format!("the `vg` MCP server runs `{command}`, which does not exist"),
            "run `vg setup` in the project folder",
        ),
        Some(_) => report.note_ok("MCP server is set"),
    }
}

fn check_team_mcp(report: &mut Report, dir: &Path) {
    let path = dir.join(".mcp.json");
    let config = match read_json(&path) {
        Ok(config) => config,
        Err(err) => {
            report.fail(&format!("{err:#}"), "repair the JSON, then run `vg setup`");
            return;
        }
    };
    let command = config
        .get("mcpServers")
        .and_then(|servers| servers.get("vg"))
        .and_then(|server| server.get("command"))
        .and_then(Value::as_str);
    judge_mcp_command(
        report,
        command,
        &format!("the `vg` MCP server is not in {}", path.display()),
    );
}

fn check_local_mcp(report: &mut Report, dir: &Path) {
    let Some(home) = std::env::var_os("HOME") else {
        report.fail(
            "HOME is not set, so the `vg` MCP server Claude Code keeps for this project cannot be found",
            "set HOME, then run `vg setup` in the project folder",
        );
        return;
    };
    let path = Path::new(&home).join(".claude.json");
    let config = match read_json(&path) {
        Ok(config) => config,
        Err(err) => {
            report.fail(&format!("{err:#}"), "repair the JSON, then run `vg setup`");
            return;
        }
    };
    let mut keys = Vec::new();
    if let Ok(canonical) = dir.canonicalize() {
        keys.push(canonical.display().to_string());
    }
    keys.push(dir.display().to_string());
    let command = keys.iter().find_map(|key| {
        config
            .get("projects")
            .and_then(|projects| projects.get(key))
            .and_then(|project| project.get("mcpServers"))
            .and_then(|servers| servers.get("vg"))
            .and_then(|server| server.get("command"))
            .and_then(Value::as_str)
    });
    judge_mcp_command(
        report,
        command,
        &format!(
            "the `vg` MCP server is not registered for {} in {} (claude mcp add --scope local)",
            dir.display(),
            path.display()
        ),
    );
}

fn check_models(report: &mut Report, store: &Store) {
    let config = match store.read_config() {
        Ok(config) => config,
        Err(err) => {
            report.fail(
                &format!("the configuration cannot be read: {err}"),
                "repair .vg/config.toml, or delete it and run `vg setup`",
            );
            return;
        }
    };
    if find_on_path(&config.models.server_command).is_none() {
        report.warn(
            &format!(
                "`{}` is not on PATH (needed only for `vg build`)",
                config.models.server_command
            ),
            "install the model server, or set `models.server_command` in .vg/config.toml",
        );
    }
    match vg_build::list_served_models(&config.model.base_url, Duration::from_secs(3)) {
        Err(err) => report.warn(
            &format!("the model server does not answer (needed only for `vg build`): {err}"),
            "start it in another terminal with `vg models start`",
        ),
        Ok(served) => {
            report.note_ok(&format!(
                "model server answers at {}",
                config.model.base_url
            ));
            for (role, model) in [
                ("chat", &config.model.chat_model),
                ("embedding", &config.model.embed_model),
            ] {
                if served.iter().any(|name| name == model) {
                    report.note_ok(&format!("{role} model {model} is available"));
                } else {
                    report.warn(
                        &format!("the server does not list the {role} model {model}"),
                        "put the model into the folder `models.dir` names, or change the model name in .vg/config.toml",
                    );
                }
            }
        }
    }
}

pub(crate) fn describe_trace_status(status: Option<&TraceStatus>) -> String {
    let Some(status) = status else {
        return "trace record: not recorded yet".to_owned();
    };
    let state = match status.state {
        State::Running { .. } => "running",
        State::Done => "done",
        State::Failed => "failed",
    };
    let mut text = format!(
        "trace record: {state}, last commit {}, {} commits recorded",
        status.commit.as_deref().unwrap_or("none"),
        status.count
    );
    if let Some(error) = &status.error {
        text.push_str(&format!(", error: {error}"));
    }
    text
}

pub(crate) fn show_trace_status(explicit: Option<&Path>) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    println!("{}", describe_trace_status(read_status(&store).as_ref()));
    Ok(())
}

fn check_record_branch(report: &mut Report, store: &Store, dir: &Path) {
    if crate::gitflow::run_git(dir, &["rev-parse", "--git-dir"]).is_none() {
        report.warn(
            "not in a git repository, so vg records no trace",
            "run vg in a git repository to record which spec items the code keeps",
        );
        return;
    }
    let Ok(config) = store.read_config() else {
        return;
    };
    match find_record_branch(dir, config.trace.branch.as_deref()) {
        Ok(branch) => report.note_ok(&format!("record branch is {}", branch.name)),
        Err(err) => report.warn(
            &format!("{err}, so vg records no trace"),
            "name the branch with `vg setup --branch <name>`",
        ),
    }
}

const DRIFTS_SHOWN: usize = 3;

fn check_drift(report: &mut Report, store: &Store, dir: &Path, folder: &TraceFolder) {
    if folder.links.is_empty() {
        return;
    }
    let Ok(layer) = store.read_intent_layer() else {
        return;
    };
    let Ok(judgments) = judge_trace_folder(store, dir, &layer, folder) else {
        return;
    };
    let drifts = list_drifts(&layer, &judgments);
    if drifts.is_empty() {
        return;
    }
    let shown: Vec<String> = drifts
        .iter()
        .take(DRIFTS_SHOWN)
        .map(|(name, judgment)| format!("{name} {}", judgment.link.file))
        .collect();
    let more = drifts.len().saturating_sub(DRIFTS_SHOWN);
    report.warn(
        &format!(
            "{} trace link(s) are Drift, the recorded line is no longer in the code: {}{}. The links stay",
            drifts.len(),
            shown.join("; "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ),
        "see each recorded line with `vg verify`. A link is renewed when the record branch holds the new line, and ends when its spec item is replaced",
    );
}

fn check_trace(report: &mut Report, store: &Store, dir: &Path) {
    match crate::trace::read_trace_folder(store, dir) {
        Ok(folder) => {
            for trace in &folder.broken {
                report.fail(
                    &format!("{} is broken: {}", trace.file, trace.problems.join("; ")),
                    "rebuild it with `vg trace record`",
                );
            }
            check_drift(report, store, dir, &folder);
        }
        Err(err) => report.fail(
            &format!("the trace files cannot be listed: {err:#}"),
            "rebuild them with `vg trace record`",
        ),
    }
    check_record_branch(report, store, dir);
    let status = read_status(store);
    let text = describe_trace_status(status.as_ref());
    match status.map(|status| status.state) {
        Some(State::Failed) => report.warn(&text, "run `vg trace record` and read what it prints"),
        _ => report.note_ok(&text),
    }
}

pub(crate) fn run_doctor(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = find_project_dir(explicit)?;
    let store = project::open(Some(&dir), None)?;
    let mut report = Report::default();
    println!("project: {}", dir.display());
    check_binary(&mut report);
    check_update(&mut report);
    check_ontology(&mut report, &store, &dir);
    crate::graph::check_untyped(&mut report, &store);
    check_queue(&mut report, &store);
    let sharing = crate::sharing::find_sharing(&dir);
    check_hooks(&mut report, &dir, sharing);
    check_hooks_running_twice(&mut report, &dir, sharing);
    check_dialog_hooks(&mut report, &dir);
    check_mcp(&mut report, &dir, sharing);
    check_trace(&mut report, &store, &dir);
    check_models(&mut report, &store);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    anyhow::ensure!(report.failed == 0, "{} check(s) failed", report.failed);
    Ok(())
}
