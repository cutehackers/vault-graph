use vg_model::TraceLink;
use vg_model::trace::{TRACE_SHAPES, write_trace_file};

use crate::{RuleChecker, ShapeViolation, VerifyError};

pub fn check_trace_shape(
    checker: &impl RuleChecker,
    trace_ttl: &str,
) -> Result<Vec<ShapeViolation>, VerifyError> {
    checker.find_violations(TRACE_SHAPES, trace_ttl)
}

pub fn find_broken_links(
    checker: &impl RuleChecker,
    links: &[TraceLink],
) -> Result<Vec<TraceLink>, VerifyError> {
    if check_trace_shape(checker, &write_trace_file(links))?.is_empty() {
        return Ok(Vec::new());
    }
    let mut broken = Vec::new();
    for link in links {
        let text = write_trace_file(std::slice::from_ref(link));
        if !check_trace_shape(checker, &text)?.is_empty() {
            broken.push(link.clone());
        }
    }
    Ok(broken)
}
