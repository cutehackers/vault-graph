use std::borrow::Cow;
use std::collections::BTreeMap;

use regex::Regex;
use vg_model::{
    ActionDefinition, ActionId, CompactGate, Constraint, EntityId, GateSection, KindId, Published,
    Rule, ToolCall, Verdict, Violation, normalize_predicate,
};
use vg_store::{Ontology, Store};

use crate::VerifyError;
use crate::bash_ast::{BashCommand, extract_bash_commands};

#[derive(Debug, Clone, Copy, Default)]
pub struct Gate;

enum EntityContext<'a> {
    Compact(&'a CompactGate),
    Section(&'a GateSection),
    Ontology(&'a Ontology, BTreeMap<EntityId, EntityId>),
}

enum ResolvedEntity {
    Index(u32),
    Id(EntityId),
}

impl EntityContext<'_> {
    fn resolve_value(&self, value: &str) -> Option<ResolvedEntity> {
        match self {
            Self::Compact(compact) => compact
                .resolve_name_index(value)
                .or_else(|| compact.resolve_anchor_index(value))
                .map(ResolvedEntity::Index),
            Self::Section(section) => section
                .resolve_name(value)
                .or_else(|| section.resolve_anchor(value))
                .cloned()
                .map(ResolvedEntity::Id),
            Self::Ontology(ontology, redirects) => ontology
                .find_named_entity(value)
                .or_else(|| ontology.find_anchored_entity(value))
                .map(|entity| {
                    ResolvedEntity::Id(redirects.get(&entity.id).unwrap_or(&entity.id).clone())
                }),
        }
    }

    fn has_any_kind(&self, entity: &ResolvedEntity, kinds: &[KindId]) -> bool {
        match (self, entity) {
            (Self::Compact(compact), ResolvedEntity::Index(idx)) => {
                kinds.iter().any(|kind| compact.has_kind_index(*idx, kind))
            }
            (Self::Section(section), ResolvedEntity::Id(id)) => {
                kinds.iter().any(|kind| section.has_kind(id, kind))
            }
            (Self::Ontology(ontology, _), ResolvedEntity::Id(id)) => {
                let expanded = ontology.list_expanded_kinds_of(id);
                kinds.iter().any(|kind| expanded.contains(kind))
            }
            _ => false,
        }
    }

    fn has_relation(&self, entity: &ResolvedEntity, predicate: &str, target: &EntityId) -> bool {
        match (self, entity) {
            (Self::Compact(compact), ResolvedEntity::Index(idx)) => {
                compact.has_relation_index(*idx, predicate, target)
            }
            (Self::Section(section), ResolvedEntity::Id(id)) => {
                section.has_relation(id, predicate, target)
            }
            (Self::Ontology(ontology, redirects), ResolvedEntity::Id(id)) => {
                let canonical_entity = redirects.get(id).unwrap_or(id);
                let canonical_target = redirects.get(target).unwrap_or(target);
                let wanted = normalize_predicate(predicate);
                let superseded = ontology.list_superseded();
                ontology.facts.iter().any(|fact| {
                    if superseded.contains(&fact.id) {
                        return false;
                    }
                    let Some(triple) = &fact.triple else {
                        return false;
                    };
                    let subject = redirects.get(&triple.subject).unwrap_or(&triple.subject);
                    let object = redirects.get(&triple.object).unwrap_or(&triple.object);
                    if subject == canonical_entity
                        && object == canonical_target
                        && normalize_predicate(&triple.predicate) == wanted
                    {
                        return true;
                    }
                    if object == canonical_entity && subject == canonical_target {
                        let triple_pred = normalize_predicate(&triple.predicate);
                        return ontology.relation_schemas.iter().any(|schema| {
                            !schema.forbidden
                                && normalize_predicate(&schema.predicate) == triple_pred
                                && schema
                                    .inverse
                                    .as_deref()
                                    .is_some_and(|inv| normalize_predicate(inv) == wanted)
                        });
                    }
                    false
                })
            }
            _ => false,
        }
    }
}

impl Gate {
    #[must_use]
    pub fn make() -> Self {
        Self
    }

    pub fn check(&self, ontology: &Ontology, call: &ToolCall) -> Result<Verdict, VerifyError> {
        let actions: Vec<&ActionDefinition> = ontology.actions.iter().map(Published::get).collect();
        let rules: Vec<&Rule> = ontology.rules.values().map(|stored| &stored.rule).collect();
        let context = EntityContext::Ontology(ontology, ontology.build_redirect_map());
        evaluate_rules(&actions, &rules, &context, call)
    }

    pub fn check_gate_section(
        &self,
        section: &GateSection,
        call: &ToolCall,
    ) -> Result<Verdict, VerifyError> {
        let actions: Vec<&ActionDefinition> = section.actions.iter().collect();
        let rules: Vec<&Rule> = section.rules.iter().collect();
        let context = EntityContext::Section(section);
        evaluate_rules(&actions, &rules, &context, call)
    }

    pub fn check_compact_gate(
        &self,
        compact: &CompactGate,
        call: &ToolCall,
    ) -> Result<Verdict, VerifyError> {
        let actions: Vec<&ActionDefinition> = compact.actions.iter().collect();
        let rules: Vec<&Rule> = compact.rules.iter().collect();
        let context = EntityContext::Compact(compact);
        evaluate_rules(&actions, &rules, &context, call)
    }

    pub fn check_project(&self, store: &Store, call: &ToolCall) -> Result<Verdict, VerifyError> {
        store.check_format()?;
        if !store.has_rules() {
            return Ok(Verdict::Allow);
        }
        if let Ok(fingerprint) = store.compute_graph_fingerprint()
            && let Ok(Some(compact)) = store
                .open_graph_index()
                .read_compact_gate_if_current(fingerprint)
        {
            return self.check_compact_gate(&compact, call);
        }
        let rules_only = store.load_rules()?;
        let needs_entities = rules_only.rules.values().any(|stored| {
            matches!(
                stored.rule.constraint,
                Constraint::ParamIsKind { .. } | Constraint::ParamHasRelation { .. }
            )
        });
        if needs_entities {
            let ontology = store.load()?;
            self.check(&ontology, call)
        } else {
            self.check(&rules_only, call)
        }
    }
}

fn is_constraint_violated(
    constraint: &Constraint,
    params: &[(String, String)],
    context: &EntityContext<'_>,
) -> bool {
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
        Constraint::ParamIsKind { param, kinds } => params.iter().any(|(name, value)| {
            name == param
                && context
                    .resolve_value(value)
                    .is_some_and(|entity| context.has_any_kind(&entity, kinds))
        }),
        Constraint::ParamHasRelation {
            param,
            predicate,
            target,
        } => params.iter().any(|(name, value)| {
            name == param
                && context
                    .resolve_value(value)
                    .is_some_and(|entity| context.has_relation(&entity, predicate, target))
        }),
    }
}

fn evaluate_rules(
    actions: &[&ActionDefinition],
    rules: &[&Rule],
    context: &EntityContext<'_>,
    call: &ToolCall,
) -> Result<Verdict, VerifyError> {
    let found = match_actions(actions, call);
    if found.occurrences.is_empty() {
        return found.settle(Verdict::Allow);
    }
    let mut violations: Vec<Violation> = Vec::new();
    for occurrence in &found.occurrences {
        for rule in rules.iter().filter(|rule| rule.action == occurrence.action) {
            if is_constraint_violated(&rule.constraint, &occurrence.params, context) {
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
    is_blocking_with_gate(&GateSection::default(), action, rule, text)
}

pub fn is_blocking_with_gate(
    section: &GateSection,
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
    let context = EntityContext::Section(section);
    Ok(!evaluate_rules(&[action], &[rule], &context, &call)?.is_allow())
}

fn is_bash_command_start(action: &ActionDefinition) -> bool {
    action.tool == "Bash" && action.field == "command" && !action.anywhere
}

fn wrap_pattern(action: &ActionDefinition, pattern: &str) -> String {
    if is_bash_command_start(action) {
        format!("^(?:{pattern})")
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

fn is_excepted_bash(exceptions: &[Regex], command_text: &str) -> bool {
    exceptions.iter().any(|exception| {
        let Some(matched) = exception.find(command_text) else {
            return false;
        };
        if matched.start() != 0 || matched.is_empty() {
            return false;
        }
        let ends_a_word = command_text[matched.end()..]
            .chars()
            .next()
            .is_none_or(|next| {
                next.is_whitespace() || COMMAND_BREAKS.contains(&next) || next == ')'
            });
        ends_a_word && !matched.as_str().contains(COMMAND_BREAKS)
    })
}

fn is_excepted_general(exceptions: &[Regex], text: &str, start: usize) -> bool {
    exceptions.iter().any(|exception| {
        let Some(captures) = exception.captures_at(text, start) else {
            return false;
        };
        let (Some(whole), Some(body)) = (captures.get(0), captures.get(2)) else {
            return false;
        };
        whole.start() == start && !body.is_empty()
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

fn collect_params(pattern: &Regex, captures: &regex::Captures<'_>) -> Vec<(String, String)> {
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
    params
}

fn match_bash_action(action: &ActionDefinition, commands: &[BashCommand], found: &mut Found) {
    let required = find_required_text(&action.pattern);
    if !required.is_empty()
        && !commands
            .iter()
            .any(|command| command.text.contains(required))
    {
        return;
    }
    let pattern = match compile_action_regex(action) {
        Ok(pattern) => pattern,
        Err(err) => {
            found.broken.get_or_insert(err);
            return;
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
    for command in commands {
        if !required.is_empty() && !command.text.contains(required) {
            continue;
        }
        let Some(captures) = pattern.captures(&command.text) else {
            continue;
        };
        if is_excepted_bash(&exceptions, &command.text) {
            continue;
        }
        let occurrence = Occurrence {
            action: action.id.clone(),
            params: collect_params(&pattern, &captures),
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

fn match_actions(actions: &[&ActionDefinition], call: &ToolCall) -> Found {
    let mut found = Found {
        occurrences: Vec::new(),
        broken: None,
    };
    let mut parsed_bash: Option<Vec<BashCommand>> = None;
    for action in actions {
        if action.tool != call.tool {
            continue;
        }
        let text: Cow<'_, str> = match call.input.get(&action.field) {
            Some(serde_json::Value::String(text)) => Cow::Borrowed(text),
            Some(other) => Cow::Owned(other.to_string()),
            None => continue,
        };
        if is_bash_command_start(action) {
            let commands = parsed_bash.get_or_insert_with(|| extract_bash_commands(&text));
            match_bash_action(action, commands, &mut found);
            continue;
        }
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
            if is_excepted_general(&exceptions, &text, whole.start()) {
                continue;
            }
            let occurrence = Occurrence {
                action: action.id.clone(),
                params: collect_params(&pattern, &captures),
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
