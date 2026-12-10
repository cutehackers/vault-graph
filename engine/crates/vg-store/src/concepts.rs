use std::fs;
use std::path::PathBuf;

use crate::{Store, StoreError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConceptLine {
    pub concept: String,
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConceptMap {
    pub lines: Vec<ConceptLine>,
    pub broken: Vec<String>,
}

impl ConceptMap {
    #[must_use]
    pub fn find_patterns(&self, concept: &str) -> Vec<&str> {
        self.lines
            .iter()
            .filter(|line| line.concept == concept)
            .flat_map(|line| line.patterns.iter().map(String::as_str))
            .collect()
    }

    #[must_use]
    pub fn find_concept(&self, path: &str) -> Option<&str> {
        self.lines
            .iter()
            .find(|line| {
                line.patterns
                    .iter()
                    .any(|pattern| is_pattern_match(pattern, path))
            })
            .map(|line| line.concept.as_str())
    }
}

fn is_pattern_valid(pattern: &str) -> bool {
    if pattern
        .chars()
        .any(|letter| matches!(letter, '!' | '[' | ']' | '?' | '\\'))
    {
        return false;
    }
    let body = pattern.strip_prefix('/').unwrap_or(pattern);
    let body = body.strip_suffix('/').unwrap_or(body);
    !body.is_empty()
        && body
            .split('/')
            .all(|segment| !segment.is_empty() && (segment == "**" || !segment.contains("**")))
}

fn parse_concept_line(line: &str) -> Result<ConceptLine, String> {
    let Some((concept, rest)) = line.split_once(':') else {
        return Err(format!(
            "the concept line \"{line}\" has no colon. Write it as name: pattern pattern"
        ));
    };
    let concept = concept.trim();
    if concept.is_empty() {
        return Err(format!("the concept line \"{line}\" has no concept name"));
    }
    let patterns: Vec<String> = rest.split_whitespace().map(str::to_owned).collect();
    if patterns.is_empty() {
        return Err(format!("the concept line \"{line}\" has no path pattern"));
    }
    if let Some(pattern) = patterns.iter().find(|pattern| !is_pattern_valid(pattern)) {
        return Err(format!(
            "the concept line \"{line}\" has the pattern {pattern}. A pattern is a file path, a folder ending in /, *, or **"
        ));
    }
    Ok(ConceptLine {
        concept: concept.to_owned(),
        patterns,
    })
}

#[must_use]
pub fn read_concept_text(text: &str) -> ConceptMap {
    let mut map = ConceptMap::default();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        match parse_concept_line(line) {
            Ok(parsed) => map.lines.push(parsed),
            Err(message) => map.broken.push(message),
        }
    }
    map
}

fn is_segment_match(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|skip| is_segment_match(rest, &text[skip..])),
        Some((letter, rest)) => text
            .split_first()
            .is_some_and(|(first, tail)| first == letter && is_segment_match(rest, tail)),
    }
}

fn is_segments_match(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| is_segments_match(rest, &path[skip..])),
        Some((segment, rest)) => path.split_first().is_some_and(|(first, tail)| {
            let pattern_letters: Vec<char> = segment.chars().collect();
            let text_letters: Vec<char> = first.chars().collect();
            is_segment_match(&pattern_letters, &text_letters) && is_segments_match(rest, tail)
        }),
    }
}

#[must_use]
pub fn is_pattern_match(pattern: &str, path: &str) -> bool {
    if !is_pattern_valid(pattern) {
        return false;
    }
    let anchored = pattern.starts_with('/');
    let body = pattern.strip_prefix('/').unwrap_or(pattern);
    let folder_only = body.ends_with('/');
    let body = body.strip_suffix('/').unwrap_or(body);
    let mut segments: Vec<&str> = Vec::new();
    if !anchored && !body.contains('/') {
        segments.push("**");
    }
    segments.extend(body.split('/'));
    let path = path.strip_prefix("./").unwrap_or(path);
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let last = if folder_only {
        parts.len().saturating_sub(1)
    } else {
        parts.len()
    };
    (1..=last).any(|end| is_segments_match(&segments, &parts[..end]))
}

impl Store {
    #[must_use]
    pub fn locate_concept_file(&self) -> PathBuf {
        self.locate_root().join("ontology").join("concepts")
    }

    pub fn read_concept_map(&self) -> Result<ConceptMap, StoreError> {
        let path = self.locate_concept_file();
        match fs::read_to_string(&path) {
            Ok(text) => Ok(read_concept_text(&text)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(ConceptMap::default()),
            Err(err) => Err(StoreError::wrap_io(&path)(err)),
        }
    }
}
