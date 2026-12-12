use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use vg_model::{SpecExport, read_spec_export};
use vg_store::{IntentImport, IntentLayer, Store, read_intent_text};
use vg_verify::{CONCEPT_MAP_FILE, IntentFinding, IntentVerdict, check_intent, check_relations};

use crate::IntentAction;
use crate::code_reader::load_code_reader;
use crate::project;

pub(crate) fn run_intent(explicit: Option<&Path>, action: IntentAction) -> anyhow::Result<()> {
    match action {
        IntentAction::Check { input } => check(explicit, &input),
        IntentAction::Import { input } => import(explicit, &input),
    }
}

fn read_input(input: &str) -> anyhow::Result<SpecExport> {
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
    for line in format_import_lines(&store, &imported) {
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

pub(crate) fn check_intent_section(
    dir: &Path,
    project_files: Option<&[String]>,
    report_text: Option<&str>,
    commit: &str,
) -> anyhow::Result<Option<IntentSection>> {
    let store = Store::open(dir);
    let (layer, broken) = read_intent_files(&store, dir)?;
    if layer.items.is_empty() && broken.is_empty() {
        return Ok(None);
    }
    let map = store.read_concept_map()?;
    let reader = load_code_reader()?;
    let reader = reader.as_ref();
    let findings = check_intent(
        &layer,
        &map,
        project_files,
        reader,
        |path: &Path| std::fs::read(dir.join(path)),
        report_text,
        commit,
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
