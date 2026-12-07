use regex::Regex;
use vg_model::{ActionDef, Constraint, Rule};

use crate::BuildError;

/// An extracted item the filter stage refused, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// What was refused, in a few words.
    pub what: String,
    /// Why.
    pub reason: String,
}

fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// True when the quote is really in the text. Whitespace and letter case are ignored.
pub(crate) fn grounded(quote: &str, text: &str) -> bool {
    let quote = squash(quote);
    !quote.is_empty() && squash(text).contains(&quote)
}

/// Tries a rule on an input text. The implementation lives above this layer,
/// because trying a rule needs the verify layer.
pub trait RuleTester {
    /// Returns true when `rule` blocks a call of `action` whose input field holds `text`.
    ///
    /// # Errors
    /// Returns a message when the rule cannot be tried.
    fn blocks(&self, action: &ActionDef, rule: &Rule, text: &str) -> Result<bool, String>;
}

/// Self-test of a rule against its own examples.
///
/// The blocked example is required and must be blocked. The allowed example,
/// when given, must pass. A rule that fails is useless or harmful, so it never
/// reaches the review queue.
///
/// # Errors
/// Returns [`BuildError::Invalid`] with what failed.
pub fn self_test(
    tester: &dyn RuleTester,
    action: &ActionDef,
    rule: &Rule,
) -> Result<(), BuildError> {
    let run = |text: &str| {
        tester
            .blocks(action, rule, text)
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

/// Code check of a rule and its action definition.
///
/// The pattern must compile, the tool and field must look like names, and the
/// parameter of the constraint must be a named group of the pattern.
///
/// # Errors
/// Returns [`BuildError::Invalid`] with the reason.
pub fn validate_rule(action: &ActionDef, rule: &Rule) -> Result<(), BuildError> {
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
