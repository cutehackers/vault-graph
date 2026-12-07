use vg_model::{
    Approval, Approver, Basis, Evidence, Fact, FactId, Proposal, ProposalId, ProposalItem,
    Published, RuleDraft, Source,
};
use vg_store::{ChangeRecord, Store, now};

use crate::{BuildError, RuleTester, self_test, validate_rule};

pub(crate) fn log(
    store: &Store,
    event: &str,
    kind: &str,
    id: &str,
    reason: &str,
) -> Result<(), BuildError> {
    store.log_change(&ChangeRecord {
        at: now(),
        event: event.into(),
        kind: kind.into(),
        id: id.into(),
        reason: reason.into(),
    })?;
    Ok(())
}

fn kind(item: &ProposalItem) -> &'static str {
    match item {
        ProposalItem::Rule { .. } => "rule",
        ProposalItem::Fact { .. } => "fact",
    }
}

pub(crate) fn publish(store: &Store, item: Published<ProposalItem>) -> Result<(), BuildError> {
    match item.into_inner() {
        ProposalItem::Rule { action, rule } => {
            store.publish_rule(
                &Published::from_original(rule),
                &Published::from_original(action),
            )?;
        }
        ProposalItem::Fact { fact } => store.publish_fact(&Published::from_original(fact))?,
    }
    Ok(())
}

pub fn approve(store: &Store, id: &ProposalId, approval: Approval) -> Result<Proposal, BuildError> {
    let proposal = store.take_proposal(id)?;
    let reason = match approval.by {
        Approver::Terminal => "terminal",
        Approver::Conversation => "conversation",
    };
    let item_kind = kind(&proposal.item);
    if let Err(err) = publish(store, proposal.clone().approve(&approval)) {
        store.save_proposal(&proposal)?;
        return Err(err);
    }
    log(store, "approved", item_kind, id.as_str(), reason)?;
    Ok(proposal)
}

pub fn reject(store: &Store, id: &ProposalId) -> Result<Proposal, BuildError> {
    let proposal = store.take_proposal(id)?;
    log(
        store,
        "rejected",
        kind(&proposal.item),
        id.as_str(),
        "person",
    )?;
    Ok(proposal)
}

pub fn pending_to_ask(store: &Store, session_id: &str) -> Result<Vec<Proposal>, BuildError> {
    let pending = store.proposals()?;
    if pending.is_empty() || !store.mark_once(session_id, "asked")? {
        return Ok(Vec::new());
    }
    Ok(pending)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stated {
    Fact { statement: String, quote: String },
    Rule(Box<RuleDraft>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateOutcome {
    Published { id: String },
    Proposed { id: ProposalId },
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
    let session_id = proof
        .as_ref()
        .map_or_else(|| "unverified".to_owned(), |p| p.session_id.clone());
    let evidence = Evidence {
        source: Source::UserPrompt { session_id },
        quote,
    };

    let item = match stated {
        Stated::Fact { statement, .. } => ProposalItem::Fact {
            fact: Fact {
                id: FactId::new(&statement)?,
                statement,
                evidence,
            },
        },
        Stated::Rule(draft) => {
            let (action, rule) = draft.into_items(evidence, Basis::UserStated)?;
            validate_rule(&action, &rule)?;
            self_test(tester, &action, &rule)?;
            ProposalItem::Rule { action, rule }
        }
    };
    let (item_kind, id) = match &item {
        ProposalItem::Fact { fact } => ("fact", fact.id.to_string()),
        ProposalItem::Rule { rule, .. } => ("rule", rule.id.to_string()),
    };

    match proof {
        Some(proof) => {
            let ontology = store.load()?;
            let known = match &item {
                ProposalItem::Fact { fact } => ontology.facts.iter().any(|f| f.id == fact.id),
                ProposalItem::Rule { rule, .. } => ontology.rules.contains_key(&rule.id),
            };
            if !known {
                publish(store, Published::stated(item, &proof))?;
                log(store, "published", item_kind, &id, "user_stated")?;
            }
            Ok(StateOutcome::Published { id })
        }
        None => {
            let id = ProposalId::new(&id)?;
            store.save_proposal(&Proposal {
                id: id.clone(),
                created_at: now(),
                announced: false,
                item,
            })?;
            log(store, "proposed", item_kind, id.as_str(), "quote_not_found")?;
            Ok(StateOutcome::Proposed { id })
        }
    }
}
