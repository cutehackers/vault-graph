//! `vg setup` connects a project to Claude Code. `vg doctor` checks the result.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use serde_json::{Map, Value, json};
use vg_build::RuleTester as _;
use vg_model::Published;
use vg_store::Store;

use crate::project;
use crate::tester::GateTester;

/// The three hooks: Claude Code event, the `vg hook` argument, and whether
/// the event needs a tool matcher.
const HOOKS: [(&str, &str, bool); 3] = [
    ("UserPromptSubmit", "prompt", false),
    ("PreToolUse", "pre-tool", true),
    ("Stop", "stop", false),
];

fn project_dir(explicit: Option<&Path>) -> anyhow::Result<PathBuf> {
    match explicit {
        Some(dir) => Ok(dir.to_owned()),
        None => {
            let here = std::env::current_dir().context("cannot read the current folder")?;
            Ok(project::find(&here))
        }
    }
}

fn this_binary() -> anyhow::Result<PathBuf> {
    std::env::current_exe().context("cannot find the path of the running vg")
}

/// The shell text that starts this binary. Quoted when the path has a space.
fn shell_path(binary: &Path) -> String {
    let text = binary.display().to_string();
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// True when a hook command line runs `vg hook <kind>`, whatever the path of `vg` is.
fn is_vg_hook(command: &str, kind: &str) -> bool {
    let Some(program) = command.strip_suffix(&format!(" hook {kind}")) else {
        return false;
    };
    let program = program.trim().trim_matches('"');
    program == "vg" || program.ends_with("/vg")
}

fn read_json(path: &Path) -> anyhow::Result<Map<String, Value>> {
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

fn write_json(path: &Path, map: Map<String, Value>) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(map))?;
    text.push('\n');
    // Write to a temporary file first, so a crash never leaves half a settings file.
    let temp = path.with_extension("json.vg-tmp");
    std::fs::write(&temp, text).with_context(|| format!("cannot write {}", temp.display()))?;
    std::fs::rename(&temp, path).with_context(|| format!("cannot write {}", path.display()))
}

/// Returns the object under `key`, creating it when missing.
fn object<'a>(
    map: &'a mut Map<String, Value>,
    key: &str,
    file: &Path,
) -> anyhow::Result<&'a mut Map<String, Value>> {
    map.entry(key.to_owned())
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("`{key}` in {} is not an object", file.display()))
}

/// Puts the three vg hooks into the settings. A vg hook that is already
/// there is pointed at this binary. Every other hook is kept.
fn merge_hooks(
    settings: &mut Map<String, Value>,
    binary: &Path,
    file: &Path,
) -> anyhow::Result<()> {
    let hooks = object(settings, "hooks", file)?;
    for (event, kind, needs_matcher) in HOOKS {
        let command = format!("{} hook {kind}", shell_path(binary));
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

fn merge_mcp(config: &mut Map<String, Value>, binary: &Path, file: &Path) -> anyhow::Result<()> {
    object(config, "mcpServers", file)?.insert(
        "vg".to_owned(),
        json!({ "command": binary.display().to_string(), "args": ["mcp"] }),
    );
    Ok(())
}

pub(crate) fn setup(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = project_dir(explicit)?;
    let binary = this_binary()?;
    let settings_path = dir.join(".claude").join("settings.json");
    let mcp_path = dir.join(".mcp.json");

    // Read both files before writing anything, so a broken file stops the
    // whole setup instead of leaving it half done.
    let mut settings = read_json(&settings_path)?;
    let mut mcp = read_json(&mcp_path)?;
    merge_hooks(&mut settings, &binary, &settings_path)?;
    merge_mcp(&mut mcp, &binary, &mcp_path)?;

    let store = Store::open(&dir);
    store.init()?;
    println!("ontology folder: {}", store.root().display());
    write_json(&settings_path, settings)?;
    println!("hooks: {}", settings_path.display());
    write_json(&mcp_path, mcp)?;
    println!("MCP server: {}", mcp_path.display());
    println!(
        "\nNext:\n  1. Restart Claude Code in this folder and allow the `vg` MCP server when it asks.\n  \
2. Tell Claude a rule, or build rules from a document with `vg build <file>`.\n  \
3. Run `vg doctor` when something does not work."
    );
    Ok(())
}

/// Collects the lines of `vg doctor` and remembers whether anything failed.
#[derive(Default)]
struct Report {
    failed: usize,
    warned: usize,
}

impl Report {
    // The printing methods read better as methods, although only the counters use `self`.
    #[allow(clippy::unused_self)]
    fn ok(&self, what: &str) {
        println!("ok    {what}");
    }

    fn warn(&mut self, what: &str, fix: &str) {
        self.warned += 1;
        println!("warn  {what}\n      fix: {fix}");
    }

    fn fail(&mut self, what: &str, fix: &str) {
        self.failed += 1;
        println!("FAIL  {what}\n      fix: {fix}");
    }
}

/// The first `vg` on PATH.
fn on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The program of a hook command line, without quotes.
fn program_of(command: &str) -> &str {
    let command = command.trim();
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => command.split(' ').next().unwrap_or(command),
    }
}

fn runnable(program: &str) -> bool {
    if program.contains('/') {
        Path::new(program).is_file()
    } else {
        on_path(program).is_some()
    }
}

fn check_binary(report: &mut Report) {
    let Ok(binary) = this_binary() else {
        report.warn(
            "cannot find the path of the running vg",
            "run vg by its full path",
        );
        return;
    };
    match on_path("vg") {
        Some(found) if same_file(&found, &binary) => {
            report.ok(&format!("`vg` on PATH is this engine ({})", found.display()));
        }
        Some(found) => report.warn(
            &format!(
                "`vg` on PATH is {}, not this engine ({})",
                found.display(),
                binary.display()
            ),
            "run `cargo xtask install` in the engine folder. It renames the old Python `vg` to `vg-py`.",
        ),
        None => report.warn(
            "`vg` is not on PATH",
            "run `cargo xtask install` in the engine folder, and put ~/.local/bin on PATH",
        ),
    }
}

fn check_ontology(report: &mut Report, store: &Store) {
    if !store.exists() {
        report.fail(
            &format!("no ontology folder at {}", store.root().display()),
            "run `vg setup` in the project folder",
        );
        return;
    }
    let ontology = match store.load() {
        Ok(ontology) => ontology,
        Err(err) => {
            report.fail(
                &format!("the ontology cannot be read, so no rule blocks anything: {err}"),
                "repair the named file (it is Turtle text), or restore it with `git checkout -- <file>`",
            );
            return;
        }
    };
    report.ok(&format!(
        "ontology loads: {} concepts, {} rules, {} facts",
        ontology.concepts.len(),
        ontology.rules.len(),
        ontology.facts.len()
    ));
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
        if rule.blocked_example.trim().is_empty() {
            continue;
        }
        match GateTester.blocks(action, rule, &rule.blocked_example) {
            Ok(true) => {}
            Ok(false) => report.fail(
                &format!(
                    "rule {id} does not block its own example `{}`",
                    rule.blocked_example
                ),
                &format!("run `vg rules edit {id} --pattern '<regex>'`"),
            ),
            Err(err) => report.fail(
                &format!("rule {id} cannot be tried: {err}"),
                &format!("run `vg rules edit {id} --pattern '<regex>'` or `vg rules retire {id}`"),
            ),
        }
    }
    match store.proposals() {
        Ok(pending) if pending.is_empty() => report.ok("nothing waits for review"),
        Ok(pending) => report.warn(
            &format!("{} proposal(s) wait for review", pending.len()),
            "run `vg review`",
        ),
        Err(err) => report.fail(
            &format!("the review queue cannot be read: {err}"),
            "delete the broken file in .vg/ontology/proposed",
        ),
    }
}

fn check_hooks(report: &mut Report, dir: &Path) {
    let path = dir.join(".claude").join("settings.json");
    let settings = match read_json(&path) {
        Ok(settings) => settings,
        Err(err) => {
            report.fail(&format!("{err:#}"), "repair the JSON, then run `vg setup`");
            return;
        }
    };
    for (event, kind, _) in HOOKS {
        let commands: Vec<&str> = settings
            .get("hooks")
            .and_then(|hooks| hooks.get(event))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .filter_map(|entry| entry.get("command").and_then(Value::as_str))
            .filter(|command| is_vg_hook(command, kind))
            .collect();
        match commands.first() {
            None => report.fail(
                &format!("the {event} hook is not in {}", path.display()),
                "run `vg setup` in the project folder",
            ),
            Some(command) if !runnable(program_of(command)) => report.fail(
                &format!(
                    "the {event} hook runs `{}`, which does not exist",
                    program_of(command)
                ),
                "run `vg setup` in the project folder",
            ),
            Some(_) => report.ok(&format!("{event} hook is set")),
        }
    }
}

fn check_mcp(report: &mut Report, dir: &Path) {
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
    match command {
        None => report.fail(
            &format!("the `vg` MCP server is not in {}", path.display()),
            "run `vg setup` in the project folder",
        ),
        Some(command) if !runnable(command) => report.fail(
            &format!("the `vg` MCP server runs `{command}`, which does not exist"),
            "run `vg setup` in the project folder",
        ),
        Some(_) => report.ok("MCP server is set"),
    }
}

/// The model server is needed only for `vg build`, so its problems are warnings.
fn check_models(report: &mut Report, store: &Store) {
    let config = match store.config() {
        Ok(config) => config,
        Err(err) => {
            report.fail(
                &format!("the configuration cannot be read: {err}"),
                "repair .vg/config.toml, or delete it and run `vg setup`",
            );
            return;
        }
    };
    if on_path(&config.models.server_command).is_none() {
        report.warn(
            &format!(
                "`{}` is not on PATH (needed only for `vg build`)",
                config.models.server_command
            ),
            "install the model server, or set `models.server_command` in .vg/config.toml",
        );
    }
    match vg_build::served_models(&config.model.base_url, Duration::from_secs(3)) {
        Err(err) => report.warn(
            &format!("the model server does not answer (needed only for `vg build`): {err}"),
            "start it in another terminal with `vg models start`",
        ),
        Ok(served) => {
            report.ok(&format!(
                "model server answers at {}",
                config.model.base_url
            ));
            for (role, model) in [
                ("chat", &config.model.chat_model),
                ("embedding", &config.model.embed_model),
            ] {
                if served.iter().any(|name| name == model) {
                    report.ok(&format!("{role} model {model} is available"));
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

pub(crate) fn doctor(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = project_dir(explicit)?;
    let store = project::open(Some(&dir), None)?;
    let mut report = Report::default();
    println!("project: {}", dir.display());
    check_binary(&mut report);
    check_ontology(&mut report, &store);
    check_hooks(&mut report, &dir);
    check_mcp(&mut report, &dir);
    check_models(&mut report, &store);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    anyhow::ensure!(report.failed == 0, "{} check(s) failed", report.failed);
    Ok(())
}
