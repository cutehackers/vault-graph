//! `vg setup` connects a project to Claude Code. `vg doctor` checks the result.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use serde_json::{Map, Value, json};
use vg_build::RuleTester as _;
use vg_model::Published;
use vg_store::{OriginalProblem, Store};

use crate::project;
use crate::tester::GateTester;

/// The one line that installs the engine.
pub(crate) const INSTALL_LINE: &str = "curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh";

/// Where `vg doctor` looks for newer releases. `VG_RELEASES_URL` overrides it.
const RELEASES_URL: &str =
    "https://api.github.com/repos/cutehackers/vault-graph/releases?per_page=30";
/// Release tags of the engine start with this. The repository also holds
/// releases of the Python tool.
const TAG_PREFIX: &str = "engine-v";

/// The hooks: Claude Code event, the `vg hook` argument, and whether the
/// event needs a tool matcher.
const HOOKS: [(&str, &str, bool); 4] = [
    ("SessionStart", "session-start", false),
    ("UserPromptSubmit", "prompt", false),
    ("PreToolUse", "pre-tool", true),
    ("Stop", "stop", false),
];

pub(crate) fn project_dir(explicit: Option<&Path>) -> anyhow::Result<PathBuf> {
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

/// The shell text of one hook.
///
/// The shared form runs `vg` from PATH, so the same settings file works for
/// every teammate. On a machine without the engine it does nothing: Claude
/// Code is not blocked, and the session start says once how to install it.
/// The absolute form names this binary and works on this machine only.
fn hook_command(kind: &str, absolute: Option<&Path>) -> String {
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

/// True when a hook command line runs `vg hook <kind>`, whatever the path of `vg` is.
fn is_vg_hook(command: &str, kind: &str) -> bool {
    let wanted = format!("vg hook {kind}");
    command.match_indices(&wanted).any(|(at, _)| {
        let before = command[..at].chars().next_back();
        let after = command[at + wanted.len()..].chars().next();
        before.is_none_or(|ch| ch == ' ' || ch == '/') && after.is_none_or(|ch| ch == ' ')
    })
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
    absolute: Option<&Path>,
    file: &Path,
) -> anyhow::Result<()> {
    let hooks = object(settings, "hooks", file)?;
    for (event, kind, needs_matcher) in HOOKS {
        let command = hook_command(kind, absolute);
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

fn merge_mcp(
    config: &mut Map<String, Value>,
    absolute: Option<&Path>,
    file: &Path,
) -> anyhow::Result<()> {
    let command = absolute.map_or_else(|| "vg".to_owned(), |binary| binary.display().to_string());
    object(config, "mcpServers", file)?.insert(
        "vg".to_owned(),
        json!({ "command": command, "args": ["mcp"] }),
    );
    Ok(())
}

pub(crate) fn setup(explicit: Option<&Path>, absolute: bool) -> anyhow::Result<()> {
    let dir = project_dir(explicit)?;
    let binary = if absolute { Some(this_binary()?) } else { None };
    let settings_path = dir.join(".claude").join("settings.json");
    let mcp_path = dir.join(".mcp.json");

    // Read both files before writing anything, so a broken file stops the
    // whole setup instead of leaving it half done.
    let mut settings = read_json(&settings_path)?;
    let mut mcp = read_json(&mcp_path)?;
    merge_hooks(&mut settings, binary.as_deref(), &settings_path)?;
    merge_mcp(&mut mcp, binary.as_deref(), &mcp_path)?;

    let store = Store::open(&dir);
    store.init()?;
    println!("ontology folder: {}", store.root().display());
    write_json(&settings_path, settings)?;
    println!("hooks: {}", settings_path.display());
    write_json(&mcp_path, mcp)?;
    println!("MCP server: {}", mcp_path.display());
    setup_subfolder(explicit, &dir, binary.as_deref())?;
    if absolute {
        println!("\nThese settings name the vg of this machine. Do not commit them for a team.");
    } else {
        println!(
            "\nTo share with your team, commit `.vg/`, `.claude/settings.json` and `.mcp.json`. \
Teammates then only install vg."
        );
    }
    println!(
        "\nNext:\n  1. Restart Claude Code in this folder and allow the `vg` MCP server when it asks.\n  \
2. Tell Claude a rule in your own words.\n  \
3. Run `vg doctor` when something does not work."
    );
    Ok(())
}

/// Claude Code reads `.claude/settings.json` only from the folder a session
/// starts in, never from a folder above it. So when `vg setup` runs in a
/// subfolder of the project, that folder gets the same hooks and MCP entry.
/// The hooks find `.vg` in the folders above by themselves.
fn setup_subfolder(
    explicit: Option<&Path>,
    project: &Path,
    binary: Option<&Path>,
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

/// Collects the lines of `vg doctor` and remembers whether anything failed.
#[derive(Default)]
pub(crate) struct Report {
    pub(crate) failed: usize,
    pub(crate) warned: usize,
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
            &format!("install again: {INSTALL_LINE}. It renames the old Python `vg` to `vg-py`."),
        ),
        None => report.warn(
            "`vg` is not on PATH",
            &format!("install it: {INSTALL_LINE}. Then put ~/.local/bin on PATH. Until then the shared hooks do nothing."),
        ),
    }
}

/// Text with whitespace squeezed and letter case removed, for finding a quote.
fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What a merge can leave in the original files.
fn check_merge_leftovers(report: &mut Report, store: &Store) {
    let problems = match store.original_problems() {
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

/// The ontology part of `vg doctor`, which is also all of `vg verify`.
pub(crate) fn check_ontology(report: &mut Report, store: &Store, dir: &Path) {
    if !store.exists() {
        report.fail(
            &format!("no ontology folder at {}", store.root().display()),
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
        // The merge check above already said what is wrong and how to repair it.
        Err(_) if report.failed > failed_before => return,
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
    if let Some(line) = vg_verify::written_by_hand(&ontology.rules_ttl) {
        let shown: String = line.chars().take(80).collect();
        report.warn(
            &format!(
                "rules.ttl holds a rule that vg did not write, starting at `{shown}`. It still blocks, but because of it every check reads all rules and concepts instead of only the rules of the command, which is slower with many rules"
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
            match GateTester.blocks(action, rule, &rule.blocked_example) {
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
            if GateTester.blocks(action, rule, example) == Ok(true) {
                report.fail(
                    &format!("rule {id} blocks `{example}`, which must stay allowed"),
                    &fix,
                );
            }
        }
        if report.failed == failed_here {
            tested += 1;
        }
        // The rule keeps applying when its source sentence is gone. A person decides what to do.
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
        report.ok(&format!("{tested} rule(s) pass their own test"));
    }
}

fn check_queue(report: &mut Report, store: &Store) {
    if !store.exists() {
        return;
    }
    match store.proposals() {
        Ok(pending) if pending.is_empty() => report.ok("nothing waits for review"),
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

/// Numbers of a version text such as `0.2.1`, for comparing.
fn version_numbers(text: &str) -> Vec<u64> {
    text.split('.')
        .map(|part| part.trim().parse().unwrap_or(0))
        .collect()
}

/// Says when a newer release exists. Says nothing when the network or the
/// answer is not usable: a doctor that fails offline would be noise.
fn check_update(report: &mut Report) {
    if std::env::var_os("VG_NO_UPDATE_CHECK").is_some() {
        return;
    }
    let url = std::env::var("VG_RELEASES_URL").unwrap_or_else(|_| RELEASES_URL.to_owned());
    // The engine is built without a TLS library, and the releases are
    // behind https. `curl` is part of macOS and is what the installer uses.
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
        .max_by_key(|version| version_numbers(version));
    match newest {
        Some(newest) if version_numbers(newest) > version_numbers(current) => report.warn(
            &format!("vg {newest} is out, and this is {current}"),
            &format!("update with: {INSTALL_LINE}"),
        ),
        Some(_) => report.ok(&format!("vg {current} is the newest release")),
        None => {}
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
            Some(command)
                if !command.contains("command -v vg") && !runnable(program_of(command)) =>
            {
                report.fail(
                    &format!(
                        "the {event} hook runs `{}`, which does not exist",
                        program_of(command)
                    ),
                    "run `vg setup` in the project folder",
                );
            }
            Some(_) => report.ok(&format!("{event} hook is set")),
        }
    }
}

/// A hook on the `Elicitation` event can answer the dialog in which vg asks
/// the user to confirm an approval, so that the user never sees it.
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
    check_update(&mut report);
    check_ontology(&mut report, &store, &dir);
    check_queue(&mut report, &store);
    check_hooks(&mut report, &dir);
    check_dialog_hooks(&mut report, &dir);
    check_mcp(&mut report, &dir);
    check_models(&mut report, &store);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    anyhow::ensure!(report.failed == 0, "{} check(s) failed", report.failed);
    Ok(())
}
