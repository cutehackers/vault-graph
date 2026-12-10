use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use vg_model::{Fact, FactId, KindId, RuleId, TermId, VaultPage};
use vg_store::{IntentLayer, Ontology, Store, StoreError, StoredRule, StoredTerm};

use crate::lookup::{
    Lookup, find_named, fold_text, has_mention, is_a_name_of_its_own, is_one_plain_word,
    look_up_for_a_path, sort_names,
};

pub const FILE_INDEX: &str = "file-index";

pub const FILE_INDEX_FORMAT: u32 = 2;

pub const INTENT_LINKS: &str = "intent-links";

const OBSERVED_KINDS: [&str; 2] = ["I", "D"];

const ORIGINALS: [&str; 5] = [
    "terms.ttl",
    "actions.ttl",
    "rules.ttl",
    "facts.ttl",
    "frame.ttl",
];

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
    pub subject: TermId,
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

type ConflictLine = (TermId, String, KindId, Vec<Fact>);

type BundleLine = (
    Vec<(usize, StoredTerm)>,
    Vec<usize>,
    Vec<(usize, Fact)>,
    Vec<StoredRule>,
    Vec<(usize, VaultPage)>,
    Vec<(usize, ConflictLine)>,
);

type NameLine = (String, usize, bool);

type SpanLine = (TermId, usize, usize, bool);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    text: String,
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
    paths.push(ontology.join("judgments.jsonl"));
    paths.push(store.locate_inferred());
    paths.push(store.locate_cache_file("vault.json"));
    paths.extend(store.list_intent_files().unwrap_or_default());
    paths.push(store.locate_cache_file(INTENT_LINKS));
    paths
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentShown {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
}

impl IntentShown {
    fn rank(&self) -> (usize, &str, u32, &str) {
        let kind = match self.kind.as_str() {
            "I" => 0,
            "D" => 1,
            "M" => 2,
            _ => 3,
        };
        let number = self
            .block
            .get(1..)
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0);
        (kind, &self.spec, number, &self.block)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntentPlaces {
    table: BTreeMap<String, Vec<IntentShown>>,
}

#[must_use]
pub fn normalize_place(place: &str) -> Option<String> {
    let path = place.split('#').next().unwrap_or("");
    let path = path.split(':').next().unwrap_or("");
    let mut path = path.trim();
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    (!path.is_empty()).then(|| path.to_owned())
}

#[must_use]
pub fn parse_observed_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(iri, path)| !iri.is_empty() && !path.is_empty())
        .map(|(iri, path)| (iri.to_owned(), path.to_owned()))
        .collect()
}

impl IntentPlaces {
    #[must_use]
    pub fn build(layer: &IntentLayer, observed: &[(String, String)]) -> Self {
        let replaced: BTreeSet<&str> = layer
            .items
            .iter()
            .flat_map(|item| item.supersedes.iter().map(String::as_str))
            .collect();
        let mut table: BTreeMap<String, Vec<IntentShown>> = BTreeMap::new();
        let mut add = |path: String, shown: IntentShown| {
            let list = table.entry(path).or_default();
            if !list.iter().any(|have| have.iri == shown.iri) {
                list.push(shown);
            }
        };
        let mut known: BTreeMap<&str, IntentShown> = BTreeMap::new();
        for item in &layer.items {
            if replaced.contains(item.iri.as_str()) {
                continue;
            }
            let shown = IntentShown {
                iri: item.iri.clone(),
                spec: item.spec.clone(),
                block: item.block.clone(),
                kind: item.kind.clone(),
                title: item.title.clone(),
            };
            for place in item
                .places
                .iter()
                .filter_map(|place| normalize_place(place))
            {
                add(place, shown.clone());
            }
            known.insert(item.iri.as_str(), shown);
        }
        for (iri, path) in observed {
            let Some(shown) = known.get(iri.as_str()) else {
                continue;
            };
            if !OBSERVED_KINDS.contains(&shown.kind.as_str()) {
                continue;
            }
            if let Some(path) = normalize_place(path) {
                add(path, shown.clone());
            }
        }
        for list in table.values_mut() {
            list.sort_by(|left, right| left.rank().cmp(&right.rank()));
        }
        Self { table }
    }

    #[must_use]
    pub fn find(&self, path: &str) -> &[IntentShown] {
        self.table.get(path).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

#[derive(Default)]
struct Bundle<'a> {
    terms: Vec<(usize, &'a StoredTerm)>,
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
    places: &mut BTreeMap<&'a TermId, usize>,
    bundles: &mut Vec<Bundle<'a>>,
    id: &'a TermId,
) -> usize {
    *places.entry(id).or_insert_with(|| {
        bundles.push(Bundle::default());
        bundles.len() - 1
    })
}

pub fn build_file_index(
    ontology: &Ontology,
    pages: &[VaultPage],
    conflicts: &[IndexedConflict],
    intent: &IntentPlaces,
    fingerprint: &Fingerprint,
) -> Result<String, FileIndexError> {
    let mut places: BTreeMap<&TermId, usize> = BTreeMap::new();
    let mut bundles: Vec<Bundle<'_>> = Vec::new();
    let mut ids: Vec<&TermId> = Vec::new();
    for (ordinal, term) in ontology.terms.iter().enumerate() {
        let place = place_bundle(&mut places, &mut bundles, &term.id);
        if place == ids.len() {
            ids.push(&term.id);
        }
        if let Some(bundle) = bundles.get_mut(place) {
            bundle.terms.push((ordinal, term));
            bundle
                .names
                .extend(term.list_names().map(|name| fold_text(name)));
        }
    }
    let superseded = ontology.list_superseded();
    let mut holders: BTreeMap<&FactId, BTreeSet<usize>> = BTreeMap::new();
    for (ordinal, fact) in ontology.facts.iter().enumerate() {
        if superseded.contains(&fact.id) {
            continue;
        }
        let mut owners: BTreeSet<usize> = BTreeSet::new();
        match &fact.triple {
            Some(triple) => {
                let from = place_bundle(&mut places, &mut bundles, &triple.subject);
                if from == ids.len() {
                    ids.push(&triple.subject);
                }
                let to = place_bundle(&mut places, &mut bundles, &triple.object);
                if to == ids.len() {
                    ids.push(&triple.object);
                }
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
            .filter_map(|id| places.get(id).copied())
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

    let mut every_name: Vec<(String, (&TermId, usize, bool))> = ontology
        .terms
        .iter()
        .flat_map(|term| {
            let place = places.get(&term.id).copied().unwrap_or_default();
            term.list_names()
                .map(move |name| (fold_text(name), (&term.id, place, is_one_plain_word(name))))
        })
        .collect();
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
                .terms
                .iter()
                .map(|(ordinal, term)| (*ordinal, (*term).clone()))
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
        spans.push(((*id).clone(), body.len(), text.len(), bundle.has_anything()));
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
    out.push_str(&serde_json::to_string(&intent.table)?);
    out.push('\n');
    out.push_str(&body);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NamedTerms {
    places: Vec<usize>,
    pub ids: Vec<TermId>,
}

impl NamedTerms {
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
    places: IntentPlaces,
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
            .map_err(describe_broken("term table"))?;
        let table: BTreeMap<String, Vec<IntentShown>> =
            serde_json::from_str(take_line(&text, &mut from)?)
                .map_err(describe_broken("place table"))?;
        if names.iter().any(|(_, place, _)| *place >= spans.len()) {
            return Err(FileIndexError::Broken(
                "a name points past the term table".to_owned(),
            ));
        }
        let body = text.len() - from;
        if spans
            .iter()
            .any(|(_, start, length, _)| start.checked_add(*length).is_none_or(|end| end > body))
        {
            return Err(FileIndexError::Broken(
                "a term points past the end of the file".to_owned(),
            ));
        }
        Ok(Self {
            text,
            fingerprint,
            names,
            spans,
            places: IntentPlaces { table },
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
    pub fn find_intent(&self, path: &str) -> &[IntentShown] {
        self.places.find(path)
    }

    #[must_use]
    pub fn is_stale(&self, fingerprint: &Fingerprint) -> bool {
        self.fingerprint != fingerprint.text
    }

    #[must_use]
    pub fn find_named_terms(&self, path: &str) -> NamedTerms {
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
            return NamedTerms::default();
        }
        let places: Vec<usize> = weight.into_keys().collect();
        let ids = places
            .iter()
            .filter_map(|place| self.spans.get(*place).map(|(id, ..)| id.clone()))
            .collect();
        NamedTerms { places, ids }
    }

    #[must_use]
    pub fn has_anything_to_show(&self, named: &NamedTerms) -> bool {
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
            .ok_or_else(|| FileIndexError::Broken(format!("no term {place}")))?;
        let line = self
            .text
            .get(self.body_start + start..self.body_start + start + length)
            .ok_or_else(|| FileIndexError::Broken(format!("term {place} is cut")))?;
        serde_json::from_str(line).map_err(describe_broken("term"))
    }

    pub fn look_up_named(
        &self,
        named: &NamedTerms,
        path: &str,
    ) -> Result<PathAnswer, FileIndexError> {
        if named.is_empty() {
            return Ok(PathAnswer::default());
        }
        let mut terms: BTreeMap<usize, StoredTerm> = BTreeMap::new();
        let mut facts: BTreeMap<usize, Fact> = BTreeMap::new();
        let mut rules: BTreeMap<RuleId, StoredRule> = BTreeMap::new();
        let mut pages: BTreeMap<usize, VaultPage> = BTreeMap::new();
        let mut conflicts: BTreeMap<usize, ConflictLine> = BTreeMap::new();
        let mut neighbours: BTreeSet<usize> = BTreeSet::new();
        for place in &named.places {
            let (own_terms, own_neighbours, own_facts, own_rules, own_pages, own_conflicts) =
                self.read_bundle(*place)?;
            terms.extend(own_terms);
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
            let (_, _, near_facts, _, _, near_conflicts) = self.read_bundle(place)?;
            facts.extend(near_facts);
            conflicts.extend(near_conflicts);
        }
        let reduced = Ontology {
            terms: terms.into_values().collect(),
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
        self.look_up_named(&self.find_named_terms(path), path)
    }
}
