use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{ConceptMap, IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, FileFacts, LanguageSupport, Link};
use crate::relation_check::{TargetNames, group_concept_files, list_top_level_names};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddedLines {
    pub file: String,
    pub texts: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NewLink {
    pub from: String,
    pub to: String,
    pub file: String,
    pub evidence: String,
}

struct SourceReading<'a, R, F> {
    reader: &'a R,
    read_file: F,
    read: BTreeMap<String, Option<(String, FileFacts)>>,
}

impl<R, F> SourceReading<'_, R, F>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    fn read_facts(&mut self, path: &str) -> Option<&(String, FileFacts)> {
        let reader = self.reader;
        let read_file = &self.read_file;
        self.read
            .entry(path.to_owned())
            .or_insert_with(|| {
                if !matches!(
                    reader.find_language(Path::new(path)),
                    LanguageSupport::Compiled(_)
                ) {
                    return None;
                }
                let bytes = read_file(Path::new(path)).ok()?;
                let source = String::from_utf8_lossy(&bytes).into_owned();
                let facts = reader.read_facts(Path::new(path), &source).ok()?;
                Some((source, facts))
            })
            .as_ref()
    }

    fn collect_names(&mut self, files: &[&str]) -> TargetNames {
        TargetNames::build(files, |path| {
            self.read_facts(path)
                .map(|(_, facts)| list_top_level_names(facts))
                .unwrap_or_default()
        })
    }
}

fn read_field<'a>(item: &'a IntentEntry, name: &str) -> &'a str {
    item.fields
        .iter()
        .find(|(field, _)| field == name)
        .map_or("", |(_, value)| value.trim())
}

fn order_pair(left: &str, right: &str) -> (String, String) {
    if left <= right {
        (left.to_owned(), right.to_owned())
    } else {
        (right.to_owned(), left.to_owned())
    }
}

fn list_spec_pairs(layer: &IntentLayer) -> BTreeSet<(String, String)> {
    let replaced: BTreeSet<&str> = layer
        .items
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    layer
        .items
        .iter()
        .filter(|item| item.kind == "M" && !replaced.contains(item.iri.as_str()))
        .map(|item| (read_field(item, "from"), read_field(item, "to")))
        .filter(|(from, to)| !from.is_empty() && !to.is_empty())
        .map(|(from, to)| order_pair(from, to))
        .collect()
}

fn find_added_line<'s>(
    link: &Link,
    lines: &[&'s str],
    changed: &AddedLines,
    names: &TargetNames,
) -> Option<&'s str> {
    let spans_lines = link.end_line > link.line;
    lines
        .iter()
        .take(link.end_line.max(link.line) + 1)
        .skip(link.line)
        .copied()
        .find(|text| {
            changed.texts.contains(*text)
                && (!spans_lines || names.is_import_named(&changed.file, text))
        })
}

pub fn find_new_links<R, F>(
    layer: &IntentLayer,
    map: &ConceptMap,
    project_files: &[String],
    added: &[AddedLines],
    reader: &R,
    read_file: F,
) -> Vec<NewLink>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let known = list_spec_pairs(layer);
    let owned = group_concept_files(map, project_files);
    let mut reading = SourceReading {
        reader,
        read_file,
        read: BTreeMap::new(),
    };
    let concepts: Vec<(&str, TargetNames)> = owned
        .iter()
        .map(|(concept, files)| (*concept, reading.collect_names(files)))
        .collect();
    let mut found: BTreeMap<(String, String), NewLink> = BTreeMap::new();
    for changed in added {
        let Some(from) = map.find_concept(&changed.file) else {
            continue;
        };
        let Some((source, facts)) = reading.read_facts(&changed.file).cloned() else {
            continue;
        };
        let lines: Vec<&str> = source.lines().map(str::trim).collect();
        for (to, names) in concepts.iter().filter(|(to, _)| *to != from) {
            if known.contains(&order_pair(from, to)) {
                continue;
            }
            let added_line = names
                .find_named_links(&facts, &changed.file)
                .find_map(|link| find_added_line(link, &lines, changed, names));
            if let Some(text) = added_line {
                found
                    .entry((from.to_owned(), (*to).to_owned()))
                    .or_insert_with(|| NewLink {
                        from: from.to_owned(),
                        to: (*to).to_owned(),
                        file: changed.file.clone(),
                        evidence: text.to_owned(),
                    });
            }
        }
    }
    found.into_values().collect()
}
