use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vg_model::{
    Contradiction, Entity, EntityId, Fact, FactId, GateSection, IndexedAcceptanceCriterion,
    IndexedIntentItem, IndexedIntentShown, InferredTriple, IntentId, MemorySection, OtherEvidence,
    RouteSection, Rule, SchemaViolation, TraceLink, VaultPage, fold_name, normalize_anchor,
    split_anchor_file,
};
use vg_store::{BundleReader, StoreError};

use crate::code_facts::Definition;
use crate::intent_check::read_last_segment;
use crate::trace_drift::split_item_name;

pub const INTENT_LINKS: &str = "intent-links";

const MIN_NAME_CHARS: usize = 2;
const INDENTED_LANGUAGES: [&str; 3] = ["py", "yaml", "yml"];
const RETIRED_STATUSES: [&str; 6] = [
    "retired",
    "superseded",
    "deprecated",
    "archived",
    "rejected",
    "draft",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryContext {
    PromptText {
        text: String,
    },
    FilePath {
        path: String,
        is_write: bool,
    },
    FileLine {
        path: String,
        line: usize,
        definitions: Vec<String>,
        commit: Option<String>,
    },
    EntityName {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedItem {
    pub spec: String,
    pub block: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryIntentItem {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub by: String,
    pub source: String,
    pub place: String,
    pub evidence_line: String,
    pub commit: String,
    pub other_files: Vec<OtherEvidence>,
    pub replaced: Vec<ReplacedItem>,
}

impl QueryIntentItem {
    #[must_use]
    pub fn from_shown(shown: &IndexedIntentShown, replaced: Vec<ReplacedItem>) -> Self {
        Self {
            iri: shown.iri.clone(),
            spec: shown.spec.clone(),
            block: shown.block.clone(),
            kind: shown.kind.clone(),
            title: shown.title.clone(),
            by: shown.by.clone(),
            source: shown.source.clone(),
            place: shown.place.clone(),
            evidence_line: shown.evidence_line.clone(),
            commit: shown.commit.clone(),
            other_files: shown.other_files.clone(),
            replaced,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueryResult {
    pub entities: Vec<Entity>,
    pub rules: Vec<Rule>,
    pub near_intents: Vec<QueryIntentItem>,
    pub intents: Vec<QueryIntentItem>,
    pub acceptance: Vec<IndexedAcceptanceCriterion>,
    pub facts: Vec<Fact>,
    pub inferred_triples: Vec<InferredTriple>,
    pub violations: Vec<SchemaViolation>,
    pub contradictions: Vec<Contradiction>,
    pub pages: Vec<VaultPage>,
    pub is_clearly_named: bool,
}

impl QueryResult {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
            && self.rules.is_empty()
            && self.near_intents.is_empty()
            && self.intents.is_empty()
            && self.acceptance.is_empty()
            && self.facts.is_empty()
            && self.inferred_triples.is_empty()
            && self.violations.is_empty()
            && self.contradictions.is_empty()
            && self.pages.is_empty()
    }

    #[must_use]
    pub fn has_memory_items(&self) -> bool {
        !self.rules.is_empty()
            || !self.near_intents.is_empty()
            || !self.intents.is_empty()
            || !self.acceptance.is_empty()
            || !self.facts.is_empty()
            || !self.inferred_triples.is_empty()
            || !self.violations.is_empty()
            || !self.contradictions.is_empty()
            || !self.pages.is_empty()
    }
}

#[must_use]
pub fn is_current_vault_page(page: &VaultPage) -> bool {
    !page
        .status
        .as_deref()
        .is_some_and(|status| RETIRED_STATUSES.contains(&status))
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

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

#[must_use]
pub fn has_mention(haystack: &str, name: &str) -> bool {
    if name.chars().count() < MIN_NAME_CHARS {
        return false;
    }
    let guard_start = name.chars().next().is_some_and(is_ascii_word);
    let guard_end = name.chars().next_back().is_some_and(is_ascii_word);
    let mut from = 0;
    while let Some(offset) = haystack[from..].find(name) {
        let start = from + offset;
        let end = start + name.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        let cut_before = guard_start && before.is_some_and(is_ascii_word);
        let cut_after = guard_end && after.is_some_and(is_ascii_word);
        if !cut_before && !cut_after {
            return true;
        }
        from = start + haystack[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn is_one_plain_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase())
}

fn cover_mentions(haystack: &str, name: &str) -> String {
    haystack.replace(name, &"\u{1}".repeat(name.len()))
}

fn sort_names<K: Ord>(names: &mut [(String, K)]) {
    names.sort_by(|a, b| (b.0.chars().count(), &a.0, &a.1).cmp(&(a.0.chars().count(), &b.0, &b.1)));
}

fn find_named<'a, K: Ord + Copy>(
    sorted_names: impl IntoIterator<Item = (&'a str, K)>,
    text: &str,
) -> BTreeMap<K, usize> {
    let mut haystack = fold_name(text);
    let mut weight: BTreeMap<K, usize> = BTreeMap::new();
    for (name, key) in sorted_names {
        if name.len() > haystack.len() {
            continue;
        }
        if has_mention(&haystack, name) {
            let length = name.chars().count();
            let longest = weight.entry(key).or_insert(0);
            *longest = (*longest).max(length);
            haystack = cover_mentions(&haystack, name);
        }
    }
    weight
}

fn resolve_id<'a>(redirects: &'a BTreeMap<EntityId, EntityId>, id: &'a EntityId) -> &'a EntityId {
    redirects.get(id).unwrap_or(id)
}

fn list_superseded_facts(facts: &[Fact]) -> BTreeSet<FactId> {
    facts
        .iter()
        .filter_map(|fact| fact.supersedes.clone())
        .collect()
}

fn list_names_of_entities(
    entities: &[Entity],
    redirects: &BTreeMap<EntityId, EntityId>,
    named: &BTreeSet<EntityId>,
) -> Vec<String> {
    entities
        .iter()
        .filter(|entity| named.contains(resolve_id(redirects, &entity.id)))
        .flat_map(|entity| entity.list_names().map(str::to_owned))
        .collect()
}

fn list_replaced_items(intents: &[IndexedIntentItem], start: &str) -> Vec<ReplacedItem> {
    let mut seen: BTreeSet<String> = BTreeSet::from([start.to_owned()]);
    let mut ordered = Vec::new();
    let mut waiting = vec![start.to_owned()];
    while let Some(iri) = waiting.pop() {
        let Some(item) = intents.iter().find(|item| item.iri == iri) else {
            continue;
        };
        for older in &item.supersedes {
            if seen.insert(older.clone()) {
                ordered.push(name_replaced_item(intents, older));
                waiting.push(older.clone());
            }
        }
    }
    ordered
}

fn name_replaced_item(intents: &[IndexedIntentItem], iri: &str) -> ReplacedItem {
    if let Some(item) = intents.iter().find(|item| item.iri == iri) {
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

fn is_placed_at(item: &IndexedIntentItem, path: &str, definitions: &[String]) -> bool {
    item.places.iter().any(|place| {
        place.split_once('#').is_some_and(|(file, symbol)| {
            let name = read_last_segment(symbol.trim());
            normalize_place(file).as_deref() == Some(path)
                && definitions.iter().any(|definition| definition == name)
        })
    })
}

fn list_traced_specs(
    intents: &[IndexedIntentItem],
    traces: &[TraceLink],
    path: &str,
    commit: &str,
) -> BTreeSet<String> {
    traces
        .iter()
        .filter(|link| {
            link.commit == commit && normalize_place(&link.file).as_deref() == Some(path)
        })
        .map(|link| {
            let iri = link.item.format_iri();
            intents.iter().find(|item| item.iri == iri).map_or_else(
                || split_item_name(link).0.to_owned(),
                |item| item.spec.clone(),
            )
        })
        .collect()
}

fn populate_entities_memory(
    gate: &GateSection,
    memory: &MemorySection,
    weight: &BTreeMap<EntityId, usize>,
    result: &mut QueryResult,
) {
    let named: BTreeSet<EntityId> = weight.keys().cloned().collect();
    if named.is_empty() {
        return;
    }
    result.entities = memory
        .entities
        .iter()
        .filter(|entity| !entity.is_merged() && named.contains(&entity.id))
        .cloned()
        .collect();

    let raw_names = list_names_of_entities(&memory.entities, &gate.redirects, &named);
    let folded_names: Vec<String> = raw_names.iter().map(|name| fold_name(name)).collect();
    let mentions_named = |statement: &str| {
        let folded = fold_name(statement);
        folded_names.iter().any(|name| has_mention(&folded, name))
    };

    for rule in &gate.rules {
        if mentions_named(&rule.statement) && !result.rules.contains(rule) {
            result.rules.push(rule.clone());
        }
    }

    let superseded = list_superseded_facts(&memory.facts);
    let mut direct_facts: Vec<Fact> = Vec::new();
    let mut near: BTreeSet<EntityId> = BTreeSet::new();
    for fact in &memory.facts {
        if superseded.contains(&fact.id) {
            continue;
        }
        match &fact.triple {
            Some(triple) => {
                let subject = resolve_id(&gate.redirects, &triple.subject);
                let object = resolve_id(&gate.redirects, &triple.object);
                let from = named.contains(subject);
                let to = named.contains(object);
                if from || to {
                    direct_facts.push(fact.clone());
                    near.insert(if from {
                        object.clone()
                    } else {
                        subject.clone()
                    });
                }
            }
            None => {
                if mentions_named(&fact.statement) {
                    direct_facts.push(fact.clone());
                }
            }
        }
    }
    direct_facts.sort_by_key(|fact| {
        let score = fact.triple.as_ref().map_or(0, |triple| {
            let subject = resolve_id(&gate.redirects, &triple.subject);
            let object = resolve_id(&gate.redirects, &triple.object);
            weight.get(subject).copied().unwrap_or(0) + weight.get(object).copied().unwrap_or(0)
        });
        std::cmp::Reverse(score)
    });
    for fact in &memory.facts {
        if superseded.contains(&fact.id) {
            continue;
        }
        let Some(triple) = &fact.triple else {
            continue;
        };
        let subject = resolve_id(&gate.redirects, &triple.subject);
        let object = resolve_id(&gate.redirects, &triple.object);
        let direct = named.contains(subject) || named.contains(object);
        if !direct && (near.contains(subject) || near.contains(object)) {
            direct_facts.push(fact.clone());
        }
    }
    let matched_fact_ids: BTreeSet<FactId> =
        direct_facts.iter().map(|fact| fact.id.clone()).collect();
    result.facts = direct_facts;

    for triple in &memory.inferred_triples {
        let subject = resolve_id(&gate.redirects, &triple.subject);
        let object = resolve_id(&gate.redirects, &triple.object);
        if named.contains(subject) || named.contains(object) {
            result.inferred_triples.push(triple.clone());
        }
    }

    for violation in &memory.violations {
        if matched_fact_ids.contains(&violation.fact_id) {
            result.violations.push(violation.clone());
        }
    }

    for contradiction in &memory.contradictions {
        let relevant = contradiction.subjects.iter().any(|subject| {
            let head = subject.split(" | ").next().unwrap_or(subject).trim();
            EntityId::make(head)
                .ok()
                .is_some_and(|id| named.contains(resolve_id(&gate.redirects, &id)))
        });
        if relevant && !result.contradictions.contains(contradiction) {
            result.contradictions.push(contradiction.clone());
        }
    }

    let mut page_hits: Vec<(usize, &VaultPage)> = memory
        .vault_pages
        .iter()
        .filter(|page| is_current_vault_page(page))
        .map(|page| {
            let hits = page
                .list_linked()
                .filter(|id| named.contains(resolve_id(&gate.redirects, id)))
                .count();
            (hits, page)
        })
        .filter(|(hits, _)| *hits > 0)
        .collect();
    page_hits.sort_by(|a, b| (b.0, &b.1.date, &a.1.path).cmp(&(a.0, &a.1.date, &b.1.path)));
    result.pages = page_hits
        .into_iter()
        .map(|(_, page)| page.clone())
        .collect();
}

fn match_entities_in_text(
    gate: &GateSection,
    memory: &MemorySection,
    text: &str,
) -> BTreeMap<EntityId, usize> {
    let mut every_name: Vec<(String, EntityId)> = Vec::new();
    for entity in &memory.entities {
        let canonical = resolve_id(&gate.redirects, &entity.id);
        for name in entity.list_names() {
            every_name.push((fold_name(name), canonical.clone()));
        }
    }
    sort_names(&mut every_name);
    let weight = find_named(
        every_name.iter().map(|(name, id)| (name.as_str(), id)),
        text,
    );
    weight
        .into_iter()
        .map(|(id, score)| (id.clone(), score))
        .collect()
}

fn is_named_clearly_in_text(
    gate: &GateSection,
    memory: &MemorySection,
    named: &BTreeSet<EntityId>,
    text: &str,
) -> bool {
    if named.len() >= 2 {
        return true;
    }
    let haystack = fold_name(text);
    list_names_of_entities(&memory.entities, &gate.redirects, named)
        .into_iter()
        .filter(|name| has_mention(&haystack, &fold_name(name)))
        .any(|name| !is_one_plain_word(&name))
}

fn has_own_name_in_path(
    gate: &GateSection,
    memory: &MemorySection,
    named: &BTreeSet<EntityId>,
    path: &str,
) -> bool {
    let haystack = fold_name(path);
    list_names_of_entities(&memory.entities, &gate.redirects, named)
        .into_iter()
        .any(|name| !is_one_plain_word(&name) && has_mention(&haystack, &fold_name(&name)))
}

fn collect_intents_for_entities(
    memory: &MemorySection,
    entities: &[Entity],
) -> Vec<QueryIntentItem> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for entity in entities {
        for anchor in &entity.anchors {
            let file = split_anchor_file(&normalize_anchor(anchor));
            if let Some(shown_list) = memory.file_intent_shown.get(&file) {
                for shown in shown_list {
                    if seen.insert(shown.iri.clone()) {
                        let replaced = list_replaced_items(&memory.intents, &shown.iri);
                        out.push(QueryIntentItem::from_shown(shown, replaced));
                    }
                }
            }
        }
    }
    out
}

fn read_intent_field<'a>(item: &'a IndexedIntentItem, name: &str) -> &'a str {
    item.fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or("", |(_, value)| value.trim())
}

fn rank_intent_kind(kind: &str) -> u8 {
    match kind {
        "I" => 0,
        "D" => 1,
        "M" => 2,
        _ => 3,
    }
}

fn read_intent_block_number(block: &str) -> u64 {
    block
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .unwrap_or(0)
}

fn fold_intent_text(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .flat_map(char::to_lowercase)
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_intent_stop_word(word: &str) -> bool {
    matches!(
        word,
        "the"
            | "and"
            | "for"
            | "are"
            | "with"
            | "from"
            | "into"
            | "that"
            | "this"
            | "only"
            | "when"
            | "not"
            | "use"
            | "uses"
            | "add"
            | "run"
            | "check"
            | "checks"
            | "file"
            | "files"
            | "code"
            | "test"
            | "tests"
            | "must"
            | "should"
            | "have"
            | "error"
            | "return"
            | "returns"
            | "make"
            | "makes"
            | "keep"
            | "keeps"
            | "never"
            | "always"
            | "every"
            | "each"
            | "more"
            | "same"
            | "other"
            | "does"
            | "without"
            | "before"
            | "after"
            | "under"
            | "about"
            | "against"
    )
}

fn collect_intents_for_text(memory: &MemorySection, text: &str) -> (Vec<QueryIntentItem>, bool) {
    let folded_query = fold_intent_text(text);
    if folded_query.chars().count() < MIN_NAME_CHARS {
        return (Vec::new(), false);
    }
    let superseded: BTreeSet<&str> = memory
        .intents
        .iter()
        .flat_map(|item| item.supersedes.iter().map(String::as_str))
        .collect();
    let mut matched: Vec<(&IndexedIntentItem, bool)> = Vec::new();
    for item in &memory.intents {
        if superseded.contains(item.iri.as_str()) {
            continue;
        }
        let folded_spec = fold_intent_text(&item.spec);
        let folded_spec_block = fold_intent_text(&format!("{} {}", item.spec, item.block));
        let folded_title = fold_intent_text(&item.title);
        let raw_from = read_intent_field(item, "from");
        let raw_to = read_intent_field(item, "to");
        let folded_from = fold_intent_text(raw_from);
        let folded_to = fold_intent_text(raw_to);

        let spec_hit = (!folded_spec.is_empty() && has_mention(&folded_query, &folded_spec))
            || (!folded_spec_block.is_empty() && has_mention(&folded_query, &folded_spec_block));
        let from_hit = !folded_from.is_empty() && has_mention(&folded_query, &folded_from);
        let to_hit = !folded_to.is_empty() && has_mention(&folded_query, &folded_to);
        let title_hit = !folded_title.is_empty()
            && ((!is_intent_stop_word(&folded_query) && has_mention(&folded_title, &folded_query))
                || has_mention(&folded_query, &folded_title));
        let title_words: BTreeSet<&str> = folded_title
            .split_whitespace()
            .filter(|word| word.chars().count() >= 4 && !is_intent_stop_word(word))
            .collect();
        let title_word_hits = title_words
            .iter()
            .filter(|word| has_mention(&folded_query, word))
            .count();
        let multi_word_hit = title_word_hits >= 2;

        if !spec_hit && !from_hit && !to_hit && !title_hit && !multi_word_hit {
            continue;
        }
        let clearly = spec_hit
            || multi_word_hit
            || (from_hit && !is_one_plain_word(raw_from))
            || (to_hit && !is_one_plain_word(raw_to))
            || (title_hit && !is_one_plain_word(text.trim()));
        matched.push((item, clearly));
    }
    matched.sort_by(|(a, _), (b, _)| {
        (
            rank_intent_kind(&a.kind),
            std::cmp::Reverse(a.spec.as_str()),
            read_intent_block_number(&a.block),
            a.block.as_str(),
        )
            .cmp(&(
                rank_intent_kind(&b.kind),
                std::cmp::Reverse(b.spec.as_str()),
                read_intent_block_number(&b.block),
                b.block.as_str(),
            ))
    });
    let any_clear = matched.iter().any(|(_, clearly)| *clearly);
    let items = matched
        .into_iter()
        .map(|(item, _)| QueryIntentItem {
            iri: item.iri.clone(),
            spec: item.spec.clone(),
            block: item.block.clone(),
            kind: item.kind.clone(),
            title: item.title.clone(),
            by: read_intent_field(item, "by").to_owned(),
            source: item.source.clone(),
            place: item.places.first().cloned().unwrap_or_default(),
            evidence_line: String::new(),
            commit: String::new(),
            other_files: Vec::new(),
            replaced: list_replaced_items(&memory.intents, &item.iri),
        })
        .collect();
    (items, any_clear)
}

#[must_use]
pub fn query_graph(
    gate: &GateSection,
    memory: &MemorySection,
    context: &QueryContext,
) -> QueryResult {
    let mut result = QueryResult {
        is_clearly_named: true,
        ..QueryResult::default()
    };
    match context {
        QueryContext::PromptText { text } => {
            let weight = match_entities_in_text(gate, memory, text);
            let (text_intents, text_intents_clear) = collect_intents_for_text(memory, text);
            if weight.is_empty() {
                if text_intents.is_empty() {
                    return result;
                }
                result.is_clearly_named = text_intents_clear;
                result.intents = text_intents;
                return result;
            }
            let named: BTreeSet<EntityId> = weight.keys().cloned().collect();
            result.is_clearly_named = is_named_clearly_in_text(gate, memory, &named, text);
            populate_entities_memory(gate, memory, &weight, &mut result);
            result.intents = collect_intents_for_entities(memory, &result.entities);
            let mut seen: BTreeSet<String> =
                result.intents.iter().map(|item| item.iri.clone()).collect();
            for item in text_intents {
                if seen.insert(item.iri.clone()) {
                    result.intents.push(item);
                }
            }
            result
        }
        QueryContext::EntityName { name } => {
            let mut weight = BTreeMap::new();
            if let Some(id) = gate
                .resolve_name(name)
                .or_else(|| gate.resolve_anchor(name))
            {
                weight.insert(id.clone(), name.chars().count().max(1));
            } else {
                weight = match_entities_in_text(gate, memory, name);
            }
            if weight.is_empty() {
                return result;
            }
            populate_entities_memory(gate, memory, &weight, &mut result);
            result.intents = collect_intents_for_entities(memory, &result.entities);
            result
        }
        QueryContext::FilePath { path, .. } => {
            let normalized = split_anchor_file(&normalize_anchor(path));
            let mut weight: BTreeMap<EntityId, usize> = BTreeMap::new();
            if let Some(anchored) = memory.file_entities.get(&normalized) {
                for id in anchored {
                    weight.insert(id.clone(), normalized.chars().count().max(1));
                }
            }
            let name_matches = match_entities_in_text(gate, memory, path);
            if !name_matches.is_empty() {
                let name_set: BTreeSet<EntityId> = name_matches.keys().cloned().collect();
                if has_own_name_in_path(gate, memory, &name_set, path) {
                    for (id, score) in name_matches {
                        weight.entry(id).or_insert(score);
                    }
                }
            }
            populate_entities_memory(gate, memory, &weight, &mut result);
            if let Some(shown_list) = memory.file_intent_shown.get(&normalized) {
                result.intents = shown_list
                    .iter()
                    .map(|shown| {
                        QueryIntentItem::from_shown(
                            shown,
                            list_replaced_items(&memory.intents, &shown.iri),
                        )
                    })
                    .collect();
            }
            if let Some(acceptance) = memory.file_acceptance.get(&normalized) {
                result.acceptance = acceptance.clone();
            }
            result
        }
        QueryContext::FileLine {
            path,
            definitions,
            commit,
            ..
        } => {
            let normalized = split_anchor_file(&normalize_anchor(path));
            let mut weight: BTreeMap<EntityId, usize> = BTreeMap::new();
            if let Some(anchored) = memory.file_entities.get(&normalized) {
                for id in anchored {
                    weight.insert(id.clone(), normalized.chars().count().max(1));
                }
            }
            let name_matches = match_entities_in_text(gate, memory, path);
            if !name_matches.is_empty() {
                let name_set: BTreeSet<EntityId> = name_matches.keys().cloned().collect();
                if has_own_name_in_path(gate, memory, &name_set, path) {
                    for (id, score) in name_matches {
                        weight.entry(id).or_insert(score);
                    }
                }
            }
            populate_entities_memory(gate, memory, &weight, &mut result);
            let traced_specs = commit
                .as_deref()
                .map(|hash| list_traced_specs(&memory.intents, &memory.traces, &normalized, hash))
                .unwrap_or_default();
            if let Some(shown_list) = memory.file_intent_shown.get(&normalized) {
                for shown in shown_list {
                    let entry = memory.intents.iter().find(|item| item.iri == shown.iri);
                    let is_at_definition = shown.kind == "M"
                        && entry.is_some_and(|item| is_placed_at(item, &normalized, definitions));
                    let item = QueryIntentItem::from_shown(
                        shown,
                        list_replaced_items(&memory.intents, &shown.iri),
                    );
                    if is_at_definition || traced_specs.contains(&shown.spec) {
                        result.near_intents.push(item);
                    } else {
                        result.intents.push(item);
                    }
                }
            }
            if let Some(acceptance) = memory.file_acceptance.get(&normalized) {
                result.acceptance = acceptance.clone();
            }
            result
        }
    }
}

fn find_route_entity_indices(
    route: &RouteSection,
    raw_path: &str,
    relative_path: &str,
) -> Vec<(u32, usize)> {
    let mut weight: BTreeMap<u32, usize> = BTreeMap::new();
    if let Ok(pos) = route
        .file_entities
        .binary_search_by(|(path, _)| path.as_str().cmp(relative_path))
    {
        for &idx in &route.file_entities[pos].1 {
            weight.insert(idx, relative_path.chars().count().max(1));
        }
    }
    let name_weight = find_named(
        route
            .entity_names
            .iter()
            .map(|(name, idx, _)| (name.as_str(), *idx)),
        raw_path,
    );
    if !name_weight.is_empty() {
        let haystack = fold_name(raw_path);
        let has_own_name = route.entity_names.iter().any(|(name, idx, is_plain)| {
            !is_plain && name_weight.contains_key(idx) && has_mention(&haystack, name)
        });
        if has_own_name {
            for (idx, score) in name_weight {
                weight.entry(idx).or_insert(score);
            }
        }
    }
    weight.into_iter().collect()
}

pub fn query_file_bundles(
    reader: &mut BundleReader,
    raw_path: &str,
    relative_path: &str,
    should_load_entities: impl FnOnce(&[EntityId]) -> bool,
) -> Result<QueryResult, StoreError> {
    let Some(route) = reader.read_route()? else {
        return Ok(QueryResult::default());
    };
    let mut result = QueryResult {
        is_clearly_named: true,
        ..QueryResult::default()
    };

    let matched_indices = find_route_entity_indices(&route, raw_path, relative_path);
    let with_memory: Vec<(u32, usize)> = matched_indices
        .into_iter()
        .filter(|(idx, _)| {
            route
                .entity_spans
                .get(*idx as usize)
                .is_some_and(|span| span.has_memory)
        })
        .collect();

    if !with_memory.is_empty() {
        let ids: Vec<EntityId> = with_memory
            .iter()
            .filter_map(|(idx, _)| route.entity_spans.get(*idx as usize).map(|s| s.id.clone()))
            .collect();
        if should_load_entities(&ids) {
            let weight_map: BTreeMap<EntityId, usize> = with_memory
                .iter()
                .filter_map(|(idx, score)| {
                    route
                        .entity_spans
                        .get(*idx as usize)
                        .map(|span| (span.id.clone(), *score))
                })
                .collect();
            let direct_set: BTreeSet<u32> = with_memory.iter().map(|(idx, _)| *idx).collect();
            let mut neighbour_indices: BTreeSet<u32> = BTreeSet::new();
            let mut seen_fact_ids: BTreeSet<FactId> = BTreeSet::new();
            let mut seen_rule_ids: BTreeSet<vg_model::RuleId> = BTreeSet::new();
            let mut seen_pages: BTreeSet<String> = BTreeSet::new();
            let mut direct_facts: Vec<Fact> = Vec::new();

            for &(idx, _) in &with_memory {
                let Some(span) = route.entity_spans.get(idx as usize) else {
                    continue;
                };
                let Some(bundle) = reader.read_entity_bundle(span.offset, span.len)? else {
                    continue;
                };
                result.entities.push(bundle.entity);
                for rule in bundle.rules {
                    if seen_rule_ids.insert(rule.id.clone()) {
                        result.rules.push(rule);
                    }
                }
                for fact in bundle.facts {
                    if seen_fact_ids.insert(fact.id.clone()) {
                        direct_facts.push(fact);
                    }
                }
                for page in bundle.pages {
                    if is_current_vault_page(&page) && seen_pages.insert(page.path.clone()) {
                        result.pages.push(page);
                    }
                }
                for triple in bundle.inferred_triples {
                    if !result.inferred_triples.contains(&triple) {
                        result.inferred_triples.push(triple);
                    }
                }
                for violation in bundle.violations {
                    if !result.violations.contains(&violation) {
                        result.violations.push(violation);
                    }
                }
                for contradiction in bundle.contradictions {
                    if !result.contradictions.contains(&contradiction) {
                        result.contradictions.push(contradiction);
                    }
                }
                for neighbour in bundle.neighbours {
                    if !direct_set.contains(&neighbour) {
                        neighbour_indices.insert(neighbour);
                    }
                }
            }

            direct_facts.sort_by_key(|fact| {
                let score = fact.triple.as_ref().map_or(0, |triple| {
                    weight_map.get(&triple.subject).copied().unwrap_or(0)
                        + weight_map.get(&triple.object).copied().unwrap_or(0)
                });
                std::cmp::Reverse(score)
            });

            for neighbour in neighbour_indices {
                let Some(span) = route.entity_spans.get(neighbour as usize) else {
                    continue;
                };
                let Some(bundle) = reader.read_entity_bundle(span.offset, span.len)? else {
                    continue;
                };
                for fact in bundle.facts {
                    if fact.triple.is_some() && seen_fact_ids.insert(fact.id.clone()) {
                        direct_facts.push(fact);
                    }
                }
                for contradiction in bundle.contradictions {
                    if !result.contradictions.contains(&contradiction) {
                        result.contradictions.push(contradiction);
                    }
                }
            }

            result.facts = direct_facts;
        }
    }

    if let Ok(pos) = route
        .file_intents
        .binary_search_by(|span| span.path.as_str().cmp(relative_path))
    {
        let span = &route.file_intents[pos];
        if let Some(bundle) = reader.read_file_intent_bundle(span.offset, span.len)? {
            result.intents = bundle
                .items
                .iter()
                .map(|shown| QueryIntentItem::from_shown(shown, Vec::new()))
                .collect();
            result.acceptance = bundle.acceptance;
        }
    }

    Ok(result)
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
