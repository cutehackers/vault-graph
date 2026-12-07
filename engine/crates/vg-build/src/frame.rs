use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::json;
use vg_model::{
    CodeVerified, ConceptId, EXAMPLES_SHOWN, Fact, HeldFact, Kind, KindId, Proposal, ProposalId,
    ProposalItem, Published, RelationDef, Slug, Triple, predicate_key,
};
use vg_store::{FrameVerdict, Ontology, Store, now};

use crate::review::log;
use crate::{BuildError, ChatModel, Embedder, cosine};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOptions {
    pub cluster_threshold: f32,
    pub min_terms: usize,
    pub candidates: usize,
    pub attach_threshold: f32,
    pub definition_min_count: usize,
    pub judge_batch: usize,
}

impl Default for FrameOptions {
    fn default() -> Self {
        Self {
            cluster_threshold: 0.2,
            min_terms: 2,
            candidates: 3,
            attach_threshold: 0.45,
            definition_min_count: 2,
            judge_batch: 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermToJudge {
    pub id: ConceptId,
    pub label: String,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindJudgment {
    pub concept: ConceptId,
    pub label: String,
    pub by_embedding: Option<KindId>,
    pub by_model: Option<KindId>,
}

impl KindJudgment {
    #[must_use]
    pub fn agree(&self) -> bool {
        self.by_embedding == self.by_model
    }
}

const JUDGE_SYSTEM: &str = r#"You decide which kind each term of a software project belongs to. Answer with JSON only.

You get the kinds of the project and a numbered list of terms. Each term comes with the sentence it was found in and the kinds it may belong to.
For each term answer with exactly one of its candidate kinds, or "none" when no candidate fits. Do not invent a kind. "none" is a normal answer.

choices: one entry per term.
- term: the term exactly as given.
- kind: the name of one candidate kind, or "none"."#;

const NAME_SYSTEM: &str = r#"You name the kind that a group of terms from one software project has in common. Answer with JSON only.

- name: a short singular noun for what all these terms are, in the language of the terms, for example "service" or "team". When an existing kind fits, use its name exactly. When the terms have nothing in common, answer "".
- description: one sentence that says what a thing of this kind is. It must hold for every term of the group."#;

fn choices_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "choices": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "term": { "type": "string" }, "kind": { "type": "string" } },
                    "required": ["term", "kind"],
                    "additionalProperties": false,
                },
            },
        },
        "required": ["choices"],
        "additionalProperties": false,
    })
}

fn name_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "properties": { "name": { "type": "string" }, "description": { "type": "string" } },
        "required": ["name", "description"],
        "additionalProperties": false,
    })
}

#[derive(Debug, Deserialize)]
struct Choice {
    term: String,
    kind: String,
}

#[derive(Debug, Deserialize)]
struct Choices {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct KindName {
    name: String,
    description: String,
}

fn same_name(a: &str, b: &str) -> bool {
    match (Slug::new(a), Slug::new(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn expect_vectors(asked: usize, vectors: &[Vec<f32>]) -> Result<(), BuildError> {
    if vectors.len() == asked {
        Ok(())
    } else {
        Err(BuildError::BadModelOutput(format!(
            "asked for {asked} embeddings, got {}",
            vectors.len()
        )))
    }
}

pub fn judge_kinds(
    embedder: &dyn Embedder,
    chat: &dyn ChatModel,
    kinds: &[Kind],
    terms: &[TermToJudge],
    options: FrameOptions,
) -> Result<Vec<KindJudgment>, BuildError> {
    if kinds.is_empty() || terms.is_empty() {
        return Ok(Vec::new());
    }
    let kind_texts: Vec<String> = kinds
        .iter()
        .map(|kind| format!("{}: {}", kind.label, kind.description))
        .collect();
    let term_texts: Vec<String> = terms
        .iter()
        .map(|term| format!("{}: {}", term.label, term.quote))
        .collect();
    let kind_vectors = embedder.embed(&kind_texts)?;
    expect_vectors(kinds.len(), &kind_vectors)?;
    let term_vectors = embedder.embed(&term_texts)?;
    expect_vectors(terms.len(), &term_vectors)?;

    let mut candidates: Vec<Vec<&Kind>> = Vec::new();
    let mut out: Vec<KindJudgment> = Vec::new();
    for (term, vector) in terms.iter().zip(&term_vectors) {
        let mut scored: Vec<(f32, &Kind)> = kinds
            .iter()
            .zip(&kind_vectors)
            .map(|(kind, kind_vector)| (cosine(vector, kind_vector), kind))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.push(KindJudgment {
            concept: term.id.clone(),
            label: term.label.clone(),
            by_embedding: scored
                .first()
                .filter(|(score, _)| *score >= options.attach_threshold)
                .map(|(_, kind)| kind.id.clone()),
            by_model: None,
        });
        candidates.push(
            scored
                .into_iter()
                .take(options.candidates.max(1))
                .map(|(_, kind)| kind)
                .collect(),
        );
    }

    let batch = options.judge_batch.max(1);
    for start in (0..terms.len()).step_by(batch) {
        let end = (start + batch).min(terms.len());
        let mut user = String::from("Kinds:\n");
        for kind in kinds {
            user.push_str(&format!("- {}: {}\n", kind.label, kind.description));
        }
        user.push_str("\nTerms:\n");
        for index in start..end {
            let names: Vec<&str> = candidates[index]
                .iter()
                .map(|kind| kind.label.as_str())
                .collect();
            user.push_str(&format!(
                "{}. {} | sentence: {} | candidates: {}\n",
                index - start + 1,
                terms[index].label,
                terms[index].quote,
                names.join(", ")
            ));
        }
        let answer = match chat.complete_json(JUDGE_SYSTEM, &user, &choices_schema()) {
            Ok(answer) => answer,
            Err(BuildError::BadModelOutput(_)) => continue,
            Err(other) => return Err(other),
        };
        let Ok(parsed) = serde_json::from_str::<Choices>(&answer) else {
            continue;
        };
        for index in start..end {
            let chosen = parsed
                .choices
                .iter()
                .find(|choice| same_name(&choice.term, &terms[index].label));
            out[index].by_model = chosen.and_then(|choice| {
                candidates[index]
                    .iter()
                    .find(|kind| {
                        same_name(&kind.label, &choice.kind)
                            || same_name(kind.id.as_str(), &choice.kind)
                    })
                    .map(|kind| kind.id.clone())
            });
        }
    }
    Ok(out)
}

#[must_use]
pub fn without_the_shared_part(vectors: &[Vec<f32>]) -> Vec<Vec<f32>> {
    let Some(width) = vectors.first().map(Vec::len) else {
        return Vec::new();
    };
    #[allow(clippy::cast_precision_loss)]
    let count = vectors.len() as f32;
    let mean: Vec<f32> = (0..width)
        .map(|at| vectors.iter().map(|vector| vector[at]).sum::<f32>() / count)
        .collect();
    vectors
        .iter()
        .map(|vector| vector.iter().zip(&mean).map(|(a, b)| a - b).collect())
        .collect()
}

#[must_use]
pub fn cluster(vectors: &[Vec<f32>], threshold: f32) -> Vec<Vec<usize>> {
    let mut groups: Vec<(Vec<f32>, Vec<usize>)> = Vec::new();
    for (index, vector) in vectors.iter().enumerate() {
        let best = groups
            .iter_mut()
            .map(|group| (cosine(&group.0, vector), group))
            .filter(|(score, _)| *score >= threshold)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, (centre, members))) => {
                #[allow(clippy::cast_precision_loss)]
                let count = members.len() as f32;
                for (sum, value) in centre.iter_mut().zip(vector) {
                    *sum = (*sum * count + value) / (count + 1.0);
                }
                members.push(index);
            }
            None => groups.push((vector.clone(), vec![index])),
        }
    }
    groups.into_iter().map(|(_, members)| members).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rejections {
    pub entities: BTreeSet<String>,
    pub facts: BTreeSet<String>,
    pub kinds: BTreeSet<String>,
    pub definitions: BTreeSet<String>,
}

pub fn rejections(store: &Store) -> Result<Rejections, BuildError> {
    let judgments = store.judgments()?;
    let undone: BTreeSet<(String, String, String)> = judgments
        .iter()
        .filter(|judgment| judgment.action == "undo")
        .filter_map(|judgment| {
            Some((
                judgment.details.get("undoes")?.clone(),
                judgment.target.clone(),
                judgment.details.get("undoes_at")?.clone(),
            ))
        })
        .collect();
    let mut out = Rejections::default();
    for judgment in judgments {
        let key = (
            judgment.action.clone(),
            judgment.target.clone(),
            judgment.at.to_string(),
        );
        if undone.contains(&key) {
            continue;
        }
        match judgment.action.as_str() {
            "reject_entity" => {
                out.entities.insert(judgment.target);
            }
            "reject_fact" => {
                out.facts.insert(judgment.target);
            }
            "kind_rejected" => {
                out.kinds.insert(judgment.target);
            }
            "definition_rejected" => {
                out.definitions.insert(judgment.target);
            }
            "confirm_fact" | "add_fact" => {
                out.facts.remove(&judgment.target);
            }
            _ => {}
        }
    }
    Ok(out)
}

fn untyped(ontology: &Ontology, pending: &[Proposal]) -> Vec<TermToJudge> {
    let mut waiting: BTreeSet<&ConceptId> = BTreeSet::new();
    for proposal in pending {
        match &proposal.item {
            ProposalItem::Kind { members, .. } => waiting.extend(members),
            ProposalItem::KindChoice { concept, .. } => {
                waiting.insert(concept);
            }
            _ => {}
        }
    }
    ontology
        .concepts
        .iter()
        .filter(|concept| concept.kind.is_none() && !waiting.contains(&concept.id))
        .map(|concept| TermToJudge {
            id: concept.id.clone(),
            label: concept.label.clone(),
            quote: concept
                .evidence
                .as_ref()
                .map(|evidence| evidence.quote.clone())
                .unwrap_or_default(),
        })
        .collect()
}

#[must_use]
pub fn untyped_terms(ontology: &Ontology) -> Vec<String> {
    ontology
        .concepts
        .iter()
        .filter(|concept| concept.kind.is_none())
        .map(|concept| concept.label.clone())
        .collect()
}

pub fn propose_kinds(
    store: &Store,
    embedder: &dyn Embedder,
    chat: &dyn ChatModel,
    options: FrameOptions,
) -> Result<Vec<Proposal>, BuildError> {
    let ontology = store.load()?;
    let pending = store.proposals()?;
    let terms = untyped(&ontology, &pending);
    if terms.len() < options.min_terms.max(1) {
        return Ok(Vec::new());
    }
    let rejected = rejections(store)?;
    let labels: Vec<String> = terms.iter().map(|term| term.label.clone()).collect();
    let vectors = embedder.embed(&labels)?;
    expect_vectors(terms.len(), &vectors)?;
    let vectors = without_the_shared_part(&vectors);

    let mut proposed: Vec<Proposal> = Vec::new();
    for group in cluster(&vectors, options.cluster_threshold) {
        if group.len() < options.min_terms.max(1) {
            continue;
        }
        let mut user = String::from("Existing kinds:\n");
        for kind in &ontology.kinds {
            user.push_str(&format!("- {}: {}\n", kind.label, kind.description));
        }
        if ontology.kinds.is_empty() {
            user.push_str("(none yet)\n");
        }
        user.push_str("\nTerms of the group:\n");
        for index in &group {
            user.push_str(&format!(
                "- {} | sentence: {}\n",
                terms[*index].label, terms[*index].quote
            ));
        }
        let answer = match chat.complete_json(NAME_SYSTEM, &user, &name_schema()) {
            Ok(answer) => answer,
            Err(BuildError::BadModelOutput(_)) => continue,
            Err(other) => return Err(other),
        };
        let Ok(named) = serde_json::from_str::<KindName>(&answer) else {
            continue;
        };
        let Ok(id) = KindId::new(&named.name) else {
            continue;
        };
        if rejected.kinds.contains(id.as_str()) {
            continue;
        }
        let kind = ontology
            .kinds
            .iter()
            .find(|kind| kind.id == id)
            .cloned()
            .unwrap_or(Kind {
                id: id.clone(),
                label: named.name.trim().to_owned(),
                description: named.description.trim().to_owned(),
            });
        let members: Vec<ConceptId> = group.iter().map(|index| terms[*index].id.clone()).collect();
        let examples: Vec<String> = group
            .iter()
            .map(|index| terms[*index].label.clone())
            .collect();
        let proposal_id = ProposalId::new(&format!("kind {id}"))?;
        let earlier = proposed
            .iter_mut()
            .find(|proposal| proposal.id == proposal_id);
        if let Some(Proposal {
            item:
                ProposalItem::Kind {
                    members: have,
                    examples: shown,
                    ..
                },
            ..
        }) = earlier
        {
            have.extend(members);
            shown.extend(examples);
            continue;
        }
        let mut proposal = Proposal {
            id: proposal_id,
            created_at: now(),
            announced: false,
            item: ProposalItem::Kind {
                proposed: kind,
                members,
                examples,
            },
        };
        if let Some(Proposal {
            item:
                ProposalItem::Kind {
                    members: old_members,
                    examples: old_examples,
                    ..
                },
            created_at,
            ..
        }) = pending.iter().find(|have| have.id == proposal.id)
            && let ProposalItem::Kind {
                members, examples, ..
            } = &mut proposal.item
        {
            proposal.created_at = *created_at;
            members.splice(0..0, old_members.iter().cloned());
            examples.splice(0..0, old_examples.iter().cloned());
        }
        proposed.push(proposal);
    }
    for proposal in &proposed {
        store.save_proposal(proposal)?;
        log(store, "proposed", "kind", proposal.id.as_str(), "clustered")?;
    }
    Ok(proposed)
}

#[must_use]
pub fn frame_problem(ontology: &Ontology, triple: &Triple) -> Option<(String, bool)> {
    match ontology.frame_verdict(triple) {
        FrameVerdict::Unchecked | FrameVerdict::Fits => None,
        FrameVerdict::Reversed { definition } => Some((
            format!(
                "the direction is reversed: `{}` goes from {} to {}, and this fact goes from {} to {}",
                definition.predicate,
                definition.from,
                definition.to,
                definition.to,
                definition.from
            ),
            true,
        )),
        FrameVerdict::Undefined { from, to } => Some((
            format!("`{}` is not defined from {from} to {to}", triple.predicate),
            false,
        )),
    }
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
        if let Some((reason, reversed)) = frame_problem(&ontology, triple) {
            store.hold_fact(&HeldFact {
                fact: fact.clone(),
                reason: reason.clone(),
                reversed,
                held_at: now(),
            })?;
            store.remove_fact(&fact.id)?;
            log(store, "held", "fact", fact.id.as_str(), &reason)?;
            settled.held.push((fact.statement.clone(), reason));
        }
    }
    for held in store.held_facts()? {
        let Some(triple) = &held.fact.triple else {
            continue;
        };
        match frame_problem(&ontology, triple) {
            None => {
                store.publish_fact(&Published::verified(
                    held.fact.clone(),
                    CodeVerified::by_filter(),
                ))?;
                store.release_held(&held.fact.id)?;
                log(
                    store,
                    "published",
                    "fact",
                    held.fact.id.as_str(),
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

pub fn propose_definitions(
    store: &Store,
    options: FrameOptions,
) -> Result<Vec<Proposal>, BuildError> {
    let ontology = store.load()?;
    let rejected = rejections(store)?;
    let pending = store.proposals()?;
    let defined: BTreeSet<String> = ontology
        .relation_defs
        .iter()
        .map(|definition| predicate_key(&definition.predicate))
        .collect();
    let mut seen: BTreeMap<(String, KindId, KindId), (String, Vec<String>)> = BTreeMap::new();
    let mut count = |fact: &Fact| {
        let Some(triple) = &fact.triple else {
            return;
        };
        let (Some(from), Some(to)) = (
            ontology.kind_of(&triple.subject),
            ontology.kind_of(&triple.object),
        ) else {
            return;
        };
        seen.entry((predicate_key(&triple.predicate), from.clone(), to.clone()))
            .or_insert_with(|| (triple.predicate.clone(), Vec::new()))
            .1
            .push(fact.statement.clone());
    };
    for fact in &ontology.facts {
        if fact
            .triple
            .as_ref()
            .is_some_and(|triple| !defined.contains(&predicate_key(&triple.predicate)))
        {
            count(fact);
        }
    }
    let held = store.held_facts()?;
    for item in held.iter().filter(|item| !item.reversed) {
        count(&item.fact);
    }
    let mut proposed = Vec::new();
    for ((_, from, to), (predicate, statements)) in seen {
        if statements.len() < options.definition_min_count.max(1) {
            continue;
        }
        let definition = RelationDef::new(&predicate, &from, &to)?;
        let id = ProposalId::new(&format!("relation {}", definition.id))?;
        if rejected.definitions.contains(definition.id.as_str())
            || ontology
                .relation_defs
                .iter()
                .any(|have| have.id == definition.id)
        {
            continue;
        }
        let created_at = pending
            .iter()
            .find(|have| have.id == id)
            .map_or_else(now, |have| have.created_at);
        let fresh = !pending.iter().any(|have| have.id == id);
        let proposal = Proposal {
            id,
            created_at,
            announced: false,
            item: ProposalItem::RelationDef {
                definition,
                seen: statements.len(),
                examples: statements.into_iter().take(EXAMPLES_SHOWN).collect(),
            },
        };
        store.save_proposal(&proposal)?;
        if fresh {
            log(
                store,
                "proposed",
                "relation_definition",
                proposal.id.as_str(),
                "seen several times",
            )?;
            proposed.push(proposal);
        }
    }
    Ok(proposed)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameReport {
    pub kinds: Vec<Proposal>,
    pub definitions: Vec<Proposal>,
    pub settled: Settled,
}

pub fn propose_frame(
    store: &Store,
    embedder: &dyn Embedder,
    chat: &dyn ChatModel,
    options: FrameOptions,
) -> Result<FrameReport, BuildError> {
    let settled = settle_facts(store)?;
    let kinds = propose_kinds(store, embedder, chat, options)?;
    let definitions = propose_definitions(store, options)?;
    Ok(FrameReport {
        kinds,
        definitions,
        settled,
    })
}
