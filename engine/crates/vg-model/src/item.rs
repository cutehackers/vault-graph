use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionId, FactId, KindId, RelationId, RuleId, TermId};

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
    pub fn read_text(self) -> &'static str {
        match self {
            Self::UserStated => "user_stated",
            Self::ModelExtracted => "model_extracted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Term {
    pub id: TermId,
    pub label: String,
    pub aliases: Vec<String>,
    pub parent: Option<TermId>,
    #[serde(default)]
    pub kind: Option<KindId>,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Kind {
    pub id: KindId,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelationDefinition {
    pub id: RelationId,
    pub predicate: String,
    pub from: KindId,
    pub to: KindId,
    #[serde(default)]
    pub description: String,
}

impl RelationDefinition {
    pub fn make(predicate: &str, from: &KindId, to: &KindId) -> Result<Self, crate::ModelError> {
        Ok(Self {
            id: RelationId::make(&format!("{predicate} from {from} to {to}"))?,
            predicate: predicate.to_owned(),
            from: from.clone(),
            to: to.clone(),
            description: String::new(),
        })
    }
}

#[must_use]
pub fn normalize_predicate(predicate: &str) -> String {
    crate::Slug::make(predicate)
        .map_or_else(|_| "related".to_owned(), |slug| slug.read_text().to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Triple {
    pub subject: TermId,
    pub predicate: String,
    pub object: TermId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    pub id: FactId,
    pub statement: String,
    pub evidence: Evidence,
    #[serde(default)]
    pub triple: Option<Triple>,
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub supersedes: Option<FactId>,
    #[serde(default)]
    pub confirmed: bool,
}

impl Fact {
    pub fn wrap_stated(statement: &str, evidence: Evidence) -> Result<Self, crate::ModelError> {
        Ok(Self {
            id: FactId::make(statement)?,
            statement: statement.to_owned(),
            evidence,
            triple: None,
            valid_from: None,
            supersedes: None,
            confirmed: false,
        })
    }

    pub fn make_from_triple(
        triple: Triple,
        statement: String,
        evidence: Evidence,
    ) -> Result<Self, crate::ModelError> {
        Ok(Self {
            id: FactId::make_for_triple(&triple)?,
            statement,
            evidence,
            triple: Some(triple),
            valid_from: None,
            supersedes: None,
            confirmed: false,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActionDefinition {
    pub id: ActionId,
    pub label: String,
    pub tool: String,
    pub field: String,
    pub pattern: String,
    #[serde(default)]
    pub anywhere: bool,
    #[serde(default)]
    pub exceptions: Vec<String>,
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
