#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use vg_model::trace::{
    TraceLink, is_commit_hash, read_trace_lines, validate_trace_link, write_trace_lines,
};
use vg_model::{IntentId, shorten_hash};

const COMMIT_A: &str = "0123456789abcdef0123456789abcdef01234567";
const COMMIT_B: &str = "fedcba9876543210fedcba9876543210fedcba98";

fn make_link(block: &str, place: &str, file: &str, line: &str, commit: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make("2026-12-09-refund", block).unwrap(),
        place: place.into(),
        file: file.into(),
        evidence_line: line.into(),
        commit: commit.into(),
        target_hash: String::new(),
    }
}

#[test]
fn the_iri_is_made_from_item_place_and_file_only() {
    let link = make_link(
        "M12",
        "src/refund.rs#refund",
        "src/refund.rs",
        "pub fn refund() {",
        COMMIT_A,
    );
    let hash =
        shorten_hash("urn:vg:intent:2026-12-09-refund-m12\nsrc/refund.rs#refund\nsrc/refund.rs");
    assert_eq!(
        link.make_iri(),
        format!("urn:vg:trace:2026-12-09-refund-m12-{hash}")
    );
    assert_eq!(hash.len(), 8);
    let moved = make_link(
        "M12",
        "src/refund.rs#refund",
        "src/refund.rs",
        "pub fn refund(amount: u64) {",
        COMMIT_B,
    );
    assert_eq!(link.make_iri(), moved.make_iri());
}

#[test]
fn two_places_of_one_item_in_one_file_get_two_iris() {
    let foo = make_link("M12", "src/a.rs#Foo", "src/a.rs", "struct Foo;", COMMIT_A);
    let bar = make_link("M12", "src/a.rs#Bar", "src/a.rs", "struct Bar;", COMMIT_A);
    let other_file = make_link("M12", "src/a.rs#Foo", "src/b.rs", "struct Foo;", COMMIT_A);
    assert_ne!(foo.make_iri(), bar.make_iri());
    assert_ne!(foo.make_iri(), other_file.make_iri());
}

#[test]
fn trace_lines_round_trip_deterministically() {
    let links = vec![
        make_link("M2", "src/b.rs#B", "src/b.rs", "fn b() {", COMMIT_A),
        make_link("D1", "src/a.rs#A", "src/a.rs", "fn a() {", COMMIT_B),
        make_link("I3", "tests/x.rs", "tests/x.rs", "fn x() {", COMMIT_A),
    ];
    let mut reversed = links.clone();
    reversed.reverse();
    let text = write_trace_lines(&links);
    assert_eq!(text, write_trace_lines(&reversed));
    let parsed = read_trace_lines(&text).unwrap();
    let mut expected = links;
    expected.sort();
    assert_eq!(parsed, expected);
}

#[test]
fn a_file_without_links_is_empty() {
    assert_eq!(write_trace_lines(&[]), "");
}

#[test]
fn validates_every_trace_link_field() {
    let valid = make_link("I1", "src/a.rs", "src/a.rs", "fn a() {}", COMMIT_A);
    assert!(validate_trace_link(&valid).is_empty());
    assert!(is_commit_hash(COMMIT_A));
    assert!(!is_commit_hash("short"));
    assert!(!is_commit_hash("0123456789ABCDEF0123456789abcdef01234567"));

    let mut bad = valid;
    bad.evidence_line = "   ".into();
    bad.commit = "not-a-hash".into();
    let problems = validate_trace_link(&bad);
    assert_eq!(problems.len(), 2);
}
