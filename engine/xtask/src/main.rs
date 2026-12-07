//! Repeated tasks of the workspace. Run with `cargo xtask <task>`.
//!
//! - `ci`: fmt check, clippy with warnings as errors, tests, license check.
//! - `measure`: times the PreToolUse hook of the release binary.
//! - `schema`: rewrites `docs/schema/extraction.schema.json` from the Rust type.
//! - `install`: builds the release binary and installs it as `vg`. The older
//!   Python `vg` becomes `vg-py`, and the settings that named it follow.
//! - `dist`: builds the release binary and packs it as the release asset in
//!   `target/dist`, with its checksum file. The release workflow runs this.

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
    // Rules stand between the markers the engine writes, as published rules do.
    for i in 0..RULES {
        actions.push_str(&format!(
            "<urn:vg:action:a{i}> a vg:Action ; rdfs:label \"action {i}\" ; vg:tool \"Bash\" ; vg:field \"command\" ; vg:pattern \"tool{i}\\\\s+(?P<target>\\\\S+)\" .\n"
        ));
        rules.push_str(&format!(
            "# vg:begin <urn:vg:rule:r{i}>\n<urn:vg:rule:r{i}> a sh:NodeShape, vg:Rule ; vg:statement \"rule {i}\" ; sh:targetClass <urn:vg:action:a{i}> ; sh:not [ sh:property [ sh:path <urn:vg:param:target> ; sh:minCount 1 ; sh:in ( \"main\" ) ] ] .\n# vg:end <urn:vg:rule:r{i}>\n"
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

/// Builds the release binary and lets it install itself as `vg`.
fn install() -> anyhow::Result<()> {
    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = root().join("target/release/vg");
    let status = Command::new(&vg).arg("install").status()?;
    ensure!(status.success(), "{} install failed", vg.display());
    Ok(())
}

/// Name of the release asset. `install.sh` downloads this name.
const ASSET: &str = "vg-aarch64-apple-darwin.tar.gz";

/// Packs the release binary and writes its SHA-256 next to it.
fn dist() -> anyhow::Result<()> {
    ensure!(
        cfg!(all(target_os = "macos", target_arch = "aarch64")),
        "the release asset is built only on a Mac with Apple Silicon"
    );
    run(
        "cargo",
        &["build", "--release", "--locked", "--package", "vg-cli"],
    )?;
    let out = root().join("target/dist");
    std::fs::create_dir_all(&out)?;
    let asset = out.join(ASSET);
    let status = Command::new("tar")
        .args(["-czf"])
        .arg(&asset)
        .arg("-C")
        .arg(root().join("target/release"))
        .arg("vg")
        .status()
        .context("cannot run tar")?;
    ensure!(status.success(), "tar failed");
    let sum = Command::new("shasum")
        .args(["-a", "256", ASSET])
        .current_dir(&out)
        .output()
        .context("cannot run shasum")?;
    ensure!(sum.status.success(), "shasum failed");
    std::fs::write(out.join(format!("{ASSET}.sha256")), &sum.stdout)?;
    let version = Command::new(root().join("target/release/vg"))
        .arg("--version")
        .output()?;
    print!("{}", String::from_utf8_lossy(&version.stdout));
    println!("wrote {}", asset.display());
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("ci") => ci(),
        Some("measure") => measure(),
        Some("schema") => schema(false),
        Some("install") => install(),
        Some("dist") => dist(),
        other => bail!("unknown task {other:?}. Tasks: ci, measure, schema, install, dist"),
    }
}
