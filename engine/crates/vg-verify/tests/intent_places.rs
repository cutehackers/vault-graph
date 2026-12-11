#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, Store};
use vg_verify::{Fingerprint, IntentPlaces, OtherEvidence, list_place_sources};

const SPEC: &str = "2026-12-10-refund";
const OLD_SPEC: &str = "2026-11-01-refund";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn make_item(spec: &str, block: &str, title: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: IntentId::make(spec, block).unwrap().format_iri(),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: block.get(..1).unwrap_or_default().to_owned(),
        title: title.to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..IntentEntry::default()
    }
}

fn make_relation(spec: &str, block: &str, from: &str, rel: &str, to: &str) -> IntentEntry {
    let mut item = make_item(spec, block, "Refund uses Payment", &[]);
    item.fields = [("from", from), ("rel", rel), ("to", to)]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    item
}

fn make_items_layer(items: Vec<IntentEntry>) -> IntentLayer {
    IntentLayer {
        items,
        ..IntentLayer::default()
    }
}

fn make_link(spec: &str, block: &str, place: &str, file: &str, line: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make(spec, block).unwrap(),
        place: place.to_owned(),
        file: file.to_owned(),
        evidence_line: line.to_owned(),
        commit: COMMIT.to_owned(),
    }
}

fn make_layer() -> IntentLayer {
    IntentLayer {
        items: vec![IntentEntry {
            iri: "urn:vg:intent:2026-12-10-refund-i3".into(),
            spec: "2026-12-10-refund".into(),
            block: "I3".into(),
            kind: "I".into(),
            title: "Refund never exceeds the payment".into(),
            places: vec!["./src/refund.rs#validate".into()],
            supersedes: Vec::new(),
            covers: Vec::new(),
            checks: Vec::new(),
            fields: Vec::new(),
        }],
        ..IntentLayer::default()
    }
}

#[test]
fn the_place_cache_reads_back_only_with_the_same_fingerprint_and_format() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.ttl");
    fs::write(&source, "one\n").unwrap();
    let measure = || Fingerprint::measure(std::slice::from_ref(&source));
    let places = IntentPlaces::build(&make_layer(), &[], &[]);
    let text = places.format(&measure()).unwrap();
    let read = IntentPlaces::parse_fresh(&text, &measure()).unwrap();
    assert_eq!(read, places);
    assert_eq!(read.find("src/refund.rs")[0].block, "I3");
    let other = text.replacen("vg-intent-places 3", "vg-intent-places 999", 1);
    assert_eq!(IntentPlaces::parse_fresh(&other, &measure()), None);
    assert_eq!(
        IntentPlaces::parse_fresh("vg-intent-places 1\n", &measure()),
        None
    );
    fs::write(&source, "changed\n").unwrap();
    assert_eq!(IntentPlaces::parse_fresh(&text, &measure()), None);
}

#[test]
fn a_file_with_only_a_trace_link_is_found_with_its_evidence_line() {
    let layer = make_items_layer(vec![
        make_relation(SPEC, "M2", "Refund", "uses", "Payment"),
        make_item(SPEC, "I3", "Refund never exceeds the payment", &[]),
    ]);
    let links = [
        make_link(
            SPEC,
            "M2",
            "Refund uses Payment",
            "./src/refund.rs",
            "use crate::payment::Payment;",
        ),
        make_link(
            SPEC,
            "I3",
            "I3 Refund never exceeds the payment",
            "tests/refund.rs",
            "fn i3_refund_never_exceeds_the_payment() {",
        ),
    ];
    let places = IntentPlaces::build(&layer, &[], &links);
    let found = places.find("src/refund.rs");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].block, "M2");
    assert_eq!(found[0].kind, "M");
    assert_eq!(found[0].title, "Refund uses Payment");
    assert_eq!(found[0].evidence_line, "use crate::payment::Payment;");
    let tested = places.find("tests/refund.rs");
    assert_eq!(tested.len(), 1);
    assert_eq!(tested[0].block, "I3");
    assert_eq!(
        tested[0].evidence_line,
        "fn i3_refund_never_exceeds_the_payment() {"
    );
}

#[test]
fn an_item_found_by_its_place_or_an_observed_link_gets_the_evidence_line() {
    let layer = make_items_layer(vec![
        make_item(
            SPEC,
            "D1",
            "Refund is a function",
            &["src/refund.rs#refund"],
        ),
        make_item(SPEC, "D2", "Refund is logged", &["src/log.rs#log"]),
        make_item(SPEC, "D4", "Refund is audited", &["src/audit.rs#audit"]),
    ]);
    let observed = [(
        IntentId::make(SPEC, "D2").unwrap().format_iri(),
        "src/refund.rs".to_owned(),
    )];
    let links = [make_link(
        SPEC,
        "D1",
        "src/refund.rs#refund",
        "src/refund.rs",
        "pub fn refund(amount: u64) {",
    )];
    let places = IntentPlaces::build(&layer, &observed, &links);
    let found = places.find("src/refund.rs");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].block, "D1");
    assert_eq!(found[0].evidence_line, "pub fn refund(amount: u64) {");
    assert_eq!(found[1].block, "D2");
    assert_eq!(found[1].evidence_line, "");
    assert_eq!(places.find("src/audit.rs")[0].evidence_line, "");
}

#[test]
fn a_link_that_is_no_longer_promised_stays_out_of_the_table() {
    let mut newer = make_item(SPEC, "D1", "Refund is a function", &["src/b.rs#refund"]);
    newer.supersedes = vec![IntentId::make(OLD_SPEC, "D1").unwrap().format_iri()];
    let layer = make_items_layer(vec![
        make_item(OLD_SPEC, "D1", "Refund is a method", &["src/old.rs#refund"]),
        newer,
    ]);
    let links = [
        make_link(
            OLD_SPEC,
            "D1",
            "src/old.rs#refund",
            "src/old.rs",
            "fn refund(&self) {",
        ),
        make_link(
            SPEC,
            "D1",
            "src/a.rs#refund",
            "src/a.rs",
            "pub fn refund(amount: u64) {",
        ),
        make_link(
            "2026-10-01-gone",
            "D1",
            "src/gone.rs#refund",
            "src/gone.rs",
            "fn refund() {",
        ),
    ];
    let places = IntentPlaces::build(&layer, &[], &links);
    assert!(places.find("src/old.rs").is_empty());
    assert!(places.find("src/a.rs").is_empty());
    assert!(places.find("src/gone.rs").is_empty());
    let found = places.find("src/b.rs");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].evidence_line, "");
}

#[test]
fn several_links_of_one_item_to_one_file_keep_the_first_line_in_place_order() {
    let layer = make_items_layer(vec![make_item(
        SPEC,
        "D1",
        "Refund is a function",
        &["src/refund.rs#validate", "src/refund.rs#refund"],
    )]);
    let links = [
        make_link(
            SPEC,
            "D1",
            "src/refund.rs#validate",
            "src/refund.rs",
            "fn validate(amount: u64) {",
        ),
        make_link(
            SPEC,
            "D1",
            "src/refund.rs#refund",
            "./src/refund.rs",
            "pub fn refund(amount: u64) {",
        ),
    ];
    let places = IntentPlaces::build(&layer, &[], &links);
    let found = places.find("src/refund.rs");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].evidence_line, "pub fn refund(amount: u64) {");
    let turned: Vec<TraceLink> = links.iter().rev().cloned().collect();
    assert_eq!(IntentPlaces::build(&layer, &[], &turned), places);
}

#[test]
fn the_evidence_line_reads_back_from_the_cache_text() {
    let layer = make_items_layer(vec![make_relation(SPEC, "M2", "Refund", "uses", "Payment")]);
    let links = [make_link(
        SPEC,
        "M2",
        "Refund uses Payment",
        "src/refund.rs",
        "use crate::payment::Payment;",
    )];
    let places = IntentPlaces::build(&layer, &[], &links);
    let fingerprint = Fingerprint::measure(&[]);
    let text = places.format(&fingerprint).unwrap();
    let read = IntentPlaces::parse_fresh(&text, &fingerprint).unwrap();
    assert_eq!(read, places);
    assert_eq!(
        read.find("src/refund.rs")[0].evidence_line,
        "use crate::payment::Payment;"
    );
}

#[test]
fn a_cache_text_of_format_1_is_discarded() {
    let fingerprint = Fingerprint::measure(&[]);
    let places = IntentPlaces::build(&make_layer(), &[], &[]);
    let text = places.format(&fingerprint).unwrap();
    assert!(text.starts_with("vg-intent-places 3\n"));
    assert_eq!(IntentPlaces::parse_fresh(&text, &fingerprint), Some(places));
    let old = text.replacen("vg-intent-places 3", "vg-intent-places 1", 1);
    assert_eq!(IntentPlaces::parse_fresh(&old, &fingerprint), None);
}

#[test]
fn the_place_sources_name_the_trace_files_so_a_trace_change_remakes_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    let before = Fingerprint::measure(&list_place_sources(&store));
    let folder = store.locate_trace_folder();
    fs::create_dir_all(&folder).unwrap();
    let trace = store.locate_trace_file(SPEC);
    fs::write(&trace, "one\n").unwrap();
    assert!(list_place_sources(&store).contains(&trace));
    let added = Fingerprint::measure(&list_place_sources(&store));
    assert_ne!(added, before);
    fs::write(&trace, "changed\n").unwrap();
    let changed = Fingerprint::measure(&list_place_sources(&store));
    assert_ne!(changed, added);
    let places = IntentPlaces::build(&make_layer(), &[], &[]);
    let text = places.format(&added).unwrap();
    assert_eq!(IntentPlaces::parse_fresh(&text, &changed), None);
}

#[test]
fn a_trace_cell_carries_its_commit_and_the_other_files_of_the_same_place() {
    let layer = make_items_layer(vec![
        make_relation(SPEC, "M2", "Refund", "uses", "Payment"),
        make_item(SPEC, "D4", "Refund is validated", &["src/a.rs#validate"]),
    ]);
    let place = "Refund uses Payment";
    let links = [
        make_link(SPEC, "M2", place, "src/a.rs", "use crate::payment::Pay;"),
        make_link(
            SPEC,
            "M2",
            place,
            "src/b.rs",
            "use crate::payment::Payment;",
        ),
        make_link(
            SPEC,
            "D4",
            "src/a.rs#validate",
            "src/a.rs",
            "fn validate() {}",
        ),
    ];
    let places = IntentPlaces::build(&layer, &[], &links);
    let relation = places
        .find("src/a.rs")
        .iter()
        .find(|shown| shown.block == "M2")
        .unwrap();
    assert_eq!(relation.commit, COMMIT);
    assert_eq!(
        relation.other_files,
        [OtherEvidence {
            file: "src/b.rs".into(),
            evidence_line: "use crate::payment::Payment;".into(),
        }]
    );
    let decision = places
        .find("src/a.rs")
        .iter()
        .find(|shown| shown.block == "D4")
        .unwrap();
    assert!(decision.other_files.is_empty());
    let fingerprint = Fingerprint::measure(&[]);
    let text = places.format(&fingerprint).unwrap();
    assert_eq!(IntentPlaces::parse_fresh(&text, &fingerprint), Some(places));
}
