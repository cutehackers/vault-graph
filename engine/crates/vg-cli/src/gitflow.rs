use std::path::Path;
use std::process::Command;

use anyhow::Context as _;
use vg_store::{CODE_FACTS_CACHE_FILE, Ontology, ProofFloor, Store, Texts};
use vg_verify::{
    CodeReader, IntentFinding, NewLinkReview, PlanOptions, ScipIndex, SnapshotCodeReader,
    TopologyKind, TopologyOptions, TraceState, audit_topology, list_impacted_tests_with_options,
    read_junit_report,
};

use crate::code_reader::load_code_reader;
use crate::git_blobs::BlobReader;
use crate::new_links;
use crate::rules::{format_published, format_rule_lines};
use crate::setup::{self, Report};
use crate::trace::{
    TraceFolder, count_state, format_trace_line, judge_trace_folder_with_reader, list_drifts,
    read_trace_folder,
};

const FILES: [&str; 4] = ["frame.toml", "entities.jsonl", "facts.jsonl", "rules.jsonl"];
const BROKEN_TRACE: &str = "Broken trace";

pub(crate) fn run_git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn find_default_base(dir: &Path) -> String {
    for main in ["origin/main", "origin/master", "main", "master"] {
        if let Some(base) = run_git(dir, &["merge-base", "HEAD", main]) {
            return base.trim().to_owned();
        }
    }
    "HEAD".to_owned()
}

fn load_ontology_at(dir: &Path, revision: &str) -> anyhow::Result<Ontology> {
    let prefix = run_git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let prefix = prefix.trim();
    let mut texts = FILES.map(|file| {
        run_git(
            dir,
            &["show", &format!("{revision}:{prefix}.vg/ontology/{file}")],
        )
        .unwrap_or_default()
    });
    let [frame, entities, facts, rules] = std::mem::take(&mut texts);
    Ok(Ontology::parse_texts(Texts {
        frame,
        entities,
        facts,
        rules,
    })?)
}

fn write_section(out: &mut String, title: &str, ontology: &Ontology, ids: &[&vg_model::RuleId]) {
    if ids.is_empty() {
        return;
    }
    out.push_str(&format!("\n### {title} ({})\n", ids.len()));
    let gate = vg_reason::Reasoner::compile(
        &vg_reason::GraphReasoner,
        ontology,
        &vg_store::IntentLayer::default(),
        &[],
        &[],
        0,
    )
    .map(|compiled| compiled.gate)
    .unwrap_or_default();
    for id in ids {
        let Some(info) = ontology.rules.get(*id) else {
            continue;
        };
        out.push_str(&format!("\n- **{}** (`{id}`)\n", info.statement));
        match format_published(ontology, id) {
            Ok((action, rule)) => {
                out.push_str("\n```text\n");
                out.push_str(&format_rule_lines(&gate, &action, &rule));
                out.push_str("\n```\n");
            }
            Err(_) => out.push_str("  Incomplete rule record in rules.jsonl.\n"),
        }
    }
}

const FACTS_SHOWN: usize = 20;

fn write_facts(out: &mut String, title: &str, facts: &[&vg_model::Fact]) {
    if facts.is_empty() {
        return;
    }
    out.push_str(&format!("\n### {title} ({})\n\n", facts.len()));
    for fact in facts.iter().take(FACTS_SHOWN) {
        out.push_str(&format!("- {}", fact.statement));
        if !fact.evidence.quote.is_empty() && fact.evidence.quote != fact.statement {
            let sentence = fact
                .evidence
                .quote
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                ": \"{sentence}\" ({})",
                fact.evidence.source.label()
            ));
        }
        out.push('\n');
    }
    if facts.len() > FACTS_SHOWN {
        out.push_str(&format!(
            "- and {} more. See them with `vg facts list`.\n",
            facts.len() - FACTS_SHOWN
        ));
    }
}

pub(crate) fn summarize(
    dir: &Path,
    base: Option<&str>,
    with_new_links: bool,
) -> anyhow::Result<Option<String>> {
    if run_git(dir, &["rev-parse", "--git-dir"]).is_none() {
        return Ok(None);
    }
    let asked_base = base;
    let base = base.map_or_else(|| find_default_base(dir), str::to_owned);
    let old = load_ontology_at(dir, &base)?;
    let new = Store::open(dir).load()?;

    let action_of = |ontology: &Ontology, id: &vg_model::RuleId| {
        ontology
            .rules
            .get(id)
            .map(|info| &info.action)
            .and_then(|action| {
                ontology
                    .actions
                    .iter()
                    .map(vg_model::Published::get)
                    .find(|a| a.id == *action)
                    .cloned()
            })
    };
    let added: Vec<_> = new
        .rules
        .keys()
        .filter(|id| !old.rules.contains_key(*id))
        .collect();
    let retired: Vec<_> = old
        .rules
        .keys()
        .filter(|id| !new.rules.contains_key(*id))
        .collect();
    let changed: Vec<_> = new
        .rules
        .iter()
        .filter(|(id, info)| {
            old.rules
                .get(*id)
                .is_some_and(|before| before != *info || action_of(&old, id) != action_of(&new, id))
        })
        .map(|(id, _)| id)
        .collect();

    let short: String = base.chars().take(12).collect();
    let mut out = format!("## vg rules changed since `{short}`\n");
    if added.is_empty() && retired.is_empty() && changed.is_empty() {
        out.push_str("\nNo rule was added, changed or retired.\n");
    }
    write_section(&mut out, "Added rules", &new, &added);
    write_section(&mut out, "Changed rules", &new, &changed);
    write_section(&mut out, "Retired rules", &old, &retired);
    let find = |ontology: &'_ Ontology, id: &vg_model::FactId| {
        ontology.facts.iter().any(|fact| &fact.id == id)
    };
    let added_facts: Vec<&vg_model::Fact> = new
        .facts
        .iter()
        .filter(|fact| !find(&old, &fact.id))
        .collect();
    let removed_facts: Vec<&vg_model::Fact> = old
        .facts
        .iter()
        .filter(|fact| !find(&new, &fact.id))
        .collect();
    let changed_facts: Vec<&vg_model::Fact> = new
        .facts
        .iter()
        .filter(|fact| {
            old.facts
                .iter()
                .any(|before| before.id == fact.id && before != *fact)
        })
        .collect();
    write_facts(&mut out, "Added facts", &added_facts);
    write_facts(&mut out, "Changed facts", &changed_facts);
    write_facts(&mut out, "Removed facts", &removed_facts);
    let conflicts: Vec<vg_build::Conflict> = vg_build::list_conflicts_in(&Store::open(dir), &new)
        .unwrap_or_default()
        .into_iter()
        .filter(|conflict| {
            added_facts
                .iter()
                .chain(&changed_facts)
                .any(|fact| conflict.is_about(fact))
        })
        .collect();
    if !conflicts.is_empty() {
        out.push_str(&format!(
            "\n### Two answers after this branch ({})\n\n",
            conflicts.len()
        ));
        for conflict in conflicts.iter().take(FACTS_SHOWN) {
            out.push_str(&format!("- {}\n", crate::graph::format_conflict(conflict)));
        }
    }
    let count = |now: usize, before: usize, what: &str| {
        (now != before).then(|| format!("{what}: {before} -> {now}"))
    };
    let other: Vec<String> = [count(new.entities.len(), old.entities.len(), "entities")]
        .into_iter()
        .flatten()
        .collect();
    if !other.is_empty() {
        out.push_str(&format!("\nAlso changed: {}.\n", other.join(", ")));
    }
    if with_new_links {
        let project_files = new_links::list_project_files(dir);
        match review_new_links_since(dir, asked_base, project_files.as_deref(), None)? {
            Ok(review) => write_new_link_section(&mut out, &review),
            Err(reason) => out.push_str(&format!(
                "\n### New links outside the specs\n\nNot checked: {reason}\n"
            )),
        }
    }
    Ok(Some(out))
}

pub(crate) fn diff(explicit: Option<&Path>, base: Option<&str>) -> anyhow::Result<()> {
    let dir = setup::find_project_dir(explicit)?;
    match summarize(&dir, base, true)? {
        Some(text) => println!("{text}"),
        None => anyhow::bail!("{} is not in a git repository", dir.display()),
    }
    Ok(())
}

fn clean_field(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn review_new_links_since(
    dir: &Path,
    base: Option<&str>,
    project_files: Option<&[String]>,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<Result<NewLinkReview, String>> {
    let scan = match new_links::find_new_links_since_with_scip(dir, base, project_files, scip)? {
        Ok(scan) => scan,
        Err(reason) => return Ok(Err(reason)),
    };
    Ok(Ok(new_links::review_new_links(
        &Store::open(dir),
        &scan.links,
        scan.internal,
    )?))
}

fn count_open(review: &NewLinkReview) -> usize {
    review.groups.iter().map(|group| group.lines.len()).sum()
}

fn list_new_link_lines(review: &NewLinkReview) -> Vec<String> {
    let mut lines: Vec<String> = review
        .forbidden
        .iter()
        .map(|link| {
            format!(
                "Forbidden link\tconcepts:{} -> {}\t{}\t{}",
                clean_field(&link.from),
                clean_field(&link.to),
                clean_field(&link.file),
                clean_field(&link.evidence)
            )
        })
        .collect();
    lines.extend(
        review
            .groups
            .iter()
            .flat_map(|group| &group.lines)
            .map(|line| {
                format!(
                    "Divergence\tconcepts:{} -> {}\t{}\t{}",
                    clean_field(&line.link.from),
                    clean_field(&line.link.to),
                    clean_field(&line.link.file),
                    clean_field(&line.link.evidence)
                )
            }),
    );
    lines.extend(new_links::format_unmapped(review));
    let open = count_open(review);
    if open + review.waiting.len() + review.hidden + review.internal > 0 {
        let internal = if review.internal > 0 {
            format!(", {} internal", review.internal)
        } else {
            String::new()
        };
        lines.push(format!(
            "New links: {open} to settle, {} waiting for a spec change, {} hidden as implementation detail{internal}. Settle them with vg new-links",
            review.waiting.len(),
            review.hidden
        ));
    }
    lines
}

fn write_new_link_section(out: &mut String, review: &NewLinkReview) {
    let open = count_open(review);
    if open + review.waiting.len() + review.hidden + review.forbidden.len() + review.internal == 0 {
        return;
    }
    out.push_str(&format!("\n### New links outside the specs ({open})\n"));
    if !review.forbidden.is_empty() {
        out.push_str("\nForbidden by the frame:\n\n");
        for link in &review.forbidden {
            out.push_str(&format!(
                "- {} in {}: {}\n",
                new_links::format_pair(&clean_field(&link.from), &clean_field(&link.to)),
                clean_field(&link.file),
                clean_field(&link.evidence)
            ));
        }
    }
    for group in &review.groups {
        out.push_str(&format!("\n{}\n", new_links::read_frame_name(group.frame)));
        for (from, lines) in group.list_concepts() {
            out.push_str(&format!(
                "\n{}\n\n",
                new_links::format_concept_heading(&clean_field(from))
            ));
            for line in lines {
                out.push_str(&format!(
                    "- {} in {}: {}",
                    new_links::format_pair(&line.link.from, &line.link.to),
                    clean_field(&line.link.file),
                    clean_field(&line.link.evidence)
                ));
                if !line.reasons.is_empty() {
                    out.push_str(&format!(" ({})", line.reasons.join("; ")));
                }
                out.push('\n');
            }
        }
    }
    let internal = if review.internal > 0 {
        format!(" Internal (hidden): {}.", review.internal)
    } else {
        String::new()
    };
    out.push_str(&format!(
        "\nWaiting for a spec change: {}. Hidden as implementation detail: {}.{internal}\n",
        review.waiting.len(),
        review.hidden
    ));
}

fn list_broken_trace_lines(folder: &TraceFolder) -> Vec<String> {
    folder
        .broken
        .iter()
        .flat_map(|trace| {
            trace.problems.iter().map(|problem| {
                format!("{BROKEN_TRACE}\t{}:\t{}\t{problem}", trace.spec, trace.file)
            })
        })
        .collect()
}

struct IntentOutcome {
    failed: usize,
    findings: Vec<IntentFinding>,
}

fn print_trace_section<R: CodeReader>(
    store: &Store,
    dir: &Path,
    project_files: Option<&[String]>,
    folder: &TraceFolder,
    findings: &[IntentFinding],
    reader: &R,
    scip: Option<&ScipIndex>,
) -> anyhow::Result<()> {
    if folder.files == 0 {
        return Ok(());
    }
    let layer = store.read_intent_layer()?;
    let judgments = judge_trace_folder_with_reader(
        store,
        dir,
        &layer,
        folder,
        project_files,
        Some(reader),
        scip,
    )?;
    println!("\n## Trace layer\n");
    let drifts = list_drifts(&layer, &judgments);
    for (name, judgment) in &drifts {
        println!("{}", format_trace_line(name, judgment, findings));
    }
    println!(
        "{}Trace layer: {} links, {} drift, {} past, {} unchecked",
        if drifts.is_empty() { "" } else { "\n" },
        judgments.len(),
        drifts.len(),
        count_state(&judgments, TraceState::Past),
        count_state(&judgments, TraceState::Unchecked)
    );
    Ok(())
}

fn print_topology_section<R: CodeReader>(
    store: &Store,
    dir: &Path,
    project_files: Option<&[String]>,
    scip: Option<&ScipIndex>,
    ignore_patterns: &[String],
    reader: &R,
) -> anyhow::Result<()> {
    println!("\n## Topology audit\n");
    let Some(files) = project_files else {
        println!("Topology audit skipped: git cannot list the project files here");
        return Ok(());
    };
    let layer = store.read_intent_layer()?;
    let map = store.read_concept_map()?;
    let ontology = store.load().unwrap_or_default();
    let settled = vg_build::read_settled_links(store).unwrap_or_default();
    let audit = audit_topology(
        &layer,
        &map,
        &ontology,
        &settled,
        files,
        reader,
        |path: &Path| std::fs::read(dir.join(path)),
        TopologyOptions {
            scip,
            ignore_patterns,
        },
    );
    let mut untracked_hubs = 0usize;
    let mut undeclared_couplings = 0usize;
    let mut fragmented_concepts = 0usize;
    for finding in &audit.findings {
        match finding.kind {
            TopologyKind::UntrackedHub => untracked_hubs += 1,
            TopologyKind::UndeclaredCoupling => undeclared_couplings += 1,
            TopologyKind::FragmentedConcept => fragmented_concepts += 1,
        }
        println!(
            "{}\t{}\t{}",
            finding.kind.read_name(),
            finding.subject,
            finding.detail
        );
    }
    if !audit.findings.is_empty() {
        println!();
    }
    println!(
        "Topology audit: {} finding(s) ({} untracked hub, {} undeclared coupling, {} fragmented concept; {} files, {} edges, {} communities)",
        audit.findings.len(),
        untracked_hubs,
        undeclared_couplings,
        fragmented_concepts,
        audit.audited_files,
        audit.directed_edges,
        audit.communities
    );
    Ok(())
}

fn show_relative_path(dir: &Path, path: &Path) -> String {
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    };
    resolved
        .strip_prefix(dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

struct StaleReportCheck {
    report_path: String,
    newer_files: Vec<String>,
    fail_on_stale: bool,
}

fn is_skipped_watch_directory(name: &std::ffi::OsStr) -> bool {
    let text = name.to_string_lossy();
    text.starts_with('.') || text == "target" || text == "node_modules"
}

fn collect_newer_files_under(
    dir: &Path,
    current: &Path,
    report_modified: std::time::SystemTime,
    newer_files: &mut Vec<String>,
) {
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    let mut paths: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for entry_path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&entry_path) else {
            continue;
        };
        if meta.is_dir() {
            if entry_path
                .file_name()
                .is_some_and(is_skipped_watch_directory)
            {
                continue;
            }
            collect_newer_files_under(dir, &entry_path, report_modified, newer_files);
        } else if meta.is_file()
            && let Ok(modified) = meta.modified()
            && modified > report_modified
        {
            let rel = show_relative_path(dir, &entry_path);
            if !newer_files.contains(&rel) {
                newer_files.push(rel);
            }
        }
    }
}

fn check_report_freshness(
    dir: &Path,
    store: &Store,
    report_path: &Path,
) -> anyhow::Result<Option<StaleReportCheck>> {
    let report_modified = std::fs::metadata(report_path)
        .with_context(|| format!("cannot read metadata of {}", report_path.display()))?
        .modified()
        .with_context(|| format!("cannot read modified time of {}", report_path.display()))?;
    let layer = store.read_intent_layer()?;
    let watched = vg_verify::list_report_watched_files(&layer);
    if watched.is_empty() {
        return Ok(None);
    }
    let mut newer_files = Vec::new();
    for path in watched {
        let full = dir.join(&path);
        let Ok(meta) = std::fs::metadata(&full) else {
            continue;
        };
        if meta.is_dir() {
            collect_newer_files_under(dir, &full, report_modified, &mut newer_files);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if let Ok(modified) = meta.modified()
            && modified > report_modified
            && !newer_files.contains(&path)
        {
            newer_files.push(path);
        }
    }
    if newer_files.is_empty() {
        return Ok(None);
    }
    let fail_on_stale = store.read_config()?.verify.fail_on_stale_report;
    Ok(Some(StaleReportCheck {
        report_path: show_relative_path(dir, report_path),
        newer_files,
        fail_on_stale,
    }))
}

fn format_stale_files(files: &[String]) -> String {
    const SHOWN: usize = 3;
    if files.len() <= SHOWN {
        return files.join(", ");
    }
    format!(
        "{}, and {} more",
        files[..SHOWN].join(", "),
        files.len() - SHOWN
    )
}

#[allow(clippy::too_many_arguments)]
fn print_intent_section<R: CodeReader>(
    dir: &Path,
    project_files: Option<&[String]>,
    base: Option<&str>,
    report_text: Option<&str>,
    stale_report: Option<&StaleReportCheck>,
    scip: Option<&ScipIndex>,
    min_proof_override: Option<ProofFloor>,
    reader: &R,
    folder: &TraceFolder,
) -> anyhow::Result<IntentOutcome> {
    let section = crate::intent::check_intent_section(
        dir,
        project_files,
        report_text,
        scip,
        min_proof_override,
        reader,
        &new_links::find_base_commit(dir, base)
            .map(|_| new_links::read_head(dir))
            .unwrap_or_default(),
    )?;
    let trace_lines = list_broken_trace_lines(folder);
    let findings = section
        .as_ref()
        .map(|section| section.findings.clone())
        .unwrap_or_default();
    if section.is_none() && trace_lines.is_empty() {
        return Ok(IntentOutcome {
            failed: 0,
            findings,
        });
    }
    println!("\n## Intent layer\n");
    let mut failed = trace_lines.len();
    let mut unchecked = 0;
    if let Some(section) = &section {
        for line in &section.lines {
            println!("{line}");
        }
        failed += section.failed;
        unchecked = section.unchecked;
    }
    for line in &trace_lines {
        println!("{line}");
    }
    if section.is_some() {
        match review_new_links_since(dir, base, project_files, scip)? {
            Ok(review) => {
                for line in list_new_link_lines(&review) {
                    println!("{line}");
                }
                failed += review.forbidden.len();
            }
            Err(reason) => println!("\nNew links not checked: {reason}"),
        }
    }
    if let Some(stale) = stale_report {
        let changed = format_stale_files(&stale.newer_files);
        if stale.fail_on_stale {
            println!(
                "Stale report\t\t{}\ttest report is older than {changed}",
                stale.report_path
            );
            failed += 1;
        } else {
            println!(
                "Warning: test report {} is older than {changed}; re-run tests to refresh it",
                stale.report_path
            );
        }
    }
    println!("\nIntent layer: {failed} failed, {unchecked} unchecked");
    Ok(IntentOutcome { failed, findings })
}

fn read_test_report(path: &Path) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read the test report {}", path.display()))?;
    read_junit_report(&text)
        .with_context(|| format!("{} is not a JUnit XML test report", path.display()))?;
    Ok(text)
}

fn load_scip_file(path: &Path) -> anyhow::Result<ScipIndex> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("cannot read the SCIP index {}", path.display()))?;
    ScipIndex::decode(&bytes)
        .with_context(|| format!("{} is not a valid SCIP index", path.display()))
}

fn load_scip_index(dir: &Path, explicit: Option<&Path>) -> anyhow::Result<Option<ScipIndex>> {
    if let Some(path) = explicit {
        return load_scip_file(path).map(Some);
    }
    for candidate in [dir.join(".vg/cache/index.scip"), dir.join("index.scip")] {
        if !candidate.is_file() {
            continue;
        }
        match load_scip_file(&candidate) {
            Ok(index) => return Ok(Some(index)),
            Err(error) => {
                eprintln!(
                    "warning: ignoring unreadable SCIP index {}: {error:#}",
                    candidate.display()
                );
                return Ok(None);
            }
        }
    }
    Ok(None)
}

fn resolve_plan_base(dir: &Path, explicit: Option<&str>) -> anyhow::Result<String> {
    if let Some(rev) = explicit {
        return new_links::find_base_commit(dir, Some(rev))
            .map_err(|reason| anyhow::anyhow!("{reason}"));
    }
    if has_changed_code(dir) {
        return new_links::find_base_commit(dir, Some("HEAD"))
            .map_err(|reason| anyhow::anyhow!("{reason}"));
    }
    if let Ok(branch_base) = new_links::find_base_commit(dir, None) {
        return Ok(branch_base);
    }
    if let Ok(previous) = new_links::find_base_commit(dir, Some("HEAD~1")) {
        return Ok(previous);
    }
    new_links::find_base_commit(dir, Some("HEAD")).map_err(|reason| anyhow::anyhow!("{reason}"))
}

pub(crate) struct VerifyCommand<'a> {
    pub(crate) base: Option<&'a str>,
    pub(crate) test_report: Option<&'a Path>,
    pub(crate) scip_path: Option<&'a Path>,
    pub(crate) plan: bool,
    pub(crate) min_proof: Option<&'a str>,
    pub(crate) topology: bool,
    pub(crate) no_code_cache: bool,
}

fn print_verify_plan(
    dir: &Path,
    store: &Store,
    base: Option<&str>,
    scip_path: Option<&Path>,
) -> anyhow::Result<()> {
    let base_rev = resolve_plan_base(dir, base)?;
    let scip = load_scip_index(dir, scip_path)?;
    let config = store.read_config()?;
    let layer = store.read_intent_layer()?;
    let reader = load_code_reader()?;
    let blobs = BlobReader::open(dir);
    let head_files = new_links::list_project_files(dir);
    let base_files = new_links::list_base_files(dir, &base_rev);
    let tests = list_impacted_tests_with_options(
        &layer,
        reader.as_ref(),
        |path| std::fs::read(dir.join(path)),
        |path| {
            let clean = path.to_string_lossy().replace('\\', "/");
            blobs.read_object(&format!("{base_rev}:./{clean}"))
        },
        PlanOptions {
            head_files: head_files.as_deref(),
            base_files: base_files.as_deref(),
            scip: scip.as_ref(),
            tier1_max_hops: config.verify.read_tier1_max_hops(),
            max_callee_hops: config.verify.read_max_callee_hops(),
        },
    );
    for test in tests {
        println!("{test}");
    }
    Ok(())
}

pub(crate) fn verify(explicit: Option<&Path>, command: VerifyCommand<'_>) -> anyhow::Result<()> {
    if command.plan {
        let dir = setup::find_project_dir(explicit)?;
        let store = Store::open(&dir);
        return print_verify_plan(&dir, &store, command.base, command.scip_path);
    }
    let min_proof_override = match command.min_proof {
        Some(raw) => Some(ProofFloor::parse_level(raw).ok_or_else(|| {
            anyhow::anyhow!(
                "unknown --min-proof level {raw:?}; expected heuristic, structural, semantic, or runtime"
            )
        })?),
        None => None,
    };
    let report_text = command.test_report.map(read_test_report).transpose()?;
    let dir = setup::find_project_dir(explicit)?;
    let scip = load_scip_index(&dir, command.scip_path)?;
    let store = Store::open(&dir);
    let config = store.read_config()?;
    let mut report = Report::default();
    setup::check_ontology(&mut report, &store, &dir);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    if report.failed == 0
        && let Some(text) = summarize(&dir, command.base, false)?
    {
        println!("\n{text}");
    }
    let folder = read_trace_folder(&store, &dir)?;
    let stale_report = command
        .test_report
        .map(|path| check_report_freshness(&dir, &store, path))
        .transpose()?
        .flatten();
    let project_files = new_links::list_project_files(&dir);
    let base_reader = load_code_reader()?;
    let cached_bytes = if command.no_code_cache {
        None
    } else {
        store.read_cache_bytes(CODE_FACTS_CACHE_FILE).ok().flatten()
    };
    let snapshot_reader =
        SnapshotCodeReader::load_or_empty(base_reader.as_ref(), cached_bytes.as_deref());
    let intent = print_intent_section(
        &dir,
        project_files.as_deref(),
        command.base,
        report_text.as_deref(),
        stale_report.as_ref(),
        scip.as_ref(),
        min_proof_override,
        &snapshot_reader,
        &folder,
    )?;
    if command.topology || config.verify.topology {
        print_topology_section(
            &store,
            &dir,
            project_files.as_deref(),
            scip.as_ref(),
            &config.verify.topology_ignore,
            &snapshot_reader,
        )?;
    }
    print_trace_section(
        &store,
        &dir,
        project_files.as_deref(),
        &folder,
        &intent.findings,
        &snapshot_reader,
        scip.as_ref(),
    )?;
    if !command.no_code_cache
        && let Some(encoded) = snapshot_reader.encode_if_dirty(project_files.as_deref())
    {
        let _ = store.write_cache_bytes(CODE_FACTS_CACHE_FILE, &encoded);
    }
    let failed = report.failed + intent.failed;
    anyhow::ensure!(failed == 0, "{failed} check(s) failed");
    record_verified_commit(&store, &dir)?;
    Ok(())
}

pub(crate) const VERIFIED_COMMIT_FILE: &str = "verified-commit";

pub(crate) fn has_changed_code(dir: &Path) -> bool {
    run_git(
        dir,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            ":/",
            ":(top,exclude).vg",
        ],
    )
    .is_none_or(|status| !status.trim().is_empty())
}

fn record_verified_commit(store: &Store, dir: &Path) -> anyhow::Result<()> {
    let head = new_links::read_head(dir);
    if head.is_empty() || has_changed_code(dir) {
        return Ok(());
    }
    store.write_cache(VERIFIED_COMMIT_FILE, &format!("{head}\n"))?;
    Ok(())
}
