mod bundles;

use std::collections::{BTreeMap, BTreeSet};

use thiserror::Error;
use vg_model::{
    CompiledGraph, Contradiction, EntityId, FactId, GateSection, IndexedIntentItem,
    InferenceReport, InferredTriple, KindId, MemorySection, Published, RelationSchema,
    SchemaViolation, SchemaViolationKind, TraceLink, VaultPage, fold_name, normalize_anchor,
    normalize_predicate, split_anchor_file,
};
use vg_store::{GraphIndex as _, IntentLayer, Ontology, Store, StoreError};

pub use bundles::parse_observed_links;

#[derive(Debug, Error)]
pub enum ReasonError {
    #[error(transparent)]
    Store(#[from] StoreError),
}

pub trait Reasoner {
    fn compile(
        &self,
        ontology: &Ontology,
        intents: &IntentLayer,
        traces: &[TraceLink],
        vault_pages: &[VaultPage],
        fingerprint: u64,
    ) -> Result<CompiledGraph, ReasonError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GraphReasoner;

fn build_redirects(
    ontology: &Ontology,
    contradictions: &mut Vec<Contradiction>,
) -> BTreeMap<EntityId, EntityId> {
    let raw: BTreeMap<&EntityId, Option<&EntityId>> = ontology
        .entities
        .iter()
        .map(|entity| (&entity.id, entity.merged_into.as_ref()))
        .collect();
    let mut redirects = BTreeMap::new();
    let mut reported_cycles: BTreeSet<EntityId> = BTreeSet::new();
    for entity in &ontology.entities {
        let Some(mut target) = entity.merged_into.as_ref() else {
            continue;
        };
        let mut visited: BTreeSet<&EntityId> = BTreeSet::new();
        visited.insert(&entity.id);
        let mut hit_cycle = false;
        while let Some(maybe_next) = raw.get(target) {
            if !visited.insert(target) {
                hit_cycle = true;
                break;
            }
            match maybe_next {
                Some(next) => target = next,
                None => break,
            }
        }
        if hit_cycle {
            if reported_cycles.insert(entity.id.clone()) {
                contradictions.push(Contradiction {
                    kind: "merge_cycle".to_owned(),
                    subjects: vec![entity.id.to_string()],
                    message: format!("entity `{}` has a cycle in merged_into", entity.id),
                });
            }
            continue;
        }
        redirects.insert(entity.id.clone(), target.clone());
    }
    redirects
}

fn build_primary_kinds(
    ontology: &Ontology,
    redirects: &BTreeMap<EntityId, EntityId>,
) -> BTreeMap<EntityId, KindId> {
    let mut primary = BTreeMap::new();
    for only_active in [true, false] {
        for entity in &ontology.entities {
            if entity.is_merged() == only_active {
                continue;
            }
            if let Some(kind) = entity.kinds.first() {
                let canonical = resolve_id(redirects, &entity.id);
                primary.entry(canonical).or_insert_with(|| kind.clone());
            }
        }
    }
    primary
}

fn list_kept_conflicts(store: &Store) -> Result<BTreeSet<String>, ReasonError> {
    let judgments = store.read_judgments()?;
    let mut undone = vec![false; judgments.len()];
    for (index, judgment) in judgments.iter().enumerate() {
        if judgment.action != "undo" {
            continue;
        }
        let Some(action) = judgment.details.get("undoes") else {
            continue;
        };
        let target_at = judgment
            .details
            .get("undoes_at")
            .and_then(|value| value.parse::<u64>().ok());
        let found = judgments[..index]
            .iter()
            .enumerate()
            .rev()
            .find(|(at, old)| {
                !undone[*at]
                    && old.action == *action
                    && old.target == judgment.target
                    && target_at.is_none_or(|wanted| old.at == wanted)
            });
        if let Some((at, _)) = found {
            undone[at] = true;
        }
    }
    Ok(judgments
        .into_iter()
        .enumerate()
        .filter(|(index, judgment)| !undone[*index] && judgment.action == "keep_both")
        .map(|(_, judgment)| judgment.target)
        .collect())
}

type AnswerGroups = BTreeMap<(String, KindId), BTreeMap<EntityId, Vec<(EntityId, String, String)>>>;

fn has_source_with_multiple_objects(entries: &[(EntityId, String, String)]) -> bool {
    let mut by_source: BTreeMap<&str, BTreeSet<&EntityId>> = BTreeMap::new();
    for (object, _, source) in entries {
        by_source.entry(source.as_str()).or_default().insert(object);
    }
    by_source.values().any(|objects| objects.len() > 1)
}

fn resolve_id(redirects: &BTreeMap<EntityId, EntityId>, id: &EntityId) -> EntityId {
    redirects.get(id).cloned().unwrap_or_else(|| id.clone())
}

fn build_kind_ancestors(
    ontology: &Ontology,
    contradictions: &mut Vec<Contradiction>,
) -> BTreeMap<KindId, Vec<KindId>> {
    let parents: BTreeMap<&KindId, &KindId> = ontology
        .kinds
        .iter()
        .filter_map(|kind| kind.parent.as_ref().map(|parent| (&kind.id, parent)))
        .collect();
    let mut ancestors_map = BTreeMap::new();
    for kind in &ontology.kinds {
        let mut ancestors = Vec::new();
        let mut visited: BTreeSet<&KindId> = BTreeSet::new();
        visited.insert(&kind.id);
        let mut cursor = parents.get(&kind.id).copied();
        while let Some(parent) = cursor {
            if !visited.insert(parent) {
                contradictions.push(Contradiction {
                    kind: "kind_cycle".to_owned(),
                    subjects: vec![kind.id.to_string(), parent.to_string()],
                    message: format!(
                        "kind hierarchy cycle involving `{}` and `{parent}`",
                        kind.id
                    ),
                });
                break;
            }
            ancestors.push(parent.clone());
            cursor = parents.get(parent).copied();
        }
        ancestors.sort();
        ancestors.dedup();
        ancestors_map.insert(kind.id.clone(), ancestors);
    }
    ancestors_map
}

fn build_entity_kinds(
    ontology: &Ontology,
    redirects: &BTreeMap<EntityId, EntityId>,
    kind_ancestors: &BTreeMap<KindId, Vec<KindId>>,
) -> (BTreeMap<EntityId, Vec<KindId>>, usize) {
    let mut direct_map: BTreeMap<EntityId, BTreeSet<KindId>> = BTreeMap::new();
    for entity in &ontology.entities {
        let canonical = resolve_id(redirects, &entity.id);
        let entry = direct_map.entry(canonical).or_default();
        for kind in &entity.kinds {
            entry.insert(kind.clone());
        }
    }
    let mut expanded_map = BTreeMap::new();
    let mut inferred_count = 0usize;
    for (entity_id, direct) in direct_map {
        let mut all = direct.clone();
        for kind in &direct {
            if let Some(ancestors) = kind_ancestors.get(kind) {
                for ancestor in ancestors {
                    if all.insert(ancestor.clone()) {
                        inferred_count += 1;
                    }
                }
            }
        }
        expanded_map.insert(entity_id, all.into_iter().collect());
    }
    (expanded_map, inferred_count)
}

struct EntityLookups {
    name_to_entity: BTreeMap<String, EntityId>,
    anchor_to_entity: BTreeMap<String, EntityId>,
    file_entities: BTreeMap<String, Vec<EntityId>>,
}

fn build_lookup_maps(
    ontology: &Ontology,
    redirects: &BTreeMap<EntityId, EntityId>,
) -> EntityLookups {
    let mut name_to_entity: BTreeMap<String, EntityId> = BTreeMap::new();
    let mut anchor_to_entity: BTreeMap<String, EntityId> = BTreeMap::new();
    let mut file_entities: BTreeMap<String, Vec<EntityId>> = BTreeMap::new();

    for only_active in [true, false] {
        for entity in &ontology.entities {
            if entity.is_merged() == only_active {
                continue;
            }
            let canonical = resolve_id(redirects, &entity.id);
            let id_key = fold_name(entity.id.read_text());
            if !id_key.is_empty() {
                name_to_entity
                    .entry(id_key)
                    .or_insert_with(|| canonical.clone());
            }
            for name in entity.list_names() {
                let key = fold_name(name);
                if !key.is_empty() {
                    name_to_entity
                        .entry(key)
                        .or_insert_with(|| canonical.clone());
                }
            }
            for anchor in &entity.anchors {
                let normalized = normalize_anchor(anchor);
                if normalized.is_empty() {
                    continue;
                }
                anchor_to_entity
                    .entry(normalized.clone())
                    .or_insert_with(|| canonical.clone());
                let file = split_anchor_file(&normalized);
                if !file.is_empty() {
                    let list = file_entities.entry(file).or_default();
                    if !list.contains(&canonical) {
                        list.push(canonical.clone());
                    }
                }
            }
        }
    }
    EntityLookups {
        name_to_entity,
        anchor_to_entity,
        file_entities,
    }
}

fn find_unique_inverse(schemas: &[&RelationSchema]) -> Option<String> {
    let mut inverses: BTreeSet<&str> = BTreeSet::new();
    for schema in schemas {
        if let Some(inverse) = &schema.inverse
            && !inverse.trim().is_empty()
        {
            inverses.insert(inverse.trim());
        }
    }
    if inverses.len() == 1 {
        inverses.into_iter().next().map(str::to_owned)
    } else {
        None
    }
}

fn push_edge(
    relations: &mut BTreeMap<EntityId, Vec<(String, EntityId)>>,
    subject: &EntityId,
    predicate: &str,
    object: &EntityId,
) {
    let pair = (normalize_predicate(predicate), object.clone());
    let list = relations.entry(subject.clone()).or_default();
    if !list.contains(&pair) {
        list.push(pair);
    }
}

fn convert_intent_items(intents: &IntentLayer) -> Vec<IndexedIntentItem> {
    intents
        .items
        .iter()
        .map(|item| IndexedIntentItem {
            iri: item.iri.clone(),
            spec: item.spec.clone(),
            block: item.block.clone(),
            kind: item.kind.clone(),
            title: item.title.clone(),
            source: item.source.clone(),
            places: item.places.clone(),
            supersedes: item.supersedes.clone(),
            covers: item.covers.clone(),
            checks: item.checks.clone(),
            fields: item.fields.clone(),
        })
        .collect()
}

pub struct CompileInputs<'a> {
    pub ontology: &'a Ontology,
    pub intents: &'a IntentLayer,
    pub observed_links: &'a [(String, String)],
    pub traces: &'a [TraceLink],
    pub vault_pages: &'a [VaultPage],
    pub kept_conflicts: &'a BTreeSet<String>,
    pub fingerprint: u64,
}

impl GraphReasoner {
    pub fn compile_inputs(&self, inputs: &CompileInputs<'_>) -> Result<CompiledGraph, ReasonError> {
        let ontology = inputs.ontology;
        let intents = inputs.intents;
        let observed_links = inputs.observed_links;
        let traces = inputs.traces;
        let vault_pages = inputs.vault_pages;
        let kept_conflicts = inputs.kept_conflicts;
        let fingerprint = inputs.fingerprint;
        let mut contradictions: Vec<Contradiction> = Vec::new();
        let mut violations: Vec<SchemaViolation> = Vec::new();

        let redirects = build_redirects(ontology, &mut contradictions);
        let primary_kinds = build_primary_kinds(ontology, &redirects);
        let kind_ancestors = build_kind_ancestors(ontology, &mut contradictions);
        let (entity_kinds, inferred_kinds) =
            build_entity_kinds(ontology, &redirects, &kind_ancestors);
        let EntityLookups {
            name_to_entity,
            anchor_to_entity,
            file_entities,
        } = build_lookup_maps(ontology, &redirects);

        let superseded: BTreeSet<FactId> = ontology.list_superseded().into_iter().collect();
        let mut explicit_triples: BTreeSet<(EntityId, String, EntityId)> = BTreeSet::new();
        let mut entity_relations: BTreeMap<EntityId, Vec<(String, EntityId)>> = BTreeMap::new();
        let mut entity_facts: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();

        for (index, fact) in ontology.facts.iter().enumerate() {
            if superseded.contains(&fact.id) {
                continue;
            }
            if let Some(triple) = &fact.triple {
                let subject = resolve_id(&redirects, &triple.subject);
                let object = resolve_id(&redirects, &triple.object);
                let pred_key = normalize_predicate(&triple.predicate);
                explicit_triples.insert((subject.clone(), pred_key, object.clone()));
                push_edge(&mut entity_relations, &subject, &triple.predicate, &object);
                let subject_facts = entity_facts.entry(subject.clone()).or_default();
                if !subject_facts.contains(&index) {
                    subject_facts.push(index);
                }
                if object != subject {
                    let object_facts = entity_facts.entry(object).or_default();
                    if !object_facts.contains(&index) {
                        object_facts.push(index);
                    }
                }
            }
        }

        let mut inferred_triples: Vec<InferredTriple> = Vec::new();
        let mut inferred_keys: BTreeSet<(EntityId, String, EntityId)> = BTreeSet::new();
        let mut answer_groups: AnswerGroups = BTreeMap::new();

        for fact in &ontology.facts {
            if superseded.contains(&fact.id) {
                continue;
            }
            let Some(triple) = &fact.triple else {
                continue;
            };
            let subject = resolve_id(&redirects, &triple.subject);
            let object = resolve_id(&redirects, &triple.object);
            let pred_key = normalize_predicate(&triple.predicate);
            let sub_kinds = entity_kinds.get(&subject).cloned().unwrap_or_default();
            let obj_kinds = entity_kinds.get(&object).cloned().unwrap_or_default();

            if let Some(primary_obj_kind) = primary_kinds.get(&object) {
                answer_groups
                    .entry((
                        triple.predicate.trim().to_lowercase(),
                        primary_obj_kind.clone(),
                    ))
                    .or_default()
                    .entry(subject.clone())
                    .or_default()
                    .push((
                        object.clone(),
                        fact.statement.clone(),
                        fact.evidence.source.label(),
                    ));
            }

            let matching_schemas: Vec<&RelationSchema> = ontology
                .relation_schemas
                .iter()
                .filter(|schema| normalize_predicate(&schema.predicate) == pred_key)
                .collect();
            if matching_schemas.is_empty() {
                continue;
            }

            if let Some(forbidden) = matching_schemas.iter().find(|schema| {
                schema.forbidden
                    && sub_kinds.contains(&schema.from)
                    && obj_kinds.contains(&schema.to)
            }) {
                let message = format!(
                    "fact `{}` uses forbidden relation `{}` from `{}` to `{}`",
                    fact.statement, forbidden.predicate, forbidden.from, forbidden.to
                );
                violations.push(SchemaViolation {
                    fact_id: fact.id.clone(),
                    kind: SchemaViolationKind::ForbiddenRelation,
                    message: message.clone(),
                });
                contradictions.push(Contradiction {
                    kind: "forbidden_relation".to_owned(),
                    subjects: vec![subject.to_string(), object.to_string()],
                    message,
                });
                continue;
            }

            let allowed: Vec<&RelationSchema> = matching_schemas
                .into_iter()
                .filter(|schema| !schema.forbidden)
                .collect();
            if allowed.is_empty() {
                continue;
            }

            if sub_kinds.is_empty() || obj_kinds.is_empty() {
                if let Some(inverse_pred) = find_unique_inverse(&allowed) {
                    let inv_key = normalize_predicate(&inverse_pred);
                    let tuple = (object.clone(), inv_key, subject.clone());
                    if !explicit_triples.contains(&tuple) && inferred_keys.insert(tuple) {
                        push_edge(&mut entity_relations, &object, &inverse_pred, &subject);
                        inferred_triples.push(InferredTriple {
                            subject: object,
                            predicate: inverse_pred,
                            object: subject,
                            derived_from: fact.id.clone(),
                            via_inverse: true,
                        });
                    }
                }
                continue;
            }

            let matched: Vec<&RelationSchema> = allowed
                .iter()
                .copied()
                .filter(|schema| sub_kinds.contains(&schema.from) && obj_kinds.contains(&schema.to))
                .collect();

            if !matched.is_empty() {
                for schema in matched {
                    let Some(inverse_pred) = schema
                        .inverse
                        .as_deref()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                    else {
                        continue;
                    };
                    let inv_key = normalize_predicate(inverse_pred);
                    let tuple = (object.clone(), inv_key, subject.clone());
                    if !explicit_triples.contains(&tuple) && inferred_keys.insert(tuple) {
                        push_edge(&mut entity_relations, &object, inverse_pred, &subject);
                        inferred_triples.push(InferredTriple {
                            subject: object.clone(),
                            predicate: inverse_pred.to_owned(),
                            object: subject.clone(),
                            derived_from: fact.id.clone(),
                            via_inverse: true,
                        });
                    }
                }
                continue;
            }

            if let Some(reversed) = allowed
                .iter()
                .find(|schema| obj_kinds.contains(&schema.from) && sub_kinds.contains(&schema.to))
            {
                violations.push(SchemaViolation {
                    fact_id: fact.id.clone(),
                    kind: SchemaViolationKind::ReversedRelation,
                    message: format!(
                        "fact `{}` reverses `{}` (frame expects `{}` -> `{}`)",
                        fact.statement, reversed.predicate, reversed.from, reversed.to
                    ),
                });
                continue;
            }

            let domain_fits = allowed
                .iter()
                .any(|schema| sub_kinds.contains(&schema.from));
            if !domain_fits {
                violations.push(SchemaViolation {
                    fact_id: fact.id.clone(),
                    kind: SchemaViolationKind::DomainMismatch,
                    message: format!(
                        "fact `{}` subject `{subject}` does not match allowed domain for `{}`",
                        fact.statement, triple.predicate
                    ),
                });
            } else {
                violations.push(SchemaViolation {
                    fact_id: fact.id.clone(),
                    kind: SchemaViolationKind::RangeMismatch,
                    message: format!(
                        "fact `{}` object `{object}` does not match allowed range for `{}`",
                        fact.statement, triple.predicate
                    ),
                });
            }
        }

        for ((predicate, kind), by_subject) in answer_groups {
            if by_subject
                .values()
                .any(|entries| has_source_with_multiple_objects(entries))
            {
                continue;
            }
            for (subject, entries) in by_subject {
                let distinct_objects: BTreeSet<&EntityId> =
                    entries.iter().map(|(object, _, _)| object).collect();
                let distinct_sources: BTreeSet<&str> = entries
                    .iter()
                    .map(|(_, _, source)| source.as_str())
                    .collect();
                if distinct_objects.len() > 1 && distinct_sources.len() > 1 {
                    let mut parts: Vec<String> = entries
                        .iter()
                        .map(|(_, statement, source)| format!("\"{statement}\" ({source})"))
                        .collect();
                    parts.sort();
                    parts.dedup();
                    contradictions.push(Contradiction {
                        kind: "conflicting_facts".to_owned(),
                        subjects: vec![format!("{subject} | {predicate} | {kind}")],
                        message: parts.join(" and "),
                    });
                }
            }
        }

        let mut entity_pages: BTreeMap<EntityId, Vec<usize>> = BTreeMap::new();
        for (index, page) in vault_pages.iter().enumerate() {
            for mention in page.list_linked() {
                let canonical = resolve_id(&redirects, mention);
                let list = entity_pages.entry(canonical).or_default();
                if !list.contains(&index) {
                    list.push(index);
                }
            }
        }

        let indexed_intents = convert_intent_items(intents);
        let mut file_intents: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (index, item) in indexed_intents.iter().enumerate() {
            for place in &item.places {
                let file = split_anchor_file(place);
                if !file.is_empty() {
                    let list = file_intents.entry(file).or_default();
                    if !list.contains(&index) {
                        list.push(index);
                    }
                }
            }
        }

        if !kept_conflicts.is_empty() {
            contradictions.retain(|item| {
                !(item.kind == "conflicting_facts"
                    && item
                        .subjects
                        .first()
                        .is_some_and(|key| kept_conflicts.contains(key)))
            });
        }

        let report = InferenceReport {
            inferred_kinds,
            inferred_triples: inferred_triples.len(),
            violations: violations.clone(),
            contradictions: contradictions.clone(),
        };

        let file_intent_shown = bundles::build_file_intent_shown(intents, observed_links, traces);
        let file_acceptance = bundles::build_file_acceptance(intents);
        let (route, blob) = bundles::build_route_and_bundles(&bundles::BundleInputs {
            ontology,
            redirects: &redirects,
            superseded: &superseded,
            inferred_triples: &inferred_triples,
            violations: &violations,
            contradictions: &contradictions,
            vault_pages,
            file_intent_shown: &file_intent_shown,
            file_acceptance: &file_acceptance,
        });

        for edges in entity_relations.values_mut() {
            edges.sort();
            edges.dedup();
        }
        let gate = GateSection {
            actions: ontology
                .actions
                .iter()
                .map(|action| Published::get(action).clone())
                .collect(),
            rules: ontology
                .rules
                .values()
                .map(|stored| stored.rule.clone())
                .collect(),
            name_to_entity,
            anchor_to_entity,
            redirects,
            entity_kinds,
            kind_ancestors,
            entity_relations,
        };

        let memory = MemorySection {
            kinds: ontology.kinds.clone(),
            relations: ontology.relation_schemas.clone(),
            entities: ontology.entities.clone(),
            facts: ontology.facts.clone(),
            inferred_triples,
            violations,
            contradictions,
            intents: indexed_intents,
            traces: traces.to_vec(),
            vault_pages: vault_pages.to_vec(),
            entity_facts,
            entity_pages,
            file_entities,
            file_intents,
            file_intent_shown,
            file_acceptance,
        };

        Ok(CompiledGraph {
            fingerprint,
            gate,
            route,
            bundles: blob,
            memory,
            report,
        })
    }
}

impl Reasoner for GraphReasoner {
    fn compile(
        &self,
        ontology: &Ontology,
        intents: &IntentLayer,
        traces: &[TraceLink],
        vault_pages: &[VaultPage],
        fingerprint: u64,
    ) -> Result<CompiledGraph, ReasonError> {
        let empty_kept = BTreeSet::new();
        self.compile_inputs(&CompileInputs {
            ontology,
            intents,
            observed_links: &[],
            traces,
            vault_pages,
            kept_conflicts: &empty_kept,
            fingerprint,
        })
    }
}

pub fn compile_in_memory(store: &Store) -> Result<CompiledGraph, ReasonError> {
    let fingerprint = store.compute_graph_fingerprint()?;
    let ontology = store.load()?;
    let intents = store.read_intent_layer()?;
    let observed_links = store
        .read_cache("intent-links")
        .ok()
        .flatten()
        .map(|text| parse_observed_links(&text))
        .unwrap_or_default();
    let traces = store.read_all_traces()?;
    let vault_pages = store.read_vault_pages().unwrap_or_default();
    let kept = list_kept_conflicts(store)?;
    GraphReasoner.compile_inputs(&CompileInputs {
        ontology: &ontology,
        intents: &intents,
        observed_links: &observed_links,
        traces: &traces,
        vault_pages: &vault_pages,
        kept_conflicts: &kept,
        fingerprint,
    })
}

pub fn compile_store(store: &Store) -> Result<CompiledGraph, ReasonError> {
    store.run_locked(|| {
        let compiled = compile_in_memory(store)?;
        store.open_graph_index().write_compiled(&compiled)?;
        Ok(compiled)
    })
}

pub fn ensure_compiled_index(store: &Store) -> Result<bool, ReasonError> {
    let fingerprint = store.compute_graph_fingerprint()?;
    if store.open_graph_index().is_current(fingerprint)? {
        return Ok(false);
    }
    store.run_locked(|| {
        let current = store.compute_graph_fingerprint()?;
        if store.open_graph_index().is_current(current)? {
            return Ok(false);
        }
        let compiled = compile_in_memory(store)?;
        store.open_graph_index().write_compiled(&compiled)?;
        Ok(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vg_model::{CodeVerified, Entity, Evidence, Fact, Kind, RelationSchema, Source, Triple};
    use vg_store::Sharing;

    fn make_evidence(path: &str, quote: &str) -> Evidence {
        Evidence {
            source: Source::Document {
                path: path.to_owned(),
            },
            quote: quote.to_owned(),
        }
    }

    #[test]
    fn expands_kind_hierarchy_inverses_violations_and_redirects() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();

        let datastore = KindId::make("datastore").unwrap();
        let database = KindId::make("database").unwrap();
        let prod_db = KindId::make("production-database").unwrap();
        let service = KindId::make("service").unwrap();

        for kind in [
            Kind {
                id: datastore.clone(),
                label: "datastore".into(),
                description: "Persistent storage".into(),
                parent: None,
            },
            Kind {
                id: database.clone(),
                label: "database".into(),
                description: "Relational database".into(),
                parent: Some(datastore.clone()),
            },
            Kind {
                id: prod_db.clone(),
                label: "production-database".into(),
                description: "Live database".into(),
                parent: Some(database.clone()),
            },
            Kind {
                id: service.clone(),
                label: "service".into(),
                description: "Backend service".into(),
                parent: None,
            },
        ] {
            store.publish_kind(&Published::wrap_original(kind)).unwrap();
        }

        let mut uses = RelationSchema::make("uses", &service, &database).unwrap();
        uses.inverse = Some("used_by".into());
        store
            .publish_relation_schema(&Published::wrap_original(uses))
            .unwrap();

        let mut forbidden = RelationSchema::make("calls", &database, &service).unwrap();
        forbidden.forbidden = true;
        store
            .publish_relation_schema(&Published::wrap_original(forbidden))
            .unwrap();

        let billing_api = EntityId::make("billing-api").unwrap();
        let billing_db = EntityId::make("billing-db").unwrap();
        let old_db = EntityId::make("legacy-billing-db").unwrap();

        for entity in [
            Entity {
                id: billing_api.clone(),
                label: "billing-api".into(),
                aliases: vec!["결제 API".into()],
                kinds: vec![service.clone()],
                anchors: vec!["src/billing.rs#BillingApi".into()],
                evidence: make_evidence("docs/arch.md", "billing-api is a service."),
                merged_into: None,
            },
            Entity {
                id: billing_db.clone(),
                label: "billing-db".into(),
                aliases: vec!["결제 DB".into()],
                kinds: vec![prod_db.clone()],
                anchors: vec!["src/db.rs#BillingDb".into()],
                evidence: make_evidence("docs/arch.md", "billing-db is a production database."),
                merged_into: None,
            },
            Entity {
                id: old_db.clone(),
                label: "legacy-billing-db".into(),
                aliases: Vec::new(),
                kinds: Vec::new(),
                anchors: Vec::new(),
                evidence: make_evidence("docs/arch.md", "legacy-billing-db was renamed."),
                merged_into: Some(billing_db.clone()),
            },
        ] {
            store
                .publish_entity(&Published::wrap_verified(
                    entity,
                    CodeVerified::make_by_filter(),
                ))
                .unwrap();
        }

        let fact_uses = Fact::make_from_triple(
            Triple {
                subject: billing_api.clone(),
                predicate: "uses".into(),
                object: old_db.clone(),
            },
            "billing-api uses legacy-billing-db".into(),
            make_evidence("docs/arch.md", "billing-api uses legacy-billing-db."),
        )
        .unwrap();
        let fact_forbidden = Fact::make_from_triple(
            Triple {
                subject: billing_db.clone(),
                predicate: "calls".into(),
                object: billing_api.clone(),
            },
            "billing-db calls billing-api".into(),
            make_evidence("docs/bad.md", "billing-db calls billing-api."),
        )
        .unwrap();
        let fact_reversed = Fact::make_from_triple(
            Triple {
                subject: billing_db.clone(),
                predicate: "uses".into(),
                object: billing_api.clone(),
            },
            "billing-db uses billing-api".into(),
            make_evidence("docs/bad.md", "billing-db uses billing-api."),
        )
        .unwrap();
        for fact in [fact_uses, fact_forbidden, fact_reversed] {
            store
                .publish_fact(&Published::wrap_verified(
                    fact,
                    CodeVerified::make_by_filter(),
                ))
                .unwrap();
        }

        let compiled = compile_store(&store).unwrap();

        assert!(compiled.gate.has_kind(&billing_db, &prod_db));
        assert!(compiled.gate.has_kind(&billing_db, &database));
        assert!(compiled.gate.has_kind(&billing_db, &datastore));
        assert!(compiled.gate.has_kind(&old_db, &datastore));
        assert_eq!(compiled.report.inferred_kinds, 2);

        assert_eq!(
            compiled.gate.resolve_name("legacy-billing-db"),
            Some(&billing_db)
        );
        assert_eq!(compiled.gate.resolve_name("결제 DB"), Some(&billing_db));
        assert_eq!(
            compiled.gate.resolve_anchor("./src/db.rs#BillingDb"),
            Some(&billing_db)
        );

        assert_eq!(compiled.report.inferred_triples, 1);
        assert!(
            compiled
                .gate
                .has_relation(&billing_db, "used_by", &billing_api)
        );
        assert!(
            compiled
                .gate
                .has_relation(&billing_api, "uses", &billing_db)
        );

        assert!(
            compiled
                .report
                .violations
                .iter()
                .any(|v| v.kind == SchemaViolationKind::ForbiddenRelation)
        );
        assert!(
            compiled
                .report
                .violations
                .iter()
                .any(|v| v.kind == SchemaViolationKind::ReversedRelation)
        );
        assert!(
            compiled
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "forbidden_relation")
        );

        assert!(!ensure_compiled_index(&store).unwrap());
        std::fs::remove_file(store.open_graph_index().locate_path()).unwrap();
        assert!(ensure_compiled_index(&store).unwrap());
        assert_eq!(
            store.open_graph_index().read_gate().unwrap(),
            Some(compiled.gate)
        );
    }

    #[test]
    fn detects_kind_cycles_and_conflicting_facts_from_different_documents() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();

        let a = KindId::make("a").unwrap();
        let b = KindId::make("b").unwrap();
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: a.clone(),
                label: "a".into(),
                description: String::new(),
                parent: Some(b.clone()),
            }))
            .unwrap();
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: b.clone(),
                label: "b".into(),
                description: String::new(),
                parent: Some(a.clone()),
            }))
            .unwrap();

        let db = KindId::make("db").unwrap();
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: db.clone(),
                label: "db".into(),
                description: String::new(),
                parent: None,
            }))
            .unwrap();
        for (name, kinds) in [
            ("app", Vec::new()),
            ("postgres", vec![db.clone()]),
            ("mysql", vec![db.clone()]),
        ] {
            store
                .publish_entity(&Published::wrap_original(Entity {
                    id: EntityId::make(name).unwrap(),
                    label: name.into(),
                    aliases: Vec::new(),
                    kinds,
                    anchors: Vec::new(),
                    evidence: make_evidence("docs/a.md", name),
                    merged_into: None,
                }))
                .unwrap();
        }
        let f1 = Fact::make_from_triple(
            Triple {
                subject: EntityId::make("app").unwrap(),
                predicate: "uses".into(),
                object: EntityId::make("postgres").unwrap(),
            },
            "app uses postgres".into(),
            make_evidence("docs/a.md", "app uses postgres"),
        )
        .unwrap();
        let f2 = Fact::make_from_triple(
            Triple {
                subject: EntityId::make("app").unwrap(),
                predicate: "uses".into(),
                object: EntityId::make("mysql").unwrap(),
            },
            "app uses mysql".into(),
            make_evidence("docs/b.md", "app uses mysql"),
        )
        .unwrap();
        store.publish_fact(&Published::wrap_original(f1)).unwrap();
        store.publish_fact(&Published::wrap_original(f2)).unwrap();

        let compiled = compile_store(&store).unwrap();
        assert!(
            compiled
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "kind_cycle")
        );
        assert!(
            compiled
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "conflicting_facts")
        );
    }

    #[test]
    fn multi_hop_merges_primary_kind_conflicts_and_keep_both_work_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();

        let asset = KindId::make("asset").unwrap();
        let prod_db = KindId::make("production-database").unwrap();
        let cache = KindId::make("cache").unwrap();
        for (id, parent) in [
            (&asset, None),
            (&prod_db, Some(asset.clone())),
            (&cache, Some(asset.clone())),
        ] {
            store
                .publish_kind(&Published::wrap_original(Kind {
                    id: id.clone(),
                    label: id.to_string(),
                    description: String::new(),
                    parent,
                }))
                .unwrap();
        }

        let legacy_one = EntityId::make("legacy-one").unwrap();
        let legacy_two = EntityId::make("legacy-two").unwrap();
        let canonical_db = EntityId::make("billing-db").unwrap();
        let redis_cache = EntityId::make("redis-cache").unwrap();
        let api = EntityId::make("billing-api").unwrap();

        for entity in [
            Entity {
                id: api.clone(),
                label: "billing-api".into(),
                aliases: Vec::new(),
                kinds: Vec::new(),
                anchors: Vec::new(),
                evidence: make_evidence("docs/a.md", "billing-api"),
                merged_into: None,
            },
            Entity {
                id: canonical_db.clone(),
                label: "billing-db".into(),
                aliases: Vec::new(),
                kinds: vec![prod_db.clone()],
                anchors: vec!["src/db.rs#BillingDb".into()],
                evidence: make_evidence("docs/a.md", "billing-db"),
                merged_into: None,
            },
            Entity {
                id: legacy_two.clone(),
                label: "legacy-two".into(),
                aliases: Vec::new(),
                kinds: Vec::new(),
                anchors: Vec::new(),
                evidence: make_evidence("docs/a.md", "legacy-two"),
                merged_into: Some(canonical_db.clone()),
            },
            Entity {
                id: legacy_one.clone(),
                label: "legacy-one".into(),
                aliases: vec!["oldest-db".into()],
                kinds: Vec::new(),
                anchors: vec!["src/old.rs#OldDb".into()],
                evidence: make_evidence("docs/a.md", "legacy-one"),
                merged_into: Some(legacy_two.clone()),
            },
            Entity {
                id: redis_cache.clone(),
                label: "redis-cache".into(),
                aliases: Vec::new(),
                kinds: vec![cache.clone()],
                anchors: Vec::new(),
                evidence: make_evidence("docs/b.md", "redis-cache"),
                merged_into: None,
            },
        ] {
            store
                .publish_entity(&Published::wrap_original(entity))
                .unwrap();
        }

        let fact_db = Fact::make_from_triple(
            Triple {
                subject: api.clone(),
                predicate: "uses".into(),
                object: legacy_one.clone(),
            },
            "billing-api uses legacy-one".into(),
            make_evidence("docs/a.md", "billing-api uses legacy-one"),
        )
        .unwrap();
        let fact_cache = Fact::make_from_triple(
            Triple {
                subject: api.clone(),
                predicate: "uses".into(),
                object: redis_cache.clone(),
            },
            "billing-api uses redis-cache".into(),
            make_evidence("docs/b.md", "billing-api uses redis-cache"),
        )
        .unwrap();
        let self_loop = Fact::make_from_triple(
            Triple {
                subject: canonical_db.clone(),
                predicate: "replicates".into(),
                object: legacy_one.clone(),
            },
            "billing-db replicates legacy-one".into(),
            make_evidence("docs/a.md", "billing-db replicates legacy-one"),
        )
        .unwrap();
        for fact in [fact_db, fact_cache, self_loop] {
            store.publish_fact(&Published::wrap_original(fact)).unwrap();
        }

        let compiled = compile_store(&store).unwrap();
        assert_eq!(compiled.gate.resolve_entity_id(&legacy_one), canonical_db);
        assert_eq!(compiled.gate.resolve_name("oldest-db"), Some(&canonical_db));
        assert_eq!(
            compiled.gate.resolve_anchor("src/old.rs#OldDb"),
            Some(&canonical_db)
        );
        assert!(compiled.gate.has_kind(&legacy_one, &asset));
        assert!(
            compiled.gate.has_relation(&api, "uses", &canonical_db),
            "fact via 2-hop tombstone should resolve to canonical entity"
        );
        assert!(
            !compiled
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "conflicting_facts"),
            "different direct kinds sharing an ancestor must not conflict: {:?}",
            compiled.report.contradictions
        );
        let db_facts = compiled.memory.entity_facts.get(&canonical_db).unwrap();
        let unique_db_facts: BTreeSet<usize> = db_facts.iter().copied().collect();
        assert_eq!(db_facts.len(), unique_db_facts.len());

        let other_db = EntityId::make("analytics-db").unwrap();
        store
            .publish_entity(&Published::wrap_original(Entity {
                id: other_db.clone(),
                label: "analytics-db".into(),
                aliases: Vec::new(),
                kinds: vec![prod_db.clone()],
                anchors: Vec::new(),
                evidence: make_evidence("docs/c.md", "analytics-db"),
                merged_into: None,
            }))
            .unwrap();
        let fact_conflict = Fact::make_from_triple(
            Triple {
                subject: api.clone(),
                predicate: "uses".into(),
                object: other_db,
            },
            "billing-api uses analytics-db".into(),
            make_evidence("docs/c.md", "billing-api uses analytics-db"),
        )
        .unwrap();
        store
            .publish_fact(&Published::wrap_original(fact_conflict))
            .unwrap();

        let with_conflict = compile_store(&store).unwrap();
        assert!(
            with_conflict
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "conflicting_facts")
        );

        store
            .record_judgment(&vg_model::Judgment {
                at: 100,
                by: vg_model::Approver::Terminal,
                action: "keep_both".into(),
                target: format!("{api} | uses | {prod_db}"),
                details: BTreeMap::new(),
            })
            .unwrap();
        let after_keep_both = compile_store(&store).unwrap();
        assert!(
            !after_keep_both
                .report
                .contradictions
                .iter()
                .any(|c| c.kind == "conflicting_facts")
        );
    }

    #[test]
    fn builds_file_acceptance_and_route_spans_for_live_check_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path());
        store.init(Sharing::Team).unwrap();

        let mut layer = IntentLayer::default();
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-i1".into(),
            spec: "2026-12-10-refund".into(),
            block: "I1".into(),
            kind: "I".into(),
            title: "Old invariant".into(),
            ..vg_store::IntentEntry::default()
        });
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-i3".into(),
            spec: "2026-12-10-refund".into(),
            block: "I3".into(),
            kind: "I".into(),
            title: "Refund never exceeds payment".into(),
            supersedes: vec!["urn:vg:intent:2026-12-10-refund-i1".into()],
            ..vg_store::IntentEntry::default()
        });
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-a4".into(),
            spec: "2026-12-10-refund".into(),
            block: "A4".into(),
            kind: "A".into(),
            title: "Verify refund caps".into(),
            covers: vec![
                "urn:vg:intent:2026-12-10-refund-i1".into(),
                "urn:vg:intent:2026-12-10-refund-i3".into(),
            ],
            checks: vec![
                "./tests/refund_test.rs#i3_refund_caps".into(),
                "cargo test --test refund".into(),
                "../outside/test.rs".into(),
            ],
            ..vg_store::IntentEntry::default()
        });
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-a5".into(),
            spec: "2026-12-10-refund".into(),
            block: "A5".into(),
            kind: "A".into(),
            title: "Manual check".into(),
            covers: vec!["urn:vg:intent:2026-12-10-refund-i3".into()],
            checks: vec!["수동: inspect UI".into(), "tests/manual.rs".into()],
            ..vg_store::IntentEntry::default()
        });
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-a1".into(),
            spec: "2026-12-10-refund".into(),
            block: "A1".into(),
            kind: "A".into(),
            title: "Superseded check".into(),
            covers: vec!["urn:vg:intent:2026-12-10-refund-i3".into()],
            checks: vec!["tests/old.rs".into()],
            ..vg_store::IntentEntry::default()
        });
        layer.items.push(vg_store::IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-a2".into(),
            spec: "2026-12-10-refund".into(),
            block: "A2".into(),
            kind: "A".into(),
            title: "Replacement check".into(),
            supersedes: vec!["urn:vg:intent:2026-12-10-refund-a1".into()],
            checks: vec!["tests/new_check.rs".into()],
            ..vg_store::IntentEntry::default()
        });

        let compiled = GraphReasoner
            .compile(&Ontology::default(), &layer, &[], &[], 77)
            .unwrap();
        assert_eq!(compiled.memory.file_acceptance.len(), 2);
        assert!(
            compiled
                .memory
                .file_acceptance
                .contains_key("tests/refund_test.rs")
        );
        assert!(
            compiled
                .memory
                .file_acceptance
                .contains_key("tests/new_check.rs")
        );
        assert!(!compiled.memory.file_acceptance.contains_key("tests/old.rs"));
        assert!(
            !compiled
                .memory
                .file_acceptance
                .contains_key("tests/manual.rs")
        );

        let criteria = &compiled.memory.file_acceptance["tests/refund_test.rs"];
        assert_eq!(criteria.len(), 1);
        assert_eq!(criteria[0].block, "A4");
        assert_eq!(criteria[0].prefix, "a4_");
        assert_eq!(criteria[0].invariants.len(), 1);
        assert_eq!(criteria[0].invariants[0].block, "I3");
        assert_eq!(criteria[0].invariants[0].prefix, "i3_");

        let route_paths: Vec<&str> = compiled
            .route
            .file_intents
            .iter()
            .map(|span| span.path.as_str())
            .collect();
        assert_eq!(route_paths, ["tests/new_check.rs", "tests/refund_test.rs"]);
    }
}
