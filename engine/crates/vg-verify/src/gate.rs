use std::borrow::Cow;
use std::collections::BTreeMap;

use regex::Regex;
use vg_model::{
    ActionDefinition, ActionId, Published, RuleId, ToolCall, Verdict, Violation, turtle, vocab,
};
use vg_store::{Ontology, Store, StoredRule, Texts};

use crate::{RuleChecker, VerifyError};

#[derive(Debug, Clone, Default)]
pub struct Gate<C> {
    checker: C,
}

impl<C: RuleChecker> Gate<C> {
    pub fn make(checker: C) -> Self {
        Self { checker }
    }

    pub fn check(&self, ontology: &Ontology, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let found = match_actions(&ontology.actions, call);
        if found.occurrences.is_empty() {
            return found.settle(Verdict::Allow);
        }
        let verdict = match list_engine_blocks(&ontology.rules_ttl, &found.list_actions()) {
            Some(blocks) => {
                let shapes = format!("{}{blocks}", vocab::HEADER);
                self.judge_each(&found, &ontology.rules, |data| (shapes.clone(), data))?
            }
            None => self.judge_whole(ontology, &found)?,
        };
        found.settle(verdict)
    }

    pub fn check_project(&self, store: &Store, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let actions = store.load_actions()?;
        let found = match_actions(&actions, call);
        if found.occurrences.is_empty() {
            return found.settle(Verdict::Allow);
        }
        let rules_ttl = store.read_rules_text()?;
        let verdict = match list_engine_blocks(&rules_ttl, &found.list_actions()) {
            Some(blocks) => {
                let rules = Ontology::parse_texts(Texts {
                    rules: format!("{}{blocks}", vocab::HEADER),
                    ..Texts::default()
                })?;
                self.judge_each(&found, &rules.rules, |data| (rules.rules_ttl.clone(), data))?
            }
            None => self.judge_whole(&store.load()?, &found)?,
        };
        found.settle(verdict)
    }

    fn judge_whole(&self, ontology: &Ontology, found: &Found) -> Result<Verdict, VerifyError> {
        let shapes = format!("{}{}", vocab::HEADER, ontology.rules_ttl);
        let wrap = |call: String| {
            let data = format!(
                "{}{}\n{}\n{}\n{call}",
                vocab::HEADER,
                ontology.terms_ttl,
                ontology.actions_ttl,
                ontology.inferred_ttl,
            );
            (shapes.clone(), data)
        };
        let mut violations = match self.judge_each(found, &ontology.rules, wrap)? {
            Verdict::Deny { violations } => violations,
            Verdict::Allow => Vec::new(),
        };
        if found.occurrences.len() > 1 {
            let (shapes, data) = wrap(found.write_all_as_one_call());
            if let Verdict::Deny { violations: more } =
                self.judge(&shapes, &data, &ontology.rules)?
            {
                for violation in more {
                    if !violations.contains(&violation) {
                        violations.push(violation);
                    }
                }
            }
        }
        if violations.is_empty() {
            Ok(Verdict::Allow)
        } else {
            Ok(Verdict::Deny { violations })
        }
    }

    fn judge_each(
        &self,
        found: &Found,
        rules: &BTreeMap<RuleId, StoredRule>,
        wrap: impl Fn(String) -> (String, String),
    ) -> Result<Verdict, VerifyError> {
        let mut violations: Vec<Violation> = Vec::new();
        for occurrence in &found.occurrences {
            let call = turtle::call(std::slice::from_ref(&occurrence.action), &occurrence.params);
            let (shapes, data) = wrap(format!("{}{call}", vocab::HEADER));
            if let Verdict::Deny { violations: more } = self.judge(&shapes, &data, rules)? {
                for violation in more {
                    if !violations.contains(&violation) {
                        violations.push(violation);
                    }
                }
            }
        }
        if violations.is_empty() {
            Ok(Verdict::Allow)
        } else {
            Ok(Verdict::Deny { violations })
        }
    }

    fn judge(
        &self,
        shapes: &str,
        data: &str,
        rules: &BTreeMap<RuleId, StoredRule>,
    ) -> Result<Verdict, VerifyError> {
        let mut violations: Vec<Violation> = Vec::new();
        for found in self.checker.find_violations(shapes, data)? {
            let rule = found.source.as_deref().and_then(RuleId::parse_iri);
            let info = rule.as_ref().and_then(|id| rules.get(id));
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

fn scan_blocks<'a>(rules_ttl: &'a str, mut on_block: impl FnMut(&'a str)) -> Result<(), &'a str> {
    let mut block: Option<(usize, &str)> = None;
    let mut offset = 0;
    for line in rules_ttl.split_inclusive('\n') {
        let trimmed = line.trim();
        match block {
            Some((start, _)) => {
                if trimmed.starts_with("# vg:end <") {
                    on_block(&rules_ttl[start..offset]);
                    block = None;
                }
            }
            None => {
                if trimmed.starts_with("# vg:begin <") {
                    block = Some((offset + line.len(), trimmed));
                } else if !(trimmed.is_empty()
                    || trimmed.starts_with('#')
                    || trimmed.starts_with("@prefix"))
                {
                    return Err(trimmed);
                }
            }
        }
        offset += line.len();
    }
    match block {
        Some((_, begin)) => Err(begin),
        None => Ok(()),
    }
}

#[must_use]
pub fn find_hand_written_rule(rules_ttl: &str) -> Option<&str> {
    scan_blocks(rules_ttl, |_| {}).err()
}

fn list_engine_blocks(rules_ttl: &str, matched: &[ActionId]) -> Option<String> {
    let targets: Vec<String> = matched
        .iter()
        .map(|action| format!("<{}>", action.format_iri()))
        .collect();
    let mut out = String::new();
    scan_blocks(rules_ttl, |text| {
        if targets.iter().any(|target| text.contains(target.as_str())) {
            out.push_str(text);
        }
    })
    .ok()?;
    Some(out)
}

pub fn is_blocking(
    action: &vg_model::ActionDefinition,
    rule: &vg_model::Rule,
    text: &str,
) -> Result<bool, VerifyError> {
    let ontology = Ontology::parse_texts(Texts {
        actions: format!("{}{}", vocab::HEADER, turtle::write_action(action)),
        rules: format!("{}{}", vocab::HEADER, turtle::write_rule(rule)),
        ..Texts::default()
    })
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
    Ok(!Gate::make(crate::ShaclChecker)
        .check(&ontology, &call)?
        .is_allow())
}

const COMMAND_START: &str = r"(?:(?m:^)|[;&|({`]|\$\()\s*(?:(?:sudo|command|exec|time|nohup|then|do|else)\s+|[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*";

fn is_at_command_start(action: &vg_model::ActionDefinition) -> bool {
    action.tool == "Bash" && action.field == "command" && !action.anywhere
}

fn wrap_pattern(action: &vg_model::ActionDefinition, pattern: &str) -> String {
    if is_at_command_start(action) {
        format!("({COMMAND_START})({pattern})")
    } else {
        format!("()({pattern})")
    }
}

pub fn compile_action_regex(action: &vg_model::ActionDefinition) -> Result<Regex, VerifyError> {
    Regex::new(&wrap_pattern(action, &action.pattern)).map_err(|err| VerifyError::Pattern {
        action: action.id.to_string(),
        message: err.to_string(),
    })
}

pub fn compile_exception_regexes(
    action: &vg_model::ActionDefinition,
) -> Result<Vec<Regex>, VerifyError> {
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

fn is_excepted(
    action: &vg_model::ActionDefinition,
    exceptions: &[Regex],
    text: &str,
    start: usize,
) -> bool {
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
    fn list_actions(&self) -> Vec<ActionId> {
        let mut actions: Vec<ActionId> = Vec::new();
        for occurrence in &self.occurrences {
            if !actions.contains(&occurrence.action) {
                actions.push(occurrence.action.clone());
            }
        }
        actions
    }

    fn write_all_as_one_call(&self) -> String {
        let mut params: Vec<(String, String)> = Vec::new();
        for pair in self.occurrences.iter().flat_map(|one| &one.params) {
            if !params.contains(pair) {
                params.push(pair.clone());
            }
        }
        format!(
            "{}{}",
            vocab::HEADER,
            turtle::call(&self.list_actions(), &params)
        )
    }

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

fn match_actions(actions: &[Published<ActionDefinition>], call: &ToolCall) -> Found {
    let mut found = Found {
        occurrences: Vec::new(),
        broken: None,
    };
    for action in actions {
        let action = action.get();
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

    #[test]
    fn engine_blocks_keeps_only_rules_of_matched_actions() {
        let action = ActionId::make("push").unwrap();
        let other = ActionId::make("deploy").unwrap();
        let text = format!(
            "@prefix sh: <x> .\n\n# vg:begin <urn:vg:rule:a>\n<urn:vg:rule:a> sh:targetClass <{}> .\n# vg:end <urn:vg:rule:a>\n\n# vg:begin <urn:vg:rule:b>\n<urn:vg:rule:b> sh:targetClass <{}> .\n# vg:end <urn:vg:rule:b>\n",
            action.format_iri(),
            other.format_iri()
        );
        let blocks = list_engine_blocks(&text, std::slice::from_ref(&action)).unwrap();
        assert!(blocks.contains("urn:vg:rule:a"));
        assert!(!blocks.contains("urn:vg:rule:b"));
        let by_hand = format!("{text}<urn:x:shape> a sh:NodeShape .\n");
        assert!(list_engine_blocks(&by_hand, &[action]).is_none());
        assert_eq!(find_hand_written_rule(&text), None);
        assert_eq!(
            find_hand_written_rule(&by_hand),
            Some("<urn:x:shape> a sh:NodeShape .")
        );
        let open = "# vg:begin <urn:vg:rule:c>\n<urn:vg:rule:c> a sh:NodeShape .\n";
        assert_eq!(
            find_hand_written_rule(open),
            Some("# vg:begin <urn:vg:rule:c>")
        );
    }
}
