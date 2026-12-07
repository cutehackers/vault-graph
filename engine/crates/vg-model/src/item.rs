use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionId, ConceptId, FactId, RuleId};

/// Where a piece of evidence comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A document, by path relative to the project folder.
    Document {
        /// Path of the document.
        path: String,
    },
    /// Something the user wrote in a Claude Code session.
    UserPrompt {
        /// The session the prompt belongs to.
        session_id: String,
    },
}

impl Source {
    /// A short text form used in Turtle annotations and messages.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Document { path } => path.clone(),
            Self::UserPrompt { session_id } => format!("user prompt in session {session_id}"),
        }
    }
}

/// A source and the exact words taken from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    /// Where the quote comes from.
    pub source: Source,
    /// The quoted words.
    pub quote: String,
}

/// How an item came to exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// The user stated it in the conversation.
    UserStated,
    /// A model extracted it from a document.
    ModelExtracted,
}

impl Basis {
    /// The text written into Turtle annotations.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UserStated => "user_stated",
            Self::ModelExtracted => "model_extracted",
        }
    }
}

/// A concept of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Concept {
    /// Identifier.
    pub id: ConceptId,
    /// Preferred name.
    pub label: String,
    /// Other names with the same meaning.
    pub aliases: Vec<String>,
    /// The broader concept, when known.
    pub parent: Option<ConceptId>,
    /// Where the concept was found.
    pub evidence: Evidence,
}

/// A relation between two concepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Relation {
    /// The concept the relation starts from.
    pub subject: ConceptId,
    /// The name of the relation.
    pub predicate: String,
    /// The concept the relation points to.
    pub object: ConceptId,
    /// Where the relation was found.
    pub evidence: Evidence,
}

/// A fact about the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fact {
    /// Identifier.
    pub id: FactId,
    /// The fact as one sentence.
    pub statement: String,
    /// Where the fact comes from.
    pub evidence: Evidence,
}

/// States which tool calls count as one action of the ontology.
///
/// A tool call is this action when its tool name equals `tool` and the text in
/// the input field `field` matches `pattern`. Named groups of the pattern
/// become the parameters of the action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActionDef {
    /// Identifier.
    pub id: ActionId,
    /// Human readable name.
    pub label: String,
    /// Claude Code tool name, for example `Bash`.
    pub tool: String,
    /// Name of the input field that holds the text to match, for example `command`.
    pub field: String,
    /// Regular expression with named groups.
    pub pattern: String,
    /// For the `command` of `Bash` the pattern counts only where a command
    /// starts, so text that merely mentions the command does not match. Set
    /// this to match anywhere in the text instead. Other tools always match anywhere.
    #[serde(default)]
    pub anywhere: bool,
}

/// What a rule demands of its target action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Constraint {
    /// The action is always forbidden.
    Never,
    /// The action is forbidden when the parameter has one of the values.
    ParamNotIn {
        /// Parameter name: a named group of the action pattern.
        param: String,
        /// The forbidden values.
        values: Vec<String>,
    },
    /// The action is allowed only when the parameter has one of the values.
    ParamIn {
        /// Parameter name: a named group of the action pattern.
        param: String,
        /// The allowed values.
        values: Vec<String>,
    },
}

/// A rule that can block an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    /// Identifier.
    pub id: RuleId,
    /// The rule as one sentence.
    pub statement: String,
    /// The action the rule is about.
    pub action: ActionId,
    /// What the rule demands.
    pub constraint: Constraint,
    /// Where the rule comes from.
    pub evidence: Evidence,
    /// How the rule came to exist.
    pub basis: Basis,
    /// Text of the action's input field that the rule must block. Empty when unknown.
    #[serde(default)]
    pub blocked_example: String,
    /// Text of the action's input field that the rule must let pass. Empty when unknown.
    #[serde(default)]
    pub allowed_example: String,
    /// More texts the rule must let pass: calls it once blocked by mistake.
    #[serde(default)]
    pub also_allowed: Vec<String>,
    /// What to do instead, as one sentence for Claude. Empty when unknown.
    #[serde(default)]
    pub alternative: String,
}
