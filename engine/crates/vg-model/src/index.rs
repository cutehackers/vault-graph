use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    ActionDefinition, Entity, EntityId, Fact, FactId, Kind, KindId, RelationSchema, Rule,
    TraceLink, VaultPage, normalize_predicate,
};

#[must_use]
pub fn fold_name(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|c| if matches!(c, '-' | '_') { ' ' } else { c })
        .collect()
}

#[must_use]
pub fn normalize_anchor(anchor: &str) -> String {
    let trimmed = anchor.trim().replace('\\', "/");
    trimmed.strip_prefix("./").unwrap_or(&trimmed).to_owned()
}

#[must_use]
pub fn split_anchor_file(anchor: &str) -> String {
    let normalized = normalize_anchor(anchor);
    let head = normalized
        .split_once('#')
        .map_or(normalized.as_str(), |(file, _)| file);
    head.split_once(':')
        .map_or(head, |(file, _)| file)
        .to_owned()
}

pub const GRAPH_INDEX_LAYOUT: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemaViolationKind {
    DomainMismatch,
    RangeMismatch,
    ForbiddenRelation,
    ReversedRelation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaViolation {
    pub fact_id: FactId,
    pub kind: SchemaViolationKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contradiction {
    pub kind: String,
    pub subjects: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InferredTriple {
    pub subject: EntityId,
    pub predicate: String,
    pub object: EntityId,
    pub derived_from: FactId,
    pub via_inverse: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InferenceReport {
    pub inferred_kinds: usize,
    pub inferred_triples: usize,
    pub violations: Vec<SchemaViolation>,
    pub contradictions: Vec<Contradiction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherEvidence {
    pub file: String,
    pub evidence_line: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedCoveredInvariant {
    pub block: String,
    pub title: String,
    pub prefix: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedAcceptanceCriterion {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub title: String,
    pub prefix: String,
    pub invariants: Vec<IndexedCoveredInvariant>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedIntentShown {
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
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedIntentItem {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub places: Vec<String>,
    pub supersedes: Vec<String>,
    pub covers: Vec<String>,
    pub checks: Vec<String>,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityBundle {
    pub entity: Entity,
    pub names: Vec<String>,
    pub neighbours: Vec<u32>,
    pub facts: Vec<Fact>,
    pub rules: Vec<Rule>,
    pub pages: Vec<VaultPage>,
    pub inferred_triples: Vec<InferredTriple>,
    pub violations: Vec<SchemaViolation>,
    pub contradictions: Vec<Contradiction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIntentBundle {
    pub items: Vec<IndexedIntentShown>,
    pub acceptance: Vec<IndexedAcceptanceCriterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitySpan {
    pub id: EntityId,
    pub offset: u64,
    pub len: u32,
    pub has_memory: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIntentSpan {
    pub path: String,
    pub offset: u64,
    pub len: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSection {
    pub entity_names: Vec<(String, u32, bool)>,
    pub entity_spans: Vec<EntitySpan>,
    pub file_entities: Vec<(String, Vec<u32>)>,
    pub file_intents: Vec<FileIntentSpan>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSection {
    pub actions: Vec<ActionDefinition>,
    pub rules: Vec<Rule>,
    pub name_to_entity: BTreeMap<String, EntityId>,
    pub anchor_to_entity: BTreeMap<String, EntityId>,
    pub redirects: BTreeMap<EntityId, EntityId>,
    pub entity_kinds: BTreeMap<EntityId, Vec<KindId>>,
    pub kind_ancestors: BTreeMap<KindId, Vec<KindId>>,
    pub entity_relations: BTreeMap<EntityId, Vec<(String, EntityId)>>,
}

impl GateSection {
    #[must_use]
    pub fn resolve_entity_id(&self, id: &EntityId) -> EntityId {
        let mut current = id;
        let mut visited: BTreeSet<&EntityId> = BTreeSet::new();
        while visited.insert(current) {
            match self.redirects.get(current) {
                Some(next) => current = next,
                None => break,
            }
        }
        current.clone()
    }

    #[must_use]
    pub fn resolve_name(&self, text: &str) -> Option<&EntityId> {
        self.name_to_entity.get(&fold_name(text))
    }

    #[must_use]
    pub fn resolve_anchor(&self, anchor: &str) -> Option<&EntityId> {
        let normalized = normalize_anchor(anchor);
        self.anchor_to_entity
            .get(&normalized)
            .or_else(|| self.anchor_to_entity.get(&split_anchor_file(&normalized)))
    }

    #[must_use]
    pub fn has_kind(&self, entity: &EntityId, kind: &KindId) -> bool {
        let canonical = self.resolve_entity_id(entity);
        self.entity_kinds
            .get(&canonical)
            .is_some_and(|kinds| kinds.contains(kind))
    }

    #[must_use]
    pub fn has_relation(&self, entity: &EntityId, predicate: &str, target: &EntityId) -> bool {
        let canonical_entity = self.resolve_entity_id(entity);
        let canonical_target = self.resolve_entity_id(target);
        let key = normalize_predicate(predicate);
        self.entity_relations
            .get(&canonical_entity)
            .is_some_and(|edges| {
                edges.iter().any(|(edge_pred, edge_target)| {
                    *edge_pred == key && *edge_target == canonical_target
                })
            })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactGate {
    pub actions: Vec<ActionDefinition>,
    pub rules: Vec<Rule>,
    pub entity_id_pool: String,
    pub entity_id_spans: Vec<(u32, u32)>,
    pub kind_table: Vec<KindId>,
    pub name_pool: String,
    pub name_entries: Vec<(u32, u32, u32)>,
    pub anchor_pool: String,
    pub anchor_entries: Vec<(u32, u32, u32)>,
    pub redirects: Vec<(u32, u32)>,
    pub entity_kind_offsets: Vec<u32>,
    pub entity_kind_pool: Vec<u16>,
    pub kind_ancestors: BTreeMap<KindId, Vec<KindId>>,
    pub entity_relations: Vec<(u32, String, u32)>,
}

impl CompactGate {
    #[must_use]
    pub fn build_from_section(section: &GateSection) -> Self {
        let mut entity_ids: BTreeSet<&EntityId> = BTreeSet::new();
        for id in section.name_to_entity.values() {
            entity_ids.insert(id);
        }
        for id in section.anchor_to_entity.values() {
            entity_ids.insert(id);
        }
        for (from, to) in &section.redirects {
            entity_ids.insert(from);
            entity_ids.insert(to);
        }
        for id in section.entity_kinds.keys() {
            entity_ids.insert(id);
        }
        for (sub, edges) in &section.entity_relations {
            entity_ids.insert(sub);
            for (_, obj) in edges {
                entity_ids.insert(obj);
            }
        }
        let mut entity_id_pool = String::new();
        let mut entity_id_spans = Vec::with_capacity(entity_ids.len());
        let mut entity_to_idx: BTreeMap<&EntityId, u32> = BTreeMap::new();
        for id in entity_ids {
            let idx = u32::try_from(entity_id_spans.len()).unwrap_or(u32::MAX);
            let start = u32::try_from(entity_id_pool.len()).unwrap_or(u32::MAX);
            let text = id.read_text();
            let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
            entity_id_pool.push_str(text);
            entity_id_spans.push((start, len));
            entity_to_idx.insert(id, idx);
        }

        let mut kind_set: BTreeSet<&KindId> = BTreeSet::new();
        for kinds in section.entity_kinds.values() {
            for kind in kinds {
                kind_set.insert(kind);
            }
        }
        let kind_table: Vec<KindId> = kind_set.into_iter().cloned().collect();
        let kind_to_idx: BTreeMap<&KindId, u16> = kind_table
            .iter()
            .enumerate()
            .map(|(i, k)| (k, u16::try_from(i).unwrap_or(u16::MAX)))
            .collect();

        let mut name_pool = String::new();
        let mut name_entries = Vec::with_capacity(section.name_to_entity.len());
        for (name, id) in &section.name_to_entity {
            if let Some(&entity_idx) = entity_to_idx.get(id) {
                let start = u32::try_from(name_pool.len()).unwrap_or(u32::MAX);
                let len = u32::try_from(name.len()).unwrap_or(u32::MAX);
                name_pool.push_str(name);
                name_entries.push((start, len, entity_idx));
            }
        }

        let mut anchor_pool = String::new();
        let mut anchor_entries = Vec::with_capacity(section.anchor_to_entity.len());
        for (anchor, id) in &section.anchor_to_entity {
            if let Some(&entity_idx) = entity_to_idx.get(id) {
                let start = u32::try_from(anchor_pool.len()).unwrap_or(u32::MAX);
                let len = u32::try_from(anchor.len()).unwrap_or(u32::MAX);
                anchor_pool.push_str(anchor);
                anchor_entries.push((start, len, entity_idx));
            }
        }

        let mut redirects = Vec::with_capacity(section.redirects.len());
        for (from, to) in &section.redirects {
            if let (Some(&f), Some(&t)) = (entity_to_idx.get(from), entity_to_idx.get(to)) {
                redirects.push((f, t));
            }
        }
        redirects.sort_unstable();

        let mut entity_kind_offsets = Vec::with_capacity(entity_id_spans.len() + 1);
        let mut entity_kind_pool = Vec::new();
        for (id, &idx) in &entity_to_idx {
            let _ = idx;
            entity_kind_offsets.push(u32::try_from(entity_kind_pool.len()).unwrap_or(u32::MAX));
            if let Some(kinds) = section.entity_kinds.get(*id) {
                for kind in kinds {
                    if let Some(&k_idx) = kind_to_idx.get(kind) {
                        entity_kind_pool.push(k_idx);
                    }
                }
            }
        }
        entity_kind_offsets.push(u32::try_from(entity_kind_pool.len()).unwrap_or(u32::MAX));

        let mut entity_relations = Vec::new();
        for (sub, edges) in &section.entity_relations {
            if let Some(&sub_idx) = entity_to_idx.get(sub) {
                for (pred, obj) in edges {
                    if let Some(&obj_idx) = entity_to_idx.get(obj) {
                        entity_relations.push((sub_idx, pred.clone(), obj_idx));
                    }
                }
            }
        }
        entity_relations.sort();

        Self {
            actions: section.actions.clone(),
            rules: section.rules.clone(),
            entity_id_pool,
            entity_id_spans,
            kind_table,
            name_pool,
            name_entries,
            anchor_pool,
            anchor_entries,
            redirects,
            entity_kind_offsets,
            entity_kind_pool,
            kind_ancestors: section.kind_ancestors.clone(),
            entity_relations,
        }
    }

    #[must_use]
    pub fn expand_to_section(&self) -> GateSection {
        let ids: Vec<Option<EntityId>> = self
            .entity_id_spans
            .iter()
            .map(|&(start, len)| {
                EntityId::make(Self::read_pool_str(&self.entity_id_pool, start, len)).ok()
            })
            .collect();
        let read_id = |idx: u32| ids.get(idx as usize).and_then(Option::as_ref).cloned();

        let mut name_to_entity = BTreeMap::new();
        for &(start, len, idx) in &self.name_entries {
            if let Some(id) = read_id(idx) {
                name_to_entity.insert(
                    Self::read_pool_str(&self.name_pool, start, len).to_owned(),
                    id,
                );
            }
        }
        let mut anchor_to_entity = BTreeMap::new();
        for &(start, len, idx) in &self.anchor_entries {
            if let Some(id) = read_id(idx) {
                anchor_to_entity.insert(
                    Self::read_pool_str(&self.anchor_pool, start, len).to_owned(),
                    id,
                );
            }
        }
        let mut redirects = BTreeMap::new();
        for &(from, to) in &self.redirects {
            if let (Some(f), Some(t)) = (read_id(from), read_id(to)) {
                redirects.insert(f, t);
            }
        }
        let mut entity_kinds = BTreeMap::new();
        for (i, maybe_id) in ids.iter().enumerate() {
            let Some(id) = maybe_id else {
                continue;
            };
            let (Some(&start), Some(&end)) = (
                self.entity_kind_offsets.get(i),
                self.entity_kind_offsets.get(i + 1),
            ) else {
                continue;
            };
            if start < end
                && let Some(slice) = self.entity_kind_pool.get(start as usize..end as usize)
            {
                let kinds: Vec<KindId> = slice
                    .iter()
                    .filter_map(|&k| self.kind_table.get(k as usize).cloned())
                    .collect();
                if !kinds.is_empty() {
                    entity_kinds.insert(id.clone(), kinds);
                }
            }
        }
        let mut entity_relations: BTreeMap<EntityId, Vec<(String, EntityId)>> = BTreeMap::new();
        for (sub, pred, obj) in &self.entity_relations {
            if let (Some(s), Some(o)) = (read_id(*sub), read_id(*obj)) {
                entity_relations
                    .entry(s)
                    .or_default()
                    .push((pred.clone(), o));
            }
        }
        GateSection {
            actions: self.actions.clone(),
            rules: self.rules.clone(),
            name_to_entity,
            anchor_to_entity,
            redirects,
            entity_kinds,
            kind_ancestors: self.kind_ancestors.clone(),
            entity_relations,
        }
    }

    fn read_pool_str(pool: &str, start: u32, len: u32) -> &str {
        let s = start as usize;
        let e = s.saturating_add(len as usize);
        pool.get(s..e).unwrap_or("")
    }

    #[must_use]
    pub fn find_entity_index(&self, id: &EntityId) -> Option<u32> {
        let needle = id.read_text();
        self.entity_id_spans
            .binary_search_by(|&(start, len)| {
                Self::read_pool_str(&self.entity_id_pool, start, len).cmp(needle)
            })
            .ok()
            .and_then(|pos| u32::try_from(pos).ok())
    }

    #[must_use]
    pub fn resolve_entity_index(&self, idx: u32) -> u32 {
        let mut current = idx;
        for _ in 0..16 {
            match self
                .redirects
                .binary_search_by_key(&current, |&(from, _)| from)
            {
                Ok(pos) => current = self.redirects[pos].1,
                Err(_) => break,
            }
        }
        current
    }

    #[must_use]
    pub fn resolve_name_index(&self, text: &str) -> Option<u32> {
        let key = fold_name(text);
        self.name_entries
            .binary_search_by(|&(start, len, _)| {
                Self::read_pool_str(&self.name_pool, start, len).cmp(key.as_str())
            })
            .ok()
            .map(|pos| self.name_entries[pos].2)
    }

    #[must_use]
    pub fn resolve_anchor_index(&self, anchor: &str) -> Option<u32> {
        let normalized = normalize_anchor(anchor);
        let lookup = |needle: &str| {
            self.anchor_entries
                .binary_search_by(|&(start, len, _)| {
                    Self::read_pool_str(&self.anchor_pool, start, len).cmp(needle)
                })
                .ok()
                .map(|pos| self.anchor_entries[pos].2)
        };
        lookup(&normalized).or_else(|| lookup(&split_anchor_file(&normalized)))
    }

    #[must_use]
    pub fn has_kind_index(&self, entity_idx: u32, kind: &KindId) -> bool {
        let Ok(kind_pos) = self.kind_table.binary_search(kind) else {
            return false;
        };
        let Ok(kind_u16) = u16::try_from(kind_pos) else {
            return false;
        };
        let canonical = self.resolve_entity_index(entity_idx) as usize;
        let (Some(&start), Some(&end)) = (
            self.entity_kind_offsets.get(canonical),
            self.entity_kind_offsets.get(canonical + 1),
        ) else {
            return false;
        };
        self.entity_kind_pool
            .get(start as usize..end as usize)
            .is_some_and(|slice| slice.contains(&kind_u16))
    }

    #[must_use]
    pub fn has_relation_index(&self, entity_idx: u32, predicate: &str, target: &EntityId) -> bool {
        let Some(target_raw) = self.find_entity_index(target) else {
            return false;
        };
        let canonical_entity = self.resolve_entity_index(entity_idx);
        let canonical_target = self.resolve_entity_index(target_raw);
        let key = normalize_predicate(predicate);
        self.entity_relations
            .binary_search_by(|(sub, pred, obj)| {
                sub.cmp(&canonical_entity)
                    .then_with(|| pred.as_str().cmp(key.as_str()))
                    .then_with(|| obj.cmp(&canonical_target))
            })
            .is_ok()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySection {
    pub kinds: Vec<Kind>,
    pub relations: Vec<RelationSchema>,
    pub entities: Vec<Entity>,
    pub facts: Vec<Fact>,
    pub inferred_triples: Vec<InferredTriple>,
    pub violations: Vec<SchemaViolation>,
    pub contradictions: Vec<Contradiction>,
    pub intents: Vec<IndexedIntentItem>,
    pub traces: Vec<TraceLink>,
    pub vault_pages: Vec<VaultPage>,
    pub entity_facts: BTreeMap<EntityId, Vec<usize>>,
    pub entity_pages: BTreeMap<EntityId, Vec<usize>>,
    pub file_entities: BTreeMap<String, Vec<EntityId>>,
    pub file_intents: BTreeMap<String, Vec<usize>>,
    pub file_intent_shown: BTreeMap<String, Vec<IndexedIntentShown>>,
    pub file_acceptance: BTreeMap<String, Vec<IndexedAcceptanceCriterion>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledGraph {
    pub fingerprint: u64,
    pub gate: GateSection,
    pub route: RouteSection,
    pub bundles: Vec<u8>,
    pub memory: MemorySection,
    pub report: InferenceReport,
}
