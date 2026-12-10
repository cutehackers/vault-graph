use std::fs;

use vg_store::{IntentEntry, IntentLayer};
use vg_verify::{Fingerprint, IntentPlaces};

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
    let places = IntentPlaces::build(&make_layer(), &[]);
    let text = places.format(&measure()).unwrap();
    let read = IntentPlaces::parse_fresh(&text, &measure()).unwrap();
    assert_eq!(read, places);
    assert_eq!(read.find("src/refund.rs")[0].block, "I3");
    let other = text.replacen("vg-intent-places 1", "vg-intent-places 999", 1);
    assert_eq!(IntentPlaces::parse_fresh(&other, &measure()), None);
    assert_eq!(
        IntentPlaces::parse_fresh("vg-intent-places 1\n", &measure()),
        None
    );
    fs::write(&source, "changed\n").unwrap();
    assert_eq!(IntentPlaces::parse_fresh(&text, &measure()), None);
}
