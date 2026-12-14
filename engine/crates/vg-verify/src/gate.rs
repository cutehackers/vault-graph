use std::borrow::Cow;

use regex::Regex;
use vg_model::{
    ActionDefinition, ActionId, Constraint, GateSection, Published, Rule, ToolCall, Verdict,
    Violation,
};
use vg_store::{GraphIndex as _, Ontology, Store};

use crate::VerifyError;

#[derive(Debug, Clone, Copy, Default)]
pub struct Gate;

impl Gate {
    #[must_use]
    pub fn make() -> Self {
        Self
    }

    pub fn check(&self, ontology: &Ontology, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let actions: Vec<&ActionDefinition> = ontology.actions.iter().map(Published::get).collect();
        let rules: Vec<&Rule> = ontology.rules.values().map(|stored| &stored.rule).collect();
        evaluate_rules(&actions, &rules, call)
    }

    pub fn check_gate_section(
        &self,
        section: &GateSection,
        call: &ToolCall,
    ) -> Result<Verdict, VerifyError> {
        let actions: Vec<&ActionDefinition> = section.actions.iter().collect();
        let rules: Vec<&Rule> = section.rules.iter().collect();
        evaluate_rules(&actions, &rules, call)
    }

    pub fn check_project(&self, store: &Store, call: &ToolCall) -> Result<Verdict, VerifyError> {
        store.check_format()?;
        if !store.has_rules() {
            return Ok(Verdict::Allow);
        }
        if let Ok(fingerprint) = store.compute_graph_fingerprint()
            && let Ok(Some(section)) = store.open_graph_index().read_gate_if_current(fingerprint)
        {
            return self.check_gate_section(&section, call);
        }
        let ontology = store.load_rules()?;
        self.check(&ontology, call)
    }
}

fn is_constraint_violated(constraint: &Constraint, params: &[(String, String)]) -> bool {
    match constraint {
        Constraint::Never => true,
        Constraint::ParamNotIn { param, values } => params
            .iter()
            .any(|(name, value)| name == param && values.iter().any(|blocked| blocked == value)),
        Constraint::ParamIn { param, values } => {
            let matched: Vec<&str> = params
                .iter()
                .filter(|(name, _)| name == param)
                .map(|(_, value)| value.as_str())
                .collect();
            matched.is_empty()
                || matched
                    .iter()
                    .any(|value| !values.iter().any(|allowed| allowed == value))
        }
    }
}

fn evaluate_rules(
    actions: &[&ActionDefinition],
    rules: &[&Rule],
    call: &ToolCall,
) -> Result<Verdict, VerifyError> {
    let found = match_actions(actions, call);
    if found.occurrences.is_empty() {
        return found.settle(Verdict::Allow);
    }
    let mut violations: Vec<Violation> = Vec::new();
    for occurrence in &found.occurrences {
        for rule in rules.iter().filter(|rule| rule.action == occurrence.action) {
            if is_constraint_violated(&rule.constraint, &occurrence.params) {
                let violation = Violation {
                    rule: Some(rule.id.clone()),
                    statement: rule.statement.clone(),
                    evidence: Some(rule.evidence.clone()),
                    alternative: (!rule.alternative.is_empty()).then(|| rule.alternative.clone()),
                };
                if !violations.contains(&violation) {
                    violations.push(violation);
                }
            }
        }
    }
    let verdict = if violations.is_empty() {
        Verdict::Allow
    } else {
        Verdict::Deny { violations }
    };
    found.settle(verdict)
}

pub fn is_blocking(
    action: &ActionDefinition,
    rule: &Rule,
    text: &str,
) -> Result<bool, VerifyError> {
    let mut input = serde_json::Map::new();
    input.insert(
        action.field.clone(),
        serde_json::Value::String(text.to_owned()),
    );
    let call = ToolCall {
        tool: action.tool.clone(),
        input: serde_json::Value::Object(input),
    };
    Ok(!evaluate_rules(&[action], &[rule], &call)?.is_allow())
}

const COMMAND_START: &str = r"(?:(?m:^)|[;&|({`]|\$\()\s*(?:(?:sudo|command|exec|time|nohup|then|do|else)\s+|[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*";

fn is_at_command_start(action: &ActionDefinition) -> bool {
    action.tool == "Bash" && action.field == "command" && !action.anywhere
}

fn wrap_pattern(action: &ActionDefinition, pattern: &str) -> String {
    if is_at_command_start(action) {
        format!("({COMMAND_START})({pattern})")
    } else {
        format!("()({pattern})")
    }
}

pub fn compile_action_regex(action: &ActionDefinition) -> Result<Regex, VerifyError> {
    Regex::new(&wrap_pattern(action, &action.pattern)).map_err(|err| VerifyError::Pattern {
        action: action.id.to_string(),
        message: err.to_string(),
    })
}

pub fn compile_exception_regexes(action: &ActionDefinition) -> Result<Vec<Regex>, VerifyError> {
    action
        .exceptions
        .iter()
        .map(|exception| {
            Regex::new(&wrap_pattern(action, exception)).map_err(|err| VerifyError::Pattern {
                action: action.id.to_string(),
                message: format!("exception `{exception}`: {err}"),
            })
        })
        .collect()
}

const COMMAND_BREAKS: [char; 6] = [';', '&', '|', '\n', '`', '('];

fn is_excepted(action: &ActionDefinition, exceptions: &[Regex], text: &str, start: usize) -> bool {
    exceptions.iter().any(|exception| {
        let Some(captures) = exception.captures_at(text, start) else {
            return false;
        };
        let (Some(whole), Some(body)) = (captures.get(0), captures.get(2)) else {
            return false;
        };
        if whole.start() != start || body.is_empty() {
            return false;
        }
        if !is_at_command_start(action) {
            return true;
        }
        let ends_a_word = text[body.end()..].chars().next().is_none_or(|next| {
            next.is_whitespace() || COMMAND_BREAKS.contains(&next) || next == ')'
        });
        ends_a_word && !body.as_str().contains(COMMAND_BREAKS)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Occurrence {
    action: ActionId,
    params: Vec<(String, String)>,
}

struct Found {
    occurrences: Vec<Occurrence>,
    broken: Option<VerifyError>,
}

impl Found {
    fn settle(self, verdict: Verdict) -> Result<Verdict, VerifyError> {
        match self.broken {
            Some(err) if verdict.is_allow() => Err(err),
            _ => Ok(verdict),
        }
    }
}

const MAX_OCCURRENCES: usize = 32;

fn read_as_one_command_line(text: &str) -> String {
    let joined = text.replace("\\\n", " ");
    let mut out = String::with_capacity(joined.len());
    let mut after_blank = false;
    for ch in joined.chars() {
        let blank = ch == ' ' || ch == '\t';
        if !(blank && after_blank) {
            out.push(if blank { ' ' } else { ch });
        }
        after_blank = blank;
    }
    out
}

fn find_required_text(pattern: &str) -> &str {
    if pattern.contains('|') {
        return "";
    }
    let end = pattern
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
        .unwrap_or(pattern.len());
    let optional = matches!(pattern[end..].chars().next(), Some('?' | '*' | '{'));
    &pattern[..end.saturating_sub(usize::from(optional))]
}

fn match_actions(actions: &[&ActionDefinition], call: &ToolCall) -> Found {
    let mut found = Found {
        occurrences: Vec::new(),
        broken: None,
    };
    for action in actions {
        if action.tool != call.tool {
            continue;
        }
        let text: Cow<'_, str> = match call.input.get(&action.field) {
            Some(serde_json::Value::String(text)) => Cow::Borrowed(text),
            Some(other) => Cow::Owned(other.to_string()),
            None => continue,
        };
        let text: Cow<'_, str> = if action.tool == "Bash" && action.field == "command" {
            Cow::Owned(read_as_one_command_line(&text))
        } else {
            text
        };
        if !text.contains(find_required_text(&action.pattern)) {
            continue;
        }
        let pattern = match compile_action_regex(action) {
            Ok(pattern) => pattern,
            Err(err) => {
                found.broken.get_or_insert(err);
                continue;
            }
        };
        let exceptions = match compile_exception_regexes(action) {
            Ok(exceptions) => exceptions,
            Err(err) => {
                found.broken.get_or_insert(err);
                Vec::new()
            }
        };
        let mut count = 0;
        for captures in pattern.captures_iter(&text) {
            let Some(whole) = captures.get(0) else {
                continue;
            };
            if is_excepted(action, &exceptions, &text, whole.start()) {
                continue;
            }
            let mut params: Vec<(String, String)> = Vec::new();
            for name in pattern.capture_names().flatten() {
                if let Some(value) = captures.name(name) {
                    let value = value
                        .as_str()
                        .trim_end_matches([')', ';', '&', '|', '"', '\'', '`'])
                        .trim_start_matches(['"', '\'']);
                    let pair = (name.to_owned(), value.to_owned());
                    if !params.contains(&pair) {
                        params.push(pair);
                    }
                }
            }
            let occurrence = Occurrence {
                action: action.id.clone(),
                params,
            };
            if !found.occurrences.contains(&occurrence) {
                found.occurrences.push(occurrence);
                count += 1;
            }
            if count == MAX_OCCURRENCES {
                break;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_text_is_only_what_every_match_must_contain() {
        assert_eq!(find_required_text(r"git\s+push"), "git");
        assert_eq!(find_required_text(r"gits?\s+push"), "git");
        assert_eq!(find_required_text(r"rm*"), "r");
        assert_eq!(find_required_text(r"git|hg"), "");
        assert_eq!(find_required_text(r"(?i)drop\s+database"), "");
        assert_eq!(find_required_text(r"terraform-apply\b"), "terraform-apply");
        assert_eq!(find_required_text(""), "");
    }
}
