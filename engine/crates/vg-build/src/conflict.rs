use std::collections::{BTreeMap, BTreeSet};

use vg_model::{Approver, EntityId, Fact, KindId};
use vg_store::{Ontology, Store};

use crate::error::BuildError;
use crate::frame::list_judgments_in_force;
use crate::review::write_judgment;

pub const KEEP_BOTH: &str = "keep_both";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub subject: EntityId,
    pub predicate: String,
    pub kind: KindId,
    pub facts: Vec<Fact>,
}

impl Conflict {
    #[must_use]
    pub fn format_key(&self) -> String {
        format!("{} | {} | {}", self.subject, self.predicate, self.kind)
    }

    #[must_use]
    pub fn is_about(&self, fact: &Fact) -> bool {
        self.facts.iter().any(|own| own.id == fact.id)
    }
}

fn resolve_with<'a>(redirects: &'a BTreeMap<EntityId, EntityId>, id: &'a EntityId) -> &'a EntityId {
    redirects.get(id).unwrap_or(id)
}

fn count_objects(redirects: &BTreeMap<EntityId, EntityId>, facts: &[&Fact]) -> usize {
    facts
        .iter()
        .filter_map(|fact| fact.triple.as_ref())
        .map(|triple| resolve_with(redirects, &triple.object))
        .collect::<BTreeSet<_>>()
        .len()
}

fn has_a_source_with_two_objects(
    redirects: &BTreeMap<EntityId, EntityId>,
    facts: &[&Fact],
) -> bool {
    let mut by_source: BTreeMap<String, Vec<&Fact>> = BTreeMap::new();
    for fact in facts {
        by_source
            .entry(fact.evidence.source.label())
            .or_default()
            .push(fact);
    }
    by_source
        .values()
        .any(|own| count_objects(redirects, own) > 1)
}

#[must_use]
pub fn find_conflicts(ontology: &Ontology, kept: &BTreeSet<String>) -> Vec<Conflict> {
    let redirects = ontology.build_redirect_map();
    let mut primary_kinds: BTreeMap<&EntityId, &KindId> = BTreeMap::new();
    for only_active in [true, false] {
        for entity in &ontology.entities {
            if entity.is_merged() == only_active {
                continue;
            }
            if let Some(kind) = entity.kinds.first() {
                let canonical = resolve_with(&redirects, &entity.id);
                primary_kinds.entry(canonical).or_insert(kind);
            }
        }
    }
    let replaced: BTreeSet<vg_model::FactId> = ontology.list_superseded().into_iter().collect();
    let mut groups: BTreeMap<(String, KindId), BTreeMap<EntityId, Vec<&Fact>>> = BTreeMap::new();
    for fact in &ontology.facts {
        if replaced.contains(&fact.id) {
            continue;
        }
        let Some(triple) = &fact.triple else {
            continue;
        };
        let subject = resolve_with(&redirects, &triple.subject).clone();
        let object = resolve_with(&redirects, &triple.object);
        let Some(kind) = primary_kinds.get(object) else {
            continue;
        };
        groups
            .entry((triple.predicate.trim().to_lowercase(), (*kind).clone()))
            .or_default()
            .entry(subject)
            .or_default()
            .push(fact);
    }
    let mut out = Vec::new();
    for ((predicate, kind), by_subject) in groups {
        if by_subject
            .values()
            .any(|facts| has_a_source_with_two_objects(&redirects, facts))
        {
            continue;
        }
        for (subject, facts) in by_subject {
            if count_objects(&redirects, &facts) < 2 {
                continue;
            }
            let conflict = Conflict {
                subject,
                predicate: predicate.clone(),
                kind: kind.clone(),
                facts: facts.into_iter().cloned().collect(),
            };
            if !kept.contains(&conflict.format_key()) {
                out.push(conflict);
            }
        }
    }
    out
}

pub fn list_conflicts(store: &Store) -> Result<Vec<Conflict>, BuildError> {
    let ontology = store.load()?;
    list_conflicts_in(store, &ontology)
}

pub fn list_conflicts_in(store: &Store, ontology: &Ontology) -> Result<Vec<Conflict>, BuildError> {
    let kept: BTreeSet<String> = list_judgments_in_force(store)?
        .into_iter()
        .filter(|judgment| judgment.action == KEEP_BOTH)
        .map(|judgment| judgment.target)
        .collect();
    Ok(find_conflicts(ontology, &kept))
}

fn is_named(fact: &Fact, named: &str) -> bool {
    let wanted = named.trim().trim_end_matches('.').to_lowercase();
    fact.id.read_text().to_lowercase() == wanted
        || fact.statement.trim_end_matches('.').to_lowercase() == wanted
}

pub fn keep_both(
    store: &Store,
    first: &str,
    second: &str,
    by: Approver,
) -> Result<Conflict, BuildError> {
    let found = list_conflicts(store)?.into_iter().find(|conflict| {
        let one = conflict.facts.iter().position(|fact| is_named(fact, first));
        let other = conflict
            .facts
            .iter()
            .position(|fact| is_named(fact, second));
        matches!((one, other), (Some(one), Some(other)) if one != other)
    });
    let Some(conflict) = found else {
        return Err(BuildError::Invalid(format!(
            "vg does not show \"{}\" and \"{}\" as two answers. Run `vg facts conflicts` to see the facts that differ",
            first.trim(),
            second.trim()
        )));
    };
    write_judgment(store, by, KEEP_BOTH, &conflict.format_key(), &[])?;
    Ok(conflict)
}
