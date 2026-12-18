#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{
    Config, DEFAULT_MAX_CALLEE_HOPS, DEFAULT_TIER1_MAX_HOPS, IntentEntry, IntentLayer, ProofFloor,
    VerifyConfig, read_concept_text,
};
use vg_verify::{
    AstGrepReader, IntentVerdict, ProofStrength, ScipIndex, VerifyOptions,
    check_intent_with_options,
};

const SPEC: &str = "2026-12-18-proof";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[derive(Default)]
struct MemoryFiles {
    files: BTreeMap<String, String>,
}

impl MemoryFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.to_owned());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let key = path.to_string_lossy().replace('\\', "/");
        self.files
            .get(&key)
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, key))
    }

    fn list_paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }
}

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

fn encode_occurrence(line: usize, symbol: &str, roles: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut range = Vec::new();
    push_varint(&mut range, line as u64);
    push_varint(&mut range, 0);
    push_varint(&mut range, 10);
    push_bytes_field(&mut out, 1, &range);
    push_string_field(&mut out, 2, symbol);
    if roles != 0 {
        push_varint_field(&mut out, 3, roles as u64);
    }
    out
}

fn encode_document(path: &str, occurrences: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, path);
    for occurrence in occurrences {
        push_bytes_field(&mut out, 2, occurrence);
    }
    out
}

fn encode_index(documents: &[Vec<u8>]) -> ScipIndex {
    let mut out = Vec::new();
    push_bytes_field(&mut out, 1, b"metadata");
    for document in documents {
        push_bytes_field(&mut out, 2, document);
    }
    ScipIndex::decode(&out).unwrap()
}

fn make_iri(block: &str) -> String {
    format!("urn:vg:intent:{SPEC}/{block}")
}

fn make_relation(block: &str, from: &str, to: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: make_iri(block),
        spec: SPEC.to_owned(),
        block: block.to_owned(),
        kind: "M".to_owned(),
        title: format!("{from} uses {to}"),
        source: "spec.md".to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        fields: vec![
            ("from".to_owned(), from.to_owned()),
            ("rel".to_owned(), "uses".to_owned()),
            ("to".to_owned(), to.to_owned()),
        ],
        ..IntentEntry::default()
    }
}

fn make_invariant(block: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: make_iri(block),
        spec: SPEC.to_owned(),
        block: block.to_owned(),
        kind: "I".to_owned(),
        title: "refund stays bounded".to_owned(),
        source: "spec.md".to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..IntentEntry::default()
    }
}

fn make_acceptance(block: &str, covers: &str, check: &str) -> IntentEntry {
    IntentEntry {
        iri: make_iri(block),
        spec: SPEC.to_owned(),
        block: block.to_owned(),
        kind: "A".to_owned(),
        title: "checks refund".to_owned(),
        source: "spec.md".to_owned(),
        covers: vec![make_iri(covers)],
        checks: vec![check.to_owned()],
        ..IntentEntry::default()
    }
}

#[test]
fn classifies_scip_semantic_ast_structural_bare_name_heuristic_and_junit_runtime() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod semantic;\npub mod structural;\npub mod heuristic;\npub mod target;\n",
        )
        .with(
            "src/semantic.rs",
            "pub struct SemanticCaller;\npub fn call(target: &impl std::fmt::Debug) {\n    let _ = target.run_target();\n}\n",
        )
        .with(
            "src/structural.rs",
            "use crate::target::Target;\npub struct StructuralCaller;\npub fn take(_target: Target) {}\n",
        )
        .with(
            "src/heuristic.rs",
            "pub struct HeuristicCaller;\npub struct Target;\npub fn mention(_target: Target) {}\n",
        )
        .with(
            "src/target.rs",
            "pub struct Target;\nimpl Target {\n    pub fn run_target(&self) -> u64 { 42 }\n}\npub fn run_target() -> u64 { 42 }\n",
        )
        .with(
            "tests/target.rs",
            "use app::target::run_target;\n#[test]\nfn checks_target() {\n    assert_eq!(run_target(), 42);\n}\n",
        );
    let project_files = files.list_paths();
    let sym = "rust-analyzer cargo app 0.1.0 Target#run_target().";
    let scip = encode_index(&[
        encode_document("src/semantic.rs", &[encode_occurrence(2, sym, 0)]),
        encode_document("src/target.rs", &[encode_occurrence(2, sym, 1)]),
    ]);
    let layer = IntentLayer {
        items: vec![
            make_relation("M1", "semantic", "target", &["src/semantic.rs"]),
            make_relation("M2", "structural", "target", &["src/structural.rs"]),
            make_relation("M3", "heuristic", "target", &["src/heuristic.rs"]),
            make_relation("M4", "target", "target", &["src/target.rs#Target"]),
            make_invariant("I1", &["src/target.rs#run_target"]),
            make_acceptance("A1", "I1", "tests/target.rs#checks_target"),
        ],
        work: Vec::new(),
        broken: Vec::new(),
    };
    let map = read_concept_text("");
    let report = r#"<testsuite><testcase classname="target" name="checks_target"/></testsuite>"#;

    let with_report = check_intent_with_options(
        &layer,
        &map,
        Some(&project_files),
        &reader,
        |path| files.read(path),
        Some(report),
        COMMIT,
        VerifyOptions {
            scip: Some(&scip),
            ..VerifyOptions::default()
        },
    )
    .unwrap();

    let find_relation = |block: &str| {
        with_report
            .iter()
            .find(|finding| finding.block == block && finding.place.contains(" uses "))
            .unwrap()
    };
    assert_eq!(find_relation("M1").verdict, IntentVerdict::Convergence);
    assert_eq!(find_relation("M1").proof, ProofStrength::Semantic);
    assert_eq!(find_relation("M2").verdict, IntentVerdict::Convergence);
    assert_eq!(find_relation("M2").proof, ProofStrength::Structural);
    assert_eq!(find_relation("M3").verdict, IntentVerdict::Convergence);
    assert_eq!(find_relation("M3").proof, ProofStrength::Heuristic);

    let inv_runtime = with_report
        .iter()
        .find(|finding| finding.block == "I1" && finding.file == "tests/target.rs")
        .unwrap();
    assert_eq!(inv_runtime.verdict, IntentVerdict::Convergence);
    assert_eq!(inv_runtime.proof, ProofStrength::Runtime);

    let structural_floor = check_intent_with_options(
        &layer,
        &map,
        Some(&project_files),
        &reader,
        |path| files.read(path),
        Some(report),
        COMMIT,
        VerifyOptions {
            scip: Some(&scip),
            min_proof: ProofFloor::Structural,
            ..VerifyOptions::default()
        },
    )
    .unwrap();
    let downgraded = structural_floor
        .iter()
        .find(|finding| finding.block == "M3" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(downgraded.verdict, IntentVerdict::Unchecked);
    assert!(
        downgraded
            .evidence
            .contains("proof heuristic below min-proof structural"),
        "{}",
        downgraded.evidence
    );
    let kept_structural = structural_floor
        .iter()
        .find(|finding| finding.block == "M2" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(kept_structural.verdict, IntentVerdict::Convergence);

    let semantic_floor = check_intent_with_options(
        &layer,
        &map,
        Some(&project_files),
        &reader,
        |path| files.read(path),
        Some(report),
        COMMIT,
        VerifyOptions {
            scip: Some(&scip),
            min_proof: ProofFloor::Semantic,
            ..VerifyOptions::default()
        },
    )
    .unwrap();
    let downgraded_structural = semantic_floor
        .iter()
        .find(|finding| finding.block == "M2" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(downgraded_structural.verdict, IntentVerdict::Unchecked);
    let kept_semantic = semantic_floor
        .iter()
        .find(|finding| finding.block == "M1" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(kept_semantic.verdict, IntentVerdict::Convergence);
    let kept_runtime = semantic_floor
        .iter()
        .find(|finding| finding.block == "I1" && finding.file == "tests/target.rs")
        .unwrap();
    assert_eq!(kept_runtime.verdict, IntentVerdict::Convergence);
}

#[test]
fn strongest_relation_evidence_wins_over_earlier_bare_name_heuristic() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod a_bare;\npub mod b_imported;\npub mod refund;\n",
        )
        .with(
            "src/a_bare.rs",
            "pub struct RefundRequest;\npub fn touch(_req: RefundRequest) {}\n",
        )
        .with(
            "src/b_imported.rs",
            "use crate::refund::RefundRequest;\npub fn send(_req: RefundRequest) {}\n",
        )
        .with("src/refund.rs", "pub struct RefundRequest;\n");
    let project_files = files.list_paths();
    let layer = IntentLayer {
        items: vec![
            make_relation(
                "M1",
                "order",
                "refund",
                &["src/a_bare.rs", "src/b_imported.rs"],
            ),
            make_relation("M2", "refund", "refund", &["src/refund.rs#RefundRequest"]),
        ],
        work: Vec::new(),
        broken: Vec::new(),
    };
    let findings = check_intent_with_options(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path| files.read(path),
        None,
        COMMIT,
        VerifyOptions {
            min_proof: ProofFloor::Structural,
            ..VerifyOptions::default()
        },
    )
    .unwrap();
    let relation = findings
        .iter()
        .find(|finding| finding.block == "M1" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(relation.verdict, IntentVerdict::Convergence);
    assert_eq!(relation.proof, ProofStrength::Structural);
    assert_eq!(relation.file, "src/b_imported.rs");
}

#[test]
fn verify_config_defaults_parsing_and_clamping_work() {
    let config = VerifyConfig::default();
    assert!(config.is_default());
    assert_eq!(config.min_proof, ProofFloor::Heuristic);
    assert_eq!(config.max_callee_hops, DEFAULT_MAX_CALLEE_HOPS);
    assert_eq!(config.tier1_max_hops, DEFAULT_TIER1_MAX_HOPS);
    assert!(!config.topology);
    assert!(config.topology_ignore.is_empty());

    assert_eq!(
        ProofFloor::parse_level("structural"),
        Some(ProofFloor::Structural)
    );
    assert_eq!(
        ProofFloor::parse_level("SEMANTIC"),
        Some(ProofFloor::Semantic)
    );
    assert_eq!(
        ProofFloor::parse_level("runtime"),
        Some(ProofFloor::Runtime)
    );
    assert_eq!(ProofFloor::parse_level("unknown"), None);

    let parsed: Config = toml::from_str(
        "[verify]\nmin_proof = \"structural\"\nmax_callee_hops = 99\ntier1_max_hops = 0\ntopology = true\ntopology_ignore = [\"src/gen/**\"]\n",
    )
    .unwrap();
    assert_eq!(parsed.verify.min_proof, ProofFloor::Structural);
    assert_eq!(parsed.verify.read_max_callee_hops(), 8);
    assert_eq!(parsed.verify.read_tier1_max_hops(), 1);
    assert!(parsed.verify.topology);
    assert_eq!(parsed.verify.topology_ignore, vec!["src/gen/**"]);
}

#[test]
fn require_link_prefers_strongest_origin_among_equal_length_shortest_paths() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod entry;\npub mod a_weak;\npub mod z_strong;\npub mod target;\n",
        )
        .with(
            "src/entry.rs",
            "const WEAK_REF: &str = \"src/a_weak.rs\";\nuse crate::z_strong::forward;\npub fn run() -> &'static str { let _ = forward(); WEAK_REF }\n",
        )
        .with(
            "src/a_weak.rs",
            "use crate::target::sink;\npub fn weak_step() -> u64 { sink() }\n",
        )
        .with(
            "src/z_strong.rs",
            "use crate::target::sink;\npub fn forward() -> u64 { sink() }\n",
        )
        .with("src/target.rs", "pub fn sink() -> u64 { 1 }\n");
    let project_files = files.list_paths();
    let mut inv = make_invariant("I1", &["src/entry.rs#run"]);
    inv.verifies = vec!["require_link: src/entry.rs -> src/target.rs".to_owned()];
    let layer = IntentLayer {
        items: vec![inv],
        work: Vec::new(),
        broken: Vec::new(),
    };
    let findings = check_intent_with_options(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path| files.read(path),
        None,
        COMMIT,
        VerifyOptions {
            min_proof: ProofFloor::Structural,
            ..VerifyOptions::default()
        },
    )
    .unwrap();
    let link_finding = findings
        .iter()
        .find(|finding| finding.block == "I1" && finding.evidence.contains("via"))
        .unwrap();
    assert_eq!(link_finding.verdict, IntentVerdict::Convergence);
    assert_eq!(link_finding.proof, ProofStrength::Structural);
    assert!(
        link_finding.evidence.contains("src/z_strong.rs"),
        "{}",
        link_finding.evidence
    );
}

#[test]
fn require_link_prefers_two_hop_import_over_one_hop_string_path_and_forbid_link_reports_weakest_origin_and_scip_coverage()
 {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod entry;\npub mod mid;\npub mod target;\npub mod clean;\n",
        )
        .with(
            "src/entry.rs",
            "const DIRECT_STR: &str = \"src/target.rs\";\nuse crate::mid::step;\npub fn run() -> &'static str { let _ = step(); DIRECT_STR }\n",
        )
        .with(
            "src/mid.rs",
            "use crate::target::sink;\npub fn step() -> u64 { sink() }\n",
        )
        .with("src/target.rs", "pub fn sink() -> u64 { 1 }\n")
        .with(
            "src/clean.rs",
            "use crate::mid::step;\npub fn ok() -> u64 { step() }\n",
        );
    let project_files = files.list_paths();

    let mut req_inv = make_invariant("I1", &["src/entry.rs#run"]);
    req_inv.verifies = vec!["require_link: src/entry.rs -> src/target.rs".to_owned()];

    let mut forbid_mixed_inv = make_invariant("I2", &["src/entry.rs#run"]);
    forbid_mixed_inv.verifies = vec!["forbid_link: src/entry.rs -> src/target.rs".to_owned()];

    let mut forbid_partial_scip_inv = make_invariant("I3", &["src/clean.rs#ok"]);
    forbid_partial_scip_inv.verifies = vec!["forbid_link: src/clean.rs -> src/mid.rs".to_owned()];

    let mut forbid_clean_inv = make_invariant("I4", &["src/clean.rs#ok"]);
    forbid_clean_inv.verifies = vec!["forbid_link: src/clean.rs -> src/target.rs".to_owned()];

    let layer = IntentLayer {
        items: vec![
            req_inv,
            forbid_mixed_inv,
            forbid_partial_scip_inv,
            forbid_clean_inv,
        ],
        work: Vec::new(),
        broken: Vec::new(),
    };

    let scip = encode_index(&[encode_document("src/clean.rs", &[])]);
    let findings = check_intent_with_options(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path| files.read(path),
        None,
        COMMIT,
        VerifyOptions {
            scip: Some(&scip),
            min_proof: ProofFloor::Structural,
            ..VerifyOptions::default()
        },
    )
    .unwrap();

    let req_finding = findings
        .iter()
        .find(|finding| finding.block == "I1" && finding.evidence.contains("src/mid.rs"))
        .unwrap();
    assert_eq!(req_finding.verdict, IntentVerdict::Convergence);
    assert_eq!(req_finding.proof, ProofStrength::Structural);

    let files_chain = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod entry;\npub mod bridge;\npub mod sink;\npub mod clean;\npub mod helper;\n",
        )
        .with(
            "src/entry.rs",
            "const BRIDGE_PATH: &str = \"src/bridge.rs\";\npub fn run() -> &'static str { BRIDGE_PATH }\n",
        )
        .with(
            "src/bridge.rs",
            "use crate::sink::end;\npub fn relay() -> u64 { end() }\n",
        )
        .with("src/sink.rs", "pub fn end() -> u64 { 1 }\n")
        .with(
            "src/clean.rs",
            "use crate::helper::assist;\npub fn ok() -> u64 { assist() }\n",
        )
        .with("src/helper.rs", "pub fn assist() -> u64 { 2 }\n");
    let chain_paths = files_chain.list_paths();
    let mut mixed_forbid = make_invariant("I5", &["src/entry.rs#run"]);
    mixed_forbid.verifies = vec!["forbid_link: src/entry.rs -> src/sink.rs".to_owned()];
    let mut partial_scip_pass = make_invariant("I6", &["src/clean.rs#ok"]);
    partial_scip_pass.verifies = vec!["forbid_link: src/clean.rs -> src/sink.rs".to_owned()];
    let chain_findings = check_intent_with_options(
        &IntentLayer {
            items: vec![mixed_forbid, partial_scip_pass],
            ..IntentLayer::default()
        },
        &read_concept_text(""),
        Some(&chain_paths),
        &reader,
        |path| files_chain.read(path),
        None,
        COMMIT,
        VerifyOptions {
            scip: Some(&scip),
            ..VerifyOptions::default()
        },
    )
    .unwrap();

    let mixed_finding = chain_findings
        .iter()
        .find(|finding| {
            finding.block == "I5" && finding.verdict == IntentVerdict::InvariantViolation
        })
        .unwrap();
    assert!(
        mixed_finding.evidence.contains("[string-path]"),
        "{}",
        mixed_finding.evidence
    );

    let partial_scip_finding = chain_findings
        .iter()
        .find(|finding| finding.block == "I6" && finding.evidence.contains("forbid_link verified"))
        .unwrap();
    assert_eq!(partial_scip_finding.verdict, IntentVerdict::Convergence);
    assert_eq!(partial_scip_finding.proof, ProofStrength::Structural);
}

#[test]
fn runtime_proof_floor_scopes_runtime_requirement_to_test_backed_invariants() {
    let reader = AstGrepReader::load().unwrap();
    let files = MemoryFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod structural;\npub mod heuristic;\npub mod target;\n",
        )
        .with(
            "src/structural.rs",
            "use crate::target::Target;\npub fn take(_target: Target) {}\n",
        )
        .with(
            "src/heuristic.rs",
            "pub struct Target;\npub fn mention(_target: Target) {}\n",
        )
        .with(
            "src/target.rs",
            "pub struct Target;\npub fn run_target() -> u64 { 42 }\n",
        )
        .with(
            "tests/target.rs",
            "use app::target::run_target;\n#[test]\nfn checks_target() {\n    assert_eq!(run_target(), 42);\n}\n",
        );
    let project_files = files.list_paths();
    let mut inv = make_invariant("I1", &["src/target.rs#run_target"]);
    inv.verifies = vec!["ast_forbid: unsafe { $$$ }".to_owned()];
    let layer = IntentLayer {
        items: vec![
            make_relation("M2", "structural", "target", &["src/structural.rs"]),
            make_relation("M3", "heuristic", "target", &["src/heuristic.rs"]),
            make_relation("M4", "target", "target", &["src/target.rs#Target"]),
            inv,
            make_acceptance("A1", "I1", "tests/target.rs#checks_target"),
        ],
        work: Vec::new(),
        broken: Vec::new(),
    };
    let map = read_concept_text("");
    let report = r#"<testsuite><testcase classname="target" name="checks_target"/></testsuite>"#;

    let without_report = check_intent_with_options(
        &layer,
        &map,
        Some(&project_files),
        &reader,
        |path| files.read(path),
        None,
        COMMIT,
        VerifyOptions {
            min_proof: ProofFloor::Runtime,
            ..VerifyOptions::default()
        },
    )
    .unwrap();

    let inv_without = without_report
        .iter()
        .find(|finding| finding.block == "I1" && finding.file == "tests/target.rs")
        .unwrap();
    assert_eq!(inv_without.verdict, IntentVerdict::Unchecked);
    assert!(
        inv_without
            .evidence
            .contains("proof structural below min-proof runtime"),
        "{}",
        inv_without.evidence
    );

    let m3_without = without_report
        .iter()
        .find(|finding| finding.block == "M3" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(m3_without.verdict, IntentVerdict::Unchecked);

    let m2_without = without_report
        .iter()
        .find(|finding| finding.block == "M2" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(m2_without.verdict, IntentVerdict::Convergence);

    let at_without = without_report
        .iter()
        .find(|finding| finding.block == "I1" && finding.file == "src/target.rs")
        .unwrap();
    assert_eq!(at_without.verdict, IntentVerdict::Convergence);

    let ast_rule_without = without_report
        .iter()
        .find(|finding| finding.block == "I1" && finding.evidence.contains("ast_forbid verified"))
        .unwrap();
    assert_eq!(ast_rule_without.verdict, IntentVerdict::Convergence);

    let with_report = check_intent_with_options(
        &layer,
        &map,
        Some(&project_files),
        &reader,
        |path| files.read(path),
        Some(report),
        COMMIT,
        VerifyOptions {
            min_proof: ProofFloor::Runtime,
            ..VerifyOptions::default()
        },
    )
    .unwrap();

    let inv_with = with_report
        .iter()
        .find(|finding| finding.block == "I1" && finding.file == "tests/target.rs")
        .unwrap();
    assert_eq!(inv_with.verdict, IntentVerdict::Convergence);
    assert_eq!(inv_with.proof, ProofStrength::Runtime);

    let m3_with = with_report
        .iter()
        .find(|finding| finding.block == "M3" && finding.place.contains(" uses "))
        .unwrap();
    assert_eq!(m3_with.verdict, IntentVerdict::Unchecked);
}
