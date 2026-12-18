use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use vg_model::{
    BlockKind, CompiledGraph, IntentPutSubmission, LightSpecBlock, SpecBlock, SpecExport,
    build_put_export, read_spec_export,
};
use vg_store::{IntentEntitySync, IntentImport, IntentLayer, ProofFloor, Store, read_intent_text};
use vg_verify::{
    CONCEPT_MAP_FILE, CodeReader, IntentFinding, IntentVerdict, ScipIndex, VerifyOptions,
    check_intent_with_options, check_relations,
};

use crate::project;
use crate::{IntentAction, IntentPutArgs};

pub(crate) fn run_intent(explicit: Option<&Path>, action: IntentAction) -> anyhow::Result<()> {
    match action {
        IntentAction::Check { input } => check(explicit, &input),
        IntentAction::Import { input } => import(explicit, &input),
        IntentAction::Put(args) => put(explicit, *args),
    }
}

fn read_text_input(input: &str) -> anyhow::Result<(String, String)> {
    if input == "-" {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .context("cannot read standard input")?;
        Ok((String::from("standard input"), text))
    } else {
        let text =
            std::fs::read_to_string(input).with_context(|| format!("cannot read {input}"))?;
        Ok((input.to_owned(), text))
    }
}

fn read_input(input: &str) -> anyhow::Result<SpecExport> {
    let (name, text) = read_text_input(input)?;
    read_spec_export(&text).with_context(|| format!("{name} is not a spec export"))
}

fn print_report(store: &Store, export: &SpecExport) -> anyhow::Result<()> {
    let ontology = store.load()?;
    for line in check_relations(&ontology, export).format_lines() {
        println!("{line}");
    }
    Ok(())
}

fn check(explicit: Option<&Path>, input: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let export = read_input(input)?;
    print_report(&store, &export)
}

fn format_import_lines(store: &Store, imported: &IntentImport) -> Vec<String> {
    let missing = imported.missing_replaced.iter().map(|link| {
        format!(
            "replaced item not found: {} replaces {}",
            link.from, link.to
        )
    });
    let removed = imported
        .removed
        .iter()
        .map(|name| format!("warning: removed block {name}"));
    let broken = imported.broken_links.iter().map(|link| {
        format!(
            "warning: {} points to the removed block {}",
            link.from, link.to
        )
    });
    let project = store.locate_root().parent().unwrap_or(store.locate_root());
    let shown = imported
        .path
        .strip_prefix(project)
        .unwrap_or(&imported.path);
    missing
        .chain(removed)
        .chain(broken)
        .chain(std::iter::once(format!("wrote {}", shown.display())))
        .collect()
}

fn import(explicit: Option<&Path>, input: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let export = read_input(input)?;
    print_report(&store, &export)?;
    let imported = store.import_intent(&export)?;
    store.sync_entities_from_intent(&export)?;
    vg_reason::compile_store(&store)?;
    for line in format_import_lines(&store, &imported) {
        println!("{line}");
    }
    Ok(())
}

fn format_sync_line(sync: &IntentEntitySync) -> String {
    if sync.created.is_empty() && sync.enriched.is_empty() {
        return String::from("entities: unchanged");
    }
    let created: Vec<&str> = sync.created.iter().map(|id| id.read_text()).collect();
    let enriched: Vec<&str> = sync.enriched.iter().map(|id| id.read_text()).collect();
    format!(
        "entities: {} created ({}), {} enriched ({})",
        sync.created.len(),
        if created.is_empty() {
            String::from("-")
        } else {
            created.join(", ")
        },
        sync.enriched.len(),
        if enriched.is_empty() {
            String::from("-")
        } else {
            enriched.join(", ")
        },
    )
}

fn format_compile_line(store: &Store, compiled: &CompiledGraph) -> String {
    let graph_index = store.open_graph_index();
    let index_path = graph_index.locate_path();
    let project = store.locate_root().parent().unwrap_or(store.locate_root());
    let shown = index_path.strip_prefix(project).unwrap_or(index_path);
    format!(
        "compiled {}: {} entities, {} intent items",
        shown.display(),
        compiled.memory.entities.len(),
        compiled.memory.intents.len(),
    )
}

fn apply_put_export(store: &Store, export: &SpecExport) -> anyhow::Result<Vec<String>> {
    let ontology = store.load()?;
    let mut lines = check_relations(&ontology, export).format_lines();
    let imported = store.import_intent(export)?;
    let sync = store.sync_entities_from_intent(export)?;
    let compiled = vg_reason::compile_store(store)?;
    lines.extend(format_import_lines(store, &imported));
    lines.push(format_sync_line(&sync));
    lines.push(format_compile_line(store, &compiled));
    Ok(lines)
}

pub(crate) fn put_submission(
    store: &Store,
    submission: &IntentPutSubmission,
) -> anyhow::Result<Vec<String>> {
    let existing = store.read_intent_export(&submission.spec)?;
    let export = build_put_export(existing.as_ref(), submission)?;
    apply_put_export(store, &export)
}

fn has_any_put_flag(args: &IntentPutArgs) -> bool {
    args.spec.is_some()
        || args.kind.is_some()
        || args.id.is_some()
        || args.title.is_some()
        || args.text.is_some()
        || args.by.is_some()
        || !args.at.is_empty()
        || !args.basis.is_empty()
        || !args.covers.is_empty()
        || !args.check.is_empty()
        || args.evidence.is_some()
        || !args.replaces.is_empty()
        || !args.verify.is_empty()
        || args.from.is_some()
        || args.rel.is_some()
        || args.to.is_some()
        || args.file.is_some()
}

fn clean_list(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect()
}

fn build_submission_from_flags(
    store: &Store,
    args: IntentPutArgs,
) -> anyhow::Result<IntentPutSubmission> {
    let spec = args
        .spec
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .context("--spec is required when no JSON input is given")?
        .to_owned();
    let existing = store.read_intent_export(&spec)?;
    let parsed_kind = match args.kind.as_deref() {
        Some(raw) => {
            let trimmed = raw.trim();
            let kind = BlockKind::find(&trimmed.to_ascii_uppercase()).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown block kind {trimmed:?}; expected D, I, A, F, R, X, O, or M"
                )
            })?;
            Some(kind)
        }
        None => None,
    };
    let (id, kind) = match (parsed_kind, args.id.as_deref()) {
        (_, Some(raw_id)) => {
            let id = raw_id.trim();
            let first = id.get(..1).and_then(BlockKind::find).ok_or_else(|| {
                anyhow::anyhow!(
                    "invalid block id {id:?}: must start with a kind letter (D, I, A, F, R, X, O, M) followed by a number"
                )
            })?;
            let digits = &id[1..];
            if digits.is_empty()
                || !digits.chars().all(|ch| ch.is_ascii_digit())
                || digits.parse::<u32>().is_err()
            {
                anyhow::bail!("invalid block id {id:?}: must be a kind letter and a whole number");
            }
            if let Some(expected_kind) = parsed_kind
                && first != expected_kind
            {
                anyhow::bail!(
                    "block id {id:?} has kind {first}, which does not match --kind {expected_kind}"
                );
            }
            (id.to_owned(), first)
        }
        (Some(kind), None) => {
            let max_number = existing
                .as_ref()
                .map(|export| {
                    export
                        .blocks
                        .iter()
                        .filter(|block| block.kind == kind)
                        .map(SpecBlock::read_number)
                        .max()
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            (format!("{kind}{}", max_number + 1), kind)
        }
        (None, None) => anyhow::bail!("give --kind or --id when submitting via flags"),
    };

    let title = args
        .title
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let has_m_triple = args.from.as_deref().is_some_and(|s| !s.trim().is_empty())
        && args.rel.as_deref().is_some_and(|s| !s.trim().is_empty())
        && args.to.as_deref().is_some_and(|s| !s.trim().is_empty());
    if title.is_empty() && !(kind == BlockKind::M && has_m_triple) {
        anyhow::bail!("--title is required (except for M blocks with --from, --rel, and --to)");
    }

    let block = LightSpecBlock {
        id,
        kind,
        title,
        text: args.text.unwrap_or_default(),
        by: args.by,
        at: clean_list(args.at),
        basis: clean_list(args.basis),
        covers: clean_list(args.covers),
        check: clean_list(args.check),
        evidence: args.evidence,
        replaces: clean_list(args.replaces),
        verify: clean_list(args.verify),
        from: args.from,
        rel: args.rel,
        to: args.to,
        fields: Vec::new(),
    };
    Ok(IntentPutSubmission {
        spec,
        file: args.file,
        blocks: vec![block],
        work: Vec::new(),
    })
}

fn put(explicit: Option<&Path>, args: IntentPutArgs) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let lines = if let Some(input) = args.input.as_deref() {
        anyhow::ensure!(
            !has_any_put_flag(&args),
            "give either a JSON input path/`-` or flags, not both"
        );
        let (name, text) = read_text_input(input)?;
        let value: serde_json::Value =
            serde_json::from_str(&text).with_context(|| format!("{name} is not valid JSON"))?;
        if value.get("format").is_some() {
            let export =
                read_spec_export(&text).with_context(|| format!("{name} is not a spec export"))?;
            apply_put_export(&store, &export)?
        } else {
            let submission: IntentPutSubmission = serde_json::from_value(value)
                .with_context(|| format!("{name} is not an intent put submission"))?;
            put_submission(&store, &submission)?
        }
    } else {
        let submission = build_submission_from_flags(&store, args)?;
        put_submission(&store, &submission)?
    };
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

const BROKEN_INTENT: &str = "Broken intent";
const BAD_MAP_LINE: &str = "Bad map line";
const NEWLINE_MARK: &str = " | ";
const POSITION_STARTS: &[&str] = &[" at line ", " between line ", " on line ", " line "];

fn drop_positions(error: &str) -> String {
    error
        .split(": ")
        .map(|part| {
            let cut = POSITION_STARTS
                .iter()
                .filter_map(|start| part.find(start))
                .min()
                .unwrap_or(part.len());
            &part[..cut]
        })
        .collect::<Vec<_>>()
        .join(": ")
}

pub(crate) struct IntentSection {
    pub(crate) lines: Vec<String>,
    pub(crate) failed: usize,
    pub(crate) unchecked: usize,
    pub(crate) findings: Vec<IntentFinding>,
}

fn clean_field(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(NEWLINE_MARK)
        .replace('\t', " ")
}

fn format_line(name: &str, id: &str, file: &str, evidence: &str) -> String {
    format!(
        "{}\t{}\t{}\t{}",
        name,
        clean_field(id),
        clean_field(file),
        clean_field(evidence)
    )
}

fn format_finding(finding: &IntentFinding) -> String {
    let id = if finding.spec.is_empty() && finding.block.is_empty() {
        format!("concepts:{}", finding.place)
    } else {
        format!("{}:{}", finding.spec, finding.block)
    };
    format_line(
        finding.verdict.read_name(),
        &id,
        &finding.file,
        &finding.evidence,
    )
}

fn show_path(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn read_intent_files(store: &Store, dir: &Path) -> anyhow::Result<(IntentLayer, Vec<String>)> {
    let mut layer = IntentLayer::default();
    let mut broken = Vec::new();
    for path in store.list_intent_files()? {
        let shown = show_path(dir, &path);
        let spec = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {shown}: {error}"))
            .and_then(|text| {
                read_intent_text(Path::new(&shown), &text).map_err(|error| error.to_string())
            });
        match read {
            Ok(read) => {
                layer.items.extend(read.items);
                layer.work.extend(read.work);
            }
            Err(error) => broken.push(format_line(
                BROKEN_INTENT,
                &format!("{spec}:"),
                &shown,
                &drop_positions(&error),
            )),
        }
    }
    Ok((layer, broken))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn check_intent_section<R: CodeReader>(
    dir: &Path,
    project_files: Option<&[String]>,
    report_text: Option<&str>,
    scip: Option<&ScipIndex>,
    min_proof_override: Option<ProofFloor>,
    reader: &R,
    commit: &str,
) -> anyhow::Result<Option<IntentSection>> {
    let store = Store::open(dir);
    let (layer, broken) = read_intent_files(&store, dir)?;
    if layer.items.is_empty() && broken.is_empty() {
        return Ok(None);
    }
    let map = store.read_concept_map()?;
    let config = store.read_config()?;
    let findings = check_intent_with_options(
        &layer,
        &map,
        project_files,
        reader,
        |path: &Path| std::fs::read(dir.join(path)),
        report_text,
        commit,
        VerifyOptions {
            scip,
            extra_assertions: &config.verify.extra_assertions,
            min_proof: min_proof_override.unwrap_or(config.verify.min_proof),
            max_callee_hops: config.verify.read_max_callee_hops(),
            tier1_max_hops: config.verify.read_tier1_max_hops(),
        },
    )?;
    let failed = broken.len()
        + map.broken.len()
        + findings
            .iter()
            .filter(|finding| finding.verdict.is_failure())
            .count();
    let unchecked = findings
        .iter()
        .filter(|finding| finding.verdict == IntentVerdict::Unchecked)
        .count();
    let map_lines = map
        .broken
        .iter()
        .map(|error| format_line(BAD_MAP_LINE, "concepts:", CONCEPT_MAP_FILE, error));
    let lines = broken
        .into_iter()
        .chain(findings.iter().map(format_finding))
        .chain(map_lines)
        .collect();
    Ok(Some(IntentSection {
        lines,
        failed,
        unchecked,
        findings,
    }))
}
