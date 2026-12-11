#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use vg_model::trace::{TRACE_SHAPES, TraceLink, write_trace_file, write_trace_link};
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
fn one_link_is_written_with_its_five_fields() {
    let link = make_link(
        "I1",
        "tests/refund.rs",
        "tests/refund.rs",
        "fn refund_is_\"idempotent\"() {",
        COMMIT_A,
    );
    let iri = link.make_iri();
    assert_eq!(
        write_trace_link(&link),
        format!(
            "<{iri}> a vg:TraceLink ;\n    vg:traces <urn:vg:intent:2026-12-09-refund-i1> ;\n    vg:place \"tests/refund.rs\" ;\n    vg:inFile \"tests/refund.rs\" ;\n    vg:evidenceLine \"fn refund_is_\\\"idempotent\\\"() {{\" ;\n    vg:atCommit \"{COMMIT_A}\" .\n"
        )
    );
}

#[test]
fn the_file_sorts_links_by_item_place_and_file_and_wraps_each() {
    let links = vec![
        make_link("M2", "src/b.rs#B", "src/b.rs", "fn b() {", COMMIT_A),
        make_link("D1", "src/z.rs#Z", "src/z.rs", "fn z() {", COMMIT_B),
        make_link("D1", "src/a.rs#A", "src/c.rs", "fn a() {", COMMIT_A),
        make_link("D1", "src/a.rs#A", "src/a.rs", "fn a() {", COMMIT_A),
    ];
    let text = write_trace_file(&links);
    assert!(text.starts_with(vg_model::vocab::HEADER));
    let begins: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("# vg:begin <"))
        .collect();
    let ends: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("# vg:end <"))
        .collect();
    let expected: Vec<String> = [&links[3], &links[2], &links[1], &links[0]]
        .iter()
        .map(|link| format!("{}>", link.make_iri()))
        .collect();
    assert_eq!(begins, expected);
    assert_eq!(ends, expected);
    for link in &links {
        let iri = link.make_iri();
        let block = format!(
            "\n# vg:begin <{iri}>\n{}# vg:end <{iri}>\n",
            write_trace_link(link)
        );
        assert!(text.contains(&block));
    }
}

#[test]
fn the_same_links_in_any_order_give_the_same_bytes() {
    let links = vec![
        make_link("M2", "src/b.rs#B", "src/b.rs", "fn b() {", COMMIT_A),
        make_link("D1", "src/a.rs#A", "src/a.rs", "fn a() {", COMMIT_B),
        make_link("I3", "tests/x.rs", "tests/x.rs", "fn x() {", COMMIT_A),
    ];
    let mut reversed = links.clone();
    reversed.reverse();
    assert_eq!(write_trace_file(&links), write_trace_file(&reversed));
}

#[test]
fn the_file_has_no_time_or_person() {
    let links = vec![make_link(
        "M2",
        "src/b.rs#B",
        "src/b.rs",
        "fn b() {",
        COMMIT_A,
    )];
    let text = write_trace_file(&links);
    let body = text.strip_prefix(vg_model::vocab::HEADER).unwrap();
    let predicates: Vec<&str> = body
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with("# vg:"))
        .filter_map(|line| {
            line.split_whitespace()
                .nth(if line.starts_with('<') { 1 } else { 0 })
        })
        .collect();
    assert_eq!(
        predicates,
        [
            "a",
            "vg:traces",
            "vg:place",
            "vg:inFile",
            "vg:evidenceLine",
            "vg:atCommit"
        ]
    );
    for word in ["time", "date", "author", "user", "@"] {
        assert!(!body.contains(word), "{word} appears in {body}");
    }
}

#[test]
fn a_file_without_links_is_the_header_only() {
    assert_eq!(write_trace_file(&[]), vg_model::vocab::HEADER);
}

fn read_property(shapes: &str, path: &str) -> String {
    let start = shapes
        .find(&format!("sh:path {path} "))
        .unwrap_or_else(|| panic!("{path} has no property shape"));
    let end = shapes[start..]
        .find(" ]")
        .map_or(shapes.len(), |at| start + at);
    shapes[start..end].to_owned()
}

#[test]
fn the_shapes_ask_exactly_one_of_each_field() {
    assert!(TRACE_SHAPES.contains("sh:targetClass vg:TraceLink"));
    for path in [
        "vg:traces",
        "vg:place",
        "vg:inFile",
        "vg:evidenceLine",
        "vg:atCommit",
    ] {
        let property = read_property(TRACE_SHAPES, path);
        assert!(property.contains("sh:minCount 1"), "{path}: {property}");
        assert!(property.contains("sh:maxCount 1"), "{path}: {property}");
        assert_eq!(TRACE_SHAPES.matches(&format!("sh:path {path} ")).count(), 1);
    }
    assert!(read_property(TRACE_SHAPES, "vg:traces").contains("sh:nodeKind sh:IRI"));
    assert!(read_property(TRACE_SHAPES, "vg:evidenceLine").contains("sh:minLength 1"));
    assert!(read_property(TRACE_SHAPES, "vg:atCommit").contains("^[0-9a-f]{40}$"));
}
