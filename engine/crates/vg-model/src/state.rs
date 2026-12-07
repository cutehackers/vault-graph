use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionDef, Fact, ProposalId, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Approver {
    Terminal,
    Conversation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Approval {
    pub by: Approver,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedQuote {
    pub session_id: String,
    pub quote: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeVerified(());

impl CodeVerified {
    #[must_use]
    pub fn by_filter() -> Self {
        Self(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published<T>(T);

impl<T> Published<T> {
    pub fn from_original(item: T) -> Self {
        Self(item)
    }

    pub fn stated(item: T, _proof: &VerifiedQuote) -> Self {
        Self(item)
    }

    pub fn verified(item: T, _proof: CodeVerified) -> Self {
        Self(item)
    }

    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ProposalItem {
    Rule { action: ActionDef, rule: Rule },
    Fact { fact: Fact },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Proposal {
    pub id: ProposalId,
    pub created_at: u64,
    #[serde(default)]
    pub announced: bool,
    pub item: ProposalItem,
}

impl Proposal {
    #[must_use]
    pub fn approve(self, _approval: &Approval) -> Published<ProposalItem> {
        Published(self.item)
    }

    #[must_use]
    pub fn summary(&self) -> String {
        match &self.item {
            ProposalItem::Rule { rule, .. } => format!("rule: {}", rule.statement),
            ProposalItem::Fact { fact } => format!("fact: {}", fact.statement),
        }
    }
}
