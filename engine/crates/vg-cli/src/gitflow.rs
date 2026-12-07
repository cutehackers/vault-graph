//! Rules in the git flow: what a branch changes, and the check CI runs.

use std::path::Path;
use std::process::Command;

use vg_model::vocab;
use vg_store::{Ontology, Store};

use crate::rules::{published, rule_lines};
use crate::setup::{self, Report};

const FILES: [&str; 4] = ["terms.ttl", "actions.ttl", "rules.ttl", "facts.ttl"];

fn git(dir: &Path, args: &[&str]) -> Option<String> {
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

/// The revision to compare with: where this branch left the main branch, or
/// the last commit when there is no main branch to find.
fn default_base(dir: &Path) -> String {
    for main in ["origin/main", "origin/master", "main", "master"] {
        if let Some(base) = git(dir, &["merge-base", "HEAD", main]) {
            return base.trim().to_owned();
        }
    }
    "HEAD".to_owned()
}

/// The ontology of the project as it was at a git revision.
fn ontology_at(dir: &Path, revision: &str) -> anyhow::Result<Ontology> {
    let prefix = git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
    let prefix = prefix.trim();
    let mut texts = FILES.map(|file| {
        git(
            dir,
            &["show", &format!("{revision}:{prefix}.vg/ontology/{file}")],
        )
        .unwrap_or_else(|| vocab::HEADER.to_owned())
    });
    let [terms, actions, rules, facts] = std::mem::take(&mut texts);
    Ok(Ontology::from_texts(
        terms,
        actions,
        rules,
        facts,
        String::new(),
    )?)
}

fn section(out: &mut String, title: &str, ontology: &Ontology, ids: &[&vg_model::RuleId]) {
    if ids.is_empty() {
        return;
    }
    out.push_str(&format!("\n### {title} ({})\n", ids.len()));
    for id in ids {
        let Some(info) = ontology.rules.get(*id) else {
            continue;
        };
        out.push_str(&format!("\n- **{}** (`{id}`)\n", info.statement));
        match published(ontology, id) {
            Ok((action, rule)) => {
                out.push_str("\n```text\n");
                out.push_str(&rule_lines(&action, &rule));
                out.push_str("\n```\n");
            }
            Err(_) => out.push_str("  A shape written by hand in rules.ttl. Read it there.\n"),
        }
    }
}

/// The summary of what the working tree changes against `base`, as Markdown.
/// `None` when the folder is not in a git repository.
pub(crate) fn summary(dir: &Path, base: Option<&str>) -> anyhow::Result<Option<String>> {
    if git(dir, &["rev-parse", "--git-dir"]).is_none() {
        return Ok(None);
    }
    let base = base.map_or_else(|| default_base(dir), str::to_owned);
    let old = ontology_at(dir, &base)?;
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
    section(&mut out, "Added rules", &new, &added);
    section(&mut out, "Changed rules", &new, &changed);
    section(&mut out, "Retired rules", &old, &retired);
    let count = |now: usize, before: usize, what: &str| {
        (now != before).then(|| format!("{what}: {before} -> {now}"))
    };
    let other: Vec<String> = [
        count(new.concepts.len(), old.concepts.len(), "concepts"),
        count(new.facts.len(), old.facts.len(), "facts"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !other.is_empty() {
        out.push_str(&format!("\nAlso changed: {}.\n", other.join(", ")));
    }
    Ok(Some(out))
}

pub(crate) fn diff(explicit: Option<&Path>, base: Option<&str>) -> anyhow::Result<()> {
    let dir = setup::project_dir(explicit)?;
    match summary(&dir, base)? {
        Some(text) => println!("{text}"),
        None => anyhow::bail!("{} is not in a git repository", dir.display()),
    }
    Ok(())
}

/// The check for CI and for the moment before a commit. It needs no model
/// server and no Claude Code settings.
pub(crate) fn verify(explicit: Option<&Path>, base: Option<&str>) -> anyhow::Result<()> {
    let dir = setup::project_dir(explicit)?;
    let store = Store::open(&dir);
    let mut report = Report::default();
    setup::check_ontology(&mut report, &store, &dir);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    if report.failed == 0
        && let Some(text) = summary(&dir, base)?
    {
        println!("\n{text}");
    }
    anyhow::ensure!(report.failed == 0, "{} check(s) failed", report.failed);
    Ok(())
}
