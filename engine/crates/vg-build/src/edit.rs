use vg_model::{ActionDef, Constraint, ProposalId, ProposalItem, Published, Rule, RuleId};
use vg_store::Store;

use crate::review::log;
use crate::{BuildError, RuleTester, self_test, validate_rule};

/// Changes to a rule. A field that is `None` stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleEdit {
    /// New regular expression of the action.
    pub pattern: Option<String>,
    /// New values of the constraint.
    pub values: Option<Vec<String>>,
    /// New text the rule must block.
    pub blocked_example: Option<String>,
    /// New text the rule must let pass.
    pub allowed_example: Option<String>,
    /// One more text the rule must let pass: a call it blocked by mistake.
    pub also_allow: Option<String>,
    /// New sentence that says what to do instead.
    pub alternative: Option<String>,
    /// Whether the pattern matches anywhere in the text or only where a command starts.
    pub anywhere: Option<bool>,
}

fn apply(edit: RuleEdit, action: &mut ActionDef, rule: &mut Rule) -> Result<(), BuildError> {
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

/// Edits a pending rule proposal. The edited rule must pass the code check
/// and its self-test, otherwise nothing is saved.
///
/// # Errors
/// Fails when the proposal is not a rule, the edited rule fails a check, or the store fails.
pub fn edit_proposal(
    store: &Store,
    id: &ProposalId,
    edit: RuleEdit,
    tester: &dyn RuleTester,
) -> Result<(), BuildError> {
    let mut proposal = store.proposal(id)?;
    let ProposalItem::Rule { action, rule } = &mut proposal.item else {
        return Err(BuildError::Invalid(
            "only rule proposals can be edited".into(),
        ));
    };
    apply(edit, action, rule)?;
    validate_rule(action, rule)?;
    self_test(tester, action, rule)?;
    store.save_proposal(&proposal)?;
    Ok(())
}

/// Edits a published rule in place. The edited rule must pass the code check
/// and its self-test, otherwise the published rule stays as it was.
///
/// # Errors
/// Fails when the engine did not write this rule, the edited rule fails a check, or the store fails.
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
    self_test(tester, &action, &rule)?;
    store.publish_rule(
        &Published::from_original(rule),
        &Published::from_original(action),
    )?;
    log(store, "edited", "rule", id.as_str(), "person")
}

/// Retires a published rule: it is removed from the originals and blocks nothing from then on.
///
/// # Errors
/// Fails when the engine did not write this rule or the store fails.
pub fn retire_rule(store: &Store, id: &RuleId) -> Result<(), BuildError> {
    if !store.retire_rule(id)? {
        return Err(BuildError::Invalid(format!(
            "no published rule {id} that the engine wrote. A hand-written shape is removed by editing rules.ttl."
        )));
    }
    log(store, "retired", "rule", id.as_str(), "person")
}
