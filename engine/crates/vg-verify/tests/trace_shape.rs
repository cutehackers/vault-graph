#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use vg_model::trace::write_trace_file;
use vg_model::{IntentId, TraceLink};
use vg_verify::{ShaclChecker, check_trace_shape, find_broken_links};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

const PREFIXES: &str = "@prefix vg: <urn:vg:ns:> .\n";

fn make_link(block: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make("2026-12-11-trace", block).unwrap(),
        place: "engine/crates/vg-model/src/trace.rs".into(),
        file: "engine/crates/vg-model/src/trace.rs".into(),
        evidence_line: "pub struct TraceLink {".into(),
        commit: COMMIT.into(),
    }
}

fn write_link(fields: &[&str]) -> String {
    let mut out = format!("{PREFIXES}\n<urn:vg:trace:one> a vg:TraceLink");
    for field in fields {
        out.push_str(" ;\n    ");
        out.push_str(field);
    }
    out.push_str(" .\n");
    out
}

const ITEM: &str = "vg:traces <urn:vg:intent:2026-12-11-trace:i1>";
const PLACE: &str = "vg:place \"engine/src/trace.rs\"";
const FILE: &str = "vg:inFile \"engine/src/trace.rs\"";
const LINE: &str = "vg:evidenceLine \"pub struct TraceLink {\"";
const AT: &str = "vg:atCommit \"0123456789abcdef0123456789abcdef01234567\"";

fn count_violations(data: &str) -> usize {
    check_trace_shape(&ShaclChecker, data).unwrap().len()
}

#[test]
fn passes_a_link_with_each_field_once() {
    assert_eq!(
        count_violations(&write_link(&[ITEM, PLACE, FILE, LINE, AT])),
        0
    );
}

#[test]
fn passes_a_written_trace_file() {
    let text = write_trace_file(&[make_link("I1"), make_link("D16")]);
    assert_eq!(count_violations(&text), 0);
}

#[test]
fn passes_an_empty_trace_file() {
    assert_eq!(count_violations(&write_trace_file(&[])), 0);
}

#[test]
fn rejects_a_link_without_an_item() {
    assert!(count_violations(&write_link(&[PLACE, FILE, LINE, AT])) > 0);
}

#[test]
fn rejects_a_link_without_a_file() {
    assert!(count_violations(&write_link(&[ITEM, PLACE, LINE, AT])) > 0);
}

#[test]
fn rejects_a_link_without_an_evidence_line() {
    assert!(count_violations(&write_link(&[ITEM, PLACE, FILE, AT])) > 0);
}

#[test]
fn rejects_a_link_without_a_commit() {
    assert!(count_violations(&write_link(&[ITEM, PLACE, FILE, LINE])) > 0);
}

#[test]
fn rejects_a_link_with_two_evidence_lines() {
    let second = "vg:evidenceLine \"pub fn make_iri(&self) -> String {\"";
    assert!(count_violations(&write_link(&[ITEM, PLACE, FILE, LINE, second, AT])) > 0);
}

#[test]
fn rejects_a_link_with_an_empty_evidence_line() {
    let empty = "vg:evidenceLine \"\"";
    assert!(count_violations(&write_link(&[ITEM, PLACE, FILE, empty, AT])) > 0);
}

#[test]
fn rejects_a_commit_that_is_not_forty_lowercase_hex_digits() {
    for commit in [
        "0123456",
        "0123456789ABCDEF0123456789ABCDEF01234567",
        "0123456789abcdef0123456789abcdef0123456g",
        "0123456789abcdef0123456789abcdef012345678",
    ] {
        let at = format!("vg:atCommit \"{commit}\"");
        assert!(
            count_violations(&write_link(&[ITEM, PLACE, FILE, LINE, &at])) > 0,
            "{commit}"
        );
    }
}

#[test]
fn rejects_text_that_is_not_turtle() {
    assert!(check_trace_shape(&ShaclChecker, "<urn:vg:trace:one> a").is_err());
}

#[test]
fn finds_only_the_broken_links() {
    let good = make_link("I1");
    let mut empty_line = make_link("I6");
    empty_line.evidence_line = String::new();
    let mut short_commit = make_link("A1");
    short_commit.commit = "0123456".into();
    let links = vec![good, empty_line.clone(), short_commit.clone()];
    let broken = find_broken_links(&ShaclChecker, &links).unwrap();
    assert_eq!(broken, vec![empty_line, short_commit]);
}

#[test]
fn finds_no_broken_links_when_all_pass() {
    let links = vec![make_link("I1"), make_link("D16")];
    assert!(find_broken_links(&ShaclChecker, &links).unwrap().is_empty());
}

#[test]
fn trace_shape_code_does_not_write_files() {
    let source = include_str!("../src/trace_shape.rs");
    for word in ["std::fs", "fs::", "File::", "OpenOptions", "vg_store"] {
        assert!(!source.contains(word), "{word}");
    }
}
