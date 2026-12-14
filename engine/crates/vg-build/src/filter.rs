use regex::Regex;
use vg_model::{ActionDefinition, Constraint, GateSection, Rule};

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

fn strip_heading_marks(line: &str) -> String {
    squash(line.trim_start().trim_start_matches('#'))
}

pub(crate) fn is_heading(quote: &str, text: &str) -> bool {
    let wanted = strip_heading_marks(quote);
    !wanted.is_empty()
        && text
            .lines()
            .any(|line| line.trim_start().starts_with('#') && strip_heading_marks(line) == wanted)
}

pub(crate) fn is_code_line(quote: &str, text: &str) -> bool {
    let wanted = squash(quote);
    if wanted.is_empty() {
        return false;
    }
    let mut code = String::new();
    let mut prose = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        let part = if in_fence { &mut code } else { &mut prose };
        part.push_str(line);
        part.push('\n');
    }
    squash(&code).contains(&wanted) && !squash(&prose).contains(&wanted)
}

pub trait RuleTester {
    fn is_blocking(
        &self,
        gate: &GateSection,
        action: &ActionDefinition,
        rule: &Rule,
        text: &str,
    ) -> Result<bool, String>;
}

pub fn test_rule_on_examples(
    tester: &dyn RuleTester,
    gate: &GateSection,
    action: &ActionDefinition,
    rule: &Rule,
) -> Result<(), BuildError> {
    let run = |text: &str| {
        tester
            .is_blocking(gate, action, rule, text)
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

pub const MAX_EXCEPTIONS: usize = 20;
pub const MAX_EXCEPTION_CHARS: usize = 200;

pub fn validate_rule(action: &ActionDefinition, rule: &Rule) -> Result<(), BuildError> {
    if action.tool.trim().is_empty() || action.field.trim().is_empty() {
        return Err(BuildError::Invalid(
            "the action names no tool or no input field".into(),
        ));
    }
    let pattern = Regex::new(&action.pattern)
        .map_err(|err| BuildError::Invalid(format!("the pattern does not compile: {err}")))?;
    if action.exceptions.len() > MAX_EXCEPTIONS {
        return Err(BuildError::Invalid(format!(
            "the rule has more than {MAX_EXCEPTIONS} exceptions. Rewrite the pattern instead."
        )));
    }
    for exception in &action.exceptions {
        if exception.trim().is_empty() {
            return Err(BuildError::Invalid("an exception is empty".into()));
        }
        if exception.chars().count() > MAX_EXCEPTION_CHARS {
            return Err(BuildError::Invalid(format!(
                "the exception `{exception}` is longer than {MAX_EXCEPTION_CHARS} characters, too long for a person to check"
            )));
        }
        Regex::new(exception).map_err(|err| {
            BuildError::Invalid(format!(
                "the exception `{exception}` does not compile: {err}"
            ))
        })?;
    }
    let param = match &rule.constraint {
        Constraint::Never => return Ok(()),
        Constraint::ParamNotIn { param, .. } | Constraint::ParamIn { param, .. } => param,
        Constraint::ParamIsKind { param, kinds } => {
            if kinds.is_empty() {
                return Err(BuildError::Invalid(
                    "param_is_kind needs at least one kind".into(),
                ));
            }
            param
        }
        Constraint::ParamHasRelation {
            param, predicate, ..
        } => {
            if predicate.trim().is_empty() {
                return Err(BuildError::Invalid(
                    "param_has_relation needs a relation predicate".into(),
                ));
            }
            param
        }
    };
    if pattern.capture_names().flatten().any(|name| name == param) {
        Ok(())
    } else {
        Err(BuildError::Invalid(format!(
            "the pattern has no named group `{param}`"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Install\n\nThe script installs vg.\n\n```sh\necho code only\n```\n";

    #[test]
    fn verifies_grounding_headings_and_fenced_code_lines() {
        assert!(is_grounded("The script installs vg.", TEXT));
        assert!(!is_grounded("Missing sentence.", TEXT));
        assert!(is_heading("Install", TEXT));
        assert!(!is_heading("The script installs vg.", TEXT));
        assert!(is_code_line("echo code only", TEXT));
        assert!(!is_code_line("The script installs vg.", TEXT));
    }
}
