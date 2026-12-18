#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_model::{Entity, EntityId, Evidence, Kind, KindId, RelationId, RelationSchema, Source};
use vg_store::{ConceptMap, IntentEntry, IntentLayer, Ontology};
use vg_verify::{
    AstGrepReader, DesignRelation, IntentVerdict, ProjectState, ScipError, ScipIndex,
    check_design_relations_with_scip, list_new_link_review_with_scope, scan_new_links_with_scip,
};

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn push_tag(out: &mut Vec<u8>, field: u32, wire_type: u8) {
    push_varint(out, (u64::from(field) << 3) | u64::from(wire_type));
}

fn push_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    push_tag(out, field, 2);
    push_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn push_string_field(out: &mut Vec<u8>, field: u32, text: &str) {
    push_bytes_field(out, field, text.as_bytes());
}

fn push_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    push_tag(out, field, 0);
    push_varint(out, value);
}

fn encode_occurrence(line: usize, symbol: &str, roles: i32, packed: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if packed {
        let mut range = Vec::new();
        push_varint(&mut range, line as u64);
        push_varint(&mut range, 0);
        push_varint(&mut range, 10);
        push_bytes_field(&mut out, 1, &range);
    } else {
        push_varint_field(&mut out, 1, line as u64);
        push_varint_field(&mut out, 1, 0);
        push_varint_field(&mut out, 1, 10);
    }
    push_string_field(&mut out, 2, symbol);
    if roles != 0 {
        push_varint_field(&mut out, 3, roles as u64);
    }
    out
}

fn encode_relationship(
    symbol: &str,
    is_reference: bool,
    is_implementation: bool,
    is_type_definition: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    if is_reference {
        push_varint_field(&mut out, 2, 1);
    }
    if is_implementation {
        push_varint_field(&mut out, 3, 1);
    }
    if is_type_definition {
        push_varint_field(&mut out, 4, 1);
    }
    out
}

fn encode_symbol(symbol: &str, relationships: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    for relationship in relationships {
        push_bytes_field(&mut out, 4, relationship);
    }
    out
}

fn encode_document(path: &str, occurrences: &[Vec<u8>], symbols: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, path);
    for occurrence in occurrences {
        push_bytes_field(&mut out, 2, occurrence);
    }
    for symbol in symbols {
        push_bytes_field(&mut out, 3, symbol);
    }
    out
}

fn encode_index(documents: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_bytes_field(&mut out, 1, b"metadata");
    for document in documents {
        push_bytes_field(&mut out, 2, document);
    }
    out
}

fn build_reader() -> AstGrepReader {
    AstGrepReader::load().unwrap()
}

fn read_from_map(files: &BTreeMap<String, String>, path: &Path) -> io::Result<Vec<u8>> {
    let key = path.to_string_lossy().replace('\\', "/");
    files
        .get(&key)
        .map(|text| text.as_bytes().to_vec())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
}

#[test]
fn decodes_packed_unpacked_and_ignores_local_and_unknown_fields() {
    let mut doc_a = encode_document(
        "./src/caller.rs",
        &[
            encode_occurrence(
                3,
                "rust-analyzer cargo pkg 0.1.0 Store#read_intent_layer().",
                0,
                true,
            ),
            encode_occurrence(4, "local 0", 0, false),
        ],
        &[],
    );
    push_tag(&mut doc_a, 99, 1);
    doc_a.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    push_tag(&mut doc_a, 100, 5);
    doc_a.extend_from_slice(&[1, 2, 3, 4]);

    let doc_b = encode_document(
        "src/store.rs",
        &[
            encode_occurrence(
                1,
                "rust-analyzer cargo pkg 0.1.0 Store#read_intent_layer().",
                1,
                false,
            ),
            encode_occurrence(2, "local 0", 1, true),
        ],
        &[],
    );
    let bytes = encode_index(&[doc_a, doc_b]);
    let index = ScipIndex::decode(&bytes).unwrap();
    assert_eq!(index.count_documents(), 2);
    assert!(index.has_document("src/caller.rs"));
    assert!(index.has_document("src/store.rs"));
    assert_eq!(index.count_arrows(), 1);
    let arrows = index.list_arrows("src/caller.rs");
    assert_eq!(arrows.len(), 1);
    assert_eq!(arrows[0].to, "src/store.rs");
    assert_eq!(arrows[0].line, 3);
}

#[test]
fn rejects_corrupt_scip_payloads() {
    assert_eq!(ScipIndex::decode(&[0x00]), Err(ScipError::ZeroFieldTag));
    assert_eq!(
        ScipIndex::decode(&[0x0b]),
        Err(ScipError::InvalidWireType {
            field: 1,
            wire_type: 3,
        })
    );
    assert_eq!(
        ScipIndex::decode(&[0x12, 0x05, 0x01]),
        Err(ScipError::Truncated)
    );
}

#[test]
fn method_call_converges_with_scip_and_stays_unchecked_without_it() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/handler.rs".to_owned(),
        "pub fn run(store: &impl std::fmt::Debug) {\n    let _ = store.read_intent_layer();\n}\n"
            .to_owned(),
    );
    files.insert(
        "src/store.rs".to_owned(),
        "pub struct Store;\nimpl Store {\n    pub fn read_intent_layer(&self) {}\n}\n".to_owned(),
    );
    let project_files: Vec<String> = files.keys().cloned().collect();
    let relations = vec![
        DesignRelation {
            spec: "2026-12-15-scip".to_owned(),
            block: "M1".to_owned(),
            from: "handler".to_owned(),
            rel: "calls".to_owned(),
            to: "store".to_owned(),
            places: vec!["src/handler.rs".to_owned()],
        },
        DesignRelation {
            spec: "2026-12-15-scip".to_owned(),
            block: "M2".to_owned(),
            from: "store".to_owned(),
            rel: "owns".to_owned(),
            to: "store".to_owned(),
            places: vec!["src/store.rs".to_owned()],
        },
    ];
    let reader = build_reader();
    let map = ConceptMap::default();

    let tier1 = check_design_relations_with_scip(
        &relations,
        &map,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        "abc1234",
        None,
    );
    assert_eq!(tier1.len(), 1);
    assert_eq!(tier1[0].verdict, IntentVerdict::Unchecked);

    let sym = "rust-analyzer cargo app 0.1.0 Store#read_intent_layer().";
    let scip_bytes = encode_index(&[
        encode_document("src/handler.rs", &[encode_occurrence(1, sym, 0, true)], &[]),
        encode_document("src/store.rs", &[encode_occurrence(2, sym, 1, true)], &[]),
    ]);
    let scip = ScipIndex::decode(&scip_bytes).unwrap();

    let tier2 = check_design_relations_with_scip(
        &relations,
        &map,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        "abc1234",
        Some(&scip),
    );
    assert_eq!(tier2.len(), 1);
    assert_eq!(tier2[0].verdict, IntentVerdict::Convergence);
    assert_eq!(tier2[0].evidence, "let _ = store.read_intent_layer();");
}

#[test]
fn trait_implementation_relationship_converges_with_scip() {
    let mut files = BTreeMap::new();
    files.insert(
        "src/binary_index.rs".to_owned(),
        "pub struct BinaryIndex;\nimpl BinaryIndex {\n    pub fn load(&self) {}\n}\n".to_owned(),
    );
    files.insert(
        "src/index.rs".to_owned(),
        "pub trait GraphIndex {\n    fn load(&self);\n}\n".to_owned(),
    );
    let project_files: Vec<String> = files.keys().cloned().collect();
    let relations = vec![
        DesignRelation {
            spec: "2026-12-15-scip".to_owned(),
            block: "M1".to_owned(),
            from: "binary-index".to_owned(),
            rel: "implements".to_owned(),
            to: "graph-index".to_owned(),
            places: vec!["src/binary_index.rs".to_owned()],
        },
        DesignRelation {
            spec: "2026-12-15-scip".to_owned(),
            block: "M2".to_owned(),
            from: "graph-index".to_owned(),
            rel: "defines".to_owned(),
            to: "graph-index".to_owned(),
            places: vec!["src/index.rs".to_owned()],
        },
    ];
    let reader = build_reader();
    let map = ConceptMap::default();

    let impl_sym = "rust-analyzer cargo app 0.1.0 BinaryIndex#";
    let trait_sym = "rust-analyzer cargo app 0.1.0 GraphIndex#";
    let scip_bytes = encode_index(&[
        encode_document(
            "src/binary_index.rs",
            &[encode_occurrence(0, impl_sym, 1, true)],
            &[encode_symbol(
                impl_sym,
                &[encode_relationship(trait_sym, false, true, false)],
            )],
        ),
        encode_document(
            "src/index.rs",
            &[encode_occurrence(0, trait_sym, 1, true)],
            &[],
        ),
    ]);
    let scip = ScipIndex::decode(&scip_bytes).unwrap();

    let findings = check_design_relations_with_scip(
        &relations,
        &map,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        "abc1234",
        Some(&scip),
    );
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].verdict, IntentVerdict::Convergence);
    assert_eq!(findings[0].evidence, "pub struct BinaryIndex;");
}

#[test]
fn scip_indirect_call_triggers_forbidden_link_and_uncovered_files_fall_back_to_tier1() {
    let mut now_files = BTreeMap::new();
    now_files.insert(
        "src/verify.rs".to_owned(),
        "pub fn check(builder: &impl std::fmt::Debug) {\n    let _ = builder.run_build();\n}\n"
            .to_owned(),
    );
    now_files.insert(
        "src/build.rs".to_owned(),
        "pub struct Builder;\nimpl Builder {\n    pub fn run_build(&self) {}\n}\n".to_owned(),
    );
    now_files.insert(
        "src/extra.rs".to_owned(),
        "use crate::build::Builder;\npub fn touch(_b: Builder) {}\n".to_owned(),
    );
    let mut base_files = BTreeMap::new();
    base_files.insert("src/verify.rs".to_owned(), "pub fn check() {}\n".to_owned());
    base_files.insert(
        "src/build.rs".to_owned(),
        "pub struct Builder;\n".to_owned(),
    );
    base_files.insert("src/extra.rs".to_owned(), "pub fn touch() {}\n".to_owned());

    let mut ontology = Ontology::default();
    let verify_kind = KindId::make("verify-layer").unwrap();
    let build_kind = KindId::make("build-layer").unwrap();
    ontology.kinds.push(Kind {
        id: verify_kind.clone(),
        label: "Verify layer".to_owned(),
        description: "verify layer".to_owned(),
        parent: None,
    });
    ontology.kinds.push(Kind {
        id: build_kind.clone(),
        label: "Build layer".to_owned(),
        description: "build layer".to_owned(),
        parent: None,
    });
    ontology.relation_schemas.push(RelationSchema {
        id: RelationId::make("depends-on").unwrap(),
        predicate: "depends on".to_owned(),
        from: verify_kind.clone(),
        to: build_kind.clone(),
        inverse: None,
        forbidden: true,
        description: "verify must not call build".to_owned(),
    });
    ontology.entities.push(Entity {
        id: EntityId::make("verify").unwrap(),
        label: "verify".to_owned(),
        aliases: Vec::new(),
        kinds: vec![verify_kind],
        anchors: vec!["src/verify.rs".to_owned()],
        evidence: Evidence {
            source: Source::Document {
                path: "AGENTS.md".to_owned(),
            },
            quote: "verify".to_owned(),
        },
        merged_into: None,
    });
    ontology.entities.push(Entity {
        id: EntityId::make("build").unwrap(),
        label: "build".to_owned(),
        aliases: Vec::new(),
        kinds: vec![build_kind],
        anchors: vec!["src/build.rs".to_owned()],
        evidence: Evidence {
            source: Source::Document {
                path: "AGENTS.md".to_owned(),
            },
            quote: "build".to_owned(),
        },
        merged_into: None,
    });

    let layer = IntentLayer {
        items: vec![
            IntentEntry {
                iri: "urn:vg:intent:spec:M1".to_owned(),
                spec: "spec".to_owned(),
                block: "M1".to_owned(),
                kind: "M".to_owned(),
                title: "verify reads store".to_owned(),
                places: vec!["src/verify.rs".to_owned()],
                fields: vec![
                    ("from".to_owned(), "verify".to_owned()),
                    ("rel".to_owned(), "reads".to_owned()),
                    ("to".to_owned(), "store".to_owned()),
                ],
                supersedes: Vec::new(),
                covers: Vec::new(),
                checks: Vec::new(),
                verifies: Vec::new(),
                source: String::new(),
            },
            IntentEntry {
                iri: "urn:vg:intent:spec:M2".to_owned(),
                spec: "spec".to_owned(),
                block: "M2".to_owned(),
                kind: "M".to_owned(),
                title: "build writes store".to_owned(),
                places: vec!["src/build.rs".to_owned()],
                fields: vec![
                    ("from".to_owned(), "build".to_owned()),
                    ("rel".to_owned(), "writes".to_owned()),
                    ("to".to_owned(), "store".to_owned()),
                ],
                supersedes: Vec::new(),
                covers: Vec::new(),
                checks: Vec::new(),
                verifies: Vec::new(),
                source: String::new(),
            },
            IntentEntry {
                iri: "urn:vg:intent:spec:M3".to_owned(),
                spec: "spec".to_owned(),
                block: "M3".to_owned(),
                kind: "M".to_owned(),
                title: "extra reads store".to_owned(),
                places: vec!["src/extra.rs".to_owned()],
                fields: vec![
                    ("from".to_owned(), "extra".to_owned()),
                    ("rel".to_owned(), "reads".to_owned()),
                    ("to".to_owned(), "store".to_owned()),
                ],
                supersedes: Vec::new(),
                covers: Vec::new(),
                checks: Vec::new(),
                verifies: Vec::new(),
                source: String::new(),
            },
        ],
        work: Vec::new(),
        broken: Vec::new(),
    };

    let map = ConceptMap::default();
    let reader = build_reader();
    let now_list: Vec<String> = now_files.keys().cloned().collect();
    let base_list: Vec<String> = base_files.keys().cloned().collect();
    let changed = vec!["src/verify.rs".to_owned(), "src/extra.rs".to_owned()];

    let sym = "rust-analyzer cargo app 0.1.0 Builder#run_build().";
    let scip_bytes = encode_index(&[
        encode_document("src/verify.rs", &[encode_occurrence(1, sym, 0, true)], &[]),
        encode_document("src/build.rs", &[encode_occurrence(2, sym, 1, true)], &[]),
    ]);
    let scip = ScipIndex::decode(&scip_bytes).unwrap();
    assert!(!scip.has_document("src/extra.rs"));

    let scan = scan_new_links_with_scip(
        &layer,
        &map,
        Some(&ontology),
        &changed,
        ProjectState {
            files: &now_list,
            read_file: |path: &Path| read_from_map(&now_files, path),
        },
        ProjectState {
            files: &base_list,
            read_file: |path: &Path| read_from_map(&base_files, path),
        },
        &reader,
        Some(&scip),
    );
    let review = list_new_link_review_with_scope(
        &scan.links,
        &ontology,
        &vg_verify::SettledLinks::default(),
        &layer,
        &map,
        &|path| now_files.contains_key(path),
        scan.internal,
    );
    assert_eq!(review.forbidden.len(), 1);
    assert_eq!(review.forbidden[0].from, "verify");
    assert_eq!(review.forbidden[0].to, "build");
    assert_eq!(review.forbidden[0].evidence, "let _ = builder.run_build();");

    let extra_found = review
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .any(|line| line.link.from == "extra" && line.link.to == "build");
    assert!(extra_found);
}

#[test]
fn scip_has_reference_in_range_distinguishes_real_and_fake_tests() {
    let refund_sym = "rust-analyzer cargo app 0.1.0 RefundService#process_refund().";
    let scip_bytes = encode_index(&[
        encode_document(
            "tests/refund.rs",
            &[encode_occurrence(7, refund_sym, 0, true)],
            &[],
        ),
        encode_document(
            "src/refund.rs",
            &[encode_occurrence(1, refund_sym, 1, true)],
            &[],
        ),
    ]);
    let scip = ScipIndex::decode(&scip_bytes).unwrap();
    assert!(!scip.has_reference_in_range(
        "tests/refund.rs",
        0,
        3,
        "src/refund.rs",
        Some("process_refund")
    ));
    assert!(scip.has_reference_in_range(
        "tests/refund.rs",
        5,
        8,
        "src/refund.rs",
        Some("process_refund")
    ));

    let reader = build_reader();
    let files = BTreeMap::from([
        (
            "src/refund.rs".to_owned(),
            "pub struct RefundService;\nimpl RefundService { pub fn process_refund(&self) -> bool { true } }\n".to_owned(),
        ),
        (
            "tests/refund.rs".to_owned(),
            "use crate::refund::RefundService;\n#[test]\nfn fake_test() {\n    let local_val = 1;\n    assert!(local_val > 0);\n}\n#[test]\nfn real_test() {\n    assert!(RefundService.process_refund());\n}\n".to_owned(),
        ),
    ]);
    let project_files: Vec<String> = files.keys().cloned().collect();

    let mut invariant = IntentEntry {
        iri: "urn:spec:I1".to_owned(),
        spec: "2026-12-16-refund".to_owned(),
        block: "I1".to_owned(),
        kind: "I".to_owned(),
        title: "Refund validates".to_owned(),
        places: vec!["src/refund.rs#process_refund".to_owned()],
        ..IntentEntry::default()
    };
    invariant.places = vec!["src/refund.rs#process_refund".to_owned()];

    let fake_acceptance = IntentEntry {
        iri: "urn:spec:A1".to_owned(),
        spec: "2026-12-16-refund".to_owned(),
        block: "A1".to_owned(),
        kind: "A".to_owned(),
        covers: vec!["urn:spec:I1".to_owned()],
        checks: vec!["tests/refund.rs#fake_test".to_owned()],
        ..IntentEntry::default()
    };
    let fake_layer = IntentLayer {
        items: vec![invariant.clone(), fake_acceptance],
        ..IntentLayer::default()
    };
    let fake_findings = vg_verify::check_invariants_with_options(
        &fake_layer,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        None,
        "abc1234",
        Some(&scip),
        &[],
    );
    assert_eq!(
        fake_findings[0].verdict,
        IntentVerdict::Unchecked,
        "{fake_findings:?}"
    );
    assert!(
        fake_findings[0]
            .evidence
            .contains("does not statically reach"),
        "{fake_findings:?}"
    );

    let real_acceptance = IntentEntry {
        iri: "urn:spec:A1".to_owned(),
        spec: "2026-12-16-refund".to_owned(),
        block: "A1".to_owned(),
        kind: "A".to_owned(),
        covers: vec!["urn:spec:I1".to_owned()],
        checks: vec!["tests/refund.rs#real_test".to_owned()],
        ..IntentEntry::default()
    };
    let real_layer = IntentLayer {
        items: vec![invariant, real_acceptance],
        ..IntentLayer::default()
    };
    let real_findings = vg_verify::check_invariants_with_options(
        &real_layer,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        None,
        "abc1234",
        Some(&scip),
        &[],
    );
    assert_eq!(
        real_findings[0].verdict,
        IntentVerdict::Convergence,
        "{real_findings:?}"
    );
}

#[test]
fn lists_references_in_range_and_reverse_implementations() {
    let doc_caller = encode_document(
        "src/refund.rs",
        &[
            encode_occurrence(
                2,
                "rust-analyzer cargo pkg 0.1.0 RefundPolicy#apply().",
                0,
                true,
            ),
            encode_occurrence(9, "rust-analyzer cargo pkg 0.1.0 Audit#log().", 0, true),
        ],
        &[],
    );
    let doc_policy = encode_document(
        "src/policy.rs",
        &[
            encode_occurrence(0, "rust-analyzer cargo pkg 0.1.0 RefundPolicy#", 1, true),
            encode_occurrence(
                1,
                "rust-analyzer cargo pkg 0.1.0 RefundPolicy#apply().",
                1,
                true,
            ),
        ],
        &[],
    );
    let doc_impl = encode_document(
        "src/strict_policy.rs",
        &[encode_occurrence(
            4,
            "rust-analyzer cargo pkg 0.1.0 StrictPolicy#",
            1,
            true,
        )],
        &[encode_symbol(
            "rust-analyzer cargo pkg 0.1.0 StrictPolicy#",
            &[encode_relationship(
                "rust-analyzer cargo pkg 0.1.0 RefundPolicy#",
                false,
                true,
                false,
            )],
        )],
    );
    let doc_audit = encode_document(
        "src/audit.rs",
        &[encode_occurrence(
            1,
            "rust-analyzer cargo pkg 0.1.0 Audit#log().",
            1,
            true,
        )],
        &[],
    );

    let scip = ScipIndex::decode(&encode_index(&[
        doc_caller, doc_policy, doc_impl, doc_audit,
    ]))
    .unwrap();

    assert_eq!(
        scip.list_references_in_range("src/refund.rs", 1, 5),
        vec![("src/policy.rs".to_owned(), "apply".to_owned())]
    );
    assert_eq!(
        scip.list_implementations("src/policy.rs", "RefundPolicy"),
        vec![("src/strict_policy.rs".to_owned(), "StrictPolicy".to_owned())]
    );
    assert!(
        scip.list_references_in_range("src/strict_policy.rs", 0, 10)
            .is_empty(),
        "is_implementation relationships must not appear in list_references_in_range"
    );

    let same_file_doc = encode_document(
        "src/same.rs",
        &[
            encode_occurrence(0, "rust-analyzer cargo pkg 0.1.0 LocalTrait#", 1, true),
            encode_occurrence(2, "rust-analyzer cargo pkg 0.1.0 LocalStruct#", 1, true),
        ],
        &[encode_symbol(
            "rust-analyzer cargo pkg 0.1.0 LocalStruct#",
            &[encode_relationship(
                "rust-analyzer cargo pkg 0.1.0 LocalTrait#",
                false,
                true,
                false,
            )],
        )],
    );
    let same_file_scip = ScipIndex::decode(&encode_index(&[same_file_doc])).unwrap();
    assert_eq!(
        same_file_scip.list_implementations("src/same.rs", "LocalTrait"),
        vec![("src/same.rs".to_owned(), "LocalStruct".to_owned())]
    );
}

#[test]
fn scip_covered_test_and_target_still_converge_via_one_hop_module() {
    let scip_bytes = encode_index(&[
        encode_document("tests/refund_test.rs", &[], &[]),
        encode_document("src/refund.rs", &[], &[]),
    ]);
    let scip = ScipIndex::decode(&scip_bytes).unwrap();
    let reader = build_reader();
    let files = BTreeMap::from([
        (
            "Cargo.toml".to_owned(),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n".to_owned(),
        ),
        ("src/lib.rs".to_owned(), "pub mod refund;\n".to_owned()),
        (
            "src/refund.rs".to_owned(),
            "pub fn process_refund(amount: u64) -> bool { amount <= 100 }\n".to_owned(),
        ),
        (
            "tests/common.rs".to_owned(),
            "use app::refund::process_refund;\npub fn check_refund() {\n    assert!(process_refund(50));\n}\n".to_owned(),
        ),
        (
            "tests/refund_test.rs".to_owned(),
            "mod common;\n#[test]\nfn delegates_with_scip_present() {\n    common::check_refund();\n}\n".to_owned(),
        ),
    ]);
    let project_files: Vec<String> = files.keys().cloned().collect();
    let invariant = IntentEntry {
        iri: "urn:spec:I1".to_owned(),
        spec: "2026-12-16-refund".to_owned(),
        block: "I1".to_owned(),
        kind: "I".to_owned(),
        title: "Refund validates".to_owned(),
        places: vec!["src/refund.rs#process_refund".to_owned()],
        ..IntentEntry::default()
    };
    let acceptance = IntentEntry {
        iri: "urn:spec:A1".to_owned(),
        spec: "2026-12-16-refund".to_owned(),
        block: "A1".to_owned(),
        kind: "A".to_owned(),
        covers: vec!["urn:spec:I1".to_owned()],
        checks: vec!["tests/refund_test.rs#delegates_with_scip_present".to_owned()],
        ..IntentEntry::default()
    };
    let layer = IntentLayer {
        items: vec![invariant, acceptance],
        ..IntentLayer::default()
    };
    let findings = vg_verify::check_invariants_with_options(
        &layer,
        Some(&project_files),
        &reader,
        |path| read_from_map(&files, path),
        None,
        "abc1234",
        Some(&scip),
        &[],
    );
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );
}
