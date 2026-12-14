use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    ActionDefinition, ActionId, Basis, Constraint, EntityId, Evidence, KindId, ModelError, Rule,
    RuleId,
};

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
    #[schemars(
        description = "The action is forbidden when the parameter resolves to an entity belonging to any of the kinds (including inferred parent kinds)."
    )]
    ParamIsKind,
    #[schemars(
        description = "The action is forbidden when the parameter resolves to an entity having the named relation to `target`."
    )]
    ParamHasRelation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "A rule with its action, in the flat form an agent submits to vg_propose or vg_state."
)]
pub struct RuleDraft {
    #[schemars(description = "The rule as one sentence.")]
    pub statement: String,
    #[schemars(description = "Exact words copied from the source document or user message.")]
    pub quote: String,
    #[serde(default)]
    #[schemars(description = "Relative path of the source document when proposed from a file.")]
    pub source_path: String,
    #[schemars(
        description = "Short name of the action the rule is about, for example `git push`."
    )]
    pub action_name: String,
    #[schemars(
        description = "Tool that performs the action: `Bash`, `Edit`, `Write` or another tool name."
    )]
    pub tool: String,
    #[schemars(
        description = "Input field of the tool that holds the text to match: `command` for Bash, `file_path` for Edit and Write."
    )]
    pub field: String,
    #[schemars(
        description = r#"Regular expression (Rust regex syntax) that matches the text of that field when the call is this action. Use named groups such as `(?P<branch>\S+)` for parameters."#
    )]
    pub pattern: String,
    #[schemars(description = "The kind of constraint.")]
    pub constraint: ConstraintKind,
    #[serde(default)]
    #[schemars(
        description = "Parameter the constraint is about: a named group of `pattern`. Empty for `never`."
    )]
    pub param: String,
    #[serde(default)]
    #[schemars(
        description = "Values of the parameter (or kind names for `param_is_kind`). Empty for `never` and `param_has_relation`."
    )]
    pub values: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Relation predicate for `param_has_relation`.")]
    pub predicate: String,
    #[serde(default)]
    #[schemars(description = "Target entity id or name for `param_has_relation`.")]
    pub target: String,
    #[schemars(description = "One realistic content of `field` that the rule must block.")]
    pub blocked_example: String,
    #[serde(default)]
    #[schemars(
        description = "One realistic content of `field` that is similar but must stay allowed. Empty when there is none."
    )]
    pub allowed_example: String,
    #[serde(default)]
    #[schemars(
        description = "What to do instead of the forbidden action, as one sentence. Empty when none."
    )]
    pub alternative: String,
    #[serde(default)]
    #[schemars(
        description = "False matches only where a shell command starts; true matches anywhere in the text."
    )]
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
            ConstraintKind::ParamIsKind => {
                if self.param.is_empty() || self.values.is_empty() {
                    return Err(ModelError::IncompleteConstraint {
                        kind: "param_is_kind",
                    });
                }
                let kinds: Result<Vec<KindId>, _> = self
                    .values
                    .iter()
                    .map(|value| KindId::make(value))
                    .collect();
                Constraint::ParamIsKind {
                    param: self.param,
                    kinds: kinds?,
                }
            }
            ConstraintKind::ParamHasRelation => {
                if self.param.is_empty()
                    || self.predicate.trim().is_empty()
                    || self.target.trim().is_empty()
                {
                    return Err(ModelError::IncompleteConstraint {
                        kind: "param_has_relation",
                    });
                }
                Constraint::ParamHasRelation {
                    param: self.param,
                    predicate: self.predicate.trim().to_owned(),
                    target: EntityId::make(&self.target)?,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "An entity proposed by a coding agent from project documents or code.")]
pub struct ProposedEntity {
    #[schemars(description = "Preferred display name of the entity.")]
    pub label: String,
    #[serde(default)]
    #[schemars(description = "Alternative spellings, translations, or symbol names.")]
    pub aliases: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Kind ids or labels this entity belongs to.")]
    pub kinds: Vec<String>,
    #[serde(default)]
    #[schemars(
        description = "Code anchors such as `src/refund.rs#RefundRequest` or `src/refund.rs`."
    )]
    pub anchors: Vec<String>,
    #[schemars(description = "Relative path of the project file supporting this entity.")]
    pub source_path: String,
    #[schemars(description = "Exact quote copied from `source_path`.")]
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A kind (category) proposed for frame.toml.")]
pub struct ProposedKind {
    #[schemars(description = "Short singular name of the kind, such as `database` or `service`.")]
    pub label: String,
    #[serde(default)]
    #[schemars(description = "One-sentence description of what belongs to this kind.")]
    pub description: String,
    #[serde(default)]
    #[schemars(description = "Optional parent kind id or label for hierarchy transitivity.")]
    pub parent: Option<String>,
    #[serde(default)]
    #[schemars(description = "Existing entity names or ids that belong to this kind.")]
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "An allowed or forbidden relation schema proposed for frame.toml.")]
pub struct ProposedRelation {
    #[schemars(description = "Predicate name, such as `uses` or `depends_on`.")]
    pub predicate: String,
    #[schemars(description = "Source kind id or label.")]
    pub from: String,
    #[schemars(description = "Target kind id or label.")]
    pub to: String,
    #[serde(default)]
    #[schemars(description = "Optional inverse predicate name, such as `used_by`.")]
    pub inverse: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "When true, facts or dependencies matching this schema are forbidden."
    )]
    pub forbidden: bool,
    #[serde(default)]
    #[schemars(description = "Optional description of the relation schema.")]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(description = "A fact proposed by a coding agent with source evidence.")]
pub struct ProposedFact {
    #[schemars(description = "The fact as one plain sentence.")]
    pub statement: String,
    #[serde(default)]
    #[schemars(description = "Optional subject entity name, id, or code anchor.")]
    pub subject: Option<String>,
    #[serde(default)]
    #[schemars(description = "Optional relation predicate name.")]
    pub predicate: Option<String>,
    #[serde(default)]
    #[schemars(description = "Optional object entity name, id, or code anchor.")]
    pub object: Option<String>,
    #[schemars(description = "Relative path of the project file supporting this fact.")]
    pub source_path: String,
    #[schemars(description = "Exact quote copied from `source_path`.")]
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "A proposal to merge one entity into another, preserving the old id as a merged_into redirect."
)]
pub struct ProposedMerge {
    #[schemars(description = "Entity name, id, or anchor to be merged and redirected.")]
    pub source: String,
    #[schemars(description = "Canonical entity name, id, or anchor to keep.")]
    pub target: String,
    #[schemars(description = "Short explanation for why both refer to the same entity.")]
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    description = "Structured ontology proposals submitted by a coding agent to vg_propose."
)]
pub struct ProposalSubmission {
    #[serde(default)]
    #[schemars(description = "Kinds to propose for frame.toml.")]
    pub kinds: Vec<ProposedKind>,
    #[serde(default)]
    #[schemars(description = "Relation schemas to propose for frame.toml.")]
    pub relations: Vec<ProposedRelation>,
    #[serde(default)]
    #[schemars(description = "Entities to propose for entities.jsonl.")]
    pub entities: Vec<ProposedEntity>,
    #[serde(default)]
    #[schemars(description = "Facts to propose for facts.jsonl.")]
    pub facts: Vec<ProposedFact>,
    #[serde(default)]
    #[schemars(description = "Rules to propose for rules.jsonl.")]
    pub rules: Vec<RuleDraft>,
    #[serde(default)]
    #[schemars(description = "Entity merges to propose for human review.")]
    pub merges: Vec<ProposedMerge>,
}

#[must_use]
pub fn make_proposal_schema() -> serde_json::Value {
    serde_json::Value::from(schemars::schema_for!(ProposalSubmission))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    fn make_draft(kind: ConstraintKind) -> RuleDraft {
        RuleDraft {
            statement: "Never force push to main".into(),
            quote: "never force push to main".into(),
            source_path: "docs/git.md".into(),
            action_name: "git force push".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"git push --force \S+ (?P<branch>\S+)".into(),
            constraint: kind,
            param: "branch".into(),
            values: vec!["main".into()],
            predicate: String::new(),
            target: String::new(),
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
        let (action, rule) = make_draft(ConstraintKind::ParamNotIn)
            .take_items(make_evidence(), Basis::AgentProposed)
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
        let mut draft = make_draft(ConstraintKind::ParamIn);
        draft.values.clear();
        assert!(
            draft
                .take_items(make_evidence(), Basis::AgentProposed)
                .is_err()
        );
    }

    #[test]
    fn proposal_schema_lists_all_six_proposal_sections() {
        let schema = make_proposal_schema();
        for key in ["kinds", "relations", "entities", "facts", "rules", "merges"] {
            assert!(schema["properties"][key].is_object(), "missing {key}");
        }
    }
}
