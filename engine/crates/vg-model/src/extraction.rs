use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionDef, ActionId, Basis, Constraint, Evidence, ModelError, Rule, RuleId};

/// A concept as the generative model returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExtractedConcept {
    /// Preferred name, as written in the text.
    pub name: String,
    /// Other names in the text with the same meaning, for example the English or Korean form.
    pub aliases: Vec<String>,
    /// Name of the broader concept, or an empty string.
    pub parent: String,
    /// Exact words copied from the text that show the concept.
    pub quote: String,
}

/// A relation as the generative model returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExtractedRelation {
    /// Name of the concept the relation starts from.
    pub subject: String,
    /// Short name of the relation, for example `uses`.
    pub predicate: String,
    /// Name of the concept the relation points to.
    pub object: String,
    /// Exact words copied from the text that show the relation.
    pub quote: String,
}

/// The kind of constraint in a rule draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintKind {
    /// The action is always forbidden.
    Never,
    /// The action is forbidden when the parameter has one of the values.
    ParamNotIn,
    /// The action is allowed only when the parameter has one of the values.
    ParamIn,
}

/// A rule with its action, in the flat form a model or Claude writes.
///
/// The same type is the rule part of [`Extraction`] and the rule input of the
/// MCP tool `vg_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleDraft {
    /// The rule as one sentence.
    pub statement: String,
    /// Exact words copied from the text that state the rule.
    pub quote: String,
    /// Short name of the action the rule is about, for example `git push`.
    pub action_name: String,
    /// Claude Code tool that performs the action: `Bash`, `Edit`, `Write` or another tool name.
    pub tool: String,
    /// Input field of the tool that holds the text to match: `command` for Bash, `file_path` for Edit and Write.
    pub field: String,
    /// Regular expression (Rust regex syntax) that matches the text of that field when the call is this action. Use named groups such as `(?P<branch>\S+)` for parameters.
    pub pattern: String,
    /// The kind of constraint.
    pub constraint: ConstraintKind,
    /// Parameter the constraint is about: a named group of `pattern`. Empty for `never`.
    pub param: String,
    /// Values of the parameter. Empty for `never`.
    pub values: Vec<String>,
    /// One realistic content of `field` that the rule must block.
    pub blocked_example: String,
    /// One realistic content of `field` that is similar but must stay allowed. Empty when there is none.
    pub allowed_example: String,
    /// What to do instead of the forbidden action, as one sentence taken from the text. Empty when the text names none.
    pub alternative: String,
    /// Match the pattern anywhere in the text, not only where a command starts.
    /// Not part of what a model writes.
    #[serde(default)]
    #[schemars(skip)]
    pub anywhere: bool,
}

impl RuleDraft {
    /// Turns the draft into an action definition and a rule.
    ///
    /// This checks the structure only. The build layer checks the pattern.
    ///
    /// # Errors
    /// Fails when a name is unusable as an identifier or the constraint is incomplete.
    pub fn into_items(
        self,
        evidence: Evidence,
        basis: Basis,
    ) -> Result<(ActionDef, Rule), ModelError> {
        let action_id = ActionId::new(&self.action_name)?;
        let constraint = match self.constraint {
            ConstraintKind::Never => Constraint::Never,
            ConstraintKind::ParamNotIn => {
                if self.param.is_empty() || self.values.is_empty() {
                    return Err(ModelError::IncompleteConstraint {
                        kind: "param_not_in",
                    });
                }
                Constraint::ParamNotIn {
                    param: self.param,
                    values: self.values,
                }
            }
            ConstraintKind::ParamIn => {
                if self.param.is_empty() || self.values.is_empty() {
                    return Err(ModelError::IncompleteConstraint { kind: "param_in" });
                }
                Constraint::ParamIn {
                    param: self.param,
                    values: self.values,
                }
            }
        };
        let action = ActionDef {
            id: action_id.clone(),
            label: self.action_name,
            tool: self.tool,
            field: self.field,
            pattern: self.pattern,
            anywhere: self.anywhere,
        };
        let rule = Rule {
            id: RuleId::new(&self.statement)?,
            statement: self.statement,
            action: action_id,
            constraint,
            evidence,
            basis,
            blocked_example: self.blocked_example,
            allowed_example: self.allowed_example,
            also_allowed: Vec::new(),
            alternative: self.alternative,
        };
        Ok((action, rule))
    }
}

/// Everything the generative model returns for one chunk.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Extraction {
    /// Concepts found in the chunk.
    pub concepts: Vec<ExtractedConcept>,
    /// Relations between those concepts.
    pub relations: Vec<ExtractedRelation>,
    /// Rules that forbid or restrict an action.
    pub rules: Vec<RuleDraft>,
}

/// The JSON schema of [`Extraction`], generated from the type.
#[must_use]
pub fn extraction_schema() -> serde_json::Value {
    let schema = schemars::schema_for!(Extraction);
    serde_json::Value::from(schema)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn draft(kind: ConstraintKind) -> RuleDraft {
        RuleDraft {
            statement: "Never force push to main".into(),
            quote: "never force push to main".into(),
            action_name: "git force push".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"git push --force \S+ (?P<branch>\S+)".into(),
            constraint: kind,
            param: "branch".into(),
            values: vec!["main".into()],
            blocked_example: "git push --force origin main".into(),
            allowed_example: "git push --force origin dev".into(),
            alternative: String::new(),
            anywhere: false,
        }
    }

    fn evidence() -> Evidence {
        Evidence {
            source: Source::Document {
                path: "a.md".into(),
            },
            quote: "q".into(),
        }
    }

    #[test]
    fn draft_becomes_action_and_rule() {
        let (action, rule) = draft(ConstraintKind::ParamNotIn)
            .into_items(evidence(), Basis::ModelExtracted)
            .unwrap();
        assert_eq!(action.id.as_str(), "git-force-push");
        assert_eq!(rule.action, action.id);
        assert_eq!(
            rule.constraint,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()]
            }
        );
    }

    #[test]
    fn draft_without_values_is_rejected() {
        let mut d = draft(ConstraintKind::ParamIn);
        d.values.clear();
        assert!(d.into_items(evidence(), Basis::ModelExtracted).is_err());
    }

    #[test]
    fn schema_lists_the_three_parts() {
        let schema = extraction_schema();
        let props = &schema["properties"];
        assert!(props["concepts"].is_object());
        assert!(props["relations"].is_object());
        assert!(props["rules"].is_object());
    }
}
