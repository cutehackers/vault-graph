#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use vg_model::trace::write_trace_lines;
use vg_model::{IntentId, TraceLink};
use vg_verify::{check_trace_shape, find_broken_links};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn make_link(block: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make("2026-12-11-trace", block).unwrap(),
        place: "engine/crates/vg-model/src/trace.rs".into(),
        file: "engine/crates/vg-model/src/trace.rs".into(),
        evidence_line: "pub struct TraceLink {".into(),
        commit: COMMIT.into(),
        target_hash: String::new(),
    }
}

fn count_violations(data: &str) -> usize {
    check_trace_shape(data).unwrap().len()
}

#[test]
fn passes_a_written_trace_file() {
    let text = write_trace_lines(&[make_link("I1"), make_link("D16")]);
    assert_eq!(count_violations(&text), 0);
}

#[test]
fn passes_an_empty_trace_file() {
    assert_eq!(count_violations(&write_trace_lines(&[])), 0);
}

#[test]
fn rejects_a_link_with_an_empty_place_file_or_evidence_line() {
    let mut bad_place = make_link("I1");
    bad_place.place = String::new();
    assert!(count_violations(&write_trace_lines(&[bad_place])) > 0);

    let mut bad_file = make_link("I1");
    bad_file.file = String::new();
    assert!(count_violations(&write_trace_lines(&[bad_file])) > 0);

    let mut bad_line = make_link("I1");
    bad_line.evidence_line = String::new();
    assert!(count_violations(&write_trace_lines(&[bad_line])) > 0);
}

#[test]
fn rejects_a_commit_that_is_not_forty_lowercase_hex_digits() {
    for commit in [
        "0123456",
        "0123456789ABCDEF0123456789ABCDEF01234567",
        "0123456789abcdef0123456789abcdef0123456g",
        "0123456789abcdef0123456789abcdef012345678",
    ] {
        let mut link = make_link("I1");
        link.commit = commit.to_owned();
        assert!(
            count_violations(&write_trace_lines(&[link])) > 0,
            "{commit}"
        );
    }
}

#[test]
fn rejects_text_that_is_not_jsonl() {
    assert!(check_trace_shape("{not json").is_err());
}

#[test]
fn finds_only_the_broken_links() {
    let good = make_link("I1");
    let mut empty_line = make_link("I6");
    empty_line.evidence_line = String::new();
    let mut short_commit = make_link("A1");
    short_commit.commit = "0123456".into();
    let links = vec![good, empty_line.clone(), short_commit.clone()];
    let broken = find_broken_links(&links);
    assert_eq!(broken, vec![empty_line, short_commit]);
}

#[test]
fn finds_no_broken_links_when_all_pass() {
    let links = vec![make_link("I1"), make_link("D16")];
    assert!(find_broken_links(&links).is_empty());
}

#[test]
fn trace_shape_code_does_not_write_files() {
    let source = include_str!("../src/trace_shape.rs");
    for word in ["std::fs", "fs::", "File::", "OpenOptions", "vg_store"] {
        assert!(!source.contains(word), "{word}");
    }
}
