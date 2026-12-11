use std::path::Path;
use std::process::Command;

use anyhow::Context as _;
use vg_model::{is_spec_id, vocab};
use vg_store::{Ontology, Store, Texts, read_trace_text};
use vg_verify::{NewLinkReview, RuleChecker, ShaclChecker, check_trace_shape, read_junit_report};

use crate::new_links;
use crate::rules::{format_published, format_rule_lines};
use crate::setup::{self, Report};

const FILES: [&str; 4] = ["terms.ttl", "actions.ttl", "rules.ttl", "facts.ttl"];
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
        .unwrap_or_else(|| vocab::HEADER.to_owned())
    });
    let [terms, actions, rules, facts] = std::mem::take(&mut texts);
    Ok(Ontology::parse_texts(Texts {
        terms,
        actions,
        rules,
        facts,
        ..Texts::default()
    })?)
}

fn write_section(out: &mut String, title: &str, ontology: &Ontology, ids: &[&vg_model::RuleId]) {
    if ids.is_empty() {
        return;
    }
    out.push_str(&format!("\n### {title} ({})\n", ids.len()));
    for id in ids {
        let Some(info) = ontology.rules.get(*id) else {
            continue;
        };
        out.push_str(&format!("\n- **{}** (`{id}`)\n", info.statement));
        match format_published(ontology, id) {
            Ok((action, rule)) => {
                out.push_str("\n```text\n");
                out.push_str(&format_rule_lines(&action, &rule));
                out.push_str("\n```\n");
            }
            Err(_) => out.push_str("  A shape written by hand in rules.ttl. Read it there.\n"),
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
            .and_then(|info| info.action.clone())
            .and_then(|action| {
                ontology
                    .actions
                    .iter()
                    .map(vg_model::Published::get)
                    .find(|a| a.id == action)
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
    let other: Vec<String> = [count(new.terms.len(), old.terms.len(), "terms")]
        .into_iter()
        .flatten()
        .collect();
    if !other.is_empty() {
        out.push_str(&format!("\nAlso changed: {}.\n", other.join(", ")));
    }
    if with_new_links {
        let project_files = new_links::list_project_files(dir);
        match review_new_links_since(dir, asked_base, project_files.as_deref())? {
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
) -> anyhow::Result<Result<NewLinkReview, String>> {
    let scan = match new_links::find_new_links_since(dir, base, project_files)? {
        Ok(scan) => scan,
        Err(reason) => return Ok(Err(reason)),
    };
    Ok(Ok(new_links::review_new_links(
        &Store::open(dir),
        &scan.links,
    )?))
}

fn count_open(review: &NewLinkReview) -> usize {
    review.groups.iter().map(|group| group.lines.len()).sum()
}

fn list_new_link_lines(review: &NewLinkReview) -> Vec<String> {
    let mut lines: Vec<String> = review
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
        })
        .collect();
    lines.extend(new_links::format_unmapped(review));
    let open = count_open(review);
    if open + review.waiting.len() + review.hidden > 0 {
        lines.push(format!(
            "New links: {open} to settle, {} waiting for a spec change, {} hidden as implementation detail. Settle them with vg new-links",
            review.waiting.len(),
            review.hidden
        ));
    }
    lines
}

fn write_new_link_section(out: &mut String, review: &NewLinkReview) {
    let open = count_open(review);
    if open + review.waiting.len() + review.hidden == 0 {
        return;
    }
    out.push_str(&format!("\n### New links outside the specs ({open})\n"));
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
    out.push_str(&format!(
        "\nWaiting for a spec change: {}. Hidden as implementation detail: {}.\n",
        review.waiting.len(),
        review.hidden
    ));
}

pub(crate) struct BrokenTrace {
    pub(crate) spec: String,
    pub(crate) file: String,
    pub(crate) problems: Vec<String>,
}

fn read_violation_text(message: &str) -> &str {
    match (message.find('"'), message.rfind('"')) {
        (Some(start), Some(end)) if start < end => &message[start + 1..end],
        _ => message,
    }
}

fn find_trace_problems(checker: &impl RuleChecker, name: &Path, text: &str) -> Vec<String> {
    match check_trace_shape(checker, text) {
        Err(_) => vec!["the file is not valid Turtle".to_owned()],
        Ok(violations) if !violations.is_empty() => {
            let mut problems: Vec<String> = violations
                .iter()
                .map(|violation| {
                    clean_field(&format!(
                        "a trace link breaks the trace shape: {}",
                        read_violation_text(&violation.message)
                    ))
                })
                .collect();
            problems.sort();
            problems
        }
        Ok(_) => read_trace_text(name, text)
            .err()
            .map(|error| clean_field(&error.to_string()))
            .into_iter()
            .collect(),
    }
}

pub(crate) fn find_broken_traces(store: &Store, dir: &Path) -> anyhow::Result<Vec<BrokenTrace>> {
    let mut broken = Vec::new();
    for path in store.list_trace_files()? {
        let spec = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_spec_id(&spec) {
            continue;
        }
        let file = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let problems = match std::fs::read_to_string(&path) {
            Ok(text) => find_trace_problems(&ShaclChecker, Path::new(&file), &text),
            Err(error) => vec![clean_field(&format!("cannot read the file: {error}"))],
        };
        if !problems.is_empty() {
            broken.push(BrokenTrace {
                spec,
                file,
                problems,
            });
        }
    }
    Ok(broken)
}

fn list_broken_trace_lines(dir: &Path) -> anyhow::Result<Vec<String>> {
    Ok(find_broken_traces(&Store::open(dir), dir)?
        .iter()
        .flat_map(|trace| {
            trace.problems.iter().map(|problem| {
                format!("{BROKEN_TRACE}\t{}:\t{}\t{problem}", trace.spec, trace.file)
            })
        })
        .collect())
}

fn print_intent_section(
    dir: &Path,
    base: Option<&str>,
    report_text: Option<&str>,
) -> anyhow::Result<usize> {
    let project_files = new_links::list_project_files(dir);
    let section = crate::intent::check_intent_section(
        dir,
        project_files.as_deref(),
        report_text,
        &new_links::find_base_commit(dir, base)
            .map(|_| new_links::read_head(dir))
            .unwrap_or_default(),
    )?;
    let trace_lines = list_broken_trace_lines(dir)?;
    if section.is_none() && trace_lines.is_empty() {
        return Ok(0);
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
        match review_new_links_since(dir, base, project_files.as_deref())? {
            Ok(review) => {
                for line in list_new_link_lines(&review) {
                    println!("{line}");
                }
            }
            Err(reason) => println!("\nNew links not checked: {reason}"),
        }
    }
    println!("\nIntent layer: {failed} failed, {unchecked} unchecked");
    Ok(failed)
}

fn read_test_report(path: &Path) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read the test report {}", path.display()))?;
    read_junit_report(&text)
        .with_context(|| format!("{} is not a JUnit XML test report", path.display()))?;
    Ok(text)
}

pub(crate) fn verify(
    explicit: Option<&Path>,
    base: Option<&str>,
    test_report: Option<&Path>,
) -> anyhow::Result<()> {
    let report_text = test_report.map(read_test_report).transpose()?;
    let dir = setup::find_project_dir(explicit)?;
    let store = Store::open(&dir);
    let mut report = Report::default();
    setup::check_ontology(&mut report, &store, &dir);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    if report.failed == 0
        && let Some(text) = summarize(&dir, base, false)?
    {
        println!("\n{text}");
    }
    let failed = report.failed + print_intent_section(&dir, base, report_text.as_deref())?;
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
