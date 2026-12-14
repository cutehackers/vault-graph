use vg_model::TraceLink;
use vg_model::trace::{read_trace_lines, validate_trace_link};

use crate::VerifyError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeViolation {
    pub source: Option<String>,
    pub message: String,
}

#[must_use]
pub fn check_trace_links(links: &[TraceLink]) -> Vec<ShapeViolation> {
    let mut violations = Vec::new();
    for link in links {
        for problem in validate_trace_link(link) {
            violations.push(ShapeViolation {
                source: Some(link.make_iri()),
                message: problem,
            });
        }
    }
    violations
}

pub fn check_trace_shape(trace_jsonl: &str) -> Result<Vec<ShapeViolation>, VerifyError> {
    let links =
        read_trace_lines(trace_jsonl).map_err(|err| VerifyError::Validation(err.to_string()))?;
    Ok(check_trace_links(&links))
}

#[must_use]
pub fn find_broken_links(links: &[TraceLink]) -> Vec<TraceLink> {
    links
        .iter()
        .filter(|link| !validate_trace_link(link).is_empty())
        .cloned()
        .collect()
}
