use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use vg_store::Store;
use vg_verify::why::{
    FileExplanation, NearLine, WhyItem, explain_file, list_enclosing_definitions, read_source_paths,
};
use vg_verify::{AstGrepReader, CodeReader, INTENT_LINKS, IntentPlaces, parse_observed_links};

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

fn make_project_relative(project: &Path, file: &str) -> String {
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
    for candidate in candidates {
        let resolved = resolve_existing(&candidate);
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

fn load_trace_links(store: &Store) -> Vec<vg_model::TraceLink> {
    let mut links = Vec::new();
    for path in store.list_trace_files().unwrap_or_default() {
        let read = std::fs::read_to_string(&path)
            .map_err(|err| format!("{}: {err}", path.display()))
            .and_then(|text| {
                vg_store::read_trace_text(&path, &text).map_err(|err| err.to_string())
            });
        match read {
            Ok(found) => links.extend(found),
            Err(err) => eprintln!("vg: a trace file was skipped: {err}"),
        }
    }
    links
}

fn load_source_paths(store: &Store) -> BTreeMap<String, String> {
    let mut sources = BTreeMap::new();
    for path in store.list_intent_files().unwrap_or_default() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            sources.extend(read_source_paths(&text));
        }
    }
    sources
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

fn join_words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_item(item: &WhyItem, out: &mut Vec<String>) {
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

fn format_sections(items: &[WhyItem], out: &mut Vec<String>) {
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

fn format_groups(found: &FileExplanation, out: &mut Vec<String>) {
    for (title, items) in [(NEAR_TITLE, &found.near), (REST_TITLE, &found.rest)] {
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

fn format_why(
    path: &str,
    line: Option<Result<LineFacts, String>>,
    found: &FileExplanation,
) -> String {
    let mut out = Vec::new();
    let is_empty = found.near.is_empty() && found.rest.is_empty();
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
            format_sections(&found.rest, &mut out);
        }
        None => format_sections(&found.rest, &mut out),
    }
    if is_empty {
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
    let (file, line) = split_target(target);
    let path = make_project_relative(&project, file);
    let layer = store.read_intent_layer()?;
    for problem in &layer.broken {
        eprintln!("vg: an intent file was skipped: {problem}");
    }
    let observed = store
        .read_cache(INTENT_LINKS)
        .ok()
        .flatten()
        .map(|text| parse_observed_links(&text))
        .unwrap_or_default();
    let traced = load_trace_links(&store);
    let places = IntentPlaces::build(&layer, &observed, &traced);
    let sources = load_source_paths(&store);
    let line = line.map(|line| read_the_line(&project, &path, line));
    let near = match &line {
        Some(Ok(facts)) => NearLine {
            definitions: facts.definitions.clone(),
            commit: facts.commit.as_ref().map(|commit| commit.name.clone()),
        },
        _ => NearLine::default(),
    };
    let found = explain_file(&layer, &places, &sources, &traced, &path, &near);
    println!("{}", format_why(&path, line, &found));
    Ok(())
}
