use std::borrow::Cow;
use std::collections::BTreeMap;

use regex::Regex;
use vg_model::{
    ActionDef, ActionId, Published, RuleId, ToolCall, Verdict, Violation, turtle, vocab,
};
use vg_store::{Ontology, RuleInfo, Store};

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
    /// becomes one node, and that node is validated against the rules that
    /// target a matched action. The ontology itself is never changed.
    ///
    /// When `rules.ttl` holds a shape the engine did not write, the node is
    /// validated against every shape, together with the terms and the
    /// reasoner output, because such a shape may refer to any of them.
    ///
    /// # Errors
    /// Fails when validation cannot run, or when an action pattern is invalid
    /// and no other rule blocks the call.
    pub fn check(&self, ontology: &Ontology, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let found = match_actions(&ontology.actions, call);
        if found.actions.is_empty() {
            return found.settle(Verdict::Allow);
        }
        let verdict = match engine_blocks(&ontology.rules_ttl, &found.actions) {
            Some(blocks) => self.judge(
                &format!("{}{blocks}", vocab::HEADER),
                &found.call_only(),
                &ontology.rules,
            )?,
            None => self.judge_whole(ontology, &found)?,
        };
        found.settle(verdict)
    }

    /// Checks one tool call against the files of a project, reading only what
    /// the call needs.
    ///
    /// The action definitions are always read. The rules are read only when
    /// the call matches an action, and then only the rules of that action are
    /// parsed. Terms, facts and the reasoner output are read only when
    /// `rules.ttl` holds a shape the engine did not write. The verdict is the
    /// same as [`Gate::check`] gives for [`Store::load`].
    ///
    /// # Errors
    /// Fails when a file cannot be read, validation cannot run, or an action
    /// pattern is invalid and no other rule blocks the call.
    pub fn check_project(&self, store: &Store, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let actions = store.load_actions()?;
        let found = match_actions(&actions, call);
        if found.actions.is_empty() {
            return found.settle(Verdict::Allow);
        }
        let rules_ttl = store.rules_text()?;
        let verdict = match engine_blocks(&rules_ttl, &found.actions) {
            Some(blocks) => {
                let shapes = format!("{}{blocks}", vocab::HEADER);
                let rules = Ontology::from_texts(
                    String::new(),
                    String::new(),
                    shapes,
                    String::new(),
                    String::new(),
                )?;
                self.judge(&rules.rules_ttl, &found.call_only(), &rules.rules)?
            }
            None => self.judge_whole(&store.load()?, &found)?,
        };
        found.settle(verdict)
    }

    fn judge_whole(&self, ontology: &Ontology, found: &Found) -> Result<Verdict, VerifyError> {
        let data = format!(
            "{}{}\n{}\n{}\n{}",
            vocab::HEADER,
            ontology.terms_ttl,
            ontology.actions_ttl,
            ontology.inferred_ttl,
            turtle::call(&found.actions, &found.params),
        );
        let shapes = format!("{}{}", vocab::HEADER, ontology.rules_ttl);
        self.judge(&shapes, &data, &ontology.rules)
    }

    fn judge(
        &self,
        shapes: &str,
        data: &str,
        rules: &BTreeMap<RuleId, RuleInfo>,
    ) -> Result<Verdict, VerifyError> {
        let mut violations: Vec<Violation> = Vec::new();
        for found in self.checker.violations(shapes, data)? {
            let rule = found.source.as_deref().and_then(RuleId::from_iri);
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

/// Walks through `rules_ttl` and hands every block between the engine's
/// markers to `on_block`. Stops at the first line outside the markers that is
/// not a comment, a prefix or empty, and returns that line: a person wrote it.
/// A block without its end marker counts as written by hand too.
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

/// The first line of `rules_ttl` that the engine did not write between its
/// markers, if there is one.
///
/// While such a line is there, every check validates against all shapes
/// together with the concepts and the reasoner output, because a shape
/// written by hand may refer to any of them. `vg doctor` reports it.
#[must_use]
pub fn written_by_hand(rules_ttl: &str) -> Option<&str> {
    scan_blocks(rules_ttl, |_| {}).err()
}

/// The blocks of `rules_ttl` that mention a matched action, as Turtle without
/// prefixes. Returns `None` when the text holds anything the engine did not
/// write between its markers, so the caller validates against everything.
fn engine_blocks(rules_ttl: &str, matched: &[ActionId]) -> Option<String> {
    let targets: Vec<String> = matched
        .iter()
        .map(|action| format!("<{}>", action.iri()))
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

/// What a tool call matched.
struct Found {
    /// The action definitions the call matched.
    actions: Vec<ActionId>,
    /// The named groups that took part in a match, with their values.
    params: Vec<(String, String)>,
    /// The first action whose pattern does not compile, if any.
    broken: Option<VerifyError>,
}

impl Found {
    /// The data graph that holds only the node of the call.
    fn call_only(&self) -> String {
        format!(
            "{}{}",
            vocab::HEADER,
            turtle::call(&self.actions, &self.params)
        )
    }

    /// A rule that blocks the call wins. Otherwise an invalid pattern is
    /// reported, so the user learns that one action is not being checked.
    fn settle(self, verdict: Verdict) -> Result<Verdict, VerifyError> {
        match self.broken {
            Some(err) if verdict.is_allow() => Err(err),
            _ => Ok(verdict),
        }
    }
}

/// Text that every match of `pattern` must contain, found without compiling
/// the pattern. Empty when this scan cannot tell.
///
/// Compiling is the expensive part of a check, and most calls have nothing to
/// do with most actions. Only the leading run of plain characters is used,
/// and only when the pattern has no alternation at all.
fn required_text(pattern: &str) -> &str {
    if pattern.contains('|') {
        return "";
    }
    let end = pattern
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
        .unwrap_or(pattern.len());
    // A quantifier that allows zero applies to the last character before it.
    let optional = matches!(pattern[end..].chars().next(), Some('?' | '*' | '{'));
    &pattern[..end.saturating_sub(usize::from(optional))]
}

fn match_actions(actions: &[Published<ActionDef>], call: &ToolCall) -> Found {
    let mut found = Found {
        actions: Vec::new(),
        params: Vec::new(),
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
        if !text.contains(required_text(&action.pattern)) {
            continue;
        }
        let pattern = match action_regex(action) {
            Ok(pattern) => pattern,
            Err(err) => {
                found.broken.get_or_insert(err);
                continue;
            }
        };
        let Some(captures) = pattern.captures(&text) else {
            continue;
        };
        found.actions.push(action.id.clone());
        for name in pattern.capture_names().flatten() {
            if let Some(value) = captures.name(name) {
                // A value can carry the quotes around it and the shell
                // punctuation that follows it, as in `(git push origin "main")`.
                let value = value
                    .as_str()
                    .trim_end_matches([')', ';', '&', '|', '"', '\'', '`'])
                    .trim_start_matches(['"', '\'']);
                let pair = (name.to_owned(), value.to_owned());
                if !found.params.contains(&pair) {
                    found.params.push(pair);
                }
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
        assert_eq!(required_text(r"git\s+push"), "git");
        assert_eq!(required_text(r"gits?\s+push"), "git");
        assert_eq!(required_text(r"rm*"), "r");
        assert_eq!(required_text(r"git|hg"), "");
        assert_eq!(required_text(r"(?i)drop\s+database"), "");
        assert_eq!(required_text(r"terraform-apply\b"), "terraform-apply");
        assert_eq!(required_text(""), "");
    }

    #[test]
    fn engine_blocks_keeps_only_rules_of_matched_actions() {
        let action = ActionId::new("push").unwrap();
        let other = ActionId::new("deploy").unwrap();
        let text = format!(
            "@prefix sh: <x> .\n\n# vg:begin <urn:vg:rule:a>\n<urn:vg:rule:a> sh:targetClass <{}> .\n# vg:end <urn:vg:rule:a>\n\n# vg:begin <urn:vg:rule:b>\n<urn:vg:rule:b> sh:targetClass <{}> .\n# vg:end <urn:vg:rule:b>\n",
            action.iri(),
            other.iri()
        );
        let blocks = engine_blocks(&text, std::slice::from_ref(&action)).unwrap();
        assert!(blocks.contains("urn:vg:rule:a"));
        assert!(!blocks.contains("urn:vg:rule:b"));
        // A shape outside the markers was written by hand.
        let by_hand = format!("{text}<urn:x:shape> a sh:NodeShape .\n");
        assert!(engine_blocks(&by_hand, &[action]).is_none());
        assert_eq!(written_by_hand(&text), None);
        assert_eq!(
            written_by_hand(&by_hand),
            Some("<urn:x:shape> a sh:NodeShape .")
        );
        // A block that never ends is not the engine's either.
        let open = "# vg:begin <urn:vg:rule:c>\n<urn:vg:rule:c> a sh:NodeShape .\n";
        assert_eq!(written_by_hand(open), Some("# vg:begin <urn:vg:rule:c>"));
    }
}
