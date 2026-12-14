use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{ActionId, EntityId, FactId, KindId, RelationId, RuleId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Document { path: String },
    UserPrompt { session_id: String },
    Intent { spec_id: String },
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TaggedSource {
    Document { path: String },
    UserPrompt { session_id: String },
    Intent { spec_id: String },
}

#[derive(Serialize, Deserialize)]
enum CompactSource {
    Document(String),
    UserPrompt(String),
    Intent(String),
}

impl Serialize for Source {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            match self {
                Self::Document { path } => TaggedSource::Document { path: path.clone() },
                Self::UserPrompt { session_id } => TaggedSource::UserPrompt {
                    session_id: session_id.clone(),
                },
                Self::Intent { spec_id } => TaggedSource::Intent {
                    spec_id: spec_id.clone(),
                },
            }
            .serialize(serializer)
        } else {
            match self {
                Self::Document { path } => CompactSource::Document(path.clone()),
                Self::UserPrompt { session_id } => CompactSource::UserPrompt(session_id.clone()),
                Self::Intent { spec_id } => CompactSource::Intent(spec_id.clone()),
            }
            .serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            Ok(match TaggedSource::deserialize(deserializer)? {
                TaggedSource::Document { path } => Self::Document { path },
                TaggedSource::UserPrompt { session_id } => Self::UserPrompt { session_id },
                TaggedSource::Intent { spec_id } => Self::Intent { spec_id },
            })
        } else {
            Ok(match CompactSource::deserialize(deserializer)? {
                CompactSource::Document(path) => Self::Document { path },
                CompactSource::UserPrompt(session_id) => Self::UserPrompt { session_id },
                CompactSource::Intent(spec_id) => Self::Intent { spec_id },
            })
        }
    }
}

impl JsonSchema for Source {
    fn schema_name() -> Cow<'static, str> {
        "Source".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        TaggedSource::json_schema(generator)
    }
}

impl Source {
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Document { path } => path.clone(),
            Self::UserPrompt { session_id } => format!("user prompt in session {session_id}"),
            Self::Intent { spec_id } => format!("spec {spec_id}"),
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
    AgentProposed,
    SpecApproved,
}

impl Basis {
    #[must_use]
    pub fn read_text(self) -> &'static str {
        match self {
            Self::UserStated => "user_stated",
            Self::AgentProposed => "agent_proposed",
            Self::SpecApproved => "spec_approved",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Entity {
    pub id: EntityId,
    pub label: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub kinds: Vec<KindId>,
    #[serde(default)]
    pub anchors: Vec<String>,
    pub evidence: Evidence,
    #[serde(default)]
    pub merged_into: Option<EntityId>,
}

impl Entity {
    #[must_use]
    pub fn is_merged(&self) -> bool {
        self.merged_into.is_some()
    }

    pub fn list_names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.label.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Kind {
    pub id: KindId,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parent: Option<KindId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelationSchema {
    pub id: RelationId,
    pub predicate: String,
    pub from: KindId,
    pub to: KindId,
    #[serde(default)]
    pub inverse: Option<String>,
    #[serde(default)]
    pub forbidden: bool,
    #[serde(default)]
    pub description: String,
}

impl RelationSchema {
    pub fn make(predicate: &str, from: &KindId, to: &KindId) -> Result<Self, crate::ModelError> {
        Ok(Self {
            id: RelationId::make(&format!("{predicate} from {from} to {to}"))?,
            predicate: predicate.to_owned(),
            from: from.clone(),
            to: to.clone(),
            inverse: None,
            forbidden: false,
            description: String::new(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Frame {
    #[serde(default)]
    pub kinds: Vec<Kind>,
    #[serde(default)]
    pub relations: Vec<RelationSchema>,
}

#[must_use]
pub fn normalize_predicate(predicate: &str) -> String {
    crate::Slug::make(predicate)
        .map_or_else(|_| "related".to_owned(), |slug| slug.read_text().to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Triple {
    pub subject: EntityId,
    pub predicate: String,
    pub object: EntityId,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Constraint {
    Never,
    ParamNotIn {
        param: String,
        values: Vec<String>,
    },
    ParamIn {
        param: String,
        values: Vec<String>,
    },
    ParamIsKind {
        param: String,
        kinds: Vec<KindId>,
    },
    ParamHasRelation {
        param: String,
        predicate: String,
        target: EntityId,
    },
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TaggedConstraint {
    Never,
    ParamNotIn {
        param: String,
        values: Vec<String>,
    },
    ParamIn {
        param: String,
        values: Vec<String>,
    },
    ParamIsKind {
        param: String,
        kinds: Vec<KindId>,
    },
    ParamHasRelation {
        param: String,
        predicate: String,
        target: EntityId,
    },
}

#[derive(Serialize, Deserialize)]
enum CompactConstraint {
    Never,
    ParamNotIn(String, Vec<String>),
    ParamIn(String, Vec<String>),
    ParamIsKind(String, Vec<KindId>),
    ParamHasRelation(String, String, EntityId),
}

impl Serialize for Constraint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            match self {
                Self::Never => TaggedConstraint::Never,
                Self::ParamNotIn { param, values } => TaggedConstraint::ParamNotIn {
                    param: param.clone(),
                    values: values.clone(),
                },
                Self::ParamIn { param, values } => TaggedConstraint::ParamIn {
                    param: param.clone(),
                    values: values.clone(),
                },
                Self::ParamIsKind { param, kinds } => TaggedConstraint::ParamIsKind {
                    param: param.clone(),
                    kinds: kinds.clone(),
                },
                Self::ParamHasRelation {
                    param,
                    predicate,
                    target,
                } => TaggedConstraint::ParamHasRelation {
                    param: param.clone(),
                    predicate: predicate.clone(),
                    target: target.clone(),
                },
            }
            .serialize(serializer)
        } else {
            match self {
                Self::Never => CompactConstraint::Never,
                Self::ParamNotIn { param, values } => {
                    CompactConstraint::ParamNotIn(param.clone(), values.clone())
                }
                Self::ParamIn { param, values } => {
                    CompactConstraint::ParamIn(param.clone(), values.clone())
                }
                Self::ParamIsKind { param, kinds } => {
                    CompactConstraint::ParamIsKind(param.clone(), kinds.clone())
                }
                Self::ParamHasRelation {
                    param,
                    predicate,
                    target,
                } => CompactConstraint::ParamHasRelation(
                    param.clone(),
                    predicate.clone(),
                    target.clone(),
                ),
            }
            .serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            Ok(match TaggedConstraint::deserialize(deserializer)? {
                TaggedConstraint::Never => Self::Never,
                TaggedConstraint::ParamNotIn { param, values } => {
                    Self::ParamNotIn { param, values }
                }
                TaggedConstraint::ParamIn { param, values } => Self::ParamIn { param, values },
                TaggedConstraint::ParamIsKind { param, kinds } => {
                    Self::ParamIsKind { param, kinds }
                }
                TaggedConstraint::ParamHasRelation {
                    param,
                    predicate,
                    target,
                } => Self::ParamHasRelation {
                    param,
                    predicate,
                    target,
                },
            })
        } else {
            Ok(match CompactConstraint::deserialize(deserializer)? {
                CompactConstraint::Never => Self::Never,
                CompactConstraint::ParamNotIn(param, values) => Self::ParamNotIn { param, values },
                CompactConstraint::ParamIn(param, values) => Self::ParamIn { param, values },
                CompactConstraint::ParamIsKind(param, kinds) => Self::ParamIsKind { param, kinds },
                CompactConstraint::ParamHasRelation(param, predicate, target) => {
                    Self::ParamHasRelation {
                        param,
                        predicate,
                        target,
                    }
                }
            })
        }
    }
}

impl JsonSchema for Constraint {
    fn schema_name() -> Cow<'static, str> {
        "Constraint".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        TaggedConstraint::json_schema(generator)
    }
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleRecord {
    pub action: ActionDefinition,
    pub rule: Rule,
}
