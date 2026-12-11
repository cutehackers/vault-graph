use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{ConceptMap, IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, LanguageSupport};
use crate::code_graph::{Arrow, draw_arrows};
use crate::import_resolve::ImportResolver;
use crate::relation_check::read_text_file;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NewLink {
    pub from: String,
    pub to: String,
    pub file: String,
    pub evidence: String,
}

pub struct ProjectState<'a, F> {
    pub files: &'a [String],
    pub read_file: F,
}

fn read_field<'a>(item: &'a IntentEntry, name: &str) -> &'a str {
    item.fields
        .iter()
        .find(|(field, _)| field == name)
        .map_or("", |(_, value)| value.trim())
}

pub(crate) fn order_pair(left: &str, right: &str) -> (String, String) {
    if left <= right {
        (left.to_owned(), right.to_owned())
    } else {
        (right.to_owned(), left.to_owned())
    }
}

pub(crate) fn list_spec_pairs(layer: &IntentLayer) -> BTreeSet<(String, String)> {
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

fn draw_file_arrows<R, F>(
    reader: &R,
    resolver: &ImportResolver,
    read_file: &F,
    path: &str,
) -> Vec<Arrow>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    if !matches!(
        reader.find_language(Path::new(path)),
        LanguageSupport::Compiled(_)
    ) {
        return Vec::new();
    }
    let Ok(source) = read_text_file(read_file, path) else {
        return Vec::new();
    };
    reader
        .read_facts(Path::new(path), &source)
        .map(|facts| draw_arrows(resolver, path, &source, &facts).arrows)
        .unwrap_or_default()
}

pub fn find_new_links<R, F, G>(
    layer: &IntentLayer,
    map: &ConceptMap,
    changed: &[String],
    now: ProjectState<'_, F>,
    base: ProjectState<'_, G>,
    reader: &R,
) -> Vec<NewLink>
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    G: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let known = list_spec_pairs(layer);
    let now_resolver =
        ImportResolver::load(now.files, |path: &str| read_text_file(&now.read_file, path));
    let base_resolver = ImportResolver::load(base.files, |path: &str| {
        read_text_file(&base.read_file, path)
    });
    let base_files: BTreeSet<&str> = base.files.iter().map(String::as_str).collect();
    let mut found: BTreeMap<(String, String), NewLink> = BTreeMap::new();
    for path in changed {
        let Some(from) = map.find_concept(path) else {
            continue;
        };
        let concept_of = |arrow: &Arrow| map.find_concept(&arrow.to).filter(|to| *to != from);
        let before: BTreeSet<&str> = if base_files.contains(path.as_str()) {
            draw_file_arrows(reader, &base_resolver, &base.read_file, path)
                .iter()
                .filter_map(concept_of)
                .collect()
        } else {
            BTreeSet::new()
        };
        for arrow in draw_file_arrows(reader, &now_resolver, &now.read_file, path) {
            let Some(to) = concept_of(&arrow) else {
                continue;
            };
            if before.contains(to) || known.contains(&order_pair(from, to)) {
                continue;
            }
            found
                .entry((from.to_owned(), to.to_owned()))
                .or_insert_with(|| NewLink {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    file: path.clone(),
                    evidence: arrow.evidence.clone(),
                });
        }
    }
    found.into_values().collect()
}
