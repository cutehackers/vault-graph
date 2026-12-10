use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestOutcome {
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    pub name: String,
    pub classname: String,
    pub outcome: TestOutcome,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestReport {
    pub cases: Vec<TestCase>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TestReportError {
    #[error("the test report has no testsuite or testcase element, so it is not JUnit XML")]
    NotJunit,
    #[error("the test report breaks off inside {0}")]
    Unclosed(&'static str),
}

struct Tag<'a> {
    name: &'a str,
    attributes: Vec<(&'a str, String)>,
    is_closing: bool,
    is_empty: bool,
}

impl Tag<'_> {
    fn read_attribute(&self, name: &str) -> String {
        self.attributes
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }
}

const SKIPPED_MARKUP: &[(&str, &str, &str)] = &[
    ("<!--", "-->", "a comment"),
    ("<![CDATA[", "]]>", "a CDATA section"),
    ("<?", "?>", "a processing instruction"),
    ("<!", ">", "a declaration"),
];

fn skip_markup(rest: &str) -> Result<Option<&str>, TestReportError> {
    for (start, end, what) in SKIPPED_MARKUP {
        if let Some(body) = rest.strip_prefix(start) {
            return match body.find(end) {
                Some(at) => Ok(Some(&body[at + end.len()..])),
                None => Err(TestReportError::Unclosed(what)),
            };
        }
    }
    Ok(None)
}

fn find_tag_end(rest: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in rest.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), _) if open == c => quote = None,
            (None, '>') => return Some(at),
            _ => {}
        }
    }
    None
}

fn decode_entities(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else {
            break;
        };
        let entity = &rest[1..end];
        let character = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|digits| digits.parse().ok())
                })
                .and_then(char::from_u32),
        };
        match character {
            Some(character) => {
                decoded.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

fn read_attributes(mut text: &str) -> Vec<(&str, String)> {
    let mut attributes = Vec::new();
    loop {
        text = text.trim_start();
        let Some(equals) = text.find('=') else {
            return attributes;
        };
        let key = text[..equals].trim();
        let after = text[equals + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return attributes;
        };
        let body = &after[1..];
        let Some(close) = body.find(quote) else {
            return attributes;
        };
        attributes.push((key, decode_entities(&body[..close])));
        text = &body[close + 1..];
    }
}

fn read_tag(rest: &str) -> Result<(Tag<'_>, &str), TestReportError> {
    let end = find_tag_end(rest).ok_or(TestReportError::Unclosed("a tag"))?;
    let mut inner = &rest[1..end];
    let is_closing = inner.starts_with('/');
    if is_closing {
        inner = &inner[1..];
    }
    let is_empty = inner.ends_with('/');
    if is_empty {
        inner = &inner[..inner.len() - 1];
    }
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let name = &inner[..name_end];
    let name = name.rsplit(':').next().unwrap_or(name);
    let tag = Tag {
        name,
        attributes: read_attributes(&inner[name_end..]),
        is_closing,
        is_empty,
    };
    Ok((tag, &rest[end + 1..]))
}

fn mark_outcome(case: &mut TestCase, outcome: TestOutcome) {
    if case.outcome != TestOutcome::Failed {
        case.outcome = outcome;
    }
}

pub fn read_junit_report(text: &str) -> Result<TestReport, TestReportError> {
    let mut cases = Vec::new();
    let mut open: Option<TestCase> = None;
    let mut is_junit = false;
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        if let Some(after) = skip_markup(rest)? {
            rest = after;
            continue;
        }
        let (tag, after) = read_tag(rest)?;
        rest = after;
        match (tag.name, tag.is_closing) {
            ("testsuites" | "testsuite", _) => is_junit = true,
            ("testcase", false) => {
                is_junit = true;
                cases.extend(open.take());
                let case = TestCase {
                    name: tag.read_attribute("name"),
                    classname: tag.read_attribute("classname"),
                    outcome: TestOutcome::Passed,
                };
                if tag.is_empty {
                    cases.push(case);
                } else {
                    open = Some(case);
                }
            }
            ("testcase", true) => cases.extend(open.take()),
            ("failure" | "error", false) => {
                if let Some(case) = open.as_mut() {
                    mark_outcome(case, TestOutcome::Failed);
                }
            }
            ("skipped", false) => {
                if let Some(case) = open.as_mut() {
                    mark_outcome(case, TestOutcome::Skipped);
                }
            }
            _ => {}
        }
    }
    cases.extend(open.take());
    if !is_junit {
        return Err(TestReportError::NotJunit);
    }
    Ok(TestReport { cases })
}
