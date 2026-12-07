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

/// Approves a pending proposal: the item moves from the review queue to the
/// originals and the change is logged.
///
/// # Errors
/// Fails when no proposal has this id or the store fails.
pub fn approve(store: &Store, id: &ProposalId, approval: Approval) -> Result<Proposal, BuildError> {
    let proposal = store.take_proposal(id)?;
    let reason = match approval.by {
        Approver::Terminal => "terminal",
        Approver::Conversation => "conversation",
    };
    let item_kind = kind(&proposal.item);
    if let Err(err) = publish(store, proposal.clone().approve(&approval)) {
        // Put the proposal back so a failed write does not lose it.
        store.save_proposal(&proposal)?;
        return Err(err);
    }
    log(store, "approved", item_kind, id.as_str(), reason)?;
    Ok(proposal)
}

/// Rejects a pending proposal: it leaves the review queue and nothing is published.
///
/// # Errors
/// Fails when no proposal has this id or the store fails.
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

/// Returns the pending proposals when this session has not been asked about
/// the review queue yet, and remembers that it now has. Every later call for
/// the same session returns nothing. The Stop hook calls this, so a session
/// is asked at most once.
///
/// # Errors
/// Fails when the store fails.
pub fn pending_to_ask(store: &Store, session_id: &str) -> Result<Vec<Proposal>, BuildError> {
    let pending = store.proposals()?;
    if pending.is_empty() || !store.mark_once(session_id, "asked")? {
        return Ok(Vec::new());
    }
    Ok(pending)
}

/// Something the user stated in the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stated {
    /// A fact.
    Fact {
        /// The fact as one sentence.
        statement: String,
        /// The user's words that state it.
        quote: String,
    },
    /// A rule. The draft carries the user's words in its `quote`.
    Rule(Box<RuleDraft>),
}

/// What happened to a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateOutcome {
    /// The quote was found in the recorded user prompts, so the item was published.
    Published {
        /// Identifier of the published item.
        id: String,
    },
    /// The quote was not found, so the item waits in the review queue.
    Proposed {
        /// Identifier of the proposal.
        id: ProposalId,
    },
}

/// Publishes what the user stated, or queues it when the engine cannot find
/// the quote in its own record of user prompts. A rule must pass its
/// self-test first, so a rule that blocks nothing is refused with the reason.
///
/// # Errors
/// Fails when the item is not usable or the store fails.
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
