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
    pub add_exception: Option<String>,
    pub remove_exception: Option<String>,
}

fn apply(
    edit: RuleEdit,
    action: &mut ActionDefinition,
    rule: &mut Rule,
    tester: &dyn RuleTester,
) -> Result<(), BuildError> {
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
    if let Some(exception) = edit.remove_exception {
        let before = action.exceptions.len();
        action.exceptions.retain(|kept| *kept != exception);
        if action.exceptions.len() == before {
            return Err(BuildError::Invalid(format!(
                "the rule has no exception `{exception}`"
            )));
        }
        let mut kept = Vec::new();
        for example in std::mem::take(&mut rule.also_allowed) {
            if !tester
                .is_blocking(action, rule, &example)
                .map_err(BuildError::Invalid)?
            {
                kept.push(example);
            }
        }
        rule.also_allowed = kept;
    }
    if let Some(exception) = edit.add_exception
        && !action.exceptions.contains(&exception)
    {
        action.exceptions.push(exception);
        action.exceptions.sort();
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
    apply(edit, action, rule, tester)?;
    validate_rule(action, rule)?;
    test_rule_on_examples(tester, action, rule)?;
    store.save_proposal(&proposal)?;
    Ok(())
}

pub fn preview_rule_edit(
    store: &Store,
    id: &RuleId,
    edit: RuleEdit,
    tester: &dyn RuleTester,
) -> Result<(ActionDefinition, Rule), BuildError> {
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
    apply(edit, &mut action, &mut rule, tester)?;
    validate_rule(&action, &rule)?;
    test_rule_on_examples(tester, &action, &rule)?;
    Ok((action, rule))
}

pub fn list_rules_sharing_action(store: &Store, id: &RuleId) -> Result<Vec<RuleId>, BuildError> {
    let ontology = store.load()?;
    let Some(action) = ontology
        .rules
        .get(id)
        .and_then(|info| info.rule.as_ref())
        .map(|rule| rule.action.clone())
    else {
        return Ok(Vec::new());
    };
    Ok(ontology
        .rules
        .iter()
        .filter(|(other, info)| {
            *other != id && info.rule.as_ref().is_some_and(|rule| rule.action == action)
        })
        .map(|(other, _)| other.clone())
        .collect())
}

pub fn edit_rule(
    store: &Store,
    id: &RuleId,
    edit: RuleEdit,
    tester: &dyn RuleTester,
) -> Result<(), BuildError> {
    let (action, rule) = preview_rule_edit(store, id, edit, tester)?;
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
