use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::json;
use vg_model::{
    Approver, CodeVerified, EXAMPLES_SHOWN, Fact, HeldFact, Kind, KindId, Proposal, ProposalId,
    ProposalItem, Published, RelationDefinition, Slug, Source, TermId, Triple, normalize_predicate,
};
use vg_store::{FrameVerdict, Ontology, Store, read_clock};

use crate::review::{log, write_judgment};
use crate::{BuildError, ChatModel, Embedder, measure_cosine};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOptions {
    pub cluster_threshold: f32,
    pub min_terms: usize,
    pub candidates: usize,
    pub attach_threshold: f32,
    pub definition_min_count: usize,
    pub judge_batch: usize,
    pub small_set: usize,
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
            small_set: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermToJudge {
    pub id: TermId,
    pub label: String,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindJudgment {
    pub term: TermId,
    pub label: String,
    pub by_embedding: Option<KindId>,
    pub by_model: Option<KindId>,
}

impl KindJudgment {
    #[must_use]
    pub fn is_agreed(&self) -> bool {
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

fn make_choices_schema() -> serde_json::Value {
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

fn make_name_schema() -> serde_json::Value {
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

fn is_same_name(a: &str, b: &str) -> bool {
    match (Slug::make(a), Slug::make(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn check_vector_count(asked: usize, vectors: &[Vec<f32>]) -> Result<(), BuildError> {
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
    check_vector_count(kinds.len(), &kind_vectors)?;
    let term_vectors = embedder.embed(&term_texts)?;
    check_vector_count(terms.len(), &term_vectors)?;

    let mut candidates: Vec<Vec<&Kind>> = Vec::new();
    let mut out: Vec<KindJudgment> = Vec::new();
    for (term, vector) in terms.iter().zip(&term_vectors) {
        let mut scored: Vec<(f32, &Kind)> = kinds
            .iter()
            .zip(&kind_vectors)
            .map(|(kind, kind_vector)| (measure_cosine(vector, kind_vector), kind))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.push(KindJudgment {
            term: term.id.clone(),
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
        let answer = match chat.complete_json(JUDGE_SYSTEM, &user, &make_choices_schema()) {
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
                .find(|choice| is_same_name(&choice.term, &terms[index].label));
            out[index].by_model = chosen.and_then(|choice| {
                candidates[index]
                    .iter()
                    .find(|kind| {
                        is_same_name(&kind.label, &choice.kind)
                            || is_same_name(kind.id.read_text(), &choice.kind)
                    })
                    .map(|kind| kind.id.clone())
            });
        }
    }
    Ok(out)
}

#[must_use]
pub fn remove_the_shared_part(vectors: &[Vec<f32>]) -> Vec<Vec<f32>> {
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
            .map(|group| (measure_cosine(&group.0, vector), group))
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

fn average_between(scores: &[Vec<f32>], a: &[usize], b: &[usize]) -> f32 {
    let sum: f32 = a
        .iter()
        .flat_map(|x| b.iter().map(move |y| scores[*x][*y]))
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let pairs = (a.len() * b.len()) as f32;
    sum / pairs
}

#[must_use]
pub fn cluster_a_small_set(vectors: &[Vec<f32>], threshold: f32) -> Vec<Vec<usize>> {
    let count = vectors.len();
    let mut groups: Vec<Vec<usize>> = (0..count).map(|index| vec![index]).collect();
    let mut scores = vec![vec![0.0_f32; count]; count];
    let mut pairs: Vec<f32> = Vec::new();
    for a in 0..count {
        for b in (a + 1)..count {
            let score = measure_cosine(&vectors[a], &vectors[b]);
            scores[a][b] = score;
            scores[b][a] = score;
            pairs.push(score);
        }
    }
    if pairs.is_empty() {
        return groups;
    }
    pairs.sort_by(f32::total_cmp);
    let low = &pairs[..pairs.len().div_ceil(2)];
    #[allow(clippy::cast_precision_loss)]
    let background = low.iter().sum::<f32>() / low.len() as f32;
    let room = (1.0 - background).max(f32::EPSILON);
    for row in &mut scores {
        for score in row.iter_mut() {
            *score = (*score - background) / room;
        }
    }
    loop {
        let mut best: Option<(f32, usize, usize)> = None;
        for a in 0..groups.len() {
            for b in (a + 1)..groups.len() {
                let score = average_between(&scores, &groups[a], &groups[b]);
                if score >= threshold && best.is_none_or(|(have, _, _)| score > have) {
                    best = Some((score, a, b));
                }
            }
        }
        let Some((_, a, b)) = best else {
            break;
        };
        let joined = groups.remove(b);
        groups[a].extend(joined);
        groups[a].sort_unstable();
    }
    groups
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rejections {
    pub terms: BTreeSet<String>,
    pub facts: BTreeSet<String>,
    pub kinds: BTreeSet<String>,
    pub definitions: BTreeSet<String>,
}

pub(crate) fn list_judgments_in_force(
    store: &Store,
) -> Result<Vec<vg_model::Judgment>, BuildError> {
    let judgments = store.read_judgments()?;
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
    Ok(judgments
        .into_iter()
        .filter(|judgment| {
            !undone.contains(&(
                judgment.action.clone(),
                judgment.target.clone(),
                judgment.at.to_string(),
            ))
        })
        .collect())
}

pub fn replay_rejections(store: &Store) -> Result<Rejections, BuildError> {
    let mut out = Rejections::default();
    for judgment in list_judgments_in_force(store)? {
        match judgment.action.as_str() {
            "reject_term" => {
                out.terms.insert(judgment.target);
            }
            "reject_fact" => {
                out.facts.insert(judgment.target);
            }
            "kind_rejected" | "remove_kind" => {
                out.kinds.insert(judgment.target);
            }
            "definition_rejected" | "remove_relation" => {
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

fn collect_untyped(ontology: &Ontology, pending: &[Proposal]) -> Vec<TermToJudge> {
    let mut waiting: BTreeSet<&TermId> = BTreeSet::new();
    for proposal in pending {
        match &proposal.item {
            ProposalItem::Kind { members, .. } => waiting.extend(members),
            ProposalItem::KindChoice { term, .. } => {
                waiting.insert(term);
            }
            _ => {}
        }
    }
    ontology
        .terms
        .iter()
        .filter(|term| term.kind.is_none() && !waiting.contains(&term.id))
        .map(|term| TermToJudge {
            id: term.id.clone(),
            label: term.label.clone(),
            quote: term
                .evidence
                .as_ref()
                .map(|evidence| evidence.quote.clone())
                .unwrap_or_default(),
        })
        .collect()
}

#[must_use]
pub fn list_untyped_terms(ontology: &Ontology) -> Vec<String> {
    ontology
        .terms
        .iter()
        .filter(|term| term.kind.is_none())
        .map(|term| term.label.clone())
        .collect()
}

pub fn propose_kinds(
    store: &Store,
    embedder: &dyn Embedder,
    chat: &dyn ChatModel,
    options: FrameOptions,
) -> Result<Vec<Proposal>, BuildError> {
    let ontology = store.load()?;
    let pending = store.list_proposals()?;
    let terms = collect_untyped(&ontology, &pending);
    if terms.len() < options.min_terms.max(1) {
        return Ok(Vec::new());
    }
    let rejected = replay_rejections(store)?;
    let labels: Vec<String> = terms.iter().map(|term| term.label.clone()).collect();
    let vectors = embedder.embed(&labels)?;
    check_vector_count(terms.len(), &vectors)?;
    let groups = if terms.len() < options.small_set {
        cluster_a_small_set(&vectors, options.cluster_threshold)
    } else {
        cluster(&remove_the_shared_part(&vectors), options.cluster_threshold)
    };

    let mut proposed: Vec<Proposal> = Vec::new();
    for group in groups {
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
        let answer = match chat.complete_json(NAME_SYSTEM, &user, &make_name_schema()) {
            Ok(answer) => answer,
            Err(BuildError::BadModelOutput(_)) => continue,
            Err(other) => return Err(other),
        };
        let Ok(named) = serde_json::from_str::<KindName>(&answer) else {
            continue;
        };
        let Ok(id) = KindId::make(&named.name) else {
            continue;
        };
        if rejected.kinds.contains(id.read_text()) {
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
        let members: Vec<TermId> = group.iter().map(|index| terms[*index].id.clone()).collect();
        let examples: Vec<String> = group
            .iter()
            .map(|index| terms[*index].label.clone())
            .collect();
        let proposal_id = ProposalId::make(&format!("kind {id}"))?;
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
            created_at: read_clock(),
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
        log(
            store,
            "proposed",
            "kind",
            proposal.id.read_text(),
            "clustered",
        )?;
    }
    Ok(proposed)
}

pub fn propose_stated_kind(
    store: &Store,
    name: &str,
    description: &str,
    terms: &[String],
    by: Approver,
) -> Result<Proposal, BuildError> {
    let ontology = store.load()?;
    let id = KindId::make(name)?;
    if ontology.kinds.iter().any(|kind| kind.id == id) {
        return Err(BuildError::Invalid(format!(
            "the kind `{id}` exists already. Give the term that kind instead"
        )));
    }
    let mut members: Vec<TermId> = Vec::new();
    let mut examples: Vec<String> = Vec::new();
    for wanted in terms {
        let lowered = wanted.trim().to_lowercase();
        let term = ontology
            .terms
            .iter()
            .find(|term| {
                term.id.read_text() == lowered
                    || term.list_names().any(|name| name.to_lowercase() == lowered)
            })
            .ok_or_else(|| BuildError::Invalid(format!("there is no term named `{wanted}`")))?;
        if !members.contains(&term.id) {
            members.push(term.id.clone());
            examples.push(term.label.clone());
        }
    }
    if members.is_empty() {
        return Err(BuildError::Invalid(
            "name at least one term that has this kind".into(),
        ));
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
    let named: Vec<&str> = terms.iter().map(String::as_str).collect();
    write_judgment(
        store,
        by,
        "propose_kind",
        id.read_text(),
        &[("terms", named.join(", "))],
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

pub fn withdraw_term_from_proposed_kinds(store: &Store, term: &TermId) -> Result<(), BuildError> {
    for mut waiting in store.list_proposals()? {
        let ProposalItem::Kind {
            members, examples, ..
        } = &mut waiting.item
        else {
            continue;
        };
        let Some(position) = members.iter().position(|member| member == term) else {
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

fn fold_sentence(text: &str) -> String {
    text.to_lowercase().replace('`', "")
}

fn list_folded_names(ontology: &Ontology, id: &TermId) -> Vec<String> {
    ontology
        .find_term(id)
        .map(|term| term.list_names().map(|name| fold_sentence(name)).collect())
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
        .terms
        .iter()
        .flat_map(|term| term.list_names().map(|name| fold_sentence(name)))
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
            "the sentence names {} only inside the name of another term",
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

pub fn propose_definitions(
    store: &Store,
    options: FrameOptions,
) -> Result<Vec<Proposal>, BuildError> {
    let ontology = store.load()?;
    let rejected = replay_rejections(store)?;
    let pending = store.list_proposals()?;
    let defined: BTreeSet<String> = ontology
        .relation_definitions
        .iter()
        .map(|definition| normalize_predicate(&definition.predicate))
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
        if statements.len() < options.definition_min_count.max(1) {
            continue;
        }
        let definition = RelationDefinition::make(&predicate, &from, &to)?;
        let id = ProposalId::make(&format!("relation {}", definition.id))?;
        if rejected.definitions.contains(definition.id.read_text())
            || ontology
                .relation_definitions
                .iter()
                .any(|have| have.id == definition.id)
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
            item: ProposalItem::RelationDefinition {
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
                proposal.id.read_text(),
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
