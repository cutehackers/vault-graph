//! Repeated tasks of the workspace. Run with `cargo xtask <task>`.
//!
//! - `ci`: fmt check, clippy with warnings as errors, tests, license check.
//! - `measure`: times the PreToolUse hook of the release binary.
//! - `schema`: rewrites `docs/schema/extraction.schema.json` from the Rust type.
//! - `install`: builds the release binary and installs it as `vg`. The older
//!   Python `vg` becomes `vg-py`, and the settings that named it follow.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail, ensure};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_owned)
}

fn run(program: &str, args: &[&str]) -> anyhow::Result<()> {
    println!("$ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(root())
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    ensure!(status.success(), "{program} {} failed", args.join(" "));
    Ok(())
}

fn ci() -> anyhow::Result<()> {
    run("cargo", &["fmt", "--all", "--check"])?;
    run(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run("cargo", &["test", "--workspace"])?;
    run("cargo", &["deny", "check"])?;
    schema(true)
}

fn schema(check_only: bool) -> anyhow::Result<()> {
    let path = root().join("docs/schema/extraction.schema.json");
    let mut text = serde_json::to_string_pretty(&vg_model::extraction_schema())?;
    text.push('\n');
    if check_only {
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        ensure!(
            current == text,
            "{} is stale. Run `cargo xtask schema`.",
            path.display()
        );
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, text)?;
    println!("wrote {}", path.display());
    Ok(())
}

/// Times the whole hook process, which is what Claude Code waits for:
/// process start, reading the originals, building the query copy, validation,
/// writing the log line.
fn measure() -> anyhow::Result<()> {
    const RULES: usize = 200;
    const RUNS: usize = 30;
    const LIMIT: Duration = Duration::from_millis(300);

    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = root().join("target/release/vg");
    let project = std::env::temp_dir().join(format!("vg-measure-{}", std::process::id()));
    let ontology = project.join(".vg/ontology");
    std::fs::create_dir_all(&ontology)?;
    let header = vg_model::vocab::HEADER;
    let mut actions = String::from(header);
    let mut rules = String::from(header);
    for i in 0..RULES {
        actions.push_str(&format!(
            "<urn:vg:action:a{i}> a vg:Action ; rdfs:label \"action {i}\" ; vg:tool \"Bash\" ; vg:field \"command\" ; vg:pattern \"tool{i}\\\\s+(?P<target>\\\\S+)\" .\n"
        ));
        rules.push_str(&format!(
            "<urn:vg:rule:r{i}> a sh:NodeShape, vg:Rule ; vg:statement \"rule {i}\" ; sh:targetClass <urn:vg:action:a{i}> ; sh:not [ sh:property [ sh:path <urn:vg:param:target> ; sh:minCount 1 ; sh:in ( \"main\" ) ] ] .\n"
        ));
    }
    std::fs::write(ontology.join("actions.ttl"), actions)?;
    std::fs::write(ontology.join("rules.ttl"), rules)?;
    std::fs::write(ontology.join("terms.ttl"), header)?;
    std::fs::write(ontology.join("facts.ttl"), header)?;

    for (name, command, expect_deny) in [
        ("deny", "tool137 main", true),
        ("allow, action matched", "tool137 dev", false),
        ("allow, no action", "ls -la", false),
    ] {
        let input = serde_json::json!({
            "session_id": "measure", "cwd": project, "tool_name": "Bash",
            "tool_input": { "command": command },
        })
        .to_string();
        let once = || -> anyhow::Result<Duration> {
            let start = Instant::now();
            let mut child = Command::new(&vg)
                .args(["hook", "pre-tool"])
                .env("VG_PERSONAL_DIR", project.join("none"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            child
                .stdin
                .take()
                .context("no stdin")?
                .write_all(input.as_bytes())?;
            let output = child.wait_with_output()?;
            let elapsed = start.elapsed();
            let denied = String::from_utf8_lossy(&output.stdout).contains("\"deny\"");
            ensure!(denied == expect_deny, "unexpected verdict for `{command}`");
            Ok(elapsed)
        };
        // The first run of a freshly built binary is slower: the operating
        // system checks a new executable once. It is reported but not judged.
        let first = once()?;
        let mut times = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            times.push(once()?);
        }
        times.sort();
        let median = times[RUNS / 2];
        let worst = times[RUNS - 1];
        println!(
            "{name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, {RULES} rules"
        );
        if worst >= LIMIT {
            bail!("a check took {worst:?}, the limit is {LIMIT:?}");
        }
    }
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

/// The text `vg --version` prints only for this engine.
const ENGINE_MARK: &str = "vault-graph engine";

fn is_engine(binary: &Path) -> bool {
    Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(ENGINE_MARK))
}

/// Moves a `vg` that is not this engine out of the way as `vg-py`.
/// Returns true when it moved one.
fn rename_old_vg(bin: &Path) -> anyhow::Result<bool> {
    let vg = bin.join("vg");
    let old = bin.join("vg-py");
    if std::fs::symlink_metadata(&vg).is_err() || is_engine(&vg) {
        return Ok(false);
    }
    ensure!(
        std::fs::symlink_metadata(&old).is_err(),
        "{} is not this engine, and {} already exists. Remove one of them and run again.",
        vg.display(),
        old.display()
    );
    std::fs::rename(&vg, &old)
        .with_context(|| format!("cannot rename {} to {}", vg.display(), old.display()))?;
    println!("renamed the old {} to {}", vg.display(), old.display());
    Ok(true)
}

/// The vault-builder hooks read the path of the Python tool from this file.
fn repoint_vault_hooks(home: &Path, vg: &Path, old: &Path) -> anyhow::Result<()> {
    let path = home.join(".claude/vault-builder/vault-hooks.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut value: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if value["vg"].as_str() != vg.to_str() {
        return Ok(());
    }
    value["vg"] = serde_json::json!(old);
    let mut out = serde_json::to_string_pretty(&value)?;
    out.push('\n');
    let temp = path.with_extension("json.vg-tmp");
    std::fs::write(&temp, out)?;
    std::fs::rename(&temp, &path)?;
    println!("{} now names {}", path.display(), old.display());
    Ok(())
}

/// Registers user-scope MCP servers that started the Python tool again, with
/// its new name. Uses the `claude` command, never edits its file directly.
fn repoint_user_mcp(home: &Path, vg: &Path, old: &Path) -> anyhow::Result<()> {
    let Ok(text) = std::fs::read_to_string(home.join(".claude.json")) else {
        return Ok(());
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(());
    };
    let Some(servers) = value["mcpServers"].as_object() else {
        return Ok(());
    };
    for (name, server) in servers {
        if server["command"].as_str() != vg.to_str() {
            continue;
        }
        let args: Vec<&str> = server["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .collect();
        let old_text = old.display().to_string();
        let mut add = vec![
            "mcp",
            "add",
            "--scope",
            "user",
            name.as_str(),
            "--",
            &old_text,
        ];
        add.extend(&args);
        let removed = Command::new("claude")
            .args(["mcp", "remove", "--scope", "user", name.as_str()])
            .status();
        if removed.is_ok_and(|status| status.success())
            && Command::new("claude")
                .args(&add)
                .status()
                .is_ok_and(|s| s.success())
        {
            println!("user MCP server `{name}` now runs {old_text}");
        } else {
            println!(
                "could not change the user MCP server `{name}`. Run:\n  claude mcp remove --scope user {name}\n  claude {}",
                add.join(" ")
            );
        }
    }
    Ok(())
}

/// Installs the release binary as `vg` in `$VG_INSTALL_DIR` or `~/.local/bin`.
fn install() -> anyhow::Result<()> {
    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let bin =
        std::env::var_os("VG_INSTALL_DIR").map_or_else(|| home.join(".local/bin"), PathBuf::from);
    std::fs::create_dir_all(&bin)?;
    let vg = bin.join("vg");
    let old = bin.join("vg-py");

    if rename_old_vg(&bin)? {
        repoint_vault_hooks(&home, &vg, &old)?;
        repoint_user_mcp(&home, &vg, &old)?;
    }
    // Copy next to the target first, so a running `vg` is replaced in one step.
    let temp = bin.join(".vg-installing");
    std::fs::copy(root().join("target/release/vg"), &temp)?;
    std::fs::rename(&temp, &vg)?;
    ensure!(is_engine(&vg), "{} does not run", vg.display());
    println!("installed {}", vg.display());

    let on_path = std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir == bin));
    if !on_path {
        println!(
            "{} is not on PATH. Add it to your shell profile.",
            bin.display()
        );
    }
    println!("Next: run `vg setup` in a project folder, then `vg doctor`.");
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("ci") => ci(),
        Some("measure") => measure(),
        Some("schema") => schema(false),
        Some("install") => install(),
        other => bail!("unknown task {other:?}. Tasks: ci, measure, schema, install"),
    }
}
