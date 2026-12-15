use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_model::{EntityId, split_anchor_file};
use vg_store::{ConceptMap, IntentEntry, IntentLayer, Ontology};

use crate::code_facts::{CodeReader, LanguageSupport};
use crate::code_graph::{FileArrows, draw_arrows};
use crate::import_resolve::ImportResolver;
use crate::intent::find_entity;
use crate::intent_check::{is_outside_project, list_live_items};
use crate::new_link_review::is_forbidden_link;
use crate::query::normalize_place;
use crate::relation_check::read_text_file;
use crate::scip::ScipIndex;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NewLink {
    pub from: String,
    pub to: String,
    pub file: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewLinkScan {
    pub links: Vec<NewLink>,
    pub internal: usize,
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
const PACKAGE_MANIFESTS: [&str; 4] = ["Cargo.toml", "package.json", "go.mod", "pyproject.toml"];
const TOP_LEVEL_SOURCE_DIRS: [&str; 7] = ["src", "lib", "app", "tests", "test", "pkg", "cmd"];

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
    scip: Option<&ScipIndex>,
) -> FileArrows
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
{
    if !is_code_file(reader, path) {
        return FileArrows::default();
    }
    let Ok(source) = read_text_file(read_file, path) else {
        return FileArrows::default();
    };
    let mut drawn = reader
        .read_facts(Path::new(path), &source)
        .map(|facts| draw_arrows(resolver, path, &source, &facts))
        .unwrap_or_default();
    if let Some(scip) = scip {
        scip.augment_arrows(path, &source, &mut drawn);
    }
    drawn
}

fn split_parent_and_name(path: &str) -> (&str, &str) {
    let path = path.strip_prefix("./").unwrap_or(path);
    path.rsplit_once('/').unwrap_or(("", path))
}

fn collect_pkg_roots(files: &[String]) -> BTreeSet<String> {
    let mut roots = BTreeSet::new();
    for file in files {
        let (parent, name) = split_parent_and_name(file);
        if PACKAGE_MANIFESTS.contains(&name) {
            roots.insert(parent.to_owned());
        }
    }
    roots
}

fn find_pkg_root<'a>(pkg_roots: &'a BTreeSet<String>, path: &str) -> &'a str {
    let mut current = split_parent_and_name(path).0;
    loop {
        if let Some(found) = pkg_roots.get(current) {
            return found.as_str();
        }
        let Some((parent, _)) = current.rsplit_once('/') else {
            return pkg_roots.get("").map_or("", String::as_str);
        };
        current = parent;
    }
}

fn is_nested_module_dir(pkg_root: &str, dir: &str) -> bool {
    if dir.is_empty() {
        return false;
    }
    let relative = if pkg_root.is_empty() {
        dir
    } else if dir == pkg_root {
        ""
    } else if let Some(rest) = dir
        .strip_prefix(pkg_root)
        .and_then(|tail| tail.strip_prefix('/'))
    {
        rest
    } else {
        return false;
    };
    !relative.is_empty() && !TOP_LEVEL_SOURCE_DIRS.contains(&relative)
}

fn is_submodule_target(pkg_root: &str, from_file: &str, to_file: &str) -> bool {
    let (from_parent, from_name) = split_parent_and_name(from_file);
    let is_entry = from_name == "mod.rs"
        || from_name == "__init__.py"
        || from_name
            .rsplit_once('.')
            .is_some_and(|(stem, _)| stem == "index");
    let module_folder = if is_entry {
        from_parent.to_owned()
    } else {
        let stem = from_name
            .rsplit_once('.')
            .map_or(from_name, |(stem, _)| stem);
        if stem.is_empty() {
            return false;
        }
        if from_parent.is_empty() {
            stem.to_owned()
        } else {
            format!("{from_parent}/{stem}")
        }
    };
    is_nested_module_dir(pkg_root, &module_folder)
        && to_file
            .strip_prefix(&module_folder)
            .is_some_and(|tail| tail.starts_with('/'))
}

fn is_internal_target(pkg_roots: &BTreeSet<String>, from_file: &str, to_file: &str) -> bool {
    let from_clean = from_file.strip_prefix("./").unwrap_or(from_file);
    let to_clean = to_file.strip_prefix("./").unwrap_or(to_file);
    let from_root = find_pkg_root(pkg_roots, from_clean);
    let to_root = find_pkg_root(pkg_roots, to_clean);
    if from_root != to_root {
        return false;
    }
    if is_submodule_target(from_root, from_clean, to_clean) {
        return true;
    }
    let from_parent = split_parent_and_name(from_clean).0;
    let to_parent = split_parent_and_name(to_clean).0;
    from_parent == to_parent && is_nested_module_dir(from_root, from_parent)
}

#[derive(Default)]
struct BaseReached {
    names: BTreeSet<String>,
    entities: BTreeSet<EntityId>,
}

fn collect_concept_base_files<'a>(
    base_files: &'a [String],
    finder: &ConceptFinder<'a>,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut by_concept: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in base_files {
        for concept in finder.list_concepts(file) {
            by_concept
                .entry(concept.to_owned())
                .or_default()
                .insert(file.clone());
        }
    }
    by_concept
}

fn collect_entity_base_files(
    ontology: &Ontology,
    base_files: &BTreeSet<&str>,
) -> BTreeMap<EntityId, BTreeSet<String>> {
    let mut by_entity: BTreeMap<EntityId, BTreeSet<String>> = BTreeMap::new();
    for entity in &ontology.entities {
        let canonical = ontology.resolve_entity_id(&entity.id);
        for anchor in &entity.anchors {
            let file_part = split_anchor_file(anchor);
            if is_outside_project(&file_part) {
                continue;
            }
            if let Some(normalized) = normalize_place(&file_part)
                && base_files.contains(normalized.as_str())
            {
                by_entity
                    .entry(canonical.clone())
                    .or_default()
                    .insert(normalized);
            }
        }
    }
    by_entity
}

struct BaseIndex<'a, R, G> {
    concept_files: BTreeMap<String, BTreeSet<String>>,
    entity_files: BTreeMap<EntityId, BTreeSet<String>>,
    ontology: Option<&'a Ontology>,
    finder: &'a ConceptFinder<'a>,
    reader: &'a R,
    resolver: ImportResolver,
    read_file: G,
    arrows: BTreeMap<String, FileArrows>,
}

impl<'a, R, G> BaseIndex<'a, R, G>
where
    R: CodeReader,
    G: Fn(&Path) -> io::Result<Vec<u8>>,
{
    fn compute_reached(&mut self, from: &str) -> BaseReached {
        let mut files = self.concept_files.get(from).cloned().unwrap_or_default();
        if let Some(ontology) = self.ontology
            && let Some(entity) = find_entity(ontology, from)
            && let Some(extra) = self.entity_files.get(&entity.id)
        {
            files.extend(extra.iter().cloned());
        }
        let mut reached = BaseReached::default();
        for base_file in files {
            let drawn = self.arrows.entry(base_file.clone()).or_insert_with(|| {
                draw_file_arrows(
                    self.reader,
                    &self.resolver,
                    &self.read_file,
                    &base_file,
                    None,
                )
            });
            for arrow in &drawn.arrows {
                reached.names.extend(self.finder.list_names(&arrow.to));
                reached.names.insert(arrow.to.clone());
                if let Some(ontology) = self.ontology
                    && let Some(entity) = ontology.find_anchored_entity(&arrow.to)
                {
                    reached.entities.insert(entity.id.clone());
                }
            }
        }
        reached
    }
}

fn is_reached_in_base(
    before: &BaseReached,
    to_file: &str,
    to_concepts: &BTreeSet<&str>,
    to_names: &BTreeSet<String>,
    ontology: Option<&Ontology>,
) -> bool {
    !before.names.is_disjoint(to_names)
        || before.names.contains(to_file)
        || ontology.is_some_and(|ontology| {
            to_concepts.iter().any(|concept| {
                find_entity(ontology, concept)
                    .is_some_and(|entity| before.entities.contains(&entity.id))
            }) || ontology
                .find_anchored_entity(to_file)
                .is_some_and(|entity| before.entities.contains(&entity.id))
        })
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
    scan_new_links_with_scope(layer, map, None, changed, now, base, reader).links
}

pub fn scan_new_links_with_scope<R, F, G>(
    layer: &IntentLayer,
    map: &ConceptMap,
    ontology: Option<&Ontology>,
    changed: &[String],
    now: ProjectState<'_, F>,
    base: ProjectState<'_, G>,
    reader: &R,
) -> NewLinkScan
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    G: Fn(&Path) -> io::Result<Vec<u8>>,
{
    scan_new_links_with_scip(layer, map, ontology, changed, now, base, reader, None)
}

#[allow(clippy::too_many_arguments)]
pub fn scan_new_links_with_scip<R, F, G>(
    layer: &IntentLayer,
    map: &ConceptMap,
    ontology: Option<&Ontology>,
    changed: &[String],
    now: ProjectState<'_, F>,
    base: ProjectState<'_, G>,
    reader: &R,
    scip: Option<&ScipIndex>,
) -> NewLinkScan
where
    R: CodeReader,
    F: Fn(&Path) -> io::Result<Vec<u8>>,
    G: Fn(&Path) -> io::Result<Vec<u8>>,
{
    let known = list_spec_pairs(layer);
    let pkg_roots = collect_pkg_roots(now.files);
    let now_resolver =
        ImportResolver::load(now.files, |path: &str| read_text_file(&now.read_file, path));
    let base_resolver = ImportResolver::load(base.files, |path: &str| {
        read_text_file(&base.read_file, path)
    });
    let base_file_set: BTreeSet<&str> = base.files.iter().map(String::as_str).collect();
    let finder = ConceptFinder {
        map,
        placed: list_placed_concepts(layer),
    };
    let mut base_index = BaseIndex {
        concept_files: collect_concept_base_files(base.files, &finder),
        entity_files: ontology
            .map(|ontology| collect_entity_base_files(ontology, &base_file_set))
            .unwrap_or_default(),
        ontology,
        finder: &finder,
        reader,
        resolver: base_resolver,
        read_file: base.read_file,
        arrows: BTreeMap::new(),
    };
    let mut base_reached_by_concept: BTreeMap<String, BaseReached> = BTreeMap::new();
    let mut found: BTreeMap<(String, String), NewLink> = BTreeMap::new();
    let mut internal_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    for path in changed {
        let from_concepts = finder.list_concepts(path);
        let Some(from) = finder.pick_concept(path, &from_concepts) else {
            continue;
        };
        if !base_reached_by_concept.contains_key(from) {
            let reached = base_index.compute_reached(from);
            base_reached_by_concept.insert(from.to_owned(), reached);
        }
        let before = &base_reached_by_concept[from];
        for arrow in draw_file_arrows(reader, &now_resolver, &now.read_file, path, scip).arrows {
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
                || is_reached_in_base(before, &arrow.to, &to_concepts, &to_names, ontology)
            {
                continue;
            }
            let is_forbidden =
                ontology.is_some_and(|ontology| is_forbidden_link(ontology, from, to));
            if to_concepts.is_empty()
                && !is_forbidden
                && is_internal_target(&pkg_roots, path, &arrow.to)
            {
                internal_pairs.insert((from.to_owned(), arrow.to.clone()));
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
    NewLinkScan {
        links: found.into_values().collect(),
        internal: internal_pairs.len(),
    }
}
