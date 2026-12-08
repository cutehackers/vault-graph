use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ActionDefinition, ActionId, Basis, Constraint, Evidence, ModelError, Rule, RuleId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A term as the generative model returns it.")]
pub struct ExtractedTerm {
    #[schemars(description = "Preferred name, as written in the text.")]
    pub name: String,
    #[schemars(
        description = "Other names in the text with the same meaning, for example the English or Korean form."
    )]
    pub aliases: Vec<String>,
    #[schemars(description = "Name of the broader term, or an empty string.")]
    pub parent: String,
    #[schemars(description = "Exact words copied from the text that show the term.")]
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A relation as the generative model returns it.")]
pub struct ExtractedRelation {
    #[schemars(description = "Name of the term the relation starts from.")]
    pub subject: String,
    #[schemars(description = "Short name of the relation, for example `uses`.")]
    pub predicate: String,
    #[schemars(description = "Name of the term the relation points to.")]
    pub object: String,
    #[schemars(description = "Exact words copied from the text that show the relation.")]
    pub quote: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(description = "The kind of constraint in a rule draft.")]
pub enum ConstraintKind {
    #[schemars(description = "The action is always forbidden.")]
    Never,
    #[schemars(description = "The action is forbidden when the parameter has one of the values.")]
    ParamNotIn,
    #[schemars(
        description = "The action is allowed only when the parameter has one of the values."
    )]
    ParamIn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "A rule with its action, in the flat form a model or Claude writes.\n\nThe same type is the rule part of [`Extraction`] and the rule input of the\nMCP tool `vg_state`."
)]
pub struct RuleDraft {
    #[schemars(description = "The rule as one sentence.")]
    pub statement: String,
    #[schemars(description = "Exact words copied from the text that state the rule.")]
    pub quote: String,
    #[schemars(
        description = "Short name of the action the rule is about, for example `git push`."
    )]
    pub action_name: String,
    #[schemars(
        description = "Claude Code tool that performs the action: `Bash`, `Edit`, `Write` or another tool name."
    )]
    pub tool: String,
    #[schemars(
        description = "Input field of the tool that holds the text to match: `command` for Bash, `file_path` for Edit and Write."
    )]
    pub field: String,
    #[schemars(
        description = r#"Regular expression (Rust regex syntax) that matches the text of that field when the call is this action. Use named groups such as `(?P<branch>\S+)` for parameters. Write `\s+` between words. Match every usual spelling of an option, such as `(?:--force|-f)`, and do not rely on the order of options when the command takes them in any order. Do not use `.*`, which reaches into the next command of the line: use `[^;&|]*`."#
    )]
    pub pattern: String,
    #[schemars(description = "The kind of constraint.")]
    pub constraint: ConstraintKind,
    #[schemars(
        description = "Parameter the constraint is about: a named group of `pattern`. Empty for `never`."
    )]
    pub param: String,
    #[schemars(description = "Values of the parameter. Empty for `never`.")]
    pub values: Vec<String>,
    #[schemars(description = "One realistic content of `field` that the rule must block.")]
    pub blocked_example: String,
    #[schemars(
        description = "One realistic content of `field` that is similar but must stay allowed. Empty when there is none."
    )]
    pub allowed_example: String,
    #[schemars(
        description = "What to do instead of the forbidden action, as one sentence taken from the text. Empty when the text names none."
    )]
    pub alternative: String,
    #[serde(default)]
    #[schemars(skip)]
    pub anywhere: bool,
}

impl RuleDraft {
    pub fn take_items(
        self,
        evidence: Evidence,
        basis: Basis,
    ) -> Result<(ActionDefinition, Rule), ModelError> {
        let action_id = ActionId::make(&self.action_name)?;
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
        let action = ActionDefinition {
            id: action_id.clone(),
            label: self.action_name,
            tool: self.tool,
            field: self.field,
            pattern: self.pattern,
            anywhere: self.anywhere,
            exceptions: Vec::new(),
        };
        let rule = Rule {
            id: RuleId::make(&self.statement)?,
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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "Everything the generative model returns for one chunk.")]
pub struct Extraction {
    #[schemars(description = "Terms found in the chunk.")]
    pub terms: Vec<ExtractedTerm>,
    #[schemars(description = "Relations between those terms.")]
    pub relations: Vec<ExtractedRelation>,
    #[schemars(description = "Rules that forbid or restrict an action.")]
    pub rules: Vec<RuleDraft>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "The terms and relations the generative model returns for one chunk.")]
pub struct GraphExtraction {
    #[schemars(description = "Terms found in the chunk.")]
    pub terms: Vec<ExtractedTerm>,
    #[schemars(description = "Relations between those terms.")]
    pub relations: Vec<ExtractedRelation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "The rules the generative model returns for one chunk.")]
pub struct RuleExtraction {
    #[schemars(description = "Rules that forbid or restrict an action.")]
    pub rules: Vec<RuleDraft>,
}

#[must_use]
pub fn make_graph_schema() -> serde_json::Value {
    serde_json::Value::from(schemars::schema_for!(GraphExtraction))
}

#[must_use]
pub fn make_rule_schema() -> serde_json::Value {
    serde_json::Value::from(schemars::schema_for!(RuleExtraction))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    #[test]
    fn the_schema_asks_for_terms_before_the_relations_that_use_them() {
        let schema = make_graph_schema();
        let asked: Vec<&String> = schema["properties"]
            .as_object()
            .map(|properties| properties.keys().collect())
            .unwrap_or_default();
        assert_eq!(asked, ["terms", "relations"]);
    }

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

    fn make_evidence() -> Evidence {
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
            .take_items(make_evidence(), Basis::ModelExtracted)
            .unwrap();
        assert_eq!(action.id.read_text(), "git-force-push");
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
        assert!(
            d.take_items(make_evidence(), Basis::ModelExtracted)
                .is_err()
        );
    }

    #[test]
    fn the_graph_schema_and_the_rule_schema_share_no_part() {
        let graph = make_graph_schema();
        let rules = make_rule_schema();
        assert!(graph["properties"]["terms"].is_object());
        assert!(graph["properties"]["relations"].is_object());
        assert!(graph["properties"]["rules"].is_null());
        assert!(rules["properties"]["rules"].is_object());
        assert!(rules["properties"]["terms"].is_null());
    }
}
