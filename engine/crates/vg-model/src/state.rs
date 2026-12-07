use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionDef, Fact, ProposalId, Rule};

/// Who approved a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Approver {
    /// A person ran `vg review approve` in a terminal.
    Terminal,
    /// The user answered in the conversation and Claude passed the answer on.
    Conversation,
}

/// Proof that a person approved a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Approval {
    /// The channel of the approval.
    pub by: Approver,
    /// Unix time of the approval in seconds.
    pub at: u64,
}

/// Proof that a quote is present in what the user wrote.
///
/// The store creates this after it found the quote in its own record of user prompts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedQuote {
    /// The session whose prompt holds the quote.
    pub session_id: String,
    /// The quote as given.
    pub quote: String,
}

/// Proof that an item passed the code checks of the filter stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeVerified(());

impl CodeVerified {
    /// Creates the proof. Only the filter stage of the build layer calls this.
    #[must_use]
    pub fn by_filter() -> Self {
        Self(())
    }
}

/// A published item. The verify layer accepts only this type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published<T>(T);

impl<T> Published<T> {
    /// Wraps an item read from the original files, which hold published items only.
    pub fn from_original(item: T) -> Self {
        Self(item)
    }

    /// Publishes an item the user stated.
    pub fn stated(item: T, _proof: &VerifiedQuote) -> Self {
        Self(item)
    }

    /// Publishes an item that passed the code checks.
    pub fn verified(item: T, _proof: CodeVerified) -> Self {
        Self(item)
    }

    /// The item.
    pub fn get(&self) -> &T {
        &self.0
    }

    /// Takes the item out.
    pub fn into_inner(self) -> T {
        self.0
    }
}

/// What a proposal asks to publish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
// Proposals are few and short-lived, so the size difference does not matter.
#[allow(clippy::large_enum_variant)]
pub enum ProposalItem {
    /// A rule together with the action definition it targets.
    Rule {
        /// The action definition.
        action: ActionDef,
        /// The rule.
        rule: Rule,
    },
    /// A fact.
    Fact {
        /// The fact.
        fact: Fact,
    },
}

/// An item waiting for a person's review. Stored as one JSON file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Proposal {
    /// Identifier, also the file name.
    pub id: ProposalId,
    /// Unix time of creation in seconds.
    pub created_at: u64,
    /// No longer used. Asking is remembered per session, not per proposal.
    #[serde(default)]
    pub announced: bool,
    /// The item.
    pub item: ProposalItem,
}

impl Proposal {
    /// Turns the proposal into a published item. This is the only way a
    /// model-extracted rule becomes usable for blocking.
    #[must_use]
    pub fn approve(self, _approval: &Approval) -> Published<ProposalItem> {
        Published(self.item)
    }

    /// One line that describes the proposal to a person.
    #[must_use]
    pub fn summary(&self) -> String {
        match &self.item {
            ProposalItem::Rule { rule, .. } => format!("rule: {}", rule.statement),
            ProposalItem::Fact { fact } => format!("fact: {}", fact.statement),
        }
    }
}
