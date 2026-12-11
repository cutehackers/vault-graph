use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, BTreeSet};

use crate::{ActionDefinition, Fact, Kind, KindId, ProposalId, RelationDefinition, Rule, TermId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Approver {
    Terminal,
    Conversation,
    Viewer,
}

impl Approver {
    #[must_use]
    pub fn read_text(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Conversation => "conversation",
            Self::Viewer => "viewer",
        }
    }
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
    pub fn make_by_filter() -> Self {
        Self(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published<T>(T);

impl<T> Published<T> {
    pub fn wrap_original(item: T) -> Self {
        Self(item)
    }

    pub fn wrap_stated(item: T, _proof: &VerifiedQuote) -> Self {
        Self(item)
    }

    pub fn wrap_verified(item: T, _proof: CodeVerified) -> Self {
        Self(item)
    }

    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn take_inner(self) -> T {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ProposalItem {
    Rule {
        action: ActionDefinition,
        rule: Rule,
    },
    Fact {
        fact: Fact,
    },
    Kind {
        proposed: Kind,
        members: Vec<TermId>,
        examples: Vec<String>,
    },
    RelationDefinition {
        definition: RelationDefinition,
        examples: Vec<String>,
        seen: usize,
    },
    KindChoice {
        term: TermId,
        label: String,
        by_embedding: Option<KindId>,
        by_model: Option<KindId>,
    },
}

impl ProposalItem {
    #[must_use]
    pub fn name_kind(&self) -> &'static str {
        match self {
            Self::Rule { .. } => "rule",
            Self::Fact { .. } => "fact",
            Self::Kind { .. } => "kind",
            Self::RelationDefinition { .. } => "relation_definition",
            Self::KindChoice { .. } => "kind_choice",
        }
    }

    #[must_use]
    pub fn is_blocking(&self) -> bool {
        matches!(self, Self::Rule { .. })
    }

    #[must_use]
    pub fn is_in_a_batch(&self) -> bool {
        matches!(
            self,
            Self::Kind { .. } | Self::RelationDefinition { .. } | Self::KindChoice { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeldFact {
    pub fact: Fact,
    pub reason: String,
    pub reversed: bool,
    pub held_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgment {
    pub at: u64,
    pub by: Approver,
    pub action: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettledLinks {
    pub detail: BTreeSet<(String, String)>,
    pub waiting: BTreeSet<(String, String)>,
}

pub const EXAMPLES_SHOWN: usize = 3;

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
    pub fn summarize(&self) -> String {
        match &self.item {
            ProposalItem::Rule { rule, .. } => format!("rule: {}", rule.statement),
            ProposalItem::Fact { fact } => format!("fact: {}", fact.statement),
            ProposalItem::Kind {
                proposed, examples, ..
            } => {
                let shown: Vec<&str> = examples
                    .iter()
                    .take(EXAMPLES_SHOWN)
                    .map(String::as_str)
                    .collect();
                let more = examples.len().saturating_sub(EXAMPLES_SHOWN);
                format!(
                    "kind {}: {} e.g. {}{}",
                    proposed.label,
                    proposed.description,
                    shown.join(", "),
                    if more > 0 {
                        format!(" (+{more} more)")
                    } else {
                        String::new()
                    }
                )
            }
            ProposalItem::RelationDefinition {
                definition,
                examples,
                seen,
            } => format!(
                "relation {}: {} -> {} (seen {seen}) e.g. {}",
                definition.predicate,
                definition.from,
                definition.to,
                examples.join("; ")
            ),
            ProposalItem::KindChoice {
                label,
                by_embedding,
                by_model,
                ..
            } => {
                let name = |kind: &Option<KindId>| {
                    kind.as_ref()
                        .map_or_else(|| "none".to_owned(), ToString::to_string)
                };
                format!(
                    "kind of {label}: the large model says {}, the embedding model says {}",
                    name(by_model),
                    name(by_embedding)
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultPage {
    pub vault: String,
    pub path: String,
    pub title: String,
    pub kind: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub mentions: Vec<TermId>,
    #[serde(default)]
    pub described: Vec<TermId>,
    #[serde(default)]
    pub described_with: String,
    pub modified: u64,
    pub size: u64,
}

impl VaultPage {
    #[must_use]
    pub fn make_key(&self) -> String {
        format!("{}:{}", self.vault, self.path)
    }

    pub fn list_linked(&self) -> impl Iterator<Item = &TermId> {
        self.mentions.iter().chain(&self.described)
    }

    #[must_use]
    pub fn is_linked(&self) -> bool {
        !self.mentions.is_empty() || !self.described.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VaultCache {
    #[serde(default)]
    pub terms: String,
    #[serde(default)]
    pub pages: Vec<VaultPage>,
}
