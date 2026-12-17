mod comments;
mod layers;
mod names;
mod weakening;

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
    run_with_env(program, args, &[])
}

fn run_with_env(program: &str, args: &[&str], environment: &[(&str, &str)]) -> anyhow::Result<()> {
    println!("$ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .envs(environment.iter().copied())
        .current_dir(find_root())
        .status()
        .with_context(|| format!("cannot run {program}"))?;
    ensure!(status.success(), "{program} {} failed", args.join(" "));
    Ok(())
}

fn list_code_folders() -> Vec<PathBuf> {
    vec![find_root().join("crates"), find_root().join("xtask")]
}

type StepTimings = Vec<(&'static str, Duration)>;

fn time_step(
    timings: &mut StepTimings,
    name: &'static str,
    step: impl FnOnce() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let start = Instant::now();
    let result = step();
    timings.push((name, start.elapsed()));
    result
}

fn format_timings(timings: &StepTimings) -> String {
    let mut table = String::from("| step | seconds |\n|---|---|\n");
    for (name, took) in timings {
        table.push_str(&format!("| {name} | {:.1} |\n", took.as_secs_f64()));
    }
    let total: Duration = timings.iter().map(|(_, took)| *took).sum();
    table.push_str(&format!("| total | {:.1} |\n", total.as_secs_f64()));
    table
}

fn report_timings(timings: &StepTimings) {
    let table = format_timings(timings);
    println!("\n{table}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY")
        && let Ok(mut summary) = std::fs::OpenOptions::new().append(true).open(path)
    {
        let _ = writeln!(summary, "{table}");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CiGroup {
    Lint,
    Test,
    All,
}

fn read_ci_group(name: Option<&str>) -> anyhow::Result<CiGroup> {
    match name {
        None | Some("all") => Ok(CiGroup::All),
        Some("lint") => Ok(CiGroup::Lint),
        Some("test") => Ok(CiGroup::Test),
        Some(other) => bail!("unknown group {other:?}. Groups: lint, test, all"),
    }
}

fn find_repository_root() -> PathBuf {
    find_root().parent().map_or_else(find_root, Path::to_owned)
}

fn check_layers() -> anyhow::Result<()> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .current_dir(find_root())
        .output()
        .context("cannot run cargo metadata")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    layers::check(&serde_json::from_slice(&output.stdout)?)
}

fn find_base() -> String {
    if let Ok(base) = std::env::var("VG_BASE") {
        return base;
    }
    let has_default = Command::new("git")
        .args(["rev-parse", "--verify", "--quiet", "origin/main"])
        .current_dir(find_root())
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if has_default {
        "origin/main".to_owned()
    } else {
        String::new()
    }
}

fn check_weakening() -> anyhow::Result<()> {
    let body = std::env::var("VG_PR_BODY").unwrap_or_default();
    weakening::check(&find_repository_root(), &find_base(), &body)
}

fn has_nextest() -> bool {
    Command::new("cargo")
        .args(["nextest", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

const HERMETIC_ENVIRONMENT: [(&str, &str); 2] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_SYSTEM", "/dev/null"),
];

fn run_tests() -> anyhow::Result<()> {
    if has_nextest() {
        let profile = if std::env::var_os("CI").is_some() {
            "ci"
        } else {
            "default"
        };
        run_with_env(
            "cargo",
            &[
                "nextest",
                "run",
                "--workspace",
                "--locked",
                "--profile",
                profile,
            ],
            &HERMETIC_ENVIRONMENT,
        )?;
        return run_with_env(
            "cargo",
            &["test", "--workspace", "--locked", "--doc"],
            &HERMETIC_ENVIRONMENT,
        );
    }
    println!("nextest is not installed, so cargo test runs the tests");
    run_with_env(
        "cargo",
        &["test", "--workspace", "--locked"],
        &HERMETIC_ENVIRONMENT,
    )
}

fn run_ci_steps(timings: &mut StepTimings, group: CiGroup) -> anyhow::Result<()> {
    if group != CiGroup::Test {
        time_step(timings, "layers", check_layers)?;
        time_step(timings, "weakening", check_weakening)?;
        time_step(
            timings,
            "comments",
            || comments::check(&list_code_folders()),
        )?;
        time_step(timings, "names", || names::check(&list_code_folders()))?;
        time_step(timings, "fmt", || {
            run("cargo", &["fmt", "--all", "--check"])
        })?;
        time_step(timings, "clippy", || {
            run(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
            )
        })?;
        time_step(timings, "deny", || run("cargo", &["deny", "check"]))?;
        time_step(timings, "schema", || write_schema(true))?;
    }
    if group != CiGroup::Lint {
        time_step(timings, "test", run_tests)?;
        time_step(timings, "e2e", check_hook_verdicts)?;
        time_step(timings, "own-specs", check_own_specs)?;
    }
    Ok(())
}

fn run_ci(group: CiGroup) -> anyhow::Result<()> {
    let mut timings = StepTimings::new();
    let result = run_ci_steps(&mut timings, group);
    report_timings(&timings);
    result
}

fn check_own_specs() -> anyhow::Result<()> {
    let Some(project) = find_root().parent().map(Path::to_owned) else {
        return Ok(());
    };
    if !project.join(".vg").is_dir() {
        println!("self-check skipped: this checkout has no .vg folder");
        return Ok(());
    }
    let format = std::fs::read_to_string(project.join(".vg/ontology/format")).unwrap_or_default();
    let format = format.trim();
    if format != "2" {
        let shown = if format.is_empty() { "unknown" } else { format };
        println!(
            "self-check skipped: .vg/ontology is format {shown}; format 2 migration is scheduled for Phase 4"
        );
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
        ("proposal.schema.json", vg_model::make_proposal_schema()),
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
const GATE_MEDIAN_LIMIT: Duration = Duration::from_millis(7);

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
        .env("VG_NO_UPDATE_CHECK", "1")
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

fn write_flat_rules(ontology: &Path, count: usize) -> anyhow::Result<()> {
    let mut rules = String::new();
    for i in 0..count {
        let action_id = vg_model::ActionId::make(&format!("a{i}"))?;
        let record = vg_model::RuleRecord {
            action: vg_model::ActionDefinition {
                id: action_id.clone(),
                label: format!("action {i}"),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: format!(r"tool{i}\s+(?P<target>\S+)"),
                anywhere: false,
                exceptions: Vec::new(),
            },
            rule: vg_model::Rule {
                id: vg_model::RuleId::make(&format!("r{i}"))?,
                statement: format!("rule {i}"),
                action: action_id,
                constraint: vg_model::Constraint::ParamNotIn {
                    param: "target".into(),
                    values: vec!["main".into()],
                },
                evidence: vg_model::Evidence {
                    source: vg_model::Source::Document {
                        path: "docs/rules.md".into(),
                    },
                    quote: format!("rule {i}"),
                },
                basis: vg_model::Basis::AgentProposed,
                blocked_example: format!("tool{i} main"),
                allowed_example: format!("tool{i} dev"),
                also_allowed: Vec::new(),
                alternative: String::new(),
            },
        };
        rules.push_str(&serde_json::to_string(&record)?);
        rules.push('\n');
    }
    std::fs::write(ontology.join("rules.jsonl"), rules)?;
    Ok(())
}

fn measure_bash(vg: &Path) -> anyhow::Result<()> {
    const RULES: usize = 200;
    const FACTS: usize = 300;

    let project = std::env::temp_dir().join(format!("vg-measure-{}", std::process::id()));
    let ontology = project.join(".vg/ontology");
    std::fs::create_dir_all(&ontology)?;
    std::fs::write(ontology.join("format"), "2\n")?;
    std::fs::write(ontology.join("frame.toml"), "")?;
    write_flat_rules(&ontology, RULES)?;
    let mut entities = String::new();
    let mut facts = String::new();
    for i in 0..=FACTS {
        let entity = vg_model::Entity {
            id: vg_model::EntityId::make(&format!("part{i}"))?,
            label: format!("part{i}"),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: vg_model::Evidence {
                source: vg_model::Source::Document {
                    path: "docs/parts.md".into(),
                },
                quote: format!("part{i}"),
            },
            merged_into: None,
        };
        entities.push_str(&serde_json::to_string(&entity)?);
        entities.push('\n');
    }
    for i in 0..FACTS {
        let next = i + 1;
        let fact = vg_model::Fact {
            id: vg_model::FactId::make(&format!("f{i}"))?,
            statement: format!("part{i} uses part{next}"),
            evidence: vg_model::Evidence {
                source: vg_model::Source::Document {
                    path: "docs/parts.md".into(),
                },
                quote: format!("part{i} uses part{next}."),
            },
            triple: Some(vg_model::Triple {
                subject: vg_model::EntityId::make(&format!("part{i}"))?,
                predicate: "uses".into(),
                object: vg_model::EntityId::make(&format!("part{next}"))?,
            }),
            valid_from: None,
            supersedes: None,
            confirmed: false,
        };
        facts.push_str(&serde_json::to_string(&fact)?);
        facts.push('\n');
    }
    std::fs::write(ontology.join("entities.jsonl"), entities)?;
    std::fs::write(ontology.join("facts.jsonl"), facts)?;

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
    let mut entities = String::new();
    let mut facts = String::new();
    for i in 0..count {
        let entity = vg_model::Entity {
            id: vg_model::EntityId::make(&format!("billing-api-{i}"))?,
            label: format!("billing-api-{i}"),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: vg_model::Evidence {
                source: vg_model::Source::Document {
                    path: "docs/services.md".into(),
                },
                quote: format!("billing-api-{i}"),
            },
            merged_into: None,
        };
        entities.push_str(&serde_json::to_string(&entity)?);
        entities.push('\n');
        let next = (i + 1) % count;
        let fact = vg_model::Fact {
            id: vg_model::FactId::make(&format!("f{i}"))?,
            statement: format!("billing-api-{i} uses billing-api-{next}"),
            evidence: vg_model::Evidence {
                source: vg_model::Source::Document {
                    path: "docs/services.md".into(),
                },
                quote: format!("billing-api-{i} uses billing-api-{next}."),
            },
            triple: Some(vg_model::Triple {
                subject: vg_model::EntityId::make(&format!("billing-api-{i}"))?,
                predicate: "uses".into(),
                object: vg_model::EntityId::make(&format!("billing-api-{next}"))?,
            }),
            valid_from: None,
            supersedes: None,
            confirmed: false,
        };
        facts.push_str(&serde_json::to_string(&fact)?);
        facts.push('\n');
    }
    std::fs::write(ontology.join("entities.jsonl"), entities)?;
    std::fs::write(ontology.join("facts.jsonl"), facts)?;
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
        "work": [{ "task": "T1", "items": ["D1"], "files": ["services/billing-api-0/src/lib.rs"] }],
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
            target_hash: String::new(),
        });
    }
    let folder = project.join(".vg/ontology/trace");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(
        folder.join(format!("{spec}.jsonl")),
        vg_model::trace::write_trace_lines(&links),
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
    let index = project.join(".vg/cache/graph.idx");
    ensure!(index.exists(), "session-start wrote no {}", index.display());
    ensure!(
        !project.join(".vg/cache/file-index").exists(),
        "legacy file-index should not be created"
    );
    ensure!(
        !project.join(".vg/cache/intent-places").exists(),
        "legacy intent-places should not be created"
    );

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

fn measure_reasoned_gate(vg: &Path) -> anyhow::Result<()> {
    const ENTITIES: usize = 10_000;
    const RULES: usize = 1_000;

    let project = std::env::temp_dir().join(format!("vg-measure-10k-{}", std::process::id()));
    std::fs::remove_dir_all(&project).ok();
    let ontology = project.join(".vg/ontology");
    std::fs::create_dir_all(&ontology)?;
    std::fs::write(ontology.join("format"), "2\n")?;

    let prod_db = vg_model::KindId::make("production-database")?;
    let critical_db = vg_model::KindId::make("critical-db")?;
    let staging_kind = vg_model::KindId::make("staging-database")?;
    let service_kind = vg_model::KindId::make("service")?;
    let frame = vg_model::Frame {
        kinds: vec![
            vg_model::Kind {
                id: prod_db.clone(),
                label: "production-database".into(),
                description: "Live database".into(),
                parent: None,
            },
            vg_model::Kind {
                id: critical_db.clone(),
                label: "critical-db".into(),
                description: "Tier-0 database".into(),
                parent: Some(prod_db.clone()),
            },
            vg_model::Kind {
                id: staging_kind.clone(),
                label: "staging-database".into(),
                description: "Non-production database".into(),
                parent: None,
            },
            vg_model::Kind {
                id: service_kind.clone(),
                label: "service".into(),
                description: "Backend service".into(),
                parent: None,
            },
        ],
        relations: Vec::new(),
    };
    std::fs::write(ontology.join("frame.toml"), toml::to_string_pretty(&frame)?)?;

    let mut entities = String::new();
    let make_evidence = |quote: String| vg_model::Evidence {
        source: vg_model::Source::Document {
            path: "docs/ops.md".into(),
        },
        quote,
    };
    for (name, kind) in [("billing-db", critical_db), ("staging-db", staging_kind)] {
        let entity = vg_model::Entity {
            id: vg_model::EntityId::make(name)?,
            label: name.into(),
            aliases: Vec::new(),
            kinds: vec![kind],
            anchors: Vec::new(),
            evidence: make_evidence(format!("{name} registered")),
            merged_into: None,
        };
        entities.push_str(&serde_json::to_string(&entity)?);
        entities.push('\n');
    }
    for i in 0..(ENTITIES - 2) {
        let name = format!("service-{i}");
        let entity = vg_model::Entity {
            id: vg_model::EntityId::make(&name)?,
            label: name.clone(),
            aliases: Vec::new(),
            kinds: vec![service_kind.clone()],
            anchors: Vec::new(),
            evidence: make_evidence(name),
            merged_into: None,
        };
        entities.push_str(&serde_json::to_string(&entity)?);
        entities.push('\n');
    }
    std::fs::write(ontology.join("entities.jsonl"), entities)?;
    std::fs::write(ontology.join("facts.jsonl"), "")?;

    let mut rules = String::new();
    let drop_action_id = vg_model::ActionId::make("dropdb")?;
    let drop_record = vg_model::RuleRecord {
        action: vg_model::ActionDefinition {
            id: drop_action_id.clone(),
            label: "dropdb".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"dropdb\s+(?P<db>\S+)".into(),
            anywhere: false,
            exceptions: Vec::new(),
        },
        rule: vg_model::Rule {
            id: vg_model::RuleId::make("no-drop-production-db")?,
            statement: "Never drop a production database".into(),
            action: drop_action_id,
            constraint: vg_model::Constraint::ParamIsKind {
                param: "db".into(),
                kinds: vec![prod_db],
            },
            evidence: make_evidence("Never drop a production database".into()),
            basis: vg_model::Basis::AgentProposed,
            blocked_example: "dropdb billing-db".into(),
            allowed_example: "dropdb staging-db".into(),
            also_allowed: Vec::new(),
            alternative: "Use a migration instead.".into(),
        },
    };
    rules.push_str(&serde_json::to_string(&drop_record)?);
    rules.push('\n');
    for i in 0..(RULES - 1) {
        let action_id = vg_model::ActionId::make(&format!("a{i}"))?;
        let record = vg_model::RuleRecord {
            action: vg_model::ActionDefinition {
                id: action_id.clone(),
                label: format!("action {i}"),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: format!(r"tool{i}\s+(?P<target>\S+)"),
                anywhere: false,
                exceptions: Vec::new(),
            },
            rule: vg_model::Rule {
                id: vg_model::RuleId::make(&format!("r{i}"))?,
                statement: format!("rule {i}"),
                action: action_id,
                constraint: vg_model::Constraint::ParamNotIn {
                    param: "target".into(),
                    values: vec!["main".into()],
                },
                evidence: make_evidence(format!("rule {i}")),
                basis: vg_model::Basis::AgentProposed,
                blocked_example: format!("tool{i} main"),
                allowed_example: format!("tool{i} dev"),
                also_allowed: Vec::new(),
                alternative: String::new(),
            },
        };
        rules.push_str(&serde_json::to_string(&record)?);
        rules.push('\n');
    }
    std::fs::write(ontology.join("rules.jsonl"), rules)?;

    run_vg(vg, &project, &["compile"])?;
    ensure!(
        project.join(".vg/cache/graph.idx").exists(),
        "vg compile wrote no graph.idx"
    );

    for (name, command, expect_deny) in [
        ("10k/1k ParamIsKind deny", "dropdb billing-db", true),
        ("10k/1k ParamIsKind allow", "dropdb staging-db", false),
        (
            "10k/1k quoted string allow",
            r#"echo "a; dropdb billing-db""#,
            false,
        ),
        (
            "10k/1k nested bash -c deny",
            r#"sudo env FOO=1 bash -c "dropdb billing-db""#,
            true,
        ),
    ] {
        let input = serde_json::json!({
            "session_id": "measure-10k",
            "cwd": project,
            "tool_name": "Bash",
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
            "{name}: median {median:.1?}, worst {worst:.1?} of {RUNS} runs, first run {first:.1?}, {ENTITIES} entities, {RULES} rules"
        );
        if median > GATE_MEDIAN_LIMIT {
            bail!("{name} took {median:?} at the median, the limit is {GATE_MEDIAN_LIMIT:?}");
        }
        if worst >= WORST_LIMIT {
            bail!("{name} took {worst:?}, the limit is {WORST_LIMIT:?}");
        }
    }
    std::fs::remove_dir_all(&project).ok();
    Ok(())
}

fn measure() -> anyhow::Result<()> {
    run("cargo", &["build", "--release", "--package", "vg-cli"])?;
    let vg = find_root().join("target/release/vg");
    measure_bash(&vg)?;
    measure_reasoned_gate(&vg)?;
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

const VERDICT_CASES: [(&str, &str, bool); 7] = [
    ("a blocked command", "tool1 main", true),
    ("an allowed command", "tool1 dev", false),
    ("a quoted string", r#"echo "x; tool1 main""#, false),
    ("a chained command", "true && tool1 main", true),
    ("a piped command", "echo x | tool1 main", true),
    (
        "a nested shell",
        r#"sudo env FOO=1 bash -c "tool1 main""#,
        true,
    ),
    ("an unrelated command", "ls -la", false),
];

fn check_verdicts(vg: &Path, project: &Path) -> anyhow::Result<()> {
    let ontology = project.join(".vg/ontology");
    std::fs::create_dir_all(&ontology)?;
    std::fs::write(ontology.join("format"), "2\n")?;
    std::fs::write(ontology.join("frame.toml"), "")?;
    write_flat_rules(&ontology, 3)?;
    run_vg(vg, project, &["compile"])?;
    ensure!(
        project.join(".vg/cache/graph.idx").exists(),
        "vg compile wrote no graph.idx"
    );
    for (name, command, expects_deny) in VERDICT_CASES {
        let input = serde_json::json!({
            "session_id": "e2e",
            "cwd": project,
            "tool_name": "Bash",
            "tool_input": { "command": command },
        })
        .to_string();
        let (_, stdout) = run_hook(vg, project, "pre-tool", &input)?;
        let is_denied = stdout.contains("\"deny\"");
        ensure!(
            is_denied == expects_deny,
            "{name}: `{command}` was {} but it should be {}",
            if is_denied { "denied" } else { "allowed" },
            if expects_deny { "denied" } else { "allowed" }
        );
        println!(
            "e2e: {name} -> {}",
            if is_denied { "deny" } else { "allow" }
        );
    }
    let start = serde_json::json!({ "session_id": "e2e", "cwd": project }).to_string();
    run_hook(vg, project, "session-start", &start)?;
    Ok(())
}

fn check_hook_verdicts() -> anyhow::Result<()> {
    run("cargo", &["build", "--locked", "--package", "vg-cli"])?;
    let vg = find_root().join("target/debug/vg");
    let project = std::env::temp_dir().join(format!("vg-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&project)?;
    let result = check_verdicts(&vg, &project);
    std::fs::remove_dir_all(&project).ok();
    result
}

const HOOK_MARKER: &str = "written by cargo xtask install-hooks";

fn run_precommit() -> anyhow::Result<()> {
    comments::check(&list_code_folders())?;
    names::check(&list_code_folders())?;
    run("cargo", &["fmt", "--all", "--check"])
}

fn run_prepush() -> anyhow::Result<()> {
    run_ci(CiGroup::Lint)
}

fn install_hooks() -> anyhow::Result<()> {
    let output = Command::new("git")
        .args(["rev-parse", "--git-path", "hooks"])
        .current_dir(find_repository_root())
        .output()
        .context("cannot run git")?;
    ensure!(output.status.success(), "git rev-parse failed");
    let hooks = find_repository_root().join(String::from_utf8_lossy(&output.stdout).trim());
    std::fs::create_dir_all(&hooks)?;
    for (hook, task) in [("pre-commit", "precommit"), ("pre-push", "prepush")] {
        let path = hooks.join(hook);
        if path.exists() {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            ensure!(
                current.contains(HOOK_MARKER),
                "{} exists and xtask did not write it. Remove it first.",
                path.display()
            );
        }
        let script = format!(
            "#!/bin/sh\n# {HOOK_MARKER}\nset -e\ncd \"$(git rev-parse --show-toplevel)/engine\"\nexec cargo xtask {task}\n"
        );
        std::fs::write(&path, script)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
        }
        println!("wrote {}", path.display());
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("ci") => run_ci(read_ci_group(std::env::args().nth(2).as_deref())?),
        Some("layers") => check_layers(),
        Some("weakening") => check_weakening(),
        Some("e2e") => check_hook_verdicts(),
        Some("precommit") => run_precommit(),
        Some("prepush") => run_prepush(),
        Some("install-hooks") => install_hooks(),
        Some("comments") => comments::check(&list_code_folders()),
        Some("names") => names::check(&list_code_folders()),
        Some("measure") => measure(),
        Some("schema") => write_schema(false),
        Some("install") => install(),
        Some("dist") => pack_dist(),
        other => {
            bail!(
                "unknown task {other:?}. Tasks: ci [lint|test], layers, weakening, e2e, precommit, prepush, install-hooks, comments, names, measure, schema, install, dist"
            )
        }
    }
}
