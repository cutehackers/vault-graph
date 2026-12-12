#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, Store, WorkEntry};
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
    let other = text.replacen("vg-intent-places 4", "vg-intent-places 999", 1);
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
    assert!(text.starts_with("vg-intent-places 4\n"));
    assert_eq!(IntentPlaces::parse_fresh(&text, &fingerprint), Some(places));
    let old = text.replacen("vg-intent-places 4", "vg-intent-places 1", 1);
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

fn make_iri(spec: &str, block: &str) -> String {
    IntentId::make(spec, block).unwrap().format_iri()
}

fn make_work(spec: &str, blocks: &[&str], files: &[&str]) -> WorkEntry {
    WorkEntry {
        iri: format!("urn:vg:work:{spec}-1"),
        spec: spec.to_owned(),
        items: blocks.iter().map(|block| make_iri(spec, block)).collect(),
        files: files.iter().map(|file| (*file).to_owned()).collect(),
    }
}

fn list_blocks(places: &IntentPlaces, path: &str) -> Vec<(String, String)> {
    places
        .find(path)
        .iter()
        .map(|shown| (shown.spec.clone(), shown.block.clone()))
        .collect()
}

#[test]
fn a1_a_work_record_hangs_its_live_invariants_and_decisions_on_each_file() {
    let mut newer = make_item(SPEC, "D2", "Refund is a function", &[]);
    newer.supersedes = vec![make_iri(SPEC, "D5")];
    let layer = IntentLayer {
        items: vec![
            make_item(SPEC, "I3", "Refund never exceeds the payment", &[]),
            newer,
            make_item(SPEC, "D5", "Refund is a method", &[]),
            make_relation(SPEC, "M2", "Refund", "uses", "Payment"),
            make_item(SPEC, "D9", "Refund is audited", &[]),
        ],
        work: vec![make_work(
            SPEC,
            &["I3", "D2", "D5", "M2"],
            &["./src/refund.rs", "src/gone.rs"],
        )],
        ..IntentLayer::default()
    };
    let places = IntentPlaces::build(&layer, &[], &[]);
    let wanted = [
        (SPEC.to_owned(), "I3".to_owned()),
        (SPEC.to_owned(), "D2".to_owned()),
    ];
    assert_eq!(list_blocks(&places, "src/refund.rs"), wanted);
    assert_eq!(list_blocks(&places, "src/gone.rs"), wanted);
    for shown in places.find("src/refund.rs") {
        assert_eq!(shown.evidence_line, "");
        assert_eq!(shown.commit, "");
        assert!(shown.other_files.is_empty());
    }
}

#[test]
fn a1_a_path_that_no_work_record_names_is_found_empty_without_an_error() {
    let layer = IntentLayer {
        items: vec![make_item(SPEC, "I3", "Refund never exceeds", &[])],
        work: vec![
            make_work(SPEC, &["I3"], &["src/refund.rs", ""]),
            make_work(SPEC, &["I8"], &["src/other.rs"]),
        ],
        ..IntentLayer::default()
    };
    let places = IntentPlaces::build(&layer, &[], &[]);
    assert!(places.find("src/missing.rs").is_empty());
    assert!(places.find("").is_empty());
    assert!(places.find("src/other.rs").is_empty());
    assert_eq!(places.find("src/refund.rs").len(), 1);
}

#[test]
fn a2_without_work_records_at_and_observed_links_hang_as_before() {
    let layer = make_items_layer(vec![
        make_item(
            SPEC,
            "D1",
            "Refund is a function",
            &["src/refund.rs#refund"],
        ),
        make_item(SPEC, "I3", "Refund never exceeds the payment", &[]),
        make_relation(SPEC, "M2", "Refund", "uses", "Payment"),
    ]);
    let observed = [
        (make_iri(SPEC, "I3"), "src/renamed.rs".to_owned()),
        (make_iri(SPEC, "M2"), "src/renamed.rs".to_owned()),
    ];
    let places = IntentPlaces::build(&layer, &observed, &[]);
    assert_eq!(
        list_blocks(&places, "src/refund.rs"),
        [
            (SPEC.to_owned(), "I3".to_owned()),
            (SPEC.to_owned(), "D1".to_owned())
        ]
    );
    assert_eq!(
        list_blocks(&places, "src/renamed.rs"),
        [(SPEC.to_owned(), "I3".to_owned())]
    );
    assert!(places.find("src/old_name.rs").is_empty());
}

#[test]
fn a19_a_spec_without_work_records_hangs_its_invariants_on_every_file_it_names() {
    let mut old = make_item(SPEC, "I1", "Refund is logged", &[]);
    old.kind = "I".into();
    let mut newer = make_item(SPEC, "I2", "Refund is logged twice", &[]);
    newer.supersedes = vec![make_iri(SPEC, "I1")];
    let mut relation = make_relation(SPEC, "M2", "Refund", "uses", "Payment");
    relation.places = vec!["./src/refund.rs#refund".into(), "../other/x.rs".into()];
    let layer = make_items_layer(vec![
        old,
        newer,
        make_item(SPEC, "D4", "Refund is a function", &[]),
        relation,
        make_item(OLD_SPEC, "I7", "An older promise", &[]),
    ]);
    let places = IntentPlaces::build(&layer, &[], &[]);
    assert_eq!(
        list_blocks(&places, "src/refund.rs"),
        [
            (SPEC.to_owned(), "I2".to_owned()),
            (SPEC.to_owned(), "M2".to_owned())
        ]
    );
    assert!(
        places
            .find("../other/x.rs")
            .iter()
            .all(|shown| shown.kind != "I")
    );
}

#[test]
fn a19_a_spec_with_a_work_record_hangs_invariants_only_where_the_record_says() {
    let mut relation = make_relation(SPEC, "M2", "Refund", "uses", "Payment");
    relation.places = vec!["src/refund.rs".into()];
    let layer = IntentLayer {
        items: vec![
            make_item(SPEC, "I3", "Refund never exceeds the payment", &[]),
            relation,
        ],
        work: vec![make_work(SPEC, &["I3"], &["src/check.rs"])],
        ..IntentLayer::default()
    };
    let places = IntentPlaces::build(&layer, &[], &[]);
    assert_eq!(
        list_blocks(&places, "src/refund.rs"),
        [(SPEC.to_owned(), "M2".to_owned())]
    );
    assert_eq!(
        list_blocks(&places, "src/check.rs"),
        [(SPEC.to_owned(), "I3".to_owned())]
    );
}

#[test]
fn a2_a_work_record_adds_to_the_items_hung_by_at_and_observed_links() {
    let mut layer = make_items_layer(vec![
        make_item(
            SPEC,
            "D1",
            "Refund is a function",
            &["src/refund.rs#refund"],
        ),
        make_item(SPEC, "D2", "Refund is logged", &[]),
        make_item(SPEC, "I3", "Refund never exceeds the payment", &[]),
    ]);
    layer.work = vec![make_work(SPEC, &["D1", "I3"], &["src/refund.rs"])];
    let observed = [(make_iri(SPEC, "D2"), "src/refund.rs".to_owned())];
    let links = [make_link(
        SPEC,
        "D1",
        "src/refund.rs#refund",
        "src/refund.rs",
        "pub fn refund(amount: u64) {",
    )];
    let places = IntentPlaces::build(&layer, &observed, &links);
    let found = places.find("src/refund.rs");
    assert_eq!(
        list_blocks(&places, "src/refund.rs"),
        [
            (SPEC.to_owned(), "I3".to_owned()),
            (SPEC.to_owned(), "D1".to_owned()),
            (SPEC.to_owned(), "D2".to_owned()),
        ]
    );
    assert_eq!(found[1].evidence_line, "pub fn refund(amount: u64) {");
}

#[test]
fn a3_a_file_lists_invariants_then_decisions_then_relations_newest_spec_first() {
    let mut layer = make_items_layer(vec![
        make_item(OLD_SPEC, "I1", "Old invariant", &[]),
        make_item(OLD_SPEC, "D2", "Old decision", &[]),
        make_item(SPEC, "D10", "New decision ten", &[]),
        make_item(SPEC, "D2", "New decision two", &[]),
        make_item(SPEC, "I7", "New invariant", &[]),
        make_relation(OLD_SPEC, "M1", "Refund", "uses", "Ledger"),
        make_relation(SPEC, "M4", "Refund", "uses", "Payment"),
    ]);
    layer.work = vec![
        make_work(OLD_SPEC, &["I1", "D2"], &["src/refund.rs"]),
        make_work(SPEC, &["D10", "D2", "I7"], &["src/refund.rs"]),
    ];
    let links = [
        make_link(
            OLD_SPEC,
            "M1",
            "Refund uses Ledger",
            "src/refund.rs",
            "use crate::ledger::Ledger;",
        ),
        make_link(
            SPEC,
            "M4",
            "Refund uses Payment",
            "src/refund.rs",
            "use crate::payment::Payment;",
        ),
    ];
    let places = IntentPlaces::build(&layer, &[], &links);
    let wanted: Vec<(String, String)> = [
        (SPEC, "I7"),
        (OLD_SPEC, "I1"),
        (SPEC, "D2"),
        (SPEC, "D10"),
        (OLD_SPEC, "D2"),
        (SPEC, "M4"),
        (OLD_SPEC, "M1"),
    ]
    .into_iter()
    .map(|(spec, block)| (spec.to_owned(), block.to_owned()))
    .collect();
    assert_eq!(list_blocks(&places, "src/refund.rs"), wanted);
}

#[test]
fn a3_a_cache_text_of_format_3_is_discarded_and_a_new_text_starts_with_format_4() {
    let fingerprint = Fingerprint::measure(&[]);
    let mut layer = make_layer();
    layer.work = vec![make_work(SPEC, &["I3"], &["src/work.rs"])];
    let places = IntentPlaces::build(&layer, &[], &[]);
    let text = places.format(&fingerprint).unwrap();
    assert_eq!(text.lines().next(), Some("vg-intent-places 4"));
    assert_eq!(IntentPlaces::parse_fresh(&text, &fingerprint), Some(places));
    let old = text.replacen("vg-intent-places 4", "vg-intent-places 3", 1);
    assert_eq!(IntentPlaces::parse_fresh(&old, &fingerprint), None);
}
