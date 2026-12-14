use std::collections::{BTreeMap, BTreeSet};

use vg_model::{
    Approver, CodeVerified, EXAMPLES_SHOWN, Entity, EntityId, Fact, HeldFact, Judgment, Kind,
    KindId, Proposal, ProposalId, ProposalItem, Published, RelationSchema, Source, Triple,
    normalize_predicate,
};
use vg_store::{FrameVerdict, Ontology, Store, read_clock};

use crate::BuildError;
use crate::review::{log, write_judgment};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rejections {
    pub entities: BTreeSet<String>,
    pub facts: BTreeSet<String>,
    pub kinds: BTreeSet<String>,
    pub relations: BTreeSet<String>,
}

pub fn list_judgments_in_force(store: &Store) -> Result<Vec<Judgment>, BuildError> {
    let judgments = store.read_judgments()?;
    let mut undone: Vec<bool> = vec![false; judgments.len()];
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
        .filter(|(index, judgment)| !undone[*index] && judgment.action != "undo")
        .map(|(_, judgment)| judgment)
        .collect())
}

pub fn replay_rejections(store: &Store) -> Result<Rejections, BuildError> {
    let mut rejected = Rejections::default();
    for judgment in list_judgments_in_force(store)? {
        match judgment.action.as_str() {
            "reject_entity" | "reject_term" => {
                rejected.entities.insert(judgment.target);
            }
            "reject_fact" => {
                rejected.facts.insert(judgment.target);
            }
            "kind_rejected" | "remove_kind" => {
                rejected.kinds.insert(judgment.target);
            }
            "definition_rejected" | "relation_rejected" | "remove_relation" => {
                rejected.relations.insert(judgment.target);
            }
            _ => {}
        }
    }
    Ok(rejected)
}

#[must_use]
pub fn list_untyped_entities(ontology: &Ontology) -> Vec<&Entity> {
    ontology
        .list_active_entities()
        .filter(|entity| entity.kinds.is_empty())
        .collect()
}

pub fn propose_stated_kind(
    store: &Store,
    name: &str,
    description: &str,
    parent: Option<&str>,
    entities: &[String],
    by: Approver,
) -> Result<Proposal, BuildError> {
    let ontology = store.load()?;
    let id = KindId::make(name)?;
    if ontology.kinds.iter().any(|kind| kind.id == id) {
        return Err(BuildError::Invalid(format!(
            "the kind `{id}` exists already. Give the entity that kind instead"
        )));
    }
    let parent_id = match parent.map(str::trim).filter(|text| !text.is_empty()) {
        Some(parent_name) => {
            let pid = KindId::make(parent_name)?;
            if !ontology.kinds.iter().any(|kind| kind.id == pid) {
                return Err(BuildError::Invalid(format!(
                    "parent kind `{parent_name}` does not exist"
                )));
            }
            Some(pid)
        }
        None => None,
    };
    let mut members: Vec<EntityId> = Vec::new();
    let mut examples: Vec<String> = Vec::new();
    for wanted in entities {
        let entity = ontology
            .find_named_entity(wanted)
            .ok_or_else(|| BuildError::Invalid(format!("there is no entity named `{wanted}`")))?;
        if !members.contains(&entity.id) {
            members.push(entity.id.clone());
            examples.push(entity.label.clone());
        }
    }
    let proposal_id = ProposalId::make(&format!("kind {id}"))?;
    let mut proposal = Proposal {
        id: proposal_id,
        created_at: read_clock(),
        announced: false,
        item: ProposalItem::Kind {
            proposed: Kind {
                id: id.clone(),
                label: name.trim().to_owned(),
                description: description.trim().to_owned(),
                parent: parent_id,
            },
            members,
            examples,
        },
    };
    for waiting in store.list_proposals()? {
        match waiting.item {
            ProposalItem::Kind {
                proposed,
                members: old_members,
                examples: old_examples,
            } if waiting.id == proposal.id => {
                if let ProposalItem::Kind {
                    proposed: stated,
                    members,
                    examples,
                } = &mut proposal.item
                {
                    proposal.created_at = waiting.created_at;
                    if stated.description.is_empty() {
                        stated.description = proposed.description;
                    }
                    if stated.parent.is_none() {
                        stated.parent = proposed.parent;
                    }
                    for (member, example) in old_members.into_iter().zip(old_examples) {
                        if !members.contains(&member) {
                            members.push(member);
                            examples.push(example);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    store.save_proposal(&proposal)?;
    let named: Vec<&str> = entities.iter().map(String::as_str).collect();
    write_judgment(
        store,
        by,
        "propose_kind",
        id.read_text(),
        &[("entities", named.join(", "))],
    )?;
    log(
        store,
        "proposed",
        "kind",
        proposal.id.read_text(),
        "stated by a person",
    )?;
    Ok(proposal)
}

pub fn withdraw_entity_from_proposed_kinds(
    store: &Store,
    entity: &EntityId,
) -> Result<(), BuildError> {
    for mut waiting in store.list_proposals()? {
        let ProposalItem::Kind {
            members, examples, ..
        } = &mut waiting.item
        else {
            continue;
        };
        let Some(position) = members.iter().position(|member| member == entity) else {
            continue;
        };
        members.remove(position);
        if position < examples.len() {
            examples.remove(position);
        }
        if members.is_empty() {
            store.take_proposal(&waiting.id)?;
        } else {
            store.save_proposal(&waiting)?;
        }
    }
    Ok(())
}

#[must_use]
pub fn find_frame_problem(ontology: &Ontology, triple: &Triple) -> Option<(String, bool)> {
    match ontology.check_against_frame(triple) {
        FrameVerdict::Unchecked | FrameVerdict::Fits => None,
        FrameVerdict::Forbidden { schema } => Some((
            format!(
                "`{}` is forbidden from {} to {}",
                schema.predicate, schema.from, schema.to
            ),
            false,
        )),
        FrameVerdict::Reversed { schema } => Some((
            format!(
                "the direction is reversed: `{}` goes from {} to {}, and this fact goes from {} to {}",
                schema.predicate, schema.from, schema.to, schema.to, schema.from
            ),
            true,
        )),
        FrameVerdict::Undefined { from, to } => Some((
            format!("`{}` is not defined from {from} to {to}", triple.predicate),
            false,
        )),
    }
}

fn fold_sentence(text: &str) -> String {
    text.to_lowercase().replace('`', "")
}

fn list_folded_names(ontology: &Ontology, id: &EntityId) -> Vec<String> {
    ontology
        .find_entity(id)
        .map(|entity| entity.list_names().map(fold_sentence).collect())
        .unwrap_or_default()
}

fn is_another_thing_named_with(longer: &str, name: &str) -> bool {
    longer.len() > name.len()
        && longer.contains(name)
        && longer
            .replacen(name, "", 1)
            .chars()
            .any(char::is_alphabetic)
}

fn cover_longer_names(ontology: &Ontology, sentence: &str, names: &[String]) -> String {
    let mut longer: Vec<String> = ontology
        .list_active_entities()
        .flat_map(|entity| entity.list_names().map(fold_sentence))
        .filter(|other| {
            names
                .iter()
                .any(|name| is_another_thing_named_with(other, name))
        })
        .filter(|other| !names.contains(other))
        .collect();
    longer.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut covered = sentence.to_owned();
    for name in longer {
        covered = covered.replace(&name, &"\u{1}".repeat(name.len()));
    }
    covered
}

#[must_use]
pub fn find_evidence_problem(ontology: &Ontology, fact: &Fact) -> Option<String> {
    let triple = fact.triple.as_ref()?;
    if !matches!(fact.evidence.source, Source::Document { .. }) {
        return None;
    }
    let sentence = fold_sentence(&fact.evidence.quote);
    for id in [&triple.subject, &triple.object] {
        let names = list_folded_names(ontology, id);
        if !names.is_empty() && !names.iter().any(|name| sentence.contains(name.as_str())) {
            return Some(format!(
                "the sentence of the document does not name {}",
                ontology.label_of(id)
            ));
        }
    }
    let names = list_folded_names(ontology, &triple.subject);
    let covered = cover_longer_names(ontology, &sentence, &names);
    if !names.is_empty() && !names.iter().any(|name| covered.contains(name.as_str())) {
        return Some(format!(
            "the sentence names {} only inside the name of another entity",
            ontology.label_of(&triple.subject)
        ));
    }
    None
}

#[must_use]
pub fn find_problem(ontology: &Ontology, fact: &Fact) -> Option<(String, bool)> {
    let triple = fact.triple.as_ref()?;
    find_frame_problem(ontology, triple)
        .or_else(|| find_evidence_problem(ontology, fact).map(|reason| (reason, false)))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settled {
    pub published: Vec<String>,
    pub held: Vec<(String, String)>,
}

pub fn settle_facts(store: &Store) -> Result<Settled, BuildError> {
    let ontology = store.load()?;
    let mut settled = Settled::default();
    for fact in &ontology.facts {
        let Some(triple) = &fact.triple else {
            continue;
        };
        if fact.confirmed {
            continue;
        }
        if let Some((reason, reversed)) = find_frame_problem(&ontology, triple) {
            store.hold_fact(&HeldFact {
                fact: fact.clone(),
                reason: reason.clone(),
                reversed,
                held_at: read_clock(),
            })?;
            store.remove_fact(&fact.id)?;
            log(store, "held", "fact", fact.id.read_text(), &reason)?;
            settled.held.push((fact.statement.clone(), reason));
        }
    }
    for held in store.list_held_facts()? {
        if held.fact.triple.is_none() {
            continue;
        }
        match find_problem(&ontology, &held.fact) {
            None => {
                store.publish_fact(&Published::wrap_verified(
                    held.fact.clone(),
                    CodeVerified::make_by_filter(),
                ))?;
                store.release_held(&held.fact.id)?;
                log(
                    store,
                    "published",
                    "fact",
                    held.fact.id.read_text(),
                    "fits the frame now",
                )?;
                settled.published.push(held.fact.statement);
            }
            Some((reason, reversed)) if reason != held.reason => {
                store.hold_fact(&HeldFact {
                    reason,
                    reversed,
                    ..held
                })?;
            }
            Some(_) => {}
        }
    }
    Ok(settled)
}

pub fn propose_definitions(store: &Store, min_count: usize) -> Result<Vec<Proposal>, BuildError> {
    let ontology = store.load()?;
    let rejected = replay_rejections(store)?;
    let pending = store.list_proposals()?;
    let defined: BTreeSet<String> = ontology
        .relation_schemas
        .iter()
        .map(|schema| normalize_predicate(&schema.predicate))
        .collect();
    let mut seen: BTreeMap<(String, KindId, KindId), (String, Vec<String>)> = BTreeMap::new();
    let mut count = |fact: &Fact| {
        let Some(triple) = &fact.triple else {
            return;
        };
        let (Some(from), Some(to)) = (
            ontology.find_kind_of(&triple.subject),
            ontology.find_kind_of(&triple.object),
        ) else {
            return;
        };
        seen.entry((
            normalize_predicate(&triple.predicate),
            from.clone(),
            to.clone(),
        ))
        .or_insert_with(|| (triple.predicate.clone(), Vec::new()))
        .1
        .push(fact.statement.clone());
    };
    for fact in &ontology.facts {
        if fact
            .triple
            .as_ref()
            .is_some_and(|triple| !defined.contains(&normalize_predicate(&triple.predicate)))
        {
            count(fact);
        }
    }
    let held = store.list_held_facts()?;
    for item in held.iter().filter(|item| !item.reversed) {
        count(&item.fact);
    }
    let mut proposed = Vec::new();
    for ((_, from, to), (predicate, statements)) in seen {
        if statements.len() < min_count.max(1) {
            continue;
        }
        let schema = RelationSchema::make(&predicate, &from, &to)?;
        let id = ProposalId::make(&format!("relation {}", schema.id))?;
        if rejected.relations.contains(schema.id.read_text())
            || ontology
                .relation_schemas
                .iter()
                .any(|have| have.id == schema.id)
        {
            continue;
        }
        let created_at = pending
            .iter()
            .find(|have| have.id == id)
            .map_or_else(read_clock, |have| have.created_at);
        let fresh = !pending.iter().any(|have| have.id == id);
        let proposal = Proposal {
            id,
            created_at,
            announced: false,
            item: ProposalItem::RelationSchema {
                schema,
                seen: statements.len(),
                examples: statements.into_iter().take(EXAMPLES_SHOWN).collect(),
            },
        };
        store.save_proposal(&proposal)?;
        if fresh {
            log(
                store,
                "proposed",
                "relation_schema",
                proposal.id.read_text(),
                "seen several times",
            )?;
            proposed.push(proposal);
        }
    }
    Ok(proposed)
}
