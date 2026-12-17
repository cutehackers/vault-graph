use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vg_build::{BatchAnswer, BatchChoice, BatchEntry, BatchOutcome, Conflict, vault};
use vg_model::{Approval, Approver, FactId, GateSection, Source, VaultPage};
use vg_store::{Ontology, Store, VaultRef, read_clock};
use vg_verify::{QueryResult, is_current_vault_page};

use crate::setup::Report;
use crate::{FactsAction, FrameAction, VaultAction, project};

pub(crate) const SHOWN_IN_A_LIST: usize = 5;

const BATCH_SECTIONS: [&str; 2] = [
    "Proposed kinds and relation schemas:",
    "Concepts of the concept map that match no entity:",
];

fn find_batch_section(entry: &BatchEntry) -> usize {
    match entry {
        BatchEntry::Proposal(_) => 0,
        BatchEntry::Concept(_) => 1,
    }
}

pub(crate) fn has_a_concept_line(entries: &[BatchEntry]) -> bool {
    entries
        .iter()
        .any(|entry| matches!(entry, BatchEntry::Concept(_)))
}

pub(crate) const CONCEPT_ANSWER: &str = "A concept line is answered only by what the user says about it: `<number>=entity:<entity>` in `choose` when the user says it is another spelling of an entity, or `<number>=new:<kind>` when the user says it is a new entity of that kind. A concept line the user does not answer stays in the list.";

pub(crate) fn format_batch(entries: &[BatchEntry]) -> String {
    let mut out = String::new();
    for (section, title) in BATCH_SECTIONS.iter().enumerate() {
        let lines: Vec<(usize, &BatchEntry)> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| find_batch_section(entry) == section)
            .collect();
        if lines.is_empty() {
            continue;
        }
        out.push_str(title);
        out.push('\n');
        for (index, entry) in lines {
            out.push_str(&format!("  {}. {}\n", index + 1, entry.summarize()));
        }
    }
    out
}

pub(crate) fn parse_choices(texts: &[String]) -> anyhow::Result<Vec<(usize, BatchChoice)>> {
    texts
        .iter()
        .map(|text| {
            let (number, choice) = text
                .split_once('=')
                .with_context(|| format!("`{text}` is not `<number>=<choice>`"))?;
            let number: usize = number
                .trim()
                .parse()
                .with_context(|| format!("`{number}` is not a number of the list"))?;
            Ok((number, BatchChoice::parse(choice)?))
        })
        .collect()
}

pub(crate) fn format_outcome(outcome: &BatchOutcome) -> String {
    let mut out = format!(
        "Approved {}, rejected {}.",
        outcome.approved.len(),
        outcome.rejected.len()
    );
    for line in &outcome.approved {
        out.push_str(&format!("\n  approved: {line}"));
    }
    for line in &outcome.rejected {
        out.push_str(&format!("\n  rejected: {line}"));
    }
    for line in &outcome.failed {
        out.push_str(&format!("\n  not done: {line}"));
    }
    out
}

pub(crate) fn approve_all(
    store: &Store,
    by: Approver,
    except: Vec<usize>,
    choose: &[String],
    words: &str,
) -> anyhow::Result<BatchOutcome> {
    let answer = BatchAnswer {
        except,
        choose: parse_choices(choose)?,
        words: words.to_owned(),
    };
    let outcome = vg_build::answer_batch(
        store,
        Approval {
            by,
            at: read_clock(),
        },
        &answer,
    )?;
    let _ = vg_reason::compile_store(store);
    Ok(outcome)
}

fn label_page(page: &VaultPage) -> &str {
    if page.kind.is_empty() {
        "page"
    } else {
        &page.kind
    }
}

pub(crate) fn load_current_pages(found: &QueryResult) -> Vec<&VaultPage> {
    found
        .pages
        .iter()
        .filter(|page| is_current_vault_page(page))
        .collect()
}

pub(crate) fn format_page_line(page: &VaultPage) -> String {
    let date = page
        .date
        .as_deref()
        .map_or_else(String::new, |date| format!(" ({date})"));
    let summary = if page.summary.is_empty() || page.summary == page.title {
        String::new()
    } else {
        format!(": {}", page.summary)
    };
    format!("{}: {}{date}{summary}", label_page(page), page.title)
}

fn describe_intent_kind(kind: &str) -> &'static str {
    match kind {
        "I" => "invariant",
        "D" => "decision",
        "M" => "design relation",
        "A" => "acceptance criterion",
        "F" => "failure behaviour",
        "R" => "risk",
        "X" => "fact",
        "O" => "open question",
        _ => "spec item",
    }
}

pub(crate) fn format_query_result(found: &QueryResult, gate: &GateSection) -> String {
    let mut out = String::new();
    for entity in &found.entities {
        out.push_str(&format!("entity: {}", entity.label));
        let kinds = gate
            .entity_kinds
            .get(&entity.id)
            .map(Vec::as_slice)
            .unwrap_or(&entity.kinds);
        if !kinds.is_empty() {
            let names: Vec<&str> = kinds.iter().map(vg_model::KindId::read_text).collect();
            out.push_str(&format!(" (kinds: {})", names.join(", ")));
        }
        if !entity.aliases.is_empty() {
            out.push_str(&format!(" (also: {})", entity.aliases.join(", ")));
        }
        if !entity.anchors.is_empty() {
            out.push_str(&format!(" (anchors: {})", entity.anchors.join(", ")));
        }
        out.push('\n');
    }
    for rule in &found.rules {
        out.push_str(&format!("rule: {}\n", rule.statement));
        if !rule.evidence.quote.is_empty() {
            out.push_str(&format!(
                "  evidence: \"{}\" ({})\n",
                rule.evidence.quote,
                rule.evidence.source.label()
            ));
        }
        if !rule.alternative.is_empty() {
            out.push_str(&format!("  instead: {}\n", rule.alternative));
        }
    }
    for item in found.near_intents.iter().chain(&found.intents) {
        out.push_str(&format!(
            "{} {} ({}): {}\n",
            describe_intent_kind(&item.kind),
            item.block,
            item.spec,
            item.title
        ));
        if !item.by.is_empty() {
            out.push_str(&format!("  by: {}\n", item.by));
        }
        if !item.source.is_empty() {
            out.push_str(&format!("  source: {}\n", item.source));
        }
        if !item.evidence_line.is_empty() {
            out.push_str(&format!("  evidence: {}\n", item.evidence_line));
        }
    }
    for criterion in &found.acceptance {
        if criterion.title.is_empty() {
            out.push_str(&format!(
                "acceptance criterion {} ({})\n",
                criterion.block, criterion.spec
            ));
        } else {
            out.push_str(&format!(
                "acceptance criterion {} ({}): {}\n",
                criterion.block, criterion.spec, criterion.title
            ));
        }
        for invariant in &criterion.invariants {
            if invariant.title.is_empty() {
                out.push_str(&format!("  covers: {}\n", invariant.block));
            } else {
                out.push_str(&format!(
                    "  covers: {} {}\n",
                    invariant.block, invariant.title
                ));
            }
        }
        let tags: Vec<String> = criterion
            .invariants
            .iter()
            .map(|invariant| format!("// vg:{}", invariant.block))
            .collect();
        if tags.is_empty() {
            out.push_str(&format!(
                "  bind: {} check as <path>#<test_name>\n",
                criterion.block
            ));
        } else {
            out.push_str(&format!(
                "  bind: {} check as <path>#<test_name> (or {})\n",
                criterion.block,
                tags.join(", ")
            ));
        }
    }
    for fact in &found.facts {
        out.push_str(&format!("fact: {}", fact.statement));
        if let Some(date) = &fact.valid_from {
            out.push_str(&format!(" (since {date})"));
        }
        out.push('\n');
        if !fact.evidence.quote.is_empty() && fact.evidence.quote != fact.statement {
            out.push_str(&format!(
                "  evidence: \"{}\" ({})\n",
                fact.evidence.quote,
                fact.evidence.source.label()
            ));
        }
    }
    for triple in &found.inferred_triples {
        out.push_str(&format!(
            "inferred: {} {} {}\n",
            triple.subject, triple.predicate, triple.object
        ));
    }
    for violation in &found.violations {
        out.push_str(&format!("schema violation: {}\n", violation.message));
    }
    for contradiction in &found.contradictions {
        out.push_str(&format!(
            "two answers: {}\n  Ask the user which one holds. Then call vg_state with the user's words: the fact that holds in `statement` and the other in `replaces`, or the other in `holds_with` when the user says both hold.\n",
            contradiction.message
        ));
    }
    for page in load_current_pages(found) {
        out.push_str(&format!(
            "{}\n  page: {}/{}\n",
            format_page_line(page),
            page.vault,
            page.path
        ));
    }
    out
}

pub(crate) fn format_conflict(conflict: &Conflict) -> String {
    conflict
        .facts
        .iter()
        .map(|fact| format!("\"{}\" ({})", fact.statement, fact.evidence.source.label()))
        .collect::<Vec<_>>()
        .join(" and ")
}

pub(crate) fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn find_lost_quotes(
    ontology: &Ontology,
    dir: &Path,
) -> BTreeMap<String, Vec<(String, String)>> {
    let mut documents: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut lost: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let replaced = ontology.list_superseded();
    for fact in &ontology.facts {
        let Source::Document { path } = &fact.evidence.source else {
            continue;
        };
        if path.is_empty() || fact.evidence.quote.is_empty() || replaced.contains(&fact.id) {
            continue;
        }
        let text = documents.entry(path.clone()).or_insert_with(|| {
            std::fs::read_to_string(dir.join(path))
                .ok()
                .map(|t| squash(&t))
        });
        let there = text
            .as_ref()
            .is_some_and(|text| text.contains(&squash(&fact.evidence.quote)));
        if !there {
            lost.entry(path.clone())
                .or_default()
                .push((fact.id.to_string(), fact.statement.clone()));
        }
    }
    lost
}

pub(crate) fn check_facts(report: &mut Report, store: &Store, ontology: &Ontology, dir: &Path) {
    for (path, facts) in find_lost_quotes(ontology, dir) {
        let shown: Vec<String> = facts
            .iter()
            .take(SHOWN_IN_A_LIST)
            .map(|(id, statement)| format!("{statement} [{id}]"))
            .collect();
        let more = facts.len().saturating_sub(SHOWN_IN_A_LIST);
        report.warn(
            &format!(
                "{} fact(s) quote a sentence that is no longer in {path}: {}{}. The facts stay",
                facts.len(),
                shown.join("; "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ),
            "if a fact still holds, leave it. If the document changed its mind, correct it in `vg review open`, or run `vg facts retire <id>`",
        );
    }
    let thin: Vec<String> = ontology
        .facts
        .iter()
        .filter(|fact| !fact.confirmed)
        .filter(|fact| vg_build::find_evidence_problem(ontology, fact).is_some())
        .map(|fact| format!("{} [{}]", fact.statement, fact.id.read_text()))
        .collect();
    if !thin.is_empty() {
        let more = thin.len().saturating_sub(SHOWN_IN_A_LIST);
        let shown: Vec<&str> = thin
            .iter()
            .take(SHOWN_IN_A_LIST)
            .map(String::as_str)
            .collect();
        report.warn(
            &format!(
                "{} fact(s) quote a sentence that does not name both of their entities: {}{}",
                thin.len(),
                shown.join("; "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ),
            "read them in `vg review open`. Confirm a fact that holds, or run `vg facts retire <id>`",
        );
    }
    match vg_build::list_conflicts_in(store, ontology) {
        Ok(conflicts) if conflicts.is_empty() => {}
        Ok(conflicts) => {
            let more = conflicts.len().saturating_sub(SHOWN_IN_A_LIST);
            let shown: Vec<String> = conflicts
                .iter()
                .take(SHOWN_IN_A_LIST)
                .map(format_conflict)
                .collect();
            report.warn(
                &format!(
                    "{} thing(s) have two answers in different documents: {}{}",
                    conflicts.len(),
                    shown.join("; "),
                    if more > 0 {
                        format!(" and {more} more")
                    } else {
                        String::new()
                    }
                ),
                "see them with `vg facts conflicts`. Correct the document that is wrong and retire the old fact with `vg facts retire <id>`. If both hold, run `vg facts keep-both <id> <id>`",
            );
        }
        Err(err) => report.warn(
            &format!("the facts could not be compared: {err}"),
            "run `vg doctor` again",
        ),
    }
    match store.list_held_facts() {
        Ok(held) if held.is_empty() => {}
        Ok(held) => report.note_ok(&format!(
            "{} fact(s) are held back. See them and the reasons with `vg facts held`",
            held.len()
        )),
        Err(err) => report.fail(
            &format!("the held facts cannot be read: {err}"),
            "delete the broken file in .vg/ontology/held",
        ),
    }
}

pub(crate) fn check_untyped(report: &mut Report, store: &Store) {
    let Ok(ontology) = store.load() else {
        return;
    };
    let untyped = vg_build::list_untyped_entities(&ontology);
    if untyped.is_empty() {
        return;
    }
    let shown: Vec<&str> = untyped
        .iter()
        .take(SHOWN_IN_A_LIST)
        .map(|entity| entity.label.as_str())
        .collect();
    report.warn(
        &format!(
            "{} entity(ies) have no kind, for example {}",
            untyped.len(),
            shown.join(", ")
        ),
        "assign a kind in `vg review open`, or ask the coding agent to propose kinds with `vg_propose`",
    );
}

pub(crate) fn run_facts(explicit: Option<&Path>, action: FactsAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        FactsAction::List => {
            let ontology = store.load()?;
            let superseded = ontology.list_superseded();
            if ontology.facts.is_empty() {
                println!("No fact is published.");
            }
            for fact in &ontology.facts {
                let mut marks = Vec::new();
                if let Some(date) = &fact.valid_from {
                    marks.push(format!("since {date}"));
                }
                if let Some(old) = &fact.supersedes {
                    marks.push(format!("replaces {old}"));
                }
                if superseded.contains(&fact.id) {
                    marks.push("replaced".to_owned());
                }
                println!("[{}] {}", fact.id, fact.statement);
                println!(
                    "    quote: \"{}\" ({}){}",
                    fact.evidence.quote,
                    fact.evidence.source.label(),
                    if marks.is_empty() {
                        String::new()
                    } else {
                        format!("\n    {}", marks.join(", "))
                    }
                );
            }
            let held = store.list_held_facts()?.len();
            if held > 0 {
                println!("{held} more fact(s) are held back. See them with `vg facts held`.");
            }
        }
        FactsAction::Held => {
            let held = store.list_held_facts()?;
            if held.is_empty() {
                println!("No fact is held back.");
            }
            for item in held {
                println!("[{}] {}", item.fact.id, item.fact.statement);
                println!("    not published: {}", item.reason);
                println!(
                    "    quote: \"{}\" ({})",
                    item.fact.evidence.quote,
                    item.fact.evidence.source.label()
                );
            }
        }
        FactsAction::Conflicts => {
            let conflicts = vg_build::list_conflicts(&store)?;
            if conflicts.is_empty() {
                println!("No two documents give different answers.");
            }
            for conflict in &conflicts {
                println!(
                    "{} {}: {} answers",
                    conflict.subject,
                    conflict.predicate,
                    conflict.facts.len()
                );
                for fact in &conflict.facts {
                    println!("  [{}] {}", fact.id, fact.statement);
                    println!(
                        "      quote: \"{}\" ({})",
                        fact.evidence.quote,
                        fact.evidence.source.label()
                    );
                }
            }
            if !conflicts.is_empty() {
                println!(
                    "Retire the outdated fact with `vg facts retire <id>`. If both hold, run `vg facts keep-both <id> <id>`."
                );
            }
        }
        FactsAction::KeepBoth { first, second } => {
            let conflict = vg_build::keep_both(&store, &first, &second, Approver::Terminal)?;
            let _ = vg_reason::compile_store(&store);
            println!(
                "Recorded that both hold: {}. vg no longer reports them.",
                format_conflict(&conflict)
            );
        }
        FactsAction::Replace { old, new } => {
            let (new, old) = vg_build::replace_fact(&store, &new, &old, Approver::Terminal)?;
            println!(
                "Recorded that \"{}\" replaces \"{}\". The old fact stays in facts.jsonl and no longer reaches Claude.",
                new.statement, old.statement
            );
        }
        FactsAction::Retire { id } => {
            let id = FactId::make(&id)?;
            let published = store.remove_fact(&id)?;
            let held = store.release_held(&id)?;
            anyhow::ensure!(
                published || held,
                "no fact has the id {id}. Run `vg facts` or `vg facts held` to see the ids."
            );
            vg_build::write_judgment(
                &store,
                Approver::Terminal,
                "reject_fact",
                id.read_text(),
                &[],
            )?;
            let _ = vg_reason::compile_store(&store);
            println!("Retired {id}.");
        }
    }
    Ok(())
}

pub(crate) fn run_frame(explicit: Option<&Path>, action: FrameAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        FrameAction::Show => {
            let ontology = store.load()?;
            if ontology.kinds.is_empty() {
                println!("No kind yet. Submit kinds with `vg propose` or `vg_propose`.");
            }
            for kind in &ontology.kinds {
                let entities: Vec<&str> = ontology
                    .list_active_entities()
                    .filter(|entity| entity.kinds.contains(&kind.id))
                    .map(|entity| entity.label.as_str())
                    .collect();
                let parent = kind
                    .parent
                    .as_ref()
                    .map_or_else(String::new, |parent| format!(" (< {parent})"));
                println!(
                    "kind {}{parent}: {} ({} entities{}{})",
                    kind.label,
                    kind.description,
                    entities.len(),
                    if entities.is_empty() { "" } else { ": " },
                    entities
                        .iter()
                        .take(SHOWN_IN_A_LIST)
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            for schema in &ontology.relation_schemas {
                let qualifier = if schema.forbidden { "forbidden " } else { "" };
                let inverse = schema
                    .inverse
                    .as_deref()
                    .map_or_else(String::new, |inv| format!(" (inverse: {inv})"));
                println!(
                    "{qualifier}relation {}: {} -> {}{inverse}{}",
                    schema.predicate,
                    schema.from,
                    schema.to,
                    if schema.description.is_empty() {
                        String::new()
                    } else {
                        format!(". {}", schema.description)
                    }
                );
            }
            let untyped = vg_build::list_untyped_entities(&ontology);
            if !untyped.is_empty() {
                println!("{} entity(ies) have no kind.", untyped.len());
            }
        }
    }
    Ok(())
}

fn make_absolute(path: &Path) -> anyhow::Result<PathBuf> {
    std::fs::canonicalize(path).with_context(|| format!("{} does not exist", path.display()))
}

pub(crate) fn run_vault(explicit: Option<&Path>, action: VaultAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let mut config = store.read_local_config()?;
    match action {
        VaultAction::Add { path } => {
            let full = make_absolute(&path)?;
            anyhow::ensure!(full.is_dir(), "{} is not a folder", full.display());
            let text = full.display().to_string();
            if !config.vault.iter().any(|vault| vault.path == text) {
                config.vault.push(VaultRef { path: text });
                let root = store.locate_root();
                store.init(crate::sharing::find_sharing(root.parent().unwrap_or(root)))?;
                store.write_local_config(&config)?;
            }
            sync_and_say(&store)?;
        }
        VaultAction::Remove { path } => {
            let text = make_absolute(&path).map_or_else(
                |_| path.display().to_string(),
                |full| full.display().to_string(),
            );
            let before = config.vault.len();
            config.vault.retain(|vault| vault.path != text);
            anyhow::ensure!(
                config.vault.len() < before,
                "{text} is not one of the Vaults of this project. Run `vg vault list`."
            );
            store.write_local_config(&config)?;
            sync_and_say(&store)?;
        }
        VaultAction::List => {
            if config.vault.is_empty() {
                println!("No Vault is linked. Link one with `vg vault add <folder>`.");
            }
            for vault in &config.vault {
                println!("{}", vault.path);
            }
        }
        VaultAction::Sync => sync_and_say(&store)?,
    }
    Ok(())
}

fn sync_and_say(store: &Store) -> anyhow::Result<()> {
    let report = vault::sync(store)?;
    println!(
        "Read {} Vault(s): {} page(s), {} read again, {} linked to an entity. Nothing was written to a Vault.",
        report.vaults, report.pages, report.read_again, report.linked
    );
    for problem in &report.problems {
        println!("  problem: {problem}");
    }
    Ok(())
}
