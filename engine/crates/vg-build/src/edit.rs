use vg_model::{ActionDefinition, Constraint, ProposalId, ProposalItem, Published, Rule, RuleId};
use vg_store::Store;

use crate::review::log;
use crate::{BuildError, RuleTester, test_rule_on_examples, validate_rule};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleEdit {
    pub pattern: Option<String>,
    pub values: Option<Vec<String>>,
    pub blocked_example: Option<String>,
    pub allowed_example: Option<String>,
    pub also_allow: Option<String>,
    pub alternative: Option<String>,
    pub anywhere: Option<bool>,
}

fn apply(edit: RuleEdit, action: &mut ActionDefinition, rule: &mut Rule) -> Result<(), BuildError> {
    if let Some(pattern) = edit.pattern {
        action.pattern = pattern;
    }
    if let Some(new_values) = edit.values {
        match &mut rule.constraint {
            Constraint::Never => {
                return Err(BuildError::Invalid(
                    "this rule forbids the action always and has no values".into(),
                ));
            }
            Constraint::ParamNotIn { values, .. } | Constraint::ParamIn { values, .. } => {
                *values = new_values;
            }
        }
    }
    if let Some(example) = edit.blocked_example {
        rule.blocked_example = example;
    }
    if let Some(example) = edit.allowed_example {
        rule.allowed_example = example;
    }
    if let Some(example) = edit.also_allow
        && !rule.also_allowed.contains(&example)
    {
        rule.also_allowed.push(example);
    }
    if let Some(alternative) = edit.alternative {
        rule.alternative = alternative;
    }
    if let Some(anywhere) = edit.anywhere {
        action.anywhere = anywhere;
    }
    Ok(())
}

pub fn edit_proposal(
    store: &Store,
    id: &ProposalId,
    edit: RuleEdit,
    tester: &dyn RuleTester,
) -> Result<(), BuildError> {
    let mut proposal = store.read_proposal(id)?;
    let ProposalItem::Rule { action, rule } = &mut proposal.item else {
        return Err(BuildError::Invalid(
            "only rule proposals can be edited".into(),
        ));
    };
    apply(edit, action, rule)?;
    validate_rule(action, rule)?;
    test_rule_on_examples(tester, action, rule)?;
    store.save_proposal(&proposal)?;
    Ok(())
}

pub fn edit_rule(
    store: &Store,
    id: &RuleId,
    edit: RuleEdit,
    tester: &dyn RuleTester,
) -> Result<(), BuildError> {
    let ontology = store.load()?;
    let unknown = || BuildError::Invalid(format!("no published rule {id} that the engine wrote"));
    let mut rule = ontology
        .rules
        .get(id)
        .and_then(|info| info.rule.clone())
        .ok_or_else(unknown)?;
    let mut action = ontology
        .actions
        .iter()
        .map(Published::get)
        .find(|action| action.id == rule.action)
        .cloned()
        .ok_or_else(unknown)?;
    apply(edit, &mut action, &mut rule)?;
    validate_rule(&action, &rule)?;
    test_rule_on_examples(tester, &action, &rule)?;
    store.publish_rule(
        &Published::wrap_original(rule),
        &Published::wrap_original(action),
    )?;
    log(store, "edited", "rule", id.read_text(), "person")
}

pub fn retire_rule(store: &Store, id: &RuleId) -> Result<(), BuildError> {
    if !store.retire_rule(id)? {
        return Err(BuildError::Invalid(format!(
            "no published rule {id} that the engine wrote. A hand-written shape is removed by editing rules.ttl."
        )));
    }
    log(store, "retired", "rule", id.read_text(), "person")
}
