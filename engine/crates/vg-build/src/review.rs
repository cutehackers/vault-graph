use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use vg_model::{
    Approval, Approver, Basis, Evidence, Fact, Judgment, KindId, Proposal, ProposalId,
    ProposalItem, Published, RuleDraft, Source,
};
use vg_store::{ChangeRecord, Store, format_date, read_clock};

use crate::frame::{propose_definitions, settle_facts};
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

pub fn list_batch(store: &Store) -> Result<Vec<Proposal>, BuildError> {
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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct ShownBatch {
    shown_at: u64,
    ids: Vec<ProposalId>,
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

pub fn show_batch(store: &Store) -> Result<Vec<Proposal>, BuildError> {
    let entries = list_batch(store)?;
    let ids: Vec<ProposalId> = entries.iter().map(|proposal| proposal.id.clone()).collect();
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchDecision {
    pub except: Vec<usize>,
    pub choose: Vec<(usize, Option<KindId>)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatchOutcome {
    pub approved: Vec<String>,
    pub rejected: Vec<String>,
    pub failed: Vec<String>,
}

pub fn approve_batch(
    store: &Store,
    approval: Approval,
    decision: &BatchDecision,
) -> Result<BatchOutcome, BuildError> {
    let shown = read_shown_batch(store)?.ids;
    if shown.is_empty() {
        return Err(BuildError::Invalid(
            "no list was shown yet, so the numbers mean nothing. Show the list first".into(),
        ));
    }
    let named = decision
        .except
        .iter()
        .chain(decision.choose.iter().map(|(number, _)| number));
    if let Some(wrong) = named
        .clone()
        .find(|number| **number == 0 || **number > shown.len())
    {
        return Err(BuildError::Invalid(format!(
            "there is no number {wrong}. The list has {} entries",
            shown.len()
        )));
    }
    let mut outcome = BatchOutcome::default();
    for (index, id) in shown.iter().enumerate() {
        let number = index + 1;
        let Ok(proposal) = store.read_proposal(id) else {
            continue;
        };
        if decision.except.contains(&number) {
            reject(store, id, approval.by)?;
            outcome.rejected.push(proposal.summarize());
            continue;
        }
        let chosen = decision
            .choose
            .iter()
            .find(|(wanted, _)| *wanted == number)
            .map(|(_, kind)| kind);
        match approve_with(store, id, approval, chosen) {
            Ok(done) => outcome.approved.push(done.summarize()),
            Err(err) => outcome
                .failed
                .push(format!("{}: {err}", proposal.summarize())),
        }
    }
    remember_batch(store, &ShownBatch::default())?;
    Ok(outcome)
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
