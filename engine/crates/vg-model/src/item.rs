use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionId, ConceptId, FactId, RuleId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Document { path: String },
    UserPrompt { session_id: String },
}

impl Source {
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Document { path } => path.clone(),
            Self::UserPrompt { session_id } => format!("user prompt in session {session_id}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    pub source: Source,
    pub quote: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    UserStated,
    ModelExtracted,
}

impl Basis {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UserStated => "user_stated",
            Self::ModelExtracted => "model_extracted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Concept {
    pub id: ConceptId,
    pub label: String,
    pub aliases: Vec<String>,
    pub parent: Option<ConceptId>,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Relation {
    pub subject: ConceptId,
    pub predicate: String,
    pub object: ConceptId,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    pub id: FactId,
    pub statement: String,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActionDef {
    pub id: ActionId,
    pub label: String,
    pub tool: String,
    pub field: String,
    pub pattern: String,
    #[serde(default)]
    pub anywhere: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Constraint {
    Never,
    ParamNotIn { param: String, values: Vec<String> },
    ParamIn { param: String, values: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    pub id: RuleId,
    pub statement: String,
    pub action: ActionId,
    pub constraint: Constraint,
    pub evidence: Evidence,
    pub basis: Basis,
    #[serde(default)]
    pub blocked_example: String,
    #[serde(default)]
    pub allowed_example: String,
    #[serde(default)]
    pub also_allowed: Vec<String>,
    #[serde(default)]
    pub alternative: String,
}
