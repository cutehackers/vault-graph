use regex::Regex;
use vg_model::{ActionId, RuleId, ToolCall, Verdict, Violation, turtle, vocab};
use vg_store::Ontology;

use crate::{RuleChecker, VerifyError};

/// Decides whether a tool call may proceed.
#[derive(Debug, Clone, Default)]
pub struct Gate<C> {
    checker: C,
}

impl<C: RuleChecker> Gate<C> {
    /// Makes a gate that validates with `checker`.
    pub fn new(checker: C) -> Self {
        Self { checker }
    }

    /// Checks one tool call against the published ontology.
    ///
    /// A call that matches no action definition is allowed. Otherwise the call
    /// is added to a sandbox copy as one node and the copy is validated
    /// against the published rules. The ontology itself is never changed.
    ///
    /// # Errors
    /// Fails when an action pattern is invalid or validation cannot run.
    pub fn check(&self, ontology: &Ontology, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let (actions, params) = match_actions(ontology, call)?;
        if actions.is_empty() {
            return Ok(Verdict::Allow);
        }

        let sandbox = format!(
            "{}{}\n{}\n{}\n{}",
            vocab::HEADER,
            ontology.terms_ttl,
            ontology.actions_ttl,
            ontology.inferred_ttl,
            turtle::call(&actions, &params),
        );
        let shapes = format!("{}{}", vocab::HEADER, ontology.rules_ttl);

        let mut violations: Vec<Violation> = Vec::new();
        for found in self.checker.violations(&shapes, &sandbox)? {
            let rule = found.source.as_deref().and_then(RuleId::from_iri);
            let info = rule.as_ref().and_then(|id| ontology.rules.get(id));
            let violation = match info {
                Some(info) => Violation {
                    rule: Some(info.id.clone()),
                    statement: info.statement.clone(),
                    evidence: info.evidence.clone(),
                    alternative: info.alternative.clone(),
                },
                None => Violation {
                    rule: None,
                    statement: found.message,
                    evidence: None,
                    alternative: None,
                },
            };
            if !violations.contains(&violation) {
                violations.push(violation);
            }
        }
        if violations.is_empty() {
            Ok(Verdict::Allow)
        } else {
            Ok(Verdict::Deny { violations })
        }
    }
}

/// Tries a rule on one input text, without touching any project.
///
/// Builds an ontology that holds only this action and this rule, and checks a
/// call of the action's tool whose input field holds `text`. Returns true
/// when the rule blocks it.
///
/// # Errors
/// Fails when the rule or action cannot be rendered into a valid ontology or
/// validation cannot run.
pub fn blocks(
    action: &vg_model::ActionDef,
    rule: &vg_model::Rule,
    text: &str,
) -> Result<bool, VerifyError> {
    let ontology = Ontology::from_texts(
        vocab::HEADER.to_owned(),
        format!("{}{}", vocab::HEADER, turtle::action(action)),
        format!("{}{}", vocab::HEADER, turtle::rule(rule)),
        vocab::HEADER.to_owned(),
        String::new(),
    )
    .map_err(|err| VerifyError::Rdf {
        what: "rule",
        message: err.to_string(),
    })?;
    let mut input = serde_json::Map::new();
    input.insert(
        action.field.clone(),
        serde_json::Value::String(text.to_owned()),
    );
    let call = ToolCall {
        tool: action.tool.clone(),
        input: serde_json::Value::Object(input),
    };
    Ok(!Gate::new(crate::ShaclChecker)
        .check(&ontology, &call)?
        .is_allow())
}

/// What may stand before a command in a shell line: the start of a line, a
/// separator, or an opening of a subshell. After it come optional wrappers
/// (`sudo`, `time`, ...), shell keywords and `NAME=value` assignments.
///
/// This is a regular expression, not a shell parser. It keeps a rule from
/// matching text that only mentions a command, as in `echo "git push -f"`.
/// A separator inside a quoted string still counts as a command start.
const COMMAND_START: &str = r"(?:(?m:^)|[;&|({`]|\$\()\s*(?:(?:sudo|command|exec|time|nohup|then|do|else)\s+|[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*";

/// The regular expression that recognizes an action in a tool call.
///
/// For the `command` of `Bash` the pattern of the action must start where a
/// command starts, unless the action says `anywhere`.
///
/// # Errors
/// Fails when the pattern is not a valid regular expression.
pub fn action_regex(action: &vg_model::ActionDef) -> Result<Regex, VerifyError> {
    let text = if action.tool == "Bash" && action.field == "command" && !action.anywhere {
        format!("{COMMAND_START}(?:{})", action.pattern)
    } else {
        action.pattern.clone()
    };
    Regex::new(&text).map_err(|err| VerifyError::Pattern {
        action: action.id.to_string(),
        message: err.to_string(),
    })
}

type Matched = (Vec<ActionId>, Vec<(String, String)>);

fn match_actions(ontology: &Ontology, call: &ToolCall) -> Result<Matched, VerifyError> {
    let mut actions = Vec::new();
    let mut params: Vec<(String, String)> = Vec::new();
    for action in &ontology.actions {
        let action = action.get();
        if action.tool != call.tool {
            continue;
        }
        let text = match call.input.get(&action.field) {
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => continue,
        };
        let pattern = action_regex(action)?;
        let Some(captures) = pattern.captures(&text) else {
            continue;
        };
        actions.push(action.id.clone());
        for name in pattern.capture_names().flatten() {
            if let Some(value) = captures.name(name) {
                // A value at the end of a command can carry the shell
                // punctuation that follows it, as in `(git push origin main)`.
                let value = value
                    .as_str()
                    .trim_end_matches([')', ';', '&', '|', '"', '\'', '`']);
                let pair = (name.to_owned(), value.to_owned());
                if !params.contains(&pair) {
                    params.push(pair);
                }
            }
        }
    }
    Ok((actions, params))
}
