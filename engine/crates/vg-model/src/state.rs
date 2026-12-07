use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::{ActionDef, ConceptId, Fact, Kind, KindId, ProposalId, RelationDef, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Approver {
    Terminal,
    Conversation,
    Viewer,
}

impl Approver {
    #[must_use]
    pub fn as_str(self) -> &'static str {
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
    Rule {
        action: ActionDef,
        rule: Rule,
    },
    Fact {
        fact: Fact,
    },
    Kind {
        proposed: Kind,
        members: Vec<ConceptId>,
        examples: Vec<String>,
    },
    RelationDef {
        definition: RelationDef,
        examples: Vec<String>,
        seen: usize,
    },
    KindChoice {
        concept: ConceptId,
        label: String,
        by_embedding: Option<KindId>,
        by_model: Option<KindId>,
    },
}

impl ProposalItem {
    #[must_use]
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Rule { .. } => "rule",
            Self::Fact { .. } => "fact",
            Self::Kind { .. } => "kind",
            Self::RelationDef { .. } => "relation_definition",
            Self::KindChoice { .. } => "kind_choice",
        }
    }

    #[must_use]
    pub fn can_block(&self) -> bool {
        matches!(self, Self::Rule { .. })
    }

    #[must_use]
    pub fn in_a_batch(&self) -> bool {
        matches!(
            self,
            Self::Kind { .. } | Self::RelationDef { .. } | Self::KindChoice { .. }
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
    pub fn summary(&self) -> String {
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
            ProposalItem::RelationDef {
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
                    "kind of {label}: the large model says {}, bge-m3 says {}",
                    name(by_model),
                    name(by_embedding)
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultNode {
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
    pub mentions: Vec<ConceptId>,
    pub modified: u64,
    pub size: u64,
}

impl VaultNode {
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}:{}", self.vault, self.path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VaultCache {
    #[serde(default)]
    pub terms: String,
    #[serde(default)]
    pub nodes: Vec<VaultNode>,
}
