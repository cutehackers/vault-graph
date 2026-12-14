use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use thiserror::Error;
use vg_model::{Entity, EntityId, Fact, FactId, KindId, RuleId, VaultPage};
use vg_store::{
    ENTITIES_FILE, FACTS_FILE, FRAME_FILE, JUDGMENTS_FILE, Ontology, RULES_FILE, Store, StoreError,
    StoredRule,
};

use crate::lookup::{
    Lookup, find_named, fold_text, has_mention, is_a_name_of_its_own, is_one_plain_word,
    look_up_for_a_path, sort_names,
};

pub const FILE_INDEX: &str = "file-index";

pub const FILE_INDEX_FORMAT: u32 = 2;

const ORIGINALS: [&str; 4] = [FRAME_FILE, ENTITIES_FILE, FACTS_FILE, RULES_FILE];

#[derive(Debug, Error)]
pub enum FileIndexError {
    #[error("the file index has another format: {0}")]
    Format(String),
    #[error("the file index is broken: {0}")]
    Broken(String),
    #[error("the file index cannot be written as JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedConflict {
    pub subject: EntityId,
    pub predicate: String,
    pub kind: KindId,
    pub facts: Vec<Fact>,
}

impl IndexedConflict {
    #[must_use]
    pub fn is_about(&self, fact: &Fact) -> bool {
        self.facts.iter().any(|own| own.id == fact.id)
    }
}

type ConflictLine = (EntityId, String, KindId, Vec<Fact>);

type BundleLine = (
    Vec<(usize, Entity)>,
    Vec<usize>,
    Vec<(usize, Fact)>,
    Vec<StoredRule>,
    Vec<(usize, VaultPage)>,
    Vec<(usize, ConflictLine)>,
);

type NameLine = (String, usize, bool);

type SpanLine = (EntityId, usize, usize, bool);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub(crate) text: String,
}

impl Fingerprint {
    #[must_use]
    pub fn measure(paths: &[PathBuf]) -> Self {
        let lines: Vec<String> = paths
            .iter()
            .map(|path| match fs::metadata(path) {
                Ok(meta) => {
                    let nanos = meta
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |since| since.as_nanos());
                    format!("{}\t{}\t{nanos}", path.display(), meta.len())
                }
                Err(_) => format!("{}\tmissing", path.display()),
            })
            .collect();
        Self {
            text: lines.join("\n"),
        }
    }

    #[must_use]
    pub fn measure_store(store: &Store, personal: Option<&Path>) -> Self {
        Self::measure(&list_fingerprint_sources(store, personal))
    }
}

#[must_use]
pub fn list_fingerprint_sources(store: &Store, personal: Option<&Path>) -> Vec<PathBuf> {
    let ontology = store.locate_root().join("ontology");
    let mut paths: Vec<PathBuf> = ORIGINALS.iter().map(|name| ontology.join(name)).collect();
    if let Some(dir) = personal {
        paths.extend(ORIGINALS.iter().map(|name| dir.join(name)));
    }
    paths.push(ontology.join(JUDGMENTS_FILE));
    paths.push(store.locate_cache_file("vault.json"));
    paths
}

#[derive(Default)]
struct Bundle<'a> {
    entities: Vec<(usize, &'a Entity)>,
    names: Vec<String>,
    neighbours: BTreeSet<usize>,
    facts: Vec<(usize, &'a Fact)>,
    rules: Vec<&'a StoredRule>,
    pages: Vec<(usize, &'a VaultPage)>,
    conflicts: BTreeSet<usize>,
}

impl Bundle<'_> {
    fn has_anything(&self) -> bool {
        !self.facts.is_empty() || !self.rules.is_empty() || !self.pages.is_empty()
    }

    fn has_mention_in(&self, statement: &str) -> bool {
        self.names.iter().any(|name| has_mention(statement, name))
    }
}

fn place_bundle<'a>(
    places: &mut BTreeMap<EntityId, usize>,
    bundles: &mut Vec<Bundle<'a>>,
    ids: &mut Vec<EntityId>,
    id: &EntityId,
) -> usize {
    if let Some(existing) = places.get(id).copied() {
        return existing;
    }
    let place = bundles.len();
    bundles.push(Bundle::default());
    ids.push(id.clone());
    places.insert(id.clone(), place);
    place
}

fn resolve_with<'a>(redirects: &'a BTreeMap<EntityId, EntityId>, id: &'a EntityId) -> &'a EntityId {
    redirects.get(id).unwrap_or(id)
}

pub fn build_file_index(
    ontology: &Ontology,
    pages: &[VaultPage],
    conflicts: &[IndexedConflict],
    fingerprint: &Fingerprint,
) -> Result<String, FileIndexError> {
    let redirects = ontology.build_redirect_map();
    let mut places: BTreeMap<EntityId, usize> = BTreeMap::new();
    let mut bundles: Vec<Bundle<'_>> = Vec::new();
    let mut ids: Vec<EntityId> = Vec::new();
    for (ordinal, entity) in ontology.entities.iter().enumerate() {
        let canonical = resolve_with(&redirects, &entity.id);
        let place = place_bundle(&mut places, &mut bundles, &mut ids, canonical);
        if let Some(bundle) = bundles.get_mut(place) {
            bundle.entities.push((ordinal, entity));
            bundle.names.extend(entity.list_names().map(fold_text));
        }
    }
    let superseded: BTreeSet<FactId> = ontology.list_superseded().into_iter().collect();
    let mut holders: BTreeMap<&FactId, BTreeSet<usize>> = BTreeMap::new();
    for (ordinal, fact) in ontology.facts.iter().enumerate() {
        if superseded.contains(&fact.id) {
            continue;
        }
        let mut owners: BTreeSet<usize> = BTreeSet::new();
        match &fact.triple {
            Some(triple) => {
                let sub = resolve_with(&redirects, &triple.subject);
                let obj = resolve_with(&redirects, &triple.object);
                let from = place_bundle(&mut places, &mut bundles, &mut ids, sub);
                let to = place_bundle(&mut places, &mut bundles, &mut ids, obj);
                if let Some(bundle) = bundles.get_mut(from) {
                    bundle.neighbours.insert(to);
                }
                if let Some(bundle) = bundles.get_mut(to) {
                    bundle.neighbours.insert(from);
                }
                owners.insert(from);
                owners.insert(to);
            }
            None => {
                let statement = fold_text(&fact.statement);
                owners.extend(
                    bundles
                        .iter()
                        .enumerate()
                        .filter(|(_, bundle)| bundle.has_mention_in(&statement))
                        .map(|(place, _)| place),
                );
            }
        }
        for owner in &owners {
            if let Some(bundle) = bundles.get_mut(*owner) {
                bundle.facts.push((ordinal, fact));
            }
        }
        holders.entry(&fact.id).or_default().extend(owners);
    }
    for rule in ontology.rules.values() {
        let statement = fold_text(&rule.statement);
        for bundle in &mut bundles {
            if bundle.has_mention_in(&statement) {
                bundle.rules.push(rule);
            }
        }
    }
    for (ordinal, page) in pages.iter().enumerate() {
        let linked: BTreeSet<usize> = page
            .list_linked()
            .filter_map(|id| places.get(resolve_with(&redirects, id)).copied())
            .collect();
        for place in linked {
            if let Some(bundle) = bundles.get_mut(place) {
                bundle.pages.push((ordinal, page));
            }
        }
    }
    for (ordinal, conflict) in conflicts.iter().enumerate() {
        for fact in &conflict.facts {
            for place in holders.get(&fact.id).into_iter().flatten() {
                if let Some(bundle) = bundles.get_mut(*place) {
                    bundle.conflicts.insert(ordinal);
                }
            }
        }
    }

    let mut every_name: Vec<(String, (EntityId, usize, bool))> = Vec::new();
    for entity in &ontology.entities {
        let canonical = resolve_with(&redirects, &entity.id);
        let place = places.get(canonical).copied().unwrap_or_default();
        for name in entity.list_names() {
            every_name.push((
                fold_text(name),
                (canonical.clone(), place, is_one_plain_word(name)),
            ));
        }
    }
    sort_names(&mut every_name);
    let names: Vec<NameLine> = every_name
        .into_iter()
        .map(|(name, (_, place, is_plain))| (name, place, is_plain))
        .collect();

    let mut body = String::new();
    let mut spans: Vec<SpanLine> = Vec::new();
    for (bundle, id) in bundles.iter().zip(&ids) {
        let line: BundleLine = (
            bundle
                .entities
                .iter()
                .map(|(ordinal, entity)| (*ordinal, (*entity).clone()))
                .collect(),
            bundle.neighbours.iter().copied().collect(),
            bundle
                .facts
                .iter()
                .map(|(ordinal, fact)| (*ordinal, (*fact).clone()))
                .collect(),
            bundle.rules.iter().map(|rule| (*rule).clone()).collect(),
            bundle
                .pages
                .iter()
                .map(|(ordinal, page)| (*ordinal, (*page).clone()))
                .collect(),
            bundle
                .conflicts
                .iter()
                .filter_map(|ordinal| {
                    conflicts.get(*ordinal).map(|conflict| {
                        (
                            *ordinal,
                            (
                                conflict.subject.clone(),
                                conflict.predicate.clone(),
                                conflict.kind.clone(),
                                conflict.facts.clone(),
                            ),
                        )
                    })
                })
                .collect(),
        );
        let text = serde_json::to_string(&line)?;
        spans.push((id.clone(), body.len(), text.len(), bundle.has_anything()));
        body.push_str(&text);
        body.push('\n');
    }

    let mut out = format!("vg-file-index {FILE_INDEX_FORMAT}\n");
    out.push_str(&serde_json::to_string(&fingerprint.text)?);
    out.push('\n');
    out.push_str(&serde_json::to_string(&names)?);
    out.push('\n');
    out.push_str(&serde_json::to_string(&spans)?);
    out.push('\n');
    out.push_str(&body);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NamedEntities {
    places: Vec<usize>,
    pub ids: Vec<EntityId>,
}

impl NamedEntities {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PathAnswer {
    pub lookup: Lookup,
    conflicts: Vec<IndexedConflict>,
}

impl PathAnswer {
    #[must_use]
    pub fn list_conflicts_about(&self, facts: &[Fact]) -> Vec<IndexedConflict> {
        if facts.is_empty() {
            return Vec::new();
        }
        self.conflicts
            .iter()
            .filter(|conflict| facts.iter().any(|fact| conflict.is_about(fact)))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct FileIndex {
    text: String,
    fingerprint: String,
    names: Vec<NameLine>,
    spans: Vec<SpanLine>,
    body_start: usize,
}

fn take_line<'a>(text: &'a str, from: &mut usize) -> Result<&'a str, FileIndexError> {
    let rest = text
        .get(*from..)
        .ok_or_else(|| FileIndexError::Broken("the head is cut short".to_owned()))?;
    let end = rest
        .find('\n')
        .ok_or_else(|| FileIndexError::Broken("the head is cut short".to_owned()))?;
    let line = rest
        .get(..end)
        .ok_or_else(|| FileIndexError::Broken("the head is cut short".to_owned()))?;
    *from += end + 1;
    Ok(line)
}

fn describe_broken(what: &str) -> impl Fn(serde_json::Error) -> FileIndexError + '_ {
    move |err| FileIndexError::Broken(format!("{what}: {err}"))
}

impl FileIndex {
    pub fn parse(text: String) -> Result<Self, FileIndexError> {
        let mut from = 0;
        let head = take_line(&text, &mut from)?;
        if head != format!("vg-file-index {FILE_INDEX_FORMAT}") {
            return Err(FileIndexError::Format(head.to_owned()));
        }
        let fingerprint: String = serde_json::from_str(take_line(&text, &mut from)?)
            .map_err(describe_broken("fingerprint"))?;
        let names: Vec<NameLine> = serde_json::from_str(take_line(&text, &mut from)?)
            .map_err(describe_broken("name table"))?;
        let spans: Vec<SpanLine> = serde_json::from_str(take_line(&text, &mut from)?)
            .map_err(describe_broken("entity table"))?;
        if names.iter().any(|(_, place, _)| *place >= spans.len()) {
            return Err(FileIndexError::Broken(
                "a name points past the entity table".to_owned(),
            ));
        }
        let body = text.len() - from;
        if spans
            .iter()
            .any(|(_, start, length, _)| start.checked_add(*length).is_none_or(|end| end > body))
        {
            return Err(FileIndexError::Broken(
                "an entity points past the end of the file".to_owned(),
            ));
        }
        Ok(Self {
            text,
            fingerprint,
            names,
            spans,
            body_start: from,
        })
    }

    pub fn read(store: &Store) -> Result<Option<Self>, FileIndexError> {
        match store.read_cache(FILE_INDEX)? {
            Some(text) => Self::parse(text).map(Some),
            None => Ok(None),
        }
    }

    #[must_use]
    pub fn is_stale(&self, fingerprint: &Fingerprint) -> bool {
        self.fingerprint != fingerprint.text
    }

    #[must_use]
    pub fn find_named_entities(&self, path: &str) -> NamedEntities {
        let weight = find_named(
            self.names
                .iter()
                .map(|(name, place, _)| (name.as_str(), *place)),
            path,
        );
        let haystack = fold_text(path);
        let has_a_name_of_its_own = self.names.iter().any(|(name, place, is_plain)| {
            weight.contains_key(place) && is_a_name_of_its_own(&haystack, name, *is_plain)
        });
        if !has_a_name_of_its_own {
            return NamedEntities::default();
        }
        let places: Vec<usize> = weight.into_keys().collect();
        let ids = places
            .iter()
            .filter_map(|place| self.spans.get(*place).map(|(id, ..)| id.clone()))
            .collect();
        NamedEntities { places, ids }
    }

    #[must_use]
    pub fn has_anything_to_show(&self, named: &NamedEntities) -> bool {
        named.places.iter().any(|place| {
            self.spans
                .get(*place)
                .is_some_and(|(_, _, _, has_anything)| *has_anything)
        })
    }

    fn read_bundle(&self, place: usize) -> Result<BundleLine, FileIndexError> {
        let (_, start, length, _) = self
            .spans
            .get(place)
            .ok_or_else(|| FileIndexError::Broken(format!("no entity {place}")))?;
        let line = self
            .text
            .get(self.body_start + start..self.body_start + start + length)
            .ok_or_else(|| FileIndexError::Broken(format!("entity {place} is cut")))?;
        serde_json::from_str(line).map_err(describe_broken("entity"))
    }

    pub fn look_up_named(
        &self,
        named: &NamedEntities,
        path: &str,
    ) -> Result<PathAnswer, FileIndexError> {
        if named.is_empty() {
            return Ok(PathAnswer::default());
        }
        let mut entities: BTreeMap<usize, Entity> = BTreeMap::new();
        let mut facts: BTreeMap<usize, Fact> = BTreeMap::new();
        let mut rules: BTreeMap<RuleId, StoredRule> = BTreeMap::new();
        let mut pages: BTreeMap<usize, VaultPage> = BTreeMap::new();
        let mut conflicts: BTreeMap<usize, ConflictLine> = BTreeMap::new();
        let mut neighbours: BTreeSet<usize> = BTreeSet::new();
        for place in &named.places {
            let (own_entities, own_neighbours, own_facts, own_rules, own_pages, own_conflicts) =
                self.read_bundle(*place)?;
            entities.extend(own_entities);
            neighbours.extend(own_neighbours);
            facts.extend(own_facts);
            rules.extend(own_rules.into_iter().map(|rule| (rule.id.clone(), rule)));
            pages.extend(own_pages);
            conflicts.extend(own_conflicts);
        }
        for place in neighbours {
            if named.places.contains(&place) {
                continue;
            }
            let (near_entities, _, near_facts, _, _, near_conflicts) = self.read_bundle(place)?;
            for (ordinal, mut entity) in near_entities {
                if entity.is_merged() {
                    entity.label.clear();
                    entity.aliases.clear();
                    entities.entry(ordinal).or_insert(entity);
                }
            }
            facts.extend(near_facts);
            conflicts.extend(near_conflicts);
        }
        let reduced = Ontology {
            entities: entities.into_values().collect(),
            facts: facts.into_values().collect(),
            rules,
            ..Ontology::default()
        };
        let pages: Vec<VaultPage> = pages.into_values().collect();
        Ok(PathAnswer {
            lookup: look_up_for_a_path(&reduced, &pages, path),
            conflicts: conflicts
                .into_values()
                .map(|(subject, predicate, kind, facts)| IndexedConflict {
                    subject,
                    predicate,
                    kind,
                    facts,
                })
                .collect(),
        })
    }

    pub fn look_up_path(&self, path: &str) -> Result<PathAnswer, FileIndexError> {
        self.look_up_named(&self.find_named_entities(path), path)
    }
}
