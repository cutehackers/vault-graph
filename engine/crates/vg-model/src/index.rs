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
pub struct IndexedIntentItem {
    pub iri: String,
    pub spec: String,
    pub block: String,
    pub kind: String,
    pub title: String,
    pub places: Vec<String>,
    pub supersedes: Vec<String>,
    pub covers: Vec<String>,
    pub checks: Vec<String>,
    pub fields: Vec<(String, String)>,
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
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledGraph {
    pub fingerprint: u64,
    pub gate: GateSection,
    pub memory: MemorySection,
    pub report: InferenceReport,
}
