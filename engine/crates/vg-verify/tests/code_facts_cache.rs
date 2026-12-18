#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::{
    AstGrepReader, CodeFactsSnapshot, CodeReadError, CodeReader, FileFacts, LanguageSupport,
    SnapshotCodeReader, TraceJudgeOptions, TraceState, VerifyOptions, check_intent_with_options,
    judge_trace_links_with_options,
};

struct CountingReader {
    inner: AstGrepReader,
    parse_calls: Cell<usize>,
}

impl CountingReader {
    fn open() -> Self {
        Self {
            inner: AstGrepReader::load().unwrap(),
            parse_calls: Cell::new(0),
        }
    }

    fn count_calls(&self) -> usize {
        self.parse_calls.get()
    }
}

impl CodeReader for CountingReader {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        self.inner.find_language(path)
    }

    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError> {
        self.parse_calls.set(self.parse_calls.get() + 1);
        self.inner.read_facts(path, source)
    }
}

#[test]
fn snapshot_cache_avoids_reparse_on_hit_and_invalidates_only_modified_files() {
    let source_a = "pub fn alpha() -> u64 { 1 }\n";
    let source_b = "pub fn beta() -> u64 { 2 }\n";
    let cold_inner = CountingReader::open();
    let cold_reader = SnapshotCodeReader::load_or_empty(&cold_inner, None);

    let first_a = cold_reader
        .read_facts(Path::new("src/a.rs"), source_a)
        .unwrap();
    let first_b = cold_reader
        .read_facts(Path::new("src/b.rs"), source_b)
        .unwrap();
    assert_eq!(cold_inner.count_calls(), 2);
    assert!(cold_reader.is_dirty());
    assert_eq!(cold_reader.read_stats().hits, 0);
    assert_eq!(cold_reader.read_stats().misses, 2);

    let encoded = cold_reader.encode_if_dirty(None).unwrap();

    let warm_inner = CountingReader::open();
    let warm_reader = SnapshotCodeReader::load_or_empty(&warm_inner, Some(&encoded));
    let hit_a = warm_reader
        .read_facts(Path::new("src/a.rs"), source_a)
        .unwrap();
    let hit_b = warm_reader
        .read_facts(Path::new("src/b.rs"), source_b)
        .unwrap();
    assert_eq!(first_a, hit_a);
    assert_eq!(first_b, hit_b);
    assert_eq!(warm_inner.count_calls(), 0);
    assert!(!warm_reader.is_dirty());
    assert_eq!(warm_reader.read_stats().hits, 2);
    assert_eq!(warm_reader.read_stats().misses, 0);
    assert!(warm_reader.encode_if_dirty(None).is_none());

    let edited_a = "pub fn alpha() -> u64 { 999 }\n";
    let partial_inner = CountingReader::open();
    let partial_reader = SnapshotCodeReader::load_or_empty(&partial_inner, Some(&encoded));
    let refreshed_a = partial_reader
        .read_facts(Path::new("src/a.rs"), edited_a)
        .unwrap();
    let cached_b = partial_reader
        .read_facts(Path::new("src/b.rs"), source_b)
        .unwrap();
    assert_ne!(
        refreshed_a.definitions[0].body_hash,
        first_a.definitions[0].body_hash
    );
    assert_eq!(cached_b, first_b);
    assert_eq!(partial_inner.count_calls(), 1);
    assert_eq!(partial_reader.read_stats().hits, 1);
    assert_eq!(partial_reader.read_stats().misses, 1);
}

#[test]
fn corrupt_or_mismatched_cache_bytes_fall_back_to_cold_parsing() {
    assert!(CodeFactsSnapshot::decode(&[]).is_none());
    assert!(CodeFactsSnapshot::decode(b"BAD!").is_none());
    assert!(CodeFactsSnapshot::decode(b"VGCF\x01\x00\x00\x00").is_none());
    assert!(CodeFactsSnapshot::decode(b"VGCF\x99\x00\x00\x00").is_none());
    assert!(CodeFactsSnapshot::decode(b"VGCF\x02\x00\x00\x00\xff\xff\xff").is_none());

    let mut wrong_engine_payload = Vec::from(*b"VGCF\x02\x00\x00\x00");
    wrong_engine_payload.push(5);
    wrong_engine_payload.extend_from_slice(b"0.0.0");
    wrong_engine_payload.push(0);
    assert!(CodeFactsSnapshot::decode(&wrong_engine_payload).is_none());

    let inner = CountingReader::open();
    let reader = SnapshotCodeReader::load_or_empty(&inner, Some(b"corrupt-cache-payload"));
    let facts = reader
        .read_facts(Path::new("src/lib.rs"), "pub fn ok() {}\n")
        .unwrap();
    assert_eq!(inner.count_calls(), 1);
    assert_eq!(facts.definitions[0].name, "ok");

    let stale_reader = SnapshotCodeReader::load_or_empty(&inner, Some(&wrong_engine_payload));
    let stale_facts = stale_reader
        .read_facts(Path::new("src/lib.rs"), "pub fn ok() {}\n")
        .unwrap();
    assert_eq!(inner.count_calls(), 2);
    assert_eq!(stale_facts.definitions[0].name, "ok");
}

#[test]
fn retain_paths_normalizes_backslashes_and_dot_slash_prefixes() {
    let inner = CountingReader::open();
    let reader = SnapshotCodeReader::load_or_empty(&inner, None);
    reader
        .read_facts(Path::new("src/keep.rs"), "pub fn keep() {}\n")
        .unwrap();
    reader
        .read_facts(Path::new("src/drop.rs"), "pub fn drop_me() {}\n")
        .unwrap();
    let retained = vec![".\\src\\keep.rs".to_owned()];
    let snapshot = reader.build_snapshot(Some(&retained));
    assert_eq!(snapshot.count_entries(), 1);
    let encoded = snapshot.encode().unwrap();
    let warm_inner = CountingReader::open();
    let warm = SnapshotCodeReader::load_or_empty(&warm_inner, Some(&encoded));
    warm.read_facts(Path::new("src/keep.rs"), "pub fn keep() {}\n")
        .unwrap();
    assert_eq!(warm_inner.count_calls(), 0);
}

#[test]
fn package_init_and_language_distinguish_cached_entries() {
    let inner = CountingReader::open();
    let reader = SnapshotCodeReader::load_or_empty(&inner, None);
    let source = "from .sub import item\n";
    let init_facts = reader
        .read_facts(Path::new("pkg/__init__.py"), source)
        .unwrap();
    let mod_facts = reader.read_facts(Path::new("pkg/mod.py"), source).unwrap();
    assert_eq!(inner.count_calls(), 2);
    assert!(!init_facts.reexports.is_empty());
    assert!(mod_facts.reexports.is_empty());
}

#[test]
fn single_verify_session_shares_parsed_file_facts_across_checks() {
    let mut files = BTreeMap::new();
    files.insert(
        "Cargo.toml".to_owned(),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n".to_owned(),
    );
    files.insert(
        "src/lib.rs".to_owned(),
        "pub mod order;\npub mod refund;\n".to_owned(),
    );
    files.insert(
        "src/order.rs".to_owned(),
        "use crate::refund::Refund;\npub fn create_order() -> Refund { Refund }\n".to_owned(),
    );
    files.insert(
        "src/refund.rs".to_owned(),
        "pub struct Refund;\n".to_owned(),
    );
    let project_files: Vec<String> = files.keys().cloned().collect();
    let read_file = |path: &Path| {
        let key = path.to_string_lossy().replace('\\', "/");
        files
            .get(&key)
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
    };

    let layer = IntentLayer {
        items: vec![
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/M1".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "M1".to_owned(),
                kind: "M".to_owned(),
                title: "order uses refund".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/order.rs#create_order".to_owned()],
                fields: vec![
                    ("from".to_owned(), "order".to_owned()),
                    ("rel".to_owned(), "uses".to_owned()),
                    ("to".to_owned(), "refund".to_owned()),
                ],
                ..IntentEntry::default()
            },
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/M2".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "M2".to_owned(),
                kind: "M".to_owned(),
                title: "refund owns refund".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/refund.rs#Refund".to_owned()],
                fields: vec![
                    ("from".to_owned(), "refund".to_owned()),
                    ("rel".to_owned(), "owns".to_owned()),
                    ("to".to_owned(), "refund".to_owned()),
                ],
                ..IntentEntry::default()
            },
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/I1".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "I1".to_owned(),
                kind: "I".to_owned(),
                title: "order requires refund link".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/order.rs#create_order".to_owned()],
                verifies: vec!["require_link: src/order.rs -> src/refund.rs".to_owned()],
                ..IntentEntry::default()
            },
        ],
        ..IntentLayer::default()
    };

    let counter = CountingReader::open();
    let findings = check_intent_with_options(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &counter,
        read_file,
        None,
        "abc1234",
        VerifyOptions::default(),
    )
    .unwrap();
    assert!(!findings.is_empty());
    assert_eq!(counter.count_calls(), 2);
}

#[test]
fn single_verify_session_shares_parsed_file_facts_with_test_backed_invariants() {
    let mut files = BTreeMap::new();
    files.insert(
        "Cargo.toml".to_owned(),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n".to_owned(),
    );
    files.insert(
        "src/lib.rs".to_owned(),
        "pub mod order;\npub mod refund;\n".to_owned(),
    );
    files.insert(
        "src/order.rs".to_owned(),
        "use crate::refund::Refund;\npub fn create_order() -> Refund { Refund }\n".to_owned(),
    );
    files.insert(
        "src/refund.rs".to_owned(),
        "pub struct Refund;\n".to_owned(),
    );
    files.insert(
        "tests/order.rs".to_owned(),
        "use app::order::create_order;\n#[test]\nfn checks_order() { let _ = create_order(); assert_eq!(1 + 1, 2); }\n".to_owned(),
    );
    let project_files: Vec<String> = files.keys().cloned().collect();
    let read_file = |path: &Path| {
        let key = path.to_string_lossy().replace('\\', "/");
        files
            .get(&key)
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
    };

    let layer = IntentLayer {
        items: vec![
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/M1".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "M1".to_owned(),
                kind: "M".to_owned(),
                title: "order uses refund".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/order.rs#create_order".to_owned()],
                fields: vec![
                    ("from".to_owned(), "order".to_owned()),
                    ("rel".to_owned(), "uses".to_owned()),
                    ("to".to_owned(), "refund".to_owned()),
                ],
                ..IntentEntry::default()
            },
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/M2".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "M2".to_owned(),
                kind: "M".to_owned(),
                title: "refund owns refund".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/refund.rs#Refund".to_owned()],
                fields: vec![
                    ("from".to_owned(), "refund".to_owned()),
                    ("rel".to_owned(), "owns".to_owned()),
                    ("to".to_owned(), "refund".to_owned()),
                ],
                ..IntentEntry::default()
            },
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/I1".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "I1".to_owned(),
                kind: "I".to_owned(),
                title: "order creates refund".to_owned(),
                source: "spec.md".to_owned(),
                places: vec!["src/order.rs#create_order".to_owned()],
                verifies: vec!["require_link: src/order.rs -> src/refund.rs".to_owned()],
                ..IntentEntry::default()
            },
            IntentEntry {
                iri: "urn:vg:intent:2026-12-18-cache/A1".to_owned(),
                spec: "2026-12-18-cache".to_owned(),
                block: "A1".to_owned(),
                kind: "A".to_owned(),
                title: "tests order creation".to_owned(),
                source: "spec.md".to_owned(),
                covers: vec!["urn:vg:intent:2026-12-18-cache/I1".to_owned()],
                checks: vec!["tests/order.rs#checks_order".to_owned()],
                ..IntentEntry::default()
            },
        ],
        ..IntentLayer::default()
    };

    let counter = CountingReader::open();
    let findings = check_intent_with_options(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &counter,
        read_file,
        None,
        "abc1234",
        VerifyOptions::default(),
    )
    .unwrap();
    assert!(
        findings
            .iter()
            .any(|finding| finding.block == "I1" && finding.file == "tests/order.rs"),
        "{findings:?}"
    );
    assert_eq!(counter.count_calls(), 3);
}

#[test]
fn reformatted_relation_trace_snippet_does_not_poison_snapshot_cache() {
    let full_source = "use crate::refund::{\n    Refund,\n};\npub fn run() -> Refund { Refund }\n";
    let cold_inner = CountingReader::open();
    let cold_reader = SnapshotCodeReader::load_or_empty(&cold_inner, None);
    let initial = cold_reader
        .read_facts(Path::new("src/order.rs"), full_source)
        .unwrap();
    let encoded = cold_reader.encode_if_dirty(None).unwrap();

    let warm_inner = CountingReader::open();
    let warm_reader = SnapshotCodeReader::load_or_empty(&warm_inner, Some(&encoded));
    let mut files = BTreeMap::new();
    files.insert("src/order.rs".to_owned(), full_source.to_owned());
    let m1_id = IntentId::make("2026-12-18-cache", "M1").unwrap();
    let layer = IntentLayer {
        items: vec![IntentEntry {
            iri: m1_id.format_iri(),
            spec: "2026-12-18-cache".to_owned(),
            block: "M1".to_owned(),
            kind: "M".to_owned(),
            title: "order uses refund".to_owned(),
            source: "spec.md".to_owned(),
            fields: vec![
                ("from".to_owned(), "order".to_owned()),
                ("rel".to_owned(), "uses".to_owned()),
                ("to".to_owned(), "refund".to_owned()),
            ],
            ..IntentEntry::default()
        }],
        ..IntentLayer::default()
    };
    let links = vec![TraceLink {
        item: m1_id,
        place: "order uses refund".to_owned(),
        file: "src/order.rs".to_owned(),
        evidence_line: "use crate::refund::Refund;".to_owned(),
        commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        target_hash: String::new(),
    }];

    let judgments = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&warm_reader),
        |path| {
            let key = path.to_string_lossy().replace('\\', "/");
            files
                .get(&key)
                .map(|text| text.as_bytes().to_vec())
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
        },
        |_| true,
        TraceJudgeOptions::default(),
    );
    assert_eq!(judgments.len(), 1);
    assert_eq!(judgments[0].state, TraceState::Alive);
    assert!(!warm_reader.is_dirty());
    assert!(warm_reader.encode_if_dirty(None).is_none());

    let calls_before_recheck = warm_inner.count_calls();
    let rechecked = warm_reader
        .read_facts(Path::new("src/order.rs"), full_source)
        .unwrap();
    assert_eq!(rechecked, initial);
    assert_eq!(warm_inner.count_calls(), calls_before_recheck);
    assert!(!warm_reader.is_dirty());
}
