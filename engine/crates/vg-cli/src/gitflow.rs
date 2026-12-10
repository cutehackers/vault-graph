use std::path::Path;
use std::process::Command;

use vg_model::vocab;
use vg_store::{Ontology, Store, Texts};

use crate::rules::{format_published, format_rule_lines};
use crate::setup::{self, Report};

const FILES: [&str; 4] = ["terms.ttl", "actions.ttl", "rules.ttl", "facts.ttl"];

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

pub(crate) fn summarize(dir: &Path, base: Option<&str>) -> anyhow::Result<Option<String>> {
    if run_git(dir, &["rev-parse", "--git-dir"]).is_none() {
        return Ok(None);
    }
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
    Ok(Some(out))
}

pub(crate) fn diff(explicit: Option<&Path>, base: Option<&str>) -> anyhow::Result<()> {
    let dir = setup::find_project_dir(explicit)?;
    match summarize(&dir, base)? {
        Some(text) => println!("{text}"),
        None => anyhow::bail!("{} is not in a git repository", dir.display()),
    }
    Ok(())
}

pub(crate) fn verify(explicit: Option<&Path>, base: Option<&str>) -> anyhow::Result<()> {
    let dir = setup::find_project_dir(explicit)?;
    let store = Store::open(&dir);
    let mut report = Report::default();
    setup::check_ontology(&mut report, &store, &dir);
    println!("\n{} failed, {} warning(s)", report.failed, report.warned);
    if report.failed == 0
        && let Some(text) = summarize(&dir, base)?
    {
        println!("\n{text}");
    }
    anyhow::ensure!(report.failed == 0, "{} check(s) failed", report.failed);
    Ok(())
}
