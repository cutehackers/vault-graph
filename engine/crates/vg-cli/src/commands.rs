use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use vg_model::{Frame, ProposalSubmission, RuleRecord, ToolCall, export_turtle};
use vg_store::{Store, VerdictRecord, read_clock};
use vg_verify::Gate;

use crate::project;
use crate::tester::GateTester;

pub(crate) fn init(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = match explicit {
        Some(dir) => dir.to_owned(),
        None => std::env::current_dir().context("cannot read the current folder")?,
    };
    let store = Store::open(&dir);
    store.init(crate::sharing::find_sharing(&dir))?;
    println!("Created {}", store.locate_root().display());
    Ok(())
}

fn read_proposal_input(input: &str) -> anyhow::Result<ProposalSubmission> {
    let (name, text) = if input == "-" {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .context("cannot read standard input")?;
        (String::from("standard input"), text)
    } else {
        let text =
            std::fs::read_to_string(input).with_context(|| format!("cannot read {input}"))?;
        (input.to_owned(), text)
    };
    serde_json::from_str(&text).with_context(|| format!("{name} is not a valid proposal JSON"))
}

pub(crate) fn format_proposal_report(report: &vg_build::ProposalReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Queued for review: {}\n", report.queued.len()));
    for (id, summary) in &report.queued {
        out.push_str(&format!("  [{id}] {summary}\n"));
    }
    if !report.auto_published.is_empty() {
        out.push_str(&format!(
            "Auto-published (unconfirmed): {}\n",
            report.auto_published.len()
        ));
        for (id, summary) in &report.auto_published {
            out.push_str(&format!("  [{id}] {summary}\n"));
        }
    }
    if !report.rejected.is_empty() {
        out.push_str(&format!("Refused: {}\n", report.rejected.len()));
        for rejected in &report.rejected {
            out.push_str(&format!("  {}: {}\n", rejected.what, rejected.reason));
        }
    }
    if !report.queued.is_empty() {
        out.push_str("Run `vg review` to inspect and approve.");
    }
    out.trim_end().to_owned()
}

pub(crate) fn propose(explicit: Option<&Path>, input: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let project_dir = store
        .locate_root()
        .parent()
        .unwrap_or(store.locate_root())
        .to_owned();
    let submission = read_proposal_input(input)?;
    let report = vg_build::propose(&store, &project_dir, submission, &GateTester)?;
    println!("{}", format_proposal_report(&report));
    Ok(())
}

fn format_extract_report(report: &vg_build::ExtractReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Queued for review: {}\n", report.queued.len()));
    for (id, summary) in &report.queued {
        out.push_str(&format!("  [{id}] {summary}\n"));
    }
    if !report.merged_with_existing.is_empty() {
        out.push_str(&format!(
            "Merged with existing: {}\n",
            report.merged_with_existing.len()
        ));
        for (label, target) in &report.merged_with_existing {
            out.push_str(&format!("  {label} -> {target}\n"));
        }
    }
    if !report.merge_candidates.is_empty() {
        out.push_str(&format!(
            "Merge candidates: {}\n",
            report.merge_candidates.len()
        ));
        for candidate in &report.merge_candidates {
            out.push_str(&format!(
                "  {} -> {} ({})\n",
                candidate.source, candidate.target, candidate.reason
            ));
        }
    }
    if report.filtered_out_entities > 0 || report.filtered_out_relations > 0 {
        out.push_str(&format!(
            "Outside verifiable scope (skipped): {} entity(ies), {} relation(s)\n",
            report.filtered_out_entities, report.filtered_out_relations
        ));
    }
    if !report.rejected.is_empty() {
        out.push_str(&format!("Refused: {}\n", report.rejected.len()));
        for rejected in &report.rejected {
            out.push_str(&format!("  {}: {}\n", rejected.what, rejected.reason));
        }
    }
    if !report.queued.is_empty() {
        out.push_str("Run `vg review` to inspect and approve.");
    }
    out.trim_end().to_owned()
}

pub(crate) fn extract(
    explicit: Option<&Path>,
    doc: Option<&str>,
    from_onto: Option<&Path>,
    from_proposals: Option<&str>,
    base_url: Option<String>,
    model: Option<String>,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !(from_onto.is_some() && from_proposals.is_some()),
        "give either `--from-onto` or `--from-proposals`, not both"
    );
    let store = project::open_existing(explicit)?;
    let project_dir = store
        .locate_root()
        .parent()
        .unwrap_or(store.locate_root())
        .to_owned();
    let report = if let Some(onto_path) = from_onto {
        let text = std::fs::read_to_string(onto_path)
            .with_context(|| format!("cannot read {}", onto_path.display()))?;
        let (submission, mut skipped) = vg_build::convert_onto_json(&text, &project_dir, doc)?;
        let mut report = vg_build::extract_from_submission(&store, &project_dir, submission, doc)?;
        skipped.extend(report.rejected);
        report.rejected = skipped;
        report
    } else if let Some(input) = from_proposals {
        let submission = read_proposal_input(input)?;
        vg_build::extract_from_submission(&store, &project_dir, submission, doc)?
    } else {
        let doc_path = doc.context("give a document path, `--from-onto`, or `--from-proposals`")?;
        let resolved_url = base_url.or_else(|| std::env::var("VG_EXTRACT_URL").ok());
        let resolved_model = model.or_else(|| std::env::var("VG_EXTRACT_MODEL").ok());
        let api_key = std::env::var("VG_EXTRACT_API_KEY").ok();
        let extractor = vg_build::LocalModelExtractor::make(resolved_url, resolved_model, api_key);
        vg_build::extract_document(&store, &project_dir, doc_path, &extractor)?
    };
    println!("{}", format_extract_report(&report));
    Ok(())
}

pub(crate) fn compile(explicit: Option<&Path>) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let compiled = vg_reason::compile_store(&store)?;
    println!(
        "Compiled {}: {} entities, {} rules, {} facts, {} inferred kinds, {} inferred triples",
        store.open_graph_index().locate_path().display(),
        compiled.memory.entities.len(),
        compiled.gate.rules.len(),
        compiled.memory.facts.len(),
        compiled.report.inferred_kinds,
        compiled.report.inferred_triples,
    );
    for violation in &compiled.report.violations {
        println!(
            "  schema violation [{}]: {}",
            violation.fact_id, violation.message
        );
    }
    for contradiction in &compiled.report.contradictions {
        println!(
            "  contradiction [{}]: {}",
            contradiction.kind, contradiction.message
        );
    }
    Ok(())
}

pub(crate) fn export(explicit: Option<&Path>, turtle: bool) -> anyhow::Result<()> {
    anyhow::ensure!(
        turtle,
        "choose an export format, for example `vg export --turtle`"
    );
    let store = project::open_existing(explicit)?;
    let compiled = vg_reason::compile_in_memory(&store)?;
    let frame = Frame {
        kinds: compiled.memory.kinds,
        relations: compiled.memory.relations,
    };
    let rules: Vec<RuleRecord> = compiled
        .gate
        .rules
        .into_iter()
        .filter_map(|rule| {
            let action = compiled
                .gate
                .actions
                .iter()
                .find(|action| action.id == rule.action)
                .cloned()?;
            Some(RuleRecord { action, rule })
        })
        .collect();
    let text = export_turtle(
        &frame,
        &compiled.memory.entities,
        &compiled.memory.facts,
        &rules,
        &compiled.memory.inferred_triples,
        &compiled.gate.kind_ancestors,
    );
    print!("{text}");
    Ok(())
}

pub(crate) fn check_and_log(
    store: &Store,
    session_id: Option<String>,
    call: ToolCall,
) -> anyhow::Result<vg_model::Verdict> {
    store.check_format()?;
    let verdict = if !store.has_rules() {
        vg_model::Verdict::Allow
    } else {
        let gate = Gate::make();
        let cached = store
            .compute_graph_fingerprint()
            .ok()
            .and_then(|fingerprint| {
                store
                    .open_graph_index()
                    .read_compact_gate_if_current(fingerprint)
                    .ok()
                    .flatten()
            });
        match cached {
            Some(compact) => gate.check_compact_gate(&compact, &call)?,
            None => match vg_reason::compile_store(store) {
                Ok(compiled) => gate.check_gate_section(&compiled.gate, &call)?,
                Err(_) => {
                    let ontology = store.load_rules()?;
                    gate.check(&ontology, &call)?
                }
            },
        }
    };
    if let Err(err) = store.log_verdict(&VerdictRecord {
        at: read_clock(),
        session_id,
        call: trim_for_the_log(call, &verdict),
        verdict: verdict.clone(),
    }) {
        eprintln!("vg: the verdict was not logged: {err}");
    }
    Ok(verdict)
}

const LOGGED_CHARS: usize = 400;

fn trim_for_the_log(mut call: ToolCall, verdict: &vg_model::Verdict) -> ToolCall {
    if !verdict.is_allow() {
        return call;
    }
    if let Some(fields) = call.input.as_object_mut() {
        for value in fields.values_mut() {
            let long = match value {
                serde_json::Value::String(text) => text.chars().count() > LOGGED_CHARS,
                serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
                _ => false,
            };
            if long {
                let text = match &*value {
                    serde_json::Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let mut short: String = text.chars().take(LOGGED_CHARS).collect();
                if short.len() < text.len() {
                    short.push('…');
                }
                *value = serde_json::Value::String(short);
            }
        }
    }
    call
}

pub(crate) fn check(explicit: Option<&Path>, tool: String, input: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let input = serde_json::from_str(input).context("--input is not valid JSON")?;
    let verdict = check_and_log(&store, None, ToolCall { tool, input })?;
    match verdict.format_reason() {
        Some(reason) => println!("{reason}"),
        None => println!("allow"),
    }
    Ok(())
}
