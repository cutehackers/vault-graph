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

const REPAIR_MIN_WORDS: usize = 4;
const REPAIR_MIN_SHARE: f32 = 0.85;
const REPAIR_MIN_LETTERS: usize = 12;
const REPAIR_MIN_LETTER_SHARE: f32 = 0.9;

fn drop_link_targets(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        kept.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        rest = after.find(')').map_or("", |end| &after[end + 1..]);
        kept.push(' ');
    }
    kept.push_str(rest);
    kept
}

fn split_words(text: &str) -> Vec<String> {
    drop_link_targets(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

const REPAIR_MAX_SENTENCES: usize = 3;

fn split_line_into_sentences(line: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut marks = line.char_indices().peekable();
    while let Some((at, c)) = marks.next() {
        let ends_here = matches!(c, '.' | '!' | '?' | '。')
            && marks.peek().is_none_or(|(_, next)| next.is_whitespace());
        if ends_here {
            let end = at + c.len_utf8();
            spans.push((start, end));
            start = end;
        }
    }
    spans.push((start, line.len()));
    spans.retain(|(from, to)| !line[*from..*to].trim().is_empty());
    spans
}

fn list_passages(text: &str) -> Vec<&str> {
    let mut passages = Vec::new();
    for line in text.lines() {
        let spans = split_line_into_sentences(line);
        for first in 0..spans.len() {
            for last in first..spans.len().min(first + REPAIR_MAX_SENTENCES) {
                passages.push(line[spans[first].0..spans[last].1].trim());
            }
        }
    }
    passages
}

fn count_shared_in_order<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for item in a {
        let mut diagonal = 0;
        for (j, other) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if item == other {
                diagonal + 1
            } else {
                above.max(row[j])
            };
            diagonal = above;
        }
    }
    row[b.len()]
}

fn measure_share<T: PartialEq>(a: &[T], b: &[T]) -> f32 {
    let longer = a.len().max(b.len());
    if longer == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let share = count_shared_in_order(a, b) as f32 / longer as f32;
    share
}

fn list_letters(words: &[String]) -> Vec<char> {
    words.iter().flat_map(|word| word.chars()).collect()
}

pub(crate) fn find_sentence_meant_by(quote: &str, text: &str) -> Option<String> {
    let wanted = split_words(quote);
    let wanted_letters = list_letters(&wanted);
    if wanted.len() < REPAIR_MIN_WORDS || wanted_letters.len() < REPAIR_MIN_LETTERS {
        return None;
    }
    list_passages(text)
        .into_iter()
        .filter(|passage| !passage.starts_with('#'))
        .filter_map(|passage| {
            let words = split_words(passage);
            let by_words = measure_share(&wanted, &words);
            if by_words >= REPAIR_MIN_SHARE {
                return Some((by_words, passage));
            }
            let by_letters = measure_share(&wanted_letters, &list_letters(&words));
            (by_letters >= REPAIR_MIN_LETTER_SHARE).then_some((by_letters, passage))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, passage)| passage.to_owned())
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

fn is_part_of_a_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

fn has_whole_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(offset) = text[from..].find(word) {
        let start = from + offset;
        let end = start + word.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if !before.is_some_and(is_part_of_a_word) && !after.is_some_and(is_part_of_a_word) {
            return true;
        }
        from = start + text[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn is_short_code(span: &str) -> bool {
    span.split_whitespace().count() <= 4
        && !span
            .chars()
            .any(|c| matches!(c, '<' | '>' | '\'' | '"' | '|' | '=' | '$' | '(' | ')'))
}

pub(crate) fn find_code_that_holds(name: &str, sentence: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return None;
    }
    let parts: Vec<&str> = sentence.split('`').collect();
    if parts.len() < 3 {
        return None;
    }
    let prose: Vec<&str> = parts.iter().step_by(2).copied().collect();
    if has_whole_word(&prose.join(" ").to_lowercase(), &name) {
        return None;
    }
    let mut holding: Vec<&str> = Vec::new();
    for span in parts.iter().skip(1).step_by(2).map(|span| span.trim()) {
        let folded = span.to_lowercase();
        if folded == name {
            return None;
        }
        if has_whole_word(&folded, &name) && is_short_code(span) && !holding.contains(&span) {
            holding.push(span);
        }
    }
    match holding.as_slice() {
        [only] => Some((*only).to_owned()),
        _ => None,
    }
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

pub(crate) fn is_sentence_of(quote: &str, text: &str) -> bool {
    is_grounded(quote, text) && !is_heading(quote, text)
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

    const TEXT: &str = "# Install\n\nThe script downloads the newest engine release, checks its SHA-256 and installs it as `~/.local/bin/vg`. Run it again to update.\n\n- **billing-api** uses [PostgreSQL](https://postgresql.org) for invoices.\n";

    #[test]
    fn a_quote_with_one_wrong_character_is_replaced_by_the_sentence_of_the_text() {
        let quote = "The script downloads the newest engine release, checks its SHA-265 and installs it as `~/.local/bin/vg`.";
        assert!(!is_grounded(quote, TEXT));
        let found = find_sentence_meant_by(quote, TEXT).unwrap();
        assert!(found.contains("SHA-256"), "{found}");
        assert!(is_grounded(&found, TEXT));
    }

    #[test]
    fn a_quote_without_the_markup_of_the_text_is_replaced_by_the_sentence_of_the_text() {
        let quote = "billing-api uses PostgreSQL for invoices.";
        assert!(!is_grounded(quote, TEXT));
        let found = find_sentence_meant_by(quote, TEXT).unwrap();
        assert_eq!(
            found,
            "- **billing-api** uses [PostgreSQL](https://postgresql.org) for invoices."
        );
    }

    #[test]
    fn a_quote_over_two_sentences_with_a_repeated_word_is_replaced_by_both_sentences() {
        let quote = "The script downloads the newest engine release, checks its SHA-256 and installs it as `~/.local/bin/vg`. Run it again again to update.";
        assert!(!is_grounded(quote, TEXT));
        let found = find_sentence_meant_by(quote, TEXT).unwrap();
        assert!(found.ends_with("Run it again to update."), "{found}");
        assert!(found.starts_with("The script downloads"), "{found}");
    }

    #[test]
    fn a_korean_quote_with_a_doubled_ending_is_replaced_by_the_sentence_of_the_text() {
        let text =
            "플랫폼팀이 gateway와 배포 파이프라인을 관리한다. 인증팀이 auth-api를 운영한다.\n";
        let quote = "플랫폼팀이 gateway와 배포 파이프라인을 관리한다한다.";
        assert!(!is_grounded(quote, text));
        assert_eq!(
            find_sentence_meant_by(quote, text).unwrap(),
            "플랫폼팀이 gateway와 배포 파이프라인을 관리한다."
        );
        assert_eq!(
            find_sentence_meant_by("플랫폼팀이 gateway와 배포 파이프라인을 버린다.", text),
            None
        );
    }

    #[test]
    fn a_quote_that_says_something_else_or_is_short_finds_no_sentence() {
        assert_eq!(
            find_sentence_meant_by("billing-api uses MySQL for reports and logs.", TEXT),
            None
        );
        assert_eq!(find_sentence_meant_by("Run it again", TEXT), None);
        assert_eq!(find_sentence_meant_by("", TEXT), None);
    }
}
