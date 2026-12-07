use regex::Regex;
use vg_model::{ActionDefinition, Constraint, Rule};

use crate::BuildError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub what: String,
    pub reason: String,
}

fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn is_grounded(quote: &str, text: &str) -> bool {
    let quote = squash(quote);
    !quote.is_empty() && squash(text).contains(&quote)
}

pub trait RuleTester {
    fn is_blocking(
        &self,
        action: &ActionDefinition,
        rule: &Rule,
        text: &str,
    ) -> Result<bool, String>;
}

pub fn test_rule_on_examples(
    tester: &dyn RuleTester,
    action: &ActionDefinition,
    rule: &Rule,
) -> Result<(), BuildError> {
    let run = |text: &str| {
        tester
            .is_blocking(action, rule, text)
            .map_err(BuildError::Invalid)
    };
    if rule.blocked_example.trim().is_empty() {
        return Err(BuildError::Invalid(
            "the rule has no example of what it must block".into(),
        ));
    }
    if !run(&rule.blocked_example)? {
        return Err(BuildError::Invalid(format!(
            "the rule does not block its own example `{}`",
            rule.blocked_example
        )));
    }
    let allowed = std::iter::once(&rule.allowed_example).chain(&rule.also_allowed);
    for example in allowed.filter(|example| !example.trim().is_empty()) {
        if run(example)? {
            return Err(BuildError::Invalid(format!(
                "the rule blocks `{example}`, which must stay allowed"
            )));
        }
    }
    Ok(())
}

pub fn validate_rule(action: &ActionDefinition, rule: &Rule) -> Result<(), BuildError> {
    if action.tool.trim().is_empty() || action.field.trim().is_empty() {
        return Err(BuildError::Invalid(
            "the action names no tool or no input field".into(),
        ));
    }
    let pattern = Regex::new(&action.pattern)
        .map_err(|err| BuildError::Invalid(format!("the pattern does not compile: {err}")))?;
    let param = match &rule.constraint {
        Constraint::Never => return Ok(()),
        Constraint::ParamNotIn { param, .. } | Constraint::ParamIn { param, .. } => param,
    };
    if pattern.capture_names().flatten().any(|name| name == param) {
        Ok(())
    } else {
        Err(BuildError::Invalid(format!(
            "the pattern has no named group `{param}`"
        )))
    }
}
