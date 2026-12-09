use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use vg_model::{SpecExport, read_spec_export};
use vg_store::{IntentImport, Store};
use vg_verify::check_relations;

use crate::IntentAction;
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
