mod comments;
mod names;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail, ensure};

fn find_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_owned)
}

fn run(program: &str, args: &[&str]) -> anyhow::Result<()> {
    println!("$ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(find_root())
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    ensure!(status.success(), "{program} {} failed", args.join(" "));
    Ok(())
}

fn list_code_folders() -> Vec<PathBuf> {
    vec![find_root().join("crates"), find_root().join("xtask")]
}

fn run_ci() -> anyhow::Result<()> {
    comments::check(&list_code_folders())?;
    names::check(&list_code_folders())?;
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
    write_schema(true)
}

fn write_schema(check_only: bool) -> anyhow::Result<()> {
    let folder = find_root().join("docs/schema");
    let schemas = [
        ("graph.schema.json", vg_model::make_graph_schema()),
        ("rules.schema.json", vg_model::make_rule_schema()),
    ];
    for (name, schema) in schemas {
        let path = folder.join(name);
        let mut text = serde_json::to_string_pretty(&schema)?;
        text.push('\n');
        if check_only {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            ensure!(
                current == text,
                "{} is stale. Run `cargo xtask schema`.",
                path.display()
            );
            continue;
        }
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&path, text)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}

fn measure() -> anyhow::Result<()> {
    const RULES: usize = 200;
    const FACTS: usize = 300;
    const RUNS: usize = 30;
    const LIMIT: Duration = Duration::from_millis(300);

    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = find_root().join("target/release/vg");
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
            "# vg:begin <urn:vg:rule:r{i}>\n<urn:vg:rule:r{i}> a sh:NodeShape, vg:Rule ; vg:statement \"rule {i}\" ; sh:targetClass <urn:vg:action:a{i}> ; sh:not [ sh:property [ sh:path <urn:vg:param:target> ; sh:minCount 1 ; sh:in ( \"main\" ) ] ] .\n# vg:end <urn:vg:rule:r{i}>\n"
        ));
    }
    std::fs::write(ontology.join("actions.ttl"), actions)?;
    std::fs::write(ontology.join("rules.ttl"), rules)?;
    let mut terms = String::from(header);
    let mut facts = String::from(header);
    for i in 0..=FACTS {
        terms.push_str(&format!(
            "<urn:vg:term:part{i}> a vg:Term ; rdfs:label \"part{i}\" .\n"
        ));
    }
    for i in 0..FACTS {
        let next = i + 1;
        facts.push_str(&format!(
            "# vg:begin <urn:vg:fact:f{i}>\n<urn:vg:term:part{i}> <urn:vg:rel:uses> <urn:vg:term:part{next}> .\n<urn:vg:fact:f{i}> a vg:Fact ; vg:statement \"part{i} uses part{next}\" ; vg:subject <urn:vg:term:part{i}> ; vg:predicate \"uses\" ; vg:object <urn:vg:term:part{next}> ; vg:sourceKind \"document\" ; vg:source \"docs/parts.md\" ; vg:quote \"part{i} uses part{next}.\" .\n# vg:end <urn:vg:fact:f{i}>\n"
        ));
    }
    std::fs::write(ontology.join("terms.ttl"), terms)?;
    std::fs::write(ontology.join("facts.ttl"), facts)?;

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
        let first = once()?;
        let mut times = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            times.push(once()?);
        }
        times.sort();
        let median = times[RUNS / 2];
        let worst = times[RUNS - 1];
        println!(
            "{name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, {RULES} rules, {FACTS} facts"
        );
        if worst >= LIMIT {
            bail!("a check took {worst:?}, the limit is {LIMIT:?}");
        }
    }
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

fn install() -> anyhow::Result<()> {
    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = find_root().join("target/release/vg");
    let status = Command::new(&vg).arg("install").status()?;
    ensure!(status.success(), "{} install failed", vg.display());
    Ok(())
}

const ASSET: &str = "vg-aarch64-apple-darwin.tar.gz";

fn pack_dist() -> anyhow::Result<()> {
    ensure!(
        cfg!(all(target_os = "macos", target_arch = "aarch64")),
        "the release asset is built only on a Mac with Apple Silicon"
    );
    run(
        "cargo",
        &["build", "--release", "--locked", "--package", "vg-cli"],
    )?;
    let out = find_root().join("target/dist");
    std::fs::create_dir_all(&out)?;
    let asset = out.join(ASSET);
    let status = Command::new("tar")
        .args(["-czf"])
        .arg(&asset)
        .arg("-C")
        .arg(find_root().join("target/release"))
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
    let version = Command::new(find_root().join("target/release/vg"))
        .arg("--version")
        .output()?;
    print!("{}", String::from_utf8_lossy(&version.stdout));
    println!("wrote {}", asset.display());
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("ci") => run_ci(),
        Some("comments") => comments::check(&list_code_folders()),
        Some("names") => names::check(&list_code_folders()),
        Some("measure") => measure(),
        Some("schema") => write_schema(false),
        Some("install") => install(),
        Some("dist") => pack_dist(),
        other => {
            bail!(
                "unknown task {other:?}. Tasks: ci, comments, names, measure, schema, install, dist"
            )
        }
    }
}
