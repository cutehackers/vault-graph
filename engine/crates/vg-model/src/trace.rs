use serde::{Deserialize, Serialize};

use crate::{IntentId, ModelError, shorten_hash};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TraceLink {
    pub item: IntentId,
    pub place: String,
    pub file: String,
    pub evidence_line: String,
    pub commit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub target_hash: String,
}

impl TraceLink {
    pub const NAMESPACE: &'static str = "urn:vg:trace:";

    #[must_use]
    pub fn make_iri(&self) -> String {
        let key = format!("{}\n{}\n{}", self.item.format_iri(), self.place, self.file);
        format!(
            "{}{}-{}",
            Self::NAMESPACE,
            self.item.read_text(),
            shorten_hash(&key)
        )
    }
}

#[must_use]
pub fn is_commit_hash(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[must_use]
pub fn validate_trace_link(link: &TraceLink) -> Vec<String> {
    let mut problems = Vec::new();
    if link.item.read_text().is_empty() {
        problems.push("missing intent item".to_owned());
    }
    if link.place.trim().is_empty() {
        problems.push("place must not be empty".to_owned());
    }
    if link.file.trim().is_empty() {
        problems.push("file must not be empty".to_owned());
    }
    if link.evidence_line.trim().is_empty() {
        problems.push("evidence_line must not be empty".to_owned());
    }
    if !is_commit_hash(&link.commit) {
        problems.push(format!(
            "commit {:?} must be 40 lowercase hex characters",
            link.commit
        ));
    }
    problems
}

#[must_use]
pub fn write_trace_lines(links: &[TraceLink]) -> String {
    let mut sorted: Vec<&TraceLink> = links.iter().collect();
    sorted.sort();
    sorted.dedup();
    let mut out = String::new();
    for link in sorted {
        if let Ok(line) = serde_json::to_string(link) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

pub fn read_trace_lines(text: &str) -> Result<Vec<TraceLink>, ModelError> {
    let mut links = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let link: TraceLink = serde_json::from_str(trimmed)
            .map_err(|err| ModelError::InvalidTrace(format!("line {}: {err}", index + 1)))?;
        links.push(link);
    }
    links.sort();
    Ok(links)
}
