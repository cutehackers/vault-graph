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
    check_own_specs()?;
    run("cargo", &["deny", "check"])?;
    write_schema(true)
}

fn check_own_specs() -> anyhow::Result<()> {
    let Some(project) = find_root().parent().map(Path::to_owned) else {
        return Ok(());
    };
    if !project.join(".vg").is_dir() {
        println!("self-check skipped: this checkout has no .vg folder");
        return Ok(());
    }
    let project = project.to_string_lossy().into_owned();
    run(
        "cargo",
        &[
            "run",
            "--quiet",
            "-p",
            "vg-cli",
            "--",
            "verify",
            "--project",
            &project,
        ],
    )
}

fn write_schema(check_only: bool) -> anyhow::Result<()> {
    let folder = find_root().join("docs/schema");
    let schemas = [
        ("graph.schema.json", vg_model::make_graph_schema()),
        ("rules.schema.json", vg_model::make_rule_schema()),
        (
            "spec-export.schema.json",
            vg_model::make_spec_export_schema(),
        ),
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

const RUNS: usize = 30;
const WORST_LIMIT: Duration = Duration::from_millis(300);
const MEDIAN_LIMIT: Duration = Duration::from_millis(10);

fn run_hook(
    vg: &Path,
    project: &Path,
    hook: &str,
    input: &str,
) -> anyhow::Result<(Duration, String)> {
    let start = Instant::now();
    let mut child = Command::new(vg)
        .args(["hook", hook])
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
    ensure!(output.status.success(), "vg hook {hook} failed");
    Ok((
        elapsed,
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

fn time_runs(
    mut once: impl FnMut(usize) -> anyhow::Result<Duration>,
) -> anyhow::Result<(Duration, Duration, Duration)> {
    let first = once(0)?;
    let mut times = Vec::with_capacity(RUNS);
    for run in 1..=RUNS {
        times.push(once(run)?);
    }
    times.sort();
    Ok((first, times[RUNS / 2], times[RUNS - 1]))
}

fn measure_bash(vg: &Path) -> anyhow::Result<()> {
    const RULES: usize = 200;
    const FACTS: usize = 300;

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
        let (first, median, worst) = time_runs(|_| {
            let (elapsed, stdout) = run_hook(vg, &project, "pre-tool", &input)?;
            let denied = stdout.contains("\"deny\"");
            ensure!(denied == expect_deny, "unexpected verdict for `{command}`");
            Ok(elapsed)
        })?;
        println!(
            "{name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, {RULES} rules, {FACTS} facts"
        );
        if worst >= WORST_LIMIT {
            bail!("a check took {worst:?}, the limit is {WORST_LIMIT:?}");
        }
    }
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

fn write_memories(ontology: &Path, count: usize) -> anyhow::Result<()> {
    let header = vg_model::vocab::HEADER;
    let mut terms = String::from(header);
    let mut facts = String::from(header);
    for i in 0..count {
        terms.push_str(&format!(
            "<urn:vg:term:billing-api-{i}> a vg:Term ; rdfs:label \"billing-api-{i}\" .\n"
        ));
        let next = (i + 1) % count;
        facts.push_str(&format!(
            "# vg:begin <urn:vg:fact:f{i}>\n<urn:vg:term:billing-api-{i}> <urn:vg:rel:uses> <urn:vg:term:billing-api-{next}> .\n<urn:vg:fact:f{i}> a vg:Fact ; vg:statement \"billing-api-{i} uses billing-api-{next}\" ; vg:subject <urn:vg:term:billing-api-{i}> ; vg:predicate \"uses\" ; vg:object <urn:vg:term:billing-api-{next}> ; vg:sourceKind \"document\" ; vg:source \"docs/services.md\" ; vg:quote \"billing-api-{i} uses billing-api-{next}.\" .\n# vg:end <urn:vg:fact:f{i}>\n"
        ));
    }
    std::fs::write(ontology.join("terms.ttl"), terms)?;
    std::fs::write(ontology.join("facts.ttl"), facts)?;
    Ok(())
}

fn write_intent(vg: &Path, project: &Path, count: usize) -> anyhow::Result<()> {
    let spec = "2026-12-10-measure";
    let mut blocks = Vec::with_capacity(count * 2);
    let mut links = String::from("vg-intent-links 1 measure\n");
    for i in 0..count {
        let place = format!("services/billing-api-{i}/src/lib.rs");
        for (kind, at) in [("I", Some(place.as_str())), ("D", None)] {
            let fields: Vec<serde_json::Value> = at
                .map(|at| serde_json::json!({ "name": "at", "value": at, "line": 3 }))
                .into_iter()
                .collect();
            blocks.push(serde_json::json!({
                "id": format!("{kind}{}", i + 1), "kind": kind,
                "title": format!("billing-api-{i} keeps promise {kind}"),
                "text": "body", "file": "docs/specs/measure/spec.html", "line": 2,
                "hash": "aa", "fields": fields,
            }));
        }
        links.push_str(&format!("urn:vg:intent:{spec}-d{}\t{place}\n", i + 1));
    }
    let export = serde_json::json!({
        "format": 1, "spec": spec, "file": "docs/specs/measure/spec.html", "blocks": blocks,
    });
    let input = project.join("measure-export.json");
    std::fs::write(&input, export.to_string())?;
    let status = Command::new(vg)
        .args(["intent", "import"])
        .arg(&input)
        .current_dir(project)
        .stdout(Stdio::null())
        .status()?;
    ensure!(status.success(), "vg intent import failed");
    std::fs::remove_file(&input)?;
    std::fs::create_dir_all(project.join(".vg/cache"))?;
    std::fs::write(project.join(".vg/cache/intent-links"), links)?;
    Ok(())
}

fn make_evidence_line(index: usize) -> String {
    format!("pub fn bill_{index}() {{}}")
}

fn write_trace_links(project: &Path, count: usize) -> anyhow::Result<()> {
    let spec = "2026-12-10-measure";
    let mut links = Vec::with_capacity(count);
    for i in 0..count {
        let place = format!("services/billing-api-{i}/src/lib.rs");
        links.push(vg_model::TraceLink {
            item: vg_model::IntentId::make(spec, &format!("I{}", i + 1))?,
            place: place.clone(),
            file: place,
            evidence_line: make_evidence_line(i),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        });
    }
    let folder = project.join(".vg/ontology/trace");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(
        folder.join(format!("{spec}.ttl")),
        vg_model::trace::write_trace_file(&links),
    )?;
    Ok(())
}

fn make_read_input(project: &Path, session: &str, path: &str) -> String {
    serde_json::json!({
        "session_id": session, "cwd": project, "tool_name": "Read",
        "tool_input": { "file_path": path },
    })
    .to_string()
}

fn has_context(stdout: &str) -> bool {
    stdout.contains("additionalContext")
}

fn is_ignored_by_git(project: &Path, path: &Path) -> anyhow::Result<bool> {
    let status = Command::new("git")
        .args(["check-ignore", "--quiet"])
        .arg(path)
        .current_dir(project)
        .status()
        .context("cannot run git")?;
    Ok(status.success())
}

fn measure_file_open(vg: &Path) -> anyhow::Result<()> {
    const TERMS: usize = 5_000;
    const MEMORIES: usize = TERMS * 2;
    const SPEC_ITEMS: usize = TERMS * 2;
    const NAMED: &str = "services/billing-api-137/src/lib.rs";
    const TOLD: &str = "billing-api-137 uses billing-api-138";

    let project = std::env::temp_dir().join(format!("vg-measure-files-{}", std::process::id()));
    std::fs::create_dir_all(&project)?;
    let status = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&project)
        .status()
        .context("cannot run git")?;
    ensure!(status.success(), "git init failed");
    let status = Command::new(vg)
        .arg("init")
        .current_dir(&project)
        .stdout(Stdio::null())
        .status()?;
    ensure!(status.success(), "vg init failed");
    write_memories(&project.join(".vg/ontology"), TERMS)?;
    write_intent(vg, &project, TERMS)?;
    write_trace_links(&project, TERMS)?;
    let named = project.join(NAMED);
    if let Some(folder) = named.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let recorded = "recorded line";
    std::fs::write(&named, format!("{}\n", make_evidence_line(137)))?;

    let start = serde_json::json!({ "session_id": "measure-start", "cwd": project }).to_string();
    run_hook(vg, &project, "session-start", &start)?;
    let index = project.join(".vg/cache/file-index");
    ensure!(index.exists(), "session-start wrote no {}", index.display());

    let (_, told) = run_hook(
        vg,
        &project,
        "pre-tool",
        &make_read_input(&project, "measure-told", NAMED),
    )?;
    ensure!(
        has_context(&told) && told.contains(TOLD),
        "the first Read of {NAMED} told nothing"
    );
    ensure!(
        told.contains("invariant I138") && told.contains("decision D138"),
        "the first Read of {NAMED} told no spec items: {told}"
    );
    ensure!(
        !told.contains(recorded),
        "the first Read of {NAMED} told a recorded line that is still in the file: {told}"
    );

    let cases: [(&str, &str, bool); 3] = [
        ("nothing named", "docs/notes/readme.md", false),
        ("first told", NAMED, true),
        ("already told", NAMED, false),
    ];
    for (name, path, expect_context) in cases {
        let (first, median, worst) = time_runs(|run| {
            let session = match name {
                "first told" => format!("measure-first-{run}"),
                "already told" => "measure-told".to_owned(),
                _ => "measure-nothing".to_owned(),
            };
            let (elapsed, stdout) = run_hook(
                vg,
                &project,
                "pre-tool",
                &make_read_input(&project, &session, path),
            )?;
            ensure!(
                has_context(&stdout) == expect_context,
                "unexpected answer for `{name}`: {stdout}"
            );
            ensure!(
                !expect_context || stdout.contains(TOLD),
                "`{name}` told the wrong facts: {stdout}"
            );
            ensure!(
                !stdout.contains(recorded),
                "`{name}` told a recorded line that is still in the file: {stdout}"
            );
            Ok(elapsed)
        })?;
        println!(
            "file open, {name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, {MEMORIES} memories ({TERMS} terms, {TERMS} facts), {SPEC_ITEMS} spec items ({TERMS} observed links, {TERMS} trace links)"
        );
        if median > MEDIAN_LIMIT {
            bail!("a file open took {median:?} at the median, the limit is {MEDIAN_LIMIT:?}");
        }
        if worst >= WORST_LIMIT {
            bail!("a file open took {worst:?}, the limit is {WORST_LIMIT:?}");
        }
    }
    ensure!(index.exists(), "the file index is gone after measuring");
    ensure!(
        is_ignored_by_git(&project, &index)?,
        "git does not ignore {}",
        index.display()
    );
    println!(
        "file index: {} exists and git ignores it",
        index.strip_prefix(&project)?.display()
    );
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

const SESSION_START_LIMIT: Duration = Duration::from_millis(50);
const RECORDER_WAIT: Duration = Duration::from_secs(30);

fn run_git(project: &Path, args: &[&str]) -> anyhow::Result<String> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=measure",
            "-c",
            "user.email=measure@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(project)
        .output()
        .context("cannot run git")?;
    ensure!(
        output.status.success(),
        "git {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn run_vg(vg: &Path, project: &Path, args: &[&str]) -> anyhow::Result<()> {
    let output = Command::new(vg)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("none"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .output()?;
    ensure!(
        output.status.success(),
        "vg {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn read_trace_cache(project: &Path, name: &str) -> String {
    std::fs::read_to_string(project.join(".vg/cache").join(name)).unwrap_or_default()
}

fn has_recorded(project: &Path, commit: &str) -> bool {
    read_trace_cache(project, "trace-status").contains("state done")
        && read_trace_cache(project, "trace-tip").contains(&format!("commit {commit}"))
}

fn wait_for_recorder(project: &Path, commit: &str) -> anyhow::Result<()> {
    let start = Instant::now();
    while !has_recorded(project, commit) {
        ensure!(
            start.elapsed() < RECORDER_WAIT,
            "the recorder did not record {commit} within {RECORDER_WAIT:?}: {}",
            read_trace_cache(project, "trace-status")
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn write_trace_project(vg: &Path, project: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(project.join("src"))?;
    run_git(project, &["init", "--quiet", "-b", "main"])?;
    run_vg(vg, project, &["init"])?;
    std::fs::write(project.join("src/refund.rs"), "pub fn validate() {}\n")?;
    let export = serde_json::json!({
        "format": 1, "spec": "2026-12-11-measure", "file": "docs/specs/measure/spec.html",
        "blocks": [{
            "id": "D1", "kind": "D", "title": "refunds are validated", "text": "body",
            "file": "docs/specs/measure/spec.html", "line": 2, "hash": "aa",
            "fields": [{ "name": "at", "value": "src/refund.rs#validate", "line": 3 }],
        }],
    });
    let input = project.join("measure-export.json");
    std::fs::write(&input, export.to_string())?;
    run_vg(vg, project, &["intent", "import", "measure-export.json"])?;
    std::fs::remove_file(&input)?;
    run_git(project, &["add", "-A"])?;
    run_git(project, &["commit", "--quiet", "-m", "start"])?;
    run_vg(vg, project, &["setup", "--branch", "main"])?;
    let config = std::fs::read_to_string(project.join(".vg/config.toml"))?;
    ensure!(
        config.contains("[trace]") && config.contains("branch = \"main\""),
        "vg setup wrote no record branch: {config}"
    );
    run_vg(vg, project, &["trace", "record"])?;
    let tip = run_git(project, &["rev-parse", "main"])?;
    ensure!(
        has_recorded(project, &tip),
        "vg trace record left no trace-tip for {tip}"
    );
    Ok(())
}

fn measure_session_start(vg: &Path) -> anyhow::Result<()> {
    let project = std::env::temp_dir().join(format!("vg-measure-trace-{}", std::process::id()));
    std::fs::remove_dir_all(&project).ok();
    write_trace_project(vg, &project)?;
    let start = serde_json::json!({ "session_id": "measure-start", "cwd": project }).to_string();

    let (first, median, worst) = time_runs(|_| {
        let before = read_trace_cache(&project, "trace-status");
        let (elapsed, _) = run_hook(vg, &project, "session-start", &start)?;
        ensure!(
            read_trace_cache(&project, "trace-status") == before,
            "session-start started the recorder although the tip did not move"
        );
        Ok(elapsed)
    })?;
    report_session_start("tip unchanged", (first, median, worst));
    check_session_start("tip unchanged", median)?;

    let recorded_before = read_trace_cache(&project, "trace-tip");
    run_git(
        &project,
        &["commit", "--quiet", "--allow-empty", "-m", "move"],
    )?;
    let tip = run_git(&project, &["rev-parse", "main"])?;
    run_hook(vg, &project, "session-start", &start)?;
    wait_for_recorder(&project, &tip)?;
    let (first, median, worst) = time_runs(|_| {
        std::fs::write(project.join(".vg/cache/trace-tip"), &recorded_before)?;
        let (elapsed, _) = run_hook(vg, &project, "session-start", &start)?;
        wait_for_recorder(&project, &tip)?;
        Ok(elapsed)
    })?;
    report_session_start("tip moved", (first, median, worst));
    check_session_start("tip moved", median)?;

    let (first, median, worst) = time_runs(|run| {
        run_git(
            &project,
            &[
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                &format!("move {run}"),
            ],
        )?;
        let tip = run_git(&project, &["rev-parse", "main"])?;
        let (elapsed, _) = run_hook(vg, &project, "session-start", &start)?;
        wait_for_recorder(&project, &tip)?;
        Ok(elapsed)
    })?;
    report_session_start(
        "tip moved by a new commit, spec links read again",
        (first, median, worst),
    );
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

fn report_session_start(name: &str, (first, median, worst): (Duration, Duration, Duration)) {
    println!(
        "session start, {name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, whole hook, one intent item"
    );
}

fn check_session_start(name: &str, median: Duration) -> anyhow::Result<()> {
    if median > SESSION_START_LIMIT {
        bail!(
            "a session start ({name}) took {median:?} at the median, the limit is {SESSION_START_LIMIT:?}"
        );
    }
    Ok(())
}

fn measure() -> anyhow::Result<()> {
    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = find_root().join("target/release/vg");
    measure_bash(&vg)?;
    measure_file_open(&vg)?;
    measure_session_start(&vg)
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
