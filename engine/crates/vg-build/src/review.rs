use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use vg_model::{
    Approval, Approver, Basis, Evidence, Fact, Judgment, KindId, Proposal, ProposalId,
    ProposalItem, Published, RuleDraft, Source,
};
use vg_store::{ChangeRecord, Store, format_date, read_clock};

use crate::correct::{ConceptTarget, Correction, correct};
use crate::frame::{list_judgments_in_force, propose_definitions, settle_facts};
use crate::{BuildError, FrameOptions, RuleTester, test_rule_on_examples, validate_rule};

pub(crate) fn log(
    store: &Store,
    event: &str,
    kind: &str,
    id: &str,
    reason: &str,
) -> Result<(), BuildError> {
    store.log_change(&ChangeRecord {
        at: read_clock(),
        event: event.into(),
        kind: kind.into(),
        id: id.into(),
        reason: reason.into(),
    })?;
    Ok(())
}

pub fn write_judgment(
    store: &Store,
    by: Approver,
    action: &str,
    target: &str,
    details: &[(&str, String)],
) -> Result<(), BuildError> {
    store.record_judgment(&Judgment {
        at: read_clock(),
        by,
        action: action.to_owned(),
        target: target.to_owned(),
        details: details
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect::<BTreeMap<_, _>>(),
    })?;
    Ok(())
}

fn name_of(kind: Option<&KindId>) -> String {
    kind.map_or_else(|| "none".to_owned(), ToString::to_string)
}

pub(crate) fn publish(
    store: &Store,
    item: Published<ProposalItem>,
    by: Approver,
    chosen: Option<&Option<KindId>>,
) -> Result<(), BuildError> {
    match item.take_inner() {
        ProposalItem::Rule { action, rule } => {
            store.publish_rule(
                &Published::wrap_original(rule),
                &Published::wrap_original(action),
            )?;
        }
        ProposalItem::Fact { fact } => store.publish_fact(&Published::wrap_original(fact))?,
        ProposalItem::Kind {
            proposed, members, ..
        } => {
            store.publish_kind(&Published::wrap_original(proposed.clone()))?;
            let ontology = store.load()?;
            let mut attached = 0;
            for member in &members {
                let Some(info) = ontology
                    .find_term(member)
                    .filter(|info| info.kind.is_none())
                else {
                    continue;
                };
                let mut term = info.make_term();
                term.kind = Some(proposed.id.clone());
                store.publish_term(&Published::wrap_original(term))?;
                attached += 1;
            }
            write_judgment(
                store,
                by,
                "kind_approved",
                proposed.id.read_text(),
                &[("terms", attached.to_string())],
            )?;
        }
        ProposalItem::RelationDefinition { definition, .. } => {
            store.publish_relation_definition(&Published::wrap_original(definition.clone()))?;
            write_judgment(
                store,
                by,
                "definition_approved",
                definition.id.read_text(),
                &[],
            )?;
        }
        ProposalItem::KindChoice {
            term,
            by_embedding,
            by_model,
            ..
        } => {
            let ontology = store.load()?;
            let kind = chosen.cloned().unwrap_or_else(|| by_model.clone());
            if let Some(kind) = &kind
                && !ontology.kinds.iter().any(|known| &known.id == kind)
            {
                return Err(BuildError::Invalid(format!(
                    "there is no kind `{kind}`. The kinds are: {}",
                    ontology
                        .kinds
                        .iter()
                        .map(|known| known.id.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
            if let Some(info) = ontology.find_term(&term) {
                let mut item = info.make_term();
                item.kind.clone_from(&kind);
                store.publish_term(&Published::wrap_original(item))?;
            }
            write_judgment(
                store,
                by,
                "kind_chosen",
                term.read_text(),
                &[
                    ("by_embedding", name_of(by_embedding.as_ref())),
                    ("by_model", name_of(by_model.as_ref())),
                    ("chosen", name_of(kind.as_ref())),
                ],
            )?;
        }
    }
    Ok(())
}

pub fn approve_with(
    store: &Store,
    id: &ProposalId,
    approval: Approval,
    chosen: Option<&Option<KindId>>,
) -> Result<Proposal, BuildError> {
    let proposal = store.take_proposal(id)?;
    let item_kind = proposal.item.name_kind();
    let touches_the_frame = proposal.item.is_in_a_batch();
    if let Err(err) = publish(
        store,
        proposal.clone().approve(&approval),
        approval.by,
        chosen,
    ) {
        store.save_proposal(&proposal)?;
        return Err(err);
    }
    log(
        store,
        "approved",
        item_kind,
        id.read_text(),
        approval.by.read_text(),
    )?;
    if touches_the_frame {
        settle_facts(store)?;
        propose_definitions(store, FrameOptions::default())?;
    }
    Ok(proposal)
}

pub fn approve(store: &Store, id: &ProposalId, approval: Approval) -> Result<Proposal, BuildError> {
    approve_with(store, id, approval, None)
}

pub fn reject(store: &Store, id: &ProposalId, by: Approver) -> Result<Proposal, BuildError> {
    let proposal = store.take_proposal(id)?;
    log(
        store,
        "rejected",
        proposal.item.name_kind(),
        id.read_text(),
        by.read_text(),
    )?;
    match &proposal.item {
        ProposalItem::Kind { proposed, .. } => {
            write_judgment(store, by, "kind_rejected", proposed.id.read_text(), &[])?;
        }
        ProposalItem::RelationDefinition { definition, .. } => {
            write_judgment(
                store,
                by,
                "definition_rejected",
                definition.id.read_text(),
                &[],
            )?;
        }
        ProposalItem::KindChoice {
            term,
            by_embedding,
            by_model,
            ..
        } => write_judgment(
            store,
            by,
            "kind_chosen",
            term.read_text(),
            &[
                ("by_embedding", name_of(by_embedding.as_ref())),
                ("by_model", name_of(by_model.as_ref())),
                ("chosen", "none".to_owned()),
            ],
        )?,
        ProposalItem::Rule { .. } | ProposalItem::Fact { .. } => {}
    }
    Ok(proposal)
}

const BATCH_FILE: &str = "batch.json";

fn rank_in_batch(item: &ProposalItem) -> u8 {
    match item {
        ProposalItem::Kind { .. } => 0,
        ProposalItem::RelationDefinition { .. } => 1,
        _ => 2,
    }
}

fn list_batch(store: &Store) -> Result<Vec<Proposal>, BuildError> {
    let mut entries: Vec<Proposal> = store
        .list_proposals()?
        .into_iter()
        .filter(|proposal| proposal.item.is_in_a_batch())
        .collect();
    entries.sort_by(|a, b| {
        (rank_in_batch(&a.item), a.created_at, &a.id).cmp(&(
            rank_in_batch(&b.item),
            b.created_at,
            &b.id,
        ))
    });
    Ok(entries)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnboundConcept {
    pub concept: String,
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchEntry {
    Proposal(Box<Proposal>),
    Concept(UnboundConcept),
}

const CONCEPT_KEY: &str = "concept:";

impl BatchEntry {
    #[must_use]
    pub fn summarize(&self) -> String {
        match self {
            Self::Proposal(proposal) => proposal.summarize(),
            Self::Concept(line) => format!(
                "concept {}: no term matches, files {}",
                line.concept,
                line.patterns.join(" ")
            ),
        }
    }

    fn read_key(&self) -> String {
        match self {
            Self::Proposal(proposal) => proposal.id.read_text().to_owned(),
            Self::Concept(line) => format!("{CONCEPT_KEY}{}", line.concept),
        }
    }
}

fn list_unbound_concepts(store: &Store) -> Result<Vec<UnboundConcept>, BuildError> {
    let map = store.read_concept_map()?;
    let ontology = store.load()?;
    let rejected: BTreeSet<String> = list_judgments_in_force(store)?
        .into_iter()
        .filter(|judgment| judgment.action == CONCEPT_REJECTED)
        .map(|judgment| judgment.target)
        .collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    Ok(map
        .lines
        .iter()
        .map(|line| line.concept.as_str())
        .filter(|concept| seen.insert(concept))
        .filter(|concept| !rejected.contains(*concept))
        .filter(|concept| ontology.find_named_term(concept).is_none())
        .map(|concept| UnboundConcept {
            concept: concept.to_owned(),
            patterns: map
                .find_patterns(concept)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        })
        .collect())
}

pub fn list_batch_entries(store: &Store) -> Result<Vec<BatchEntry>, BuildError> {
    let mut entries: Vec<BatchEntry> = list_batch(store)?
        .into_iter()
        .map(|proposal| BatchEntry::Proposal(Box::new(proposal)))
        .collect();
    entries.extend(
        list_unbound_concepts(store)?
            .into_iter()
            .map(BatchEntry::Concept),
    );
    Ok(entries)
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct ShownBatch {
    shown_at: u64,
    ids: Vec<String>,
}

fn read_shown_batch(store: &Store) -> Result<ShownBatch, BuildError> {
    match store.read_cache(BATCH_FILE)? {
        Some(text) => {
            serde_json::from_str(&text).map_err(|err| BuildError::Invalid(err.to_string()))
        }
        None => Ok(ShownBatch::default()),
    }
}

fn remember_batch(store: &Store, shown: &ShownBatch) -> Result<(), BuildError> {
    let text = serde_json::to_string(shown).map_err(|err| BuildError::Invalid(err.to_string()))?;
    store.write_cache(BATCH_FILE, &text)?;
    Ok(())
}

pub fn show_batch_entries(store: &Store) -> Result<Vec<BatchEntry>, BuildError> {
    let entries = list_batch_entries(store)?;
    let ids: Vec<String> = entries.iter().map(BatchEntry::read_key).collect();
    let earlier = read_shown_batch(store)?;
    if earlier.ids != ids {
        remember_batch(
            store,
            &ShownBatch {
                shown_at: read_clock(),
                ids,
            },
        )?;
    }
    Ok(entries)
}

pub fn read_batch_shown_at(store: &Store) -> Result<Option<u64>, BuildError> {
    let shown = read_shown_batch(store)?;
    Ok((!shown.ids.is_empty()).then_some(shown.shown_at))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchChoice {
    Kind(Option<KindId>),
    Concept(ConceptTarget),
}

impl BatchChoice {
    pub fn parse(text: &str) -> Result<Self, BuildError> {
        let text = text.trim();
        let named = |rest: &str, what: &str| {
            let rest = rest.trim();
            if rest.is_empty() {
                Err(BuildError::Invalid(format!("`{text}` names no {what}")))
            } else {
                Ok(rest.to_owned())
            }
        };
        if let Some(rest) = text.strip_prefix("term:") {
            return Ok(Self::Concept(ConceptTarget::Term(named(rest, "term")?)));
        }
        if let Some(rest) = text.strip_prefix("new:") {
            return Ok(Self::Concept(ConceptTarget::NewTerm(named(rest, "kind")?)));
        }
        if text.eq_ignore_ascii_case("none") {
            return Ok(Self::Kind(None));
        }
        Ok(Self::Kind(Some(KindId::make(text)?)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchAnswer {
    pub except: Vec<usize>,
    pub choose: Vec<(usize, BatchChoice)>,
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchOutcome {
    pub approved: Vec<String>,
    pub rejected: Vec<String>,
    pub failed: Vec<String>,
}

const CONCEPT_REJECTED: &str = "concept_rejected";

struct Answering<'a> {
    store: &'a Store,
    approval: Approval,
    words: &'a str,
    outcome: BatchOutcome,
}

impl Answering<'_> {
    fn answer_proposal(
        &mut self,
        proposal: &Proposal,
        rejected: bool,
        chosen: Option<&BatchChoice>,
    ) -> Result<(), BuildError> {
        if rejected {
            reject(self.store, &proposal.id, self.approval.by)?;
            self.outcome.rejected.push(proposal.summarize());
            return Ok(());
        }
        let kind = match chosen {
            Some(BatchChoice::Concept(_)) => {
                self.outcome.failed.push(format!(
                    "{}: term: and new: answer a concept line, and this is not one",
                    proposal.summarize()
                ));
                return Ok(());
            }
            Some(BatchChoice::Kind(kind)) => Some(kind),
            None => None,
        };
        match approve_with(self.store, &proposal.id, self.approval, kind) {
            Ok(done) => self.outcome.approved.push(done.summarize()),
            Err(err) => self
                .outcome
                .failed
                .push(format!("{}: {err}", proposal.summarize())),
        }
        Ok(())
    }

    fn answer_concept(
        &mut self,
        line: &UnboundConcept,
        rejected: bool,
        chosen: Option<&BatchChoice>,
    ) -> Result<(), BuildError> {
        let summary = BatchEntry::Concept(line.clone()).summarize();
        let by = self.approval.by;
        if rejected {
            write_judgment(
                self.store,
                by,
                CONCEPT_REJECTED,
                &line.concept,
                &[("words", self.words.trim().to_owned())],
            )?;
            log(
                self.store,
                "rejected",
                "concept",
                &line.concept,
                by.read_text(),
            )?;
            self.outcome.rejected.push(summary);
            return Ok(());
        }
        let target = match chosen {
            None => return Ok(()),
            Some(BatchChoice::Concept(target)) => target,
            Some(BatchChoice::Kind(_)) => {
                self.outcome.failed.push(format!(
                    "{summary}: a concept line takes term:<name> or new:<kind>"
                ));
                return Ok(());
            }
        };
        let correction = Correction::BindConcept {
            concept: line.concept.clone(),
            to: target.clone(),
            words: self.words.to_owned(),
        };
        match correct(self.store, &correction, by) {
            Ok(_) => self.outcome.approved.push(summary),
            Err(err) => self.outcome.failed.push(format!("{summary}: {err}")),
        }
        Ok(())
    }
}

pub fn answer_batch(
    store: &Store,
    approval: Approval,
    answer: &BatchAnswer,
) -> Result<BatchOutcome, BuildError> {
    let shown = read_shown_batch(store)?.ids;
    if shown.is_empty() {
        return Err(BuildError::Invalid(
            "no list was shown yet, so the numbers mean nothing. Show the list first".into(),
        ));
    }
    let named = answer
        .except
        .iter()
        .chain(answer.choose.iter().map(|(number, _)| number));
    if let Some(wrong) = named
        .clone()
        .find(|number| **number == 0 || **number > shown.len())
    {
        return Err(BuildError::Invalid(format!(
            "there is no number {wrong}. The list has {} entries",
            shown.len()
        )));
    }
    let concepts = list_unbound_concepts(store)?;
    let mut answering = Answering {
        store,
        approval,
        words: &answer.words,
        outcome: BatchOutcome::default(),
    };
    for (index, key) in shown.iter().enumerate() {
        let number = index + 1;
        let rejected = answer.except.contains(&number);
        let chosen = answer
            .choose
            .iter()
            .find(|(wanted, _)| *wanted == number)
            .map(|(_, choice)| choice);
        if let Some(concept) = key.strip_prefix(CONCEPT_KEY) {
            if let Some(line) = concepts.iter().find(|line| line.concept == concept) {
                answering.answer_concept(line, rejected, chosen)?;
            }
            continue;
        }
        let Some(proposal) = ProposalId::make(key)
            .ok()
            .and_then(|id| store.read_proposal(&id).ok())
        else {
            continue;
        };
        answering.answer_proposal(&proposal, rejected, chosen)?;
    }
    remember_batch(store, &ShownBatch::default())?;
    Ok(answering.outcome)
}

pub fn list_pending_to_ask(store: &Store, session_id: &str) -> Result<Vec<Proposal>, BuildError> {
    let pending = store.list_proposals()?;
    if pending.is_empty() || !store.mark_once(session_id, "asked")? {
        return Ok(Vec::new());
    }
    Ok(pending)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stated {
    Fact {
        statement: String,
        quote: String,
        replaces: Option<String>,
        holds_with: Option<String>,
    },
    Rule(Box<RuleDraft>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateOutcome {
    Published { id: String },
    Proposed { id: ProposalId },
    KeptBoth { first: String, second: String },
    Dropped { kept: String, dropped: String },
}

fn find_fact_to_replace(store: &Store, named: &str) -> Result<vg_model::FactId, BuildError> {
    let wanted = named.trim().trim_end_matches('.').to_lowercase();
    let ontology = store.load()?;
    let replaced = ontology.list_superseded();
    let current: Vec<&vg_model::Fact> = ontology
        .facts
        .iter()
        .filter(|fact| !replaced.contains(&fact.id))
        .collect();
    let stated = current.iter().find(|fact| {
        fact.id.read_text().to_lowercase() == wanted
            || fact.statement.trim_end_matches('.').to_lowercase() == wanted
    });
    let quoted: Vec<&&vg_model::Fact> = current
        .iter()
        .filter(|fact| {
            fact.evidence
                .quote
                .trim()
                .trim_end_matches('.')
                .to_lowercase()
                == wanted
        })
        .collect();
    let only_quoted = match quoted.as_slice() {
        [fact] => Some(*fact),
        _ => None,
    };
    stated
        .or(only_quoted)
        .map(|fact| fact.id.clone())
        .ok_or_else(|| {
            BuildError::Invalid(format!(
                "no published fact is \"{}\". Give the old fact exactly as vg_lookup shows it",
                named.trim()
            ))
        })
}

pub fn state(
    store: &Store,
    stated: Stated,
    tester: &dyn RuleTester,
) -> Result<StateOutcome, BuildError> {
    let quote = match &stated {
        Stated::Fact { quote, .. } => quote.clone(),
        Stated::Rule(draft) => draft.quote.clone(),
    };
    let proof = store.verify_quote(&quote)?;
    if let Stated::Fact {
        statement,
        holds_with: Some(other),
        ..
    } = &stated
        && !other.trim().is_empty()
    {
        if proof.is_none() {
            return Err(BuildError::Invalid(
                "the quote is not in what the user wrote, so nothing was recorded. Copy the user's own words that say both facts hold".into(),
            ));
        }
        let conflict = crate::conflict::keep_both(store, statement, other, Approver::Conversation)?;
        log(
            store,
            "kept_both",
            "fact",
            &conflict.format_key(),
            "user_stated",
        )?;
        return Ok(StateOutcome::KeptBoth {
            first: statement.trim().to_owned(),
            second: other.trim().to_owned(),
        });
    }
    let session_id = proof
        .as_ref()
        .map_or_else(|| "unverified".to_owned(), |p| p.session_id.clone());
    let evidence = Evidence {
        source: Source::UserPrompt { session_id },
        quote,
    };

    let item = match stated {
        Stated::Fact {
            statement,
            replaces,
            ..
        } => {
            let mut fact = Fact::wrap_stated(&statement, evidence)?;
            fact.valid_from = Some(format_date(read_clock()));
            if let Some(named) = replaces.filter(|named| !named.trim().is_empty()) {
                fact.supersedes = Some(find_fact_to_replace(store, &named)?);
            }
            ProposalItem::Fact { fact }
        }
        Stated::Rule(draft) => {
            let (action, rule) = draft.take_items(evidence, Basis::UserStated)?;
            validate_rule(&action, &rule)?;
            test_rule_on_examples(tester, &action, &rule)?;
            ProposalItem::Rule { action, rule }
        }
    };
    let (item_kind, id) = match &item {
        ProposalItem::Rule { rule, .. } => ("rule", rule.id.to_string()),
        ProposalItem::Fact { fact } => ("fact", fact.id.to_string()),
        _ => {
            return Err(BuildError::Invalid(
                "only a fact or a rule can be stated".into(),
            ));
        }
    };

    match proof {
        Some(proof) => {
            let ontology = store.load()?;
            let known = match &item {
                ProposalItem::Fact { fact } => ontology.facts.iter().any(|f| f.id == fact.id),
                ProposalItem::Rule { rule, .. } => ontology.rules.contains_key(&rule.id),
                _ => false,
            };
            if known
                && let ProposalItem::Fact { fact } = &item
                && let Some(old) = fact.supersedes.as_ref().filter(|old| **old != fact.id)
            {
                store.remove_fact(old)?;
                write_judgment(
                    store,
                    Approver::Conversation,
                    "reject_fact",
                    old.read_text(),
                    &[("kept", id.clone())],
                )?;
                log(store, "retired", item_kind, old.read_text(), "user_stated")?;
                return Ok(StateOutcome::Dropped {
                    kept: id,
                    dropped: old.to_string(),
                });
            }
            if !known {
                publish(
                    store,
                    Published::wrap_stated(item, &proof),
                    Approver::Conversation,
                    None,
                )?;
                log(store, "published", item_kind, &id, "user_stated")?;
            }
            Ok(StateOutcome::Published { id })
        }
        None => {
            let id = ProposalId::make(&id)?;
            store.save_proposal(&Proposal {
                id: id.clone(),
                created_at: read_clock(),
                announced: false,
                item,
            })?;
            log(
                store,
                "proposed",
                item_kind,
                id.read_text(),
                "quote_not_found",
            )?;
            Ok(StateOutcome::Proposed { id })
        }
    }
}
