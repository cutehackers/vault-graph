use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vg_model::{GateSection, IndexedAcceptanceCriterion, MemorySection};
use vg_store::Store;
use vg_verify::{
    AstGrepReader, CodeReader, QueryContext, QueryIntentItem, QueryResult,
    list_enclosing_definitions, query_graph,
};

use crate::gitflow::run_git;
use crate::project;

const SECTIONS: [(&str, &str); 3] = [
    ("I", "Invariants"),
    ("D", "Decisions"),
    ("M", "Design relations"),
];
const OTHER_SECTION: &str = "Other items";
const NEAR_TITLE: &str = "Promises of this line";
const REST_TITLE: &str = "Other promises of this file";
const SHORT_COMMIT: usize = 7;

struct BlamedCommit {
    name: String,
    subject: String,
}

struct LineFacts {
    definitions: Vec<String>,
    commit: Option<BlamedCommit>,
}

fn split_target(target: &str) -> (&str, Option<usize>) {
    match target.rsplit_once(':') {
        Some((file, line)) if !file.is_empty() && !line.is_empty() => match line.parse() {
            Ok(line) => (file, Some(line)),
            Err(_) => (target, None),
        },
        _ => (target, None),
    }
}

fn resolve_existing(path: &Path) -> PathBuf {
    for base in path.ancestors() {
        if let Ok(real) = base.canonicalize() {
            return match path.strip_prefix(base) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_owned()
}

pub(crate) fn make_project_relative(project: &Path, file: &str) -> String {
    let given = Path::new(file);
    let root = project
        .canonicalize()
        .unwrap_or_else(|_| project.to_owned());
    let mut candidates = Vec::new();
    if given.is_absolute() {
        candidates.push(given.to_owned());
    } else {
        if let Ok(current) = std::env::current_dir() {
            candidates.push(current.join(given));
        }
        candidates.push(project.join(given));
    }
    for candidate in candidates
        .iter()
        .filter(|path| path.exists())
        .chain(candidates.iter().filter(|path| !path.exists()))
    {
        let resolved = resolve_existing(candidate);
        if let Ok(relative) = resolved.strip_prefix(&root) {
            let parts: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            if !parts.is_empty() {
                return parts.join("/");
            }
        }
    }
    file.replace('\\', "/").trim_start_matches("./").to_owned()
}

pub(crate) fn load_compiled_graph(store: &Store) -> anyhow::Result<(GateSection, MemorySection)> {
    store.check_format()?;
    let fingerprint = store.compute_graph_fingerprint()?;
    if let Some(pair) = store
        .open_graph_index()
        .read_gate_and_memory_if_current(fingerprint)?
    {
        return Ok(pair);
    }
    let compiled = vg_reason::compile_store(store)?;
    Ok((compiled.gate, compiled.memory))
}

fn load_compiled_graph_read_only(store: &Store) -> anyhow::Result<(GateSection, MemorySection)> {
    store.check_format()?;
    let fingerprint = store.compute_graph_fingerprint()?;
    if let Some(pair) = store
        .open_graph_index()
        .read_gate_and_memory_if_current(fingerprint)?
    {
        return Ok(pair);
    }
    let compiled = vg_reason::compile_in_memory(store)?;
    Ok((compiled.gate, compiled.memory))
}

fn list_the_definitions(path: &str, source: &str, line: usize) -> Vec<String> {
    let Some(facts) = AstGrepReader::load()
        .ok()
        .and_then(|reader| reader.read_facts(Path::new(path), source).ok())
    else {
        return Vec::new();
    };
    list_enclosing_definitions(path, source, &facts.definitions, line)
        .into_iter()
        .map(|definition| definition.name.clone())
        .collect()
}

fn blame_the_line(project: &Path, path: &str, line: usize) -> Option<BlamedCommit> {
    let range = format!("{line},{line}");
    let blamed = run_git(project, &["blame", "--porcelain", "-L", &range, "--", path])?;
    let name = blamed.lines().next()?.split_whitespace().next()?.to_owned();
    if name.chars().all(|letter| letter == '0') {
        return None;
    }
    let subject = blamed
        .lines()
        .find_map(|line| line.strip_prefix("summary "))
        .unwrap_or("")
        .to_owned();
    Some(BlamedCommit { name, subject })
}

fn read_the_line(project: &Path, path: &str, line: usize) -> Result<LineFacts, String> {
    let source =
        std::fs::read_to_string(project.join(path)).map_err(|_| format!("Cannot read {path}"))?;
    if line == 0 || line > source.lines().count() {
        return Err(format!("Line {line} is past the end of {path}"));
    }
    Ok(LineFacts {
        definitions: list_the_definitions(path, &source, line),
        commit: blame_the_line(project, path, line),
    })
}

pub(crate) fn read_line_context(
    project: &Path,
    path: &str,
    line: usize,
) -> Result<(Vec<String>, Option<String>), String> {
    let facts = read_the_line(project, path, line)?;
    Ok((facts.definitions, facts.commit.map(|commit| commit.name)))
}

fn join_words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_item(item: &QueryIntentItem, out: &mut Vec<String>) {
    out.push(format!(
        "- {} ({}): {}",
        item.block,
        item.spec,
        join_words(&item.title)
    ));
    if !item.by.is_empty() {
        out.push(format!("  by: {}", join_words(&item.by)));
    }
    if !item.source.is_empty() {
        out.push(format!("  source: {}", item.source));
    }
    for old in &item.replaced {
        let title = join_words(&old.title);
        if title.is_empty() {
            out.push(format!("  replaces: {} ({})", old.block, old.spec));
        } else {
            out.push(format!("  replaces: {} ({}): {title}", old.block, old.spec));
        }
    }
}

fn format_sections(items: &[QueryIntentItem], out: &mut Vec<String>) {
    for (kind, title) in SECTIONS {
        let mut of_kind = items.iter().filter(|item| item.kind == kind).peekable();
        if of_kind.peek().is_some() {
            out.push(title.to_owned());
        }
        for item in of_kind {
            format_item(item, out);
        }
    }
    let mut others = items
        .iter()
        .filter(|item| SECTIONS.iter().all(|(kind, _)| item.kind != *kind))
        .peekable();
    if others.peek().is_some() {
        out.push(OTHER_SECTION.to_owned());
    }
    for item in others {
        format_item(item, out);
    }
}

fn format_groups(found: &QueryResult, out: &mut Vec<String>) {
    for (title, items) in [
        (NEAR_TITLE, &found.near_intents),
        (REST_TITLE, &found.intents),
    ] {
        if items.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push(title.to_owned());
        format_sections(items, out);
    }
}

fn format_memory_sections(found: &QueryResult, out: &mut Vec<String>) {
    if !found.rules.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push("Rules".to_owned());
        for rule in &found.rules {
            out.push(format!("- {}", join_words(&rule.statement)));
        }
    }
    if !found.facts.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push("Facts".to_owned());
        for fact in &found.facts {
            out.push(format!(
                "- {} ({})",
                join_words(&fact.statement),
                fact.evidence.source.label()
            ));
        }
    }
    if !found.contradictions.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push("Conflicts".to_owned());
        for contradiction in &found.contradictions {
            out.push(format!("- {}", contradiction.message));
        }
    }
    let pages = crate::graph::load_current_pages(found);
    if !pages.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push("Vault".to_owned());
        for page in pages {
            out.push(format!("- {}", crate::graph::format_page_line(page)));
        }
    }
}

fn format_acceptance_section(acceptance: &[IndexedAcceptanceCriterion], out: &mut Vec<String>) {
    if acceptance.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push(String::new());
    }
    out.push("Acceptance criteria".to_owned());
    for criterion in acceptance {
        let title = join_words(&criterion.title);
        if title.is_empty() {
            out.push(format!("- {} ({})", criterion.block, criterion.spec));
        } else {
            out.push(format!(
                "- {} ({}): {title}",
                criterion.block, criterion.spec
            ));
        }
        for invariant in &criterion.invariants {
            let invariant_title = join_words(&invariant.title);
            if invariant_title.is_empty() {
                out.push(format!("  covers: {}", invariant.block));
            } else {
                out.push(format!("  covers: {} {invariant_title}", invariant.block));
            }
        }
        let tags: Vec<String> = criterion
            .invariants
            .iter()
            .map(|invariant| format!("// vg:{}", invariant.block))
            .collect();
        if tags.is_empty() {
            out.push(format!(
                "  bind: {} check as <path>#<test_name>",
                criterion.block
            ));
        } else {
            out.push(format!(
                "  bind: {} check as <path>#<test_name> (or {})",
                criterion.block,
                tags.join(", ")
            ));
        }
    }
}

fn format_why(path: &str, line: Option<Result<LineFacts, String>>, found: &QueryResult) -> String {
    let mut out = Vec::new();
    let has_intents =
        !found.near_intents.is_empty() || !found.intents.is_empty() || !found.acceptance.is_empty();
    let has_memory = !found.rules.is_empty()
        || !found.facts.is_empty()
        || !found.contradictions.is_empty()
        || !crate::graph::load_current_pages(found).is_empty();
    match line {
        Some(Ok(facts)) => {
            if !facts.definitions.is_empty() {
                out.push(format!("Definition: {}", facts.definitions.join(" > ")));
            }
            if let Some(commit) = &facts.commit {
                let short: String = commit.name.chars().take(SHORT_COMMIT).collect();
                out.push(join_words(&format!("Commit: {short} {}", commit.subject)));
            }
            format_groups(found, &mut out);
        }
        Some(Err(problem)) => {
            out.push(problem);
            format_sections(&found.intents, &mut out);
        }
        None => format_sections(&found.intents, &mut out),
    }
    format_acceptance_section(&found.acceptance, &mut out);
    format_memory_sections(found, &mut out);
    if !has_intents && !has_memory {
        out.push(format!("No approved spec item is tied to {path}"));
    }
    out.join("\n")
}

pub(crate) fn show_why(explicit: Option<&Path>, target: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let project = store
        .locate_root()
        .parent()
        .context("the store has no project folder")?
        .to_owned();
    let (file, line_number) = split_target(target);
    let path = make_project_relative(&project, file);
    if let Ok(layer) = store.read_intent_layer() {
        for problem in &layer.broken {
            eprintln!("vg: an intent file was skipped: {problem}");
        }
    }
    let (gate, memory) = load_compiled_graph_read_only(&store)?;
    let line = line_number.map(|line| read_the_line(&project, &path, line));
    let context = match (&line_number, &line) {
        (Some(line_num), Some(Ok(facts))) => QueryContext::FileLine {
            path: path.clone(),
            line: *line_num,
            definitions: facts.definitions.clone(),
            commit: facts.commit.as_ref().map(|commit| commit.name.clone()),
        },
        _ => QueryContext::FilePath {
            path: path.clone(),
            is_write: false,
        },
    };
    let found = query_graph(&gate, &memory, &context);
    println!("{}", format_why(&path, line, &found));
    Ok(())
}
