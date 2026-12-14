use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer};

use crate::code_facts::Definition;
use crate::intent_check::read_last_segment;
use crate::intent_places::{IntentPlaces, IntentShown, normalize_place};
use crate::trace_drift::split_item_name;

const BEGIN_MARK: &str = "# vg:begin <";
const SOURCE_FILE: &str = "vg:sourceFile \"";
const INDENTED_LANGUAGES: [&str; 3] = ["py", "yaml", "yml"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedItem {
    pub spec: String,
    pub block: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhyItem {
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub by: String,
    pub source: String,
    pub replaced: Vec<ReplacedItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NearLine {
    pub definitions: Vec<String>,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileExplanation {
    pub near: Vec<WhyItem>,
    pub rest: Vec<WhyItem>,
}

#[must_use]
pub fn list_replaced_items(layer: &IntentLayer, start: &str) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::from([start.to_owned()]);
    let mut ordered = Vec::new();
    let mut waiting = vec![start.to_owned()];
    while let Some(iri) = waiting.pop() {
        let Some(item) = layer.items.iter().find(|item| item.iri == iri) else {
            continue;
        };
        for older in &item.supersedes {
            if seen.insert(older.clone()) {
                ordered.push(older.clone());
                waiting.push(older.clone());
            }
        }
    }
    ordered
}

fn read_literal(quoted: &str) -> String {
    let mut out = String::new();
    let mut letters = quoted.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => break,
            '\\' => match letters.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            },
            other => out.push(other),
        }
    }
    out
}

#[must_use]
pub fn read_source_paths(intent_text: &str) -> Vec<(String, String)> {
    if let Ok(export) = vg_model::read_spec_export(intent_text) {
        return export
            .blocks
            .into_iter()
            .filter_map(|block| {
                let id = IntentId::make(&export.spec, &block.id).ok()?;
                Some((id.format_iri(), block.file))
            })
            .collect();
    }
    let mut paths: Vec<(String, String)> = Vec::new();
    let mut current: Option<&str> = None;
    for line in intent_text.lines() {
        if let Some(rest) = line.strip_prefix(BEGIN_MARK) {
            current = rest.strip_suffix('>');
            continue;
        }
        let Some(iri) = current else {
            continue;
        };
        if let Some(quoted) = line.trim_start().strip_prefix(SOURCE_FILE) {
            paths.push((iri.to_owned(), read_literal(quoted)));
            current = None;
        }
    }
    paths
}

fn is_placed_at(entry: &IntentEntry, path: &str, definitions: &[String]) -> bool {
    entry.places.iter().any(|place| {
        place.split_once('#').is_some_and(|(file, symbol)| {
            let name = read_last_segment(symbol.trim());
            normalize_place(file).as_deref() == Some(path)
                && definitions.iter().any(|definition| definition == name)
        })
    })
}

fn list_traced_specs(
    layer: &IntentLayer,
    traced: &[TraceLink],
    path: &str,
    commit: &str,
) -> BTreeSet<String> {
    traced
        .iter()
        .filter(|link| {
            link.commit == commit && normalize_place(&link.file).as_deref() == Some(path)
        })
        .map(|link| {
            let iri = link.item.format_iri();
            layer.items.iter().find(|item| item.iri == iri).map_or_else(
                || split_item_name(link).0.to_owned(),
                |item| item.spec.clone(),
            )
        })
        .collect()
}

fn name_replaced_item(layer: &IntentLayer, iri: &str) -> ReplacedItem {
    if let Some(item) = layer.items.iter().find(|item| item.iri == iri) {
        return ReplacedItem {
            spec: item.spec.clone(),
            block: item.block.clone(),
            title: item.title.clone(),
        };
    }
    let name = iri.strip_prefix(IntentId::NAMESPACE).unwrap_or(iri);
    let (spec, block) = name.rsplit_once('-').unwrap_or((name, ""));
    ReplacedItem {
        spec: spec.to_owned(),
        block: block.to_uppercase(),
        title: String::new(),
    }
}

fn explain_item(
    layer: &IntentLayer,
    entry: Option<&IntentEntry>,
    sources: &BTreeMap<String, String>,
    shown: &IntentShown,
) -> WhyItem {
    let by = entry
        .and_then(|entry| entry.fields.iter().find(|(name, _)| name == "by"))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default();
    WhyItem {
        spec: shown.spec.clone(),
        block: shown.block.clone(),
        kind: shown.kind.clone(),
        title: shown.title.clone(),
        by,
        source: sources.get(&shown.iri).cloned().unwrap_or_default(),
        replaced: list_replaced_items(layer, &shown.iri)
            .iter()
            .map(|iri| name_replaced_item(layer, iri))
            .collect(),
    }
}

#[must_use]
pub fn explain_file(
    layer: &IntentLayer,
    places: &IntentPlaces,
    sources: &BTreeMap<String, String>,
    traced: &[TraceLink],
    path: &str,
    near: &NearLine,
) -> FileExplanation {
    let traced_specs = near
        .commit
        .as_deref()
        .map(|commit| list_traced_specs(layer, traced, path, commit))
        .unwrap_or_default();
    let mut explanation = FileExplanation::default();
    for shown in places.find(path) {
        let entry = layer.items.iter().find(|item| item.iri == shown.iri);
        let is_at_definition = shown.kind == "M"
            && entry.is_some_and(|entry| is_placed_at(entry, path, &near.definitions));
        let item = explain_item(layer, entry, sources, shown);
        if is_at_definition || traced_specs.contains(&shown.spec) {
            explanation.near.push(item);
        } else {
            explanation.rest.push(item);
        }
    }
    explanation
}

#[derive(Default)]
struct BracketScan {
    depth: i64,
    has_brace: bool,
}

fn skip_quoted(letters: &[char], start: usize, quote: char) -> usize {
    let mut at = start + 1;
    while let Some(letter) = letters.get(at) {
        if *letter == '\\' {
            at += 2;
            continue;
        }
        if *letter == quote {
            return at;
        }
        at += 1;
    }
    letters.len()
}

impl BracketScan {
    fn read_line(&mut self, line: &str, is_rust: bool, is_indented: bool) {
        let letters: Vec<char> = line.chars().collect();
        let mut at = 0;
        while let Some(letter) = letters.get(at).copied() {
            match letter {
                '/' if !is_indented && letters.get(at + 1) == Some(&'/') => return,
                '#' if is_indented => return,
                '\'' if is_rust => {
                    if letters.get(at + 1) == Some(&'\\') {
                        at = skip_quoted(&letters, at, '\'');
                    } else if letters.get(at + 2) == Some(&'\'') {
                        at += 2;
                    }
                }
                '"' | '`' | '\'' => at = skip_quoted(&letters, at, letter),
                '{' => {
                    self.depth += 1;
                    self.has_brace = true;
                }
                '(' | '[' => self.depth += 1,
                '}' | ')' | ']' => self.depth -= 1,
                _ => {}
            }
            at += 1;
        }
    }
}

fn count_indent(line: &str) -> usize {
    line.chars()
        .take_while(|letter| letter.is_whitespace())
        .count()
}

fn find_braced_end(lines: &[&str], start: usize, is_rust: bool) -> usize {
    let mut scan = BracketScan::default();
    for (at, line) in lines.iter().enumerate().skip(start) {
        scan.read_line(line, is_rust, false);
        if scan.depth < 0 {
            return at.saturating_sub(1).max(start);
        }
        if scan.depth == 0 && (scan.has_brace || line.trim_end().ends_with(';')) {
            return at;
        }
    }
    lines.len().saturating_sub(1)
}

fn find_indented_end(lines: &[&str], start: usize) -> usize {
    let mut scan = BracketScan::default();
    let mut head_end = start;
    for (at, line) in lines.iter().enumerate().skip(start) {
        scan.read_line(line, false, true);
        head_end = at;
        if scan.depth <= 0 {
            break;
        }
    }
    let indent = lines.get(start).map_or(0, |line| count_indent(line));
    let mut end = head_end;
    for (at, line) in lines.iter().enumerate().skip(head_end + 1) {
        if line.trim().is_empty() {
            continue;
        }
        if count_indent(line) <= indent {
            break;
        }
        end = at;
    }
    end
}

#[must_use]
pub fn list_enclosing_definitions<'a>(
    path: &str,
    source: &str,
    definitions: &'a [Definition],
    line: usize,
) -> Vec<&'a Definition> {
    let lines: Vec<&str> = source.lines().collect();
    let Some(wanted) = line.checked_sub(1).filter(|wanted| *wanted < lines.len()) else {
        return Vec::new();
    };
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    let is_indented = INDENTED_LANGUAGES.contains(&extension);
    let is_rust = extension == "rs";
    let mut found: Vec<&Definition> = definitions
        .iter()
        .filter(|definition| definition.line <= wanted)
        .filter(|definition| {
            let end = if is_indented {
                find_indented_end(&lines, definition.line)
            } else {
                find_braced_end(&lines, definition.line, is_rust)
            };
            wanted <= end
        })
        .collect();
    found.sort_by_key(|definition| definition.line);
    found.dedup_by_key(|definition| definition.line);
    found
}
