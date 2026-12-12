use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_store::{ConceptMap, IntentEntry, IntentLayer};

use crate::code_facts::{CodeReader, LanguageSupport};
use crate::code_graph::{Arrow, draw_arrows};
use crate::import_resolve::ImportResolver;
use crate::intent_check::{is_outside_project, list_live_items};
use crate::intent_places::normalize_place;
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

pub(crate) fn list_placed_concepts(layer: &IntentLayer) -> BTreeMap<String, BTreeSet<&str>> {
    let mut placed: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for item in list_live_items(layer) {
        let from = read_field(item, "from");
        if item.kind != "M" || from.is_empty() {
            continue;
        }
        for place in &item.places {
            if is_outside_project(place.split('#').next().unwrap_or("")) {
                continue;
            }
            if let Some(path) = normalize_place(place) {
                placed.entry(path).or_default().insert(from);
            }
        }
    }
    placed
}

struct ConceptFinder<'a> {
    map: &'a ConceptMap,
    placed: BTreeMap<String, BTreeSet<&'a str>>,
}

impl<'a> ConceptFinder<'a> {
    fn list_concepts(&self, path: &str) -> BTreeSet<&'a str> {
        let mut concepts = self.placed.get(path).cloned().unwrap_or_default();
        concepts.extend(self.map.find_concept(path));
        concepts
    }

    fn list_names(&self, path: &str) -> BTreeSet<String> {
        let concepts = self.list_concepts(path);
        if concepts.is_empty() {
            BTreeSet::from([path.to_owned()])
        } else {
            concepts.into_iter().map(str::to_owned).collect()
        }
    }

    fn pick_concept(&self, path: &str, concepts: &BTreeSet<&'a str>) -> Option<&'a str> {
        self.map
            .find_concept(path)
            .or_else(|| concepts.first().copied())
    }
}

const SETTINGS_LANGUAGE: &str = "YAML";

fn is_code_file<R: CodeReader>(reader: &R, path: &str) -> bool {
    matches!(
        reader.find_language(Path::new(path)),
        LanguageSupport::Compiled(_)
    )
}

fn is_outside_target<R: CodeReader>(reader: &R, path: &str) -> bool {
    matches!(
        reader.find_language(Path::new(path)),
        LanguageSupport::Compiled(name) if name != SETTINGS_LANGUAGE
    )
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
    if !is_code_file(reader, path) {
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
    let finder = ConceptFinder {
        map,
        placed: list_placed_concepts(layer),
    };
    let mut found: BTreeMap<(String, String), NewLink> = BTreeMap::new();
    for path in changed {
        let from_concepts = finder.list_concepts(path);
        let Some(from) = finder.pick_concept(path, &from_concepts) else {
            continue;
        };
        let before: BTreeSet<String> = if base_files.contains(path.as_str()) {
            draw_file_arrows(reader, &base_resolver, &base.read_file, path)
                .iter()
                .flat_map(|arrow| finder.list_names(&arrow.to))
                .collect()
        } else {
            BTreeSet::new()
        };
        for arrow in draw_file_arrows(reader, &now_resolver, &now.read_file, path) {
            let to_concepts = finder.list_concepts(&arrow.to);
            if to_concepts.is_empty() && !is_outside_target(reader, &arrow.to) {
                continue;
            }
            let to = finder
                .pick_concept(&arrow.to, &to_concepts)
                .unwrap_or(arrow.to.as_str());
            let to_names = finder.list_names(&arrow.to);
            let is_known = from_concepts.iter().any(|from| {
                to_names
                    .iter()
                    .any(|to| known.contains(&order_pair(from, to)))
            });
            if is_known
                || arrow.to == *path
                || !from_concepts.is_disjoint(&to_concepts)
                || !before.is_disjoint(&to_names)
            {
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
