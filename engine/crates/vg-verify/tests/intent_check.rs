use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::{
    AstGrepReader, CONCEPT_MAP_FILE, CodeReadError, CodeReader, Definition, DesignRelation,
    FileFacts, IntentFinding, IntentVerdict, LanguageSupport, Link, LinkKind, NameAt, TestOutcome,
    TestReportError, check_design_relations, check_intent, check_intent_items, check_invariants,
    read_junit_report,
};

const COMMIT: &str = "abc1234";

#[derive(Default)]
struct HandFacts {
    facts: BTreeMap<String, FileFacts>,
    failing: Vec<String>,
}

impl HandFacts {
    fn with(mut self, path: &str, definitions: &[(usize, &str, &str)]) -> Self {
        let facts = FileFacts {
            definitions: definitions
                .iter()
                .map(|(line, kind, name)| Definition {
                    line: *line,
                    name: (*name).to_owned(),
                    kind: (*kind).to_owned(),
                })
                .collect(),
            ..FileFacts::default()
        };
        self.facts.insert(path.to_owned(), facts);
        self
    }

    fn with_syntax_error(mut self, path: &str) -> Self {
        self.facts
            .entry(path.to_owned())
            .or_default()
            .has_syntax_error = true;
        self
    }

    fn failing(mut self, path: &str) -> Self {
        self.failing.push(path.to_owned());
        self
    }
}

impl CodeReader for HandFacts {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("rs") => LanguageSupport::Compiled("Rust"),
            Some("kt") => LanguageSupport::NotCompiled("Kotlin"),
            _ => LanguageSupport::Unknown,
        }
    }

    fn read_facts(&self, path: &Path, _source: &str) -> Result<FileFacts, CodeReadError> {
        let key = path.to_string_lossy().into_owned();
        if self.failing.contains(&key) {
            return Err(CodeReadError::Parse {
                path: key,
                language: "Rust",
                message: String::from("the grammar version does not match"),
            });
        }
        Ok(self.facts.get(&key).cloned().unwrap_or_default())
    }
}

#[derive(Default)]
struct HandFiles {
    files: BTreeMap<String, Vec<u8>>,
    unreadable: Vec<String>,
}

impl HandFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.as_bytes().to_vec());
        self
    }

    fn with_bytes(mut self, path: &str, bytes: &[u8]) -> Self {
        self.files.insert(path.to_owned(), bytes.to_vec());
        self
    }

    fn unreadable(mut self, path: &str) -> Self {
        self.unreadable.push(path.to_owned());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let key = path.to_string_lossy().into_owned();
        if self.unreadable.contains(&key) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "permission denied",
            ));
        }
        self.files
            .get(&key)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }
}

fn make_item(spec: &str, block: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: format!("urn:{spec}:{block}"),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: block.get(..1).unwrap_or_default().to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..IntentEntry::default()
    }
}

fn make_layer(items: Vec<IntentEntry>) -> IntentLayer {
    IntentLayer {
        items,
        ..IntentLayer::default()
    }
}

fn run_check(layer: &IntentLayer, reader: &HandFacts, files: &HandFiles) -> Vec<IntentFinding> {
    check_intent_items(layer, reader, |path: &Path| files.read(path), COMMIT)
}

fn run_single(place: &str, reader: &HandFacts, files: &HandFiles) -> IntentFinding {
    let layer = make_layer(vec![make_item("s", "M1", &[place])]);
    let mut findings = run_check(&layer, reader, files);
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings.remove(0)
}

const REFUND: &str =
    "use crate::store::Store;\n\npub fn validate(amount: u64) -> bool {\n    amount > 0\n}\n";

#[test]
fn a1_defined_symbol_converges_with_its_line_text_and_block() {
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let finding = run_single("src/refund.rs#validate", &reader, &files);
    assert_eq!(
        finding,
        IntentFinding {
            verdict: IntentVerdict::Convergence,
            spec: String::from("s"),
            block: String::from("M1"),
            place: String::from("src/refund.rs#validate"),
            file: String::from("src/refund.rs"),
            evidence: String::from("pub fn validate(amount: u64) -> bool {"),
            commit: String::from(COMMIT),
        }
    );
    assert_eq!(finding.verdict.read_name(), "Convergence");
    assert!(!finding.verdict.is_failure());
}

#[test]
fn a1_renamed_symbol_is_absence_naming_the_file_and_the_name() {
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "check")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let finding = run_single("src/refund.rs#validate", &reader, &files);
    assert_eq!(finding.verdict, IntentVerdict::Absence);
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.file, "src/refund.rs");
    assert!(
        finding.evidence.contains("src/refund.rs"),
        "{}",
        finding.evidence
    );
    assert!(
        finding.evidence.contains("validate"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a1_impl_line_alone_converges_for_the_type() {
    let source = "use crate::Store;\n\nimpl Store {\n    pub fn open() {}\n}\n";
    let reader = HandFacts::default().with(
        "engine/crates/vg-store/src/intent.rs",
        &[(2, "impl", "Store"), (3, "method", "open")],
    );
    let files = HandFiles::default().with("engine/crates/vg-store/src/intent.rs", source);
    let finding = run_single(
        "./engine/crates/vg-store/src/intent.rs#Store",
        &reader,
        &files,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.file, "engine/crates/vg-store/src/intent.rs");
    assert_eq!(finding.evidence, "impl Store {");
}

#[test]
fn a1_type_and_method_symbol_is_found_by_its_last_part() {
    let source = "impl Store {\n    pub fn open() {}\n}\n";
    let reader = HandFacts::default().with(
        "src/store.rs",
        &[(0, "impl", "Store"), (1, "method", "open")],
    );
    let files = HandFiles::default().with("src/store.rs", source);
    let finding = run_single("src/store.rs#Store.open", &reader, &files);
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "pub fn open() {}");
}

#[test]
fn a1_findings_carry_no_line_number() {
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let finding = run_single("src/refund.rs#validate", &reader, &files);
    assert!(!finding.file.contains(':'));
    assert!(!finding.evidence.contains("L3"));
}

#[test]
fn a5_file_place_and_line_range_place_converge_when_the_file_exists() {
    let reader = HandFacts::default();
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    for place in ["src/refund.rs", "src/refund.rs:10-20@abc1234"] {
        let finding = run_single(place, &reader, &files);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{place}");
        assert_eq!(finding.file, "src/refund.rs");
        assert_eq!(finding.evidence, "src/refund.rs");
    }
}

#[test]
fn a5_file_place_and_line_range_place_are_absence_without_the_file() {
    let reader = HandFacts::default();
    let files = HandFiles::default();
    for place in [
        "src/refund.rs",
        "src/refund.rs:10-20@abc1234",
        "src/refund.rs#validate",
    ] {
        let finding = run_single(place, &reader, &files);
        assert_eq!(finding.verdict, IntentVerdict::Absence, "{place}");
        assert_eq!(finding.file, "src/refund.rs");
        assert!(
            finding.evidence.contains("src/refund.rs"),
            "{}",
            finding.evidence
        );
    }
}

#[test]
fn a2_place_outside_the_project_is_unchecked() {
    let reader = HandFacts::default();
    let files = HandFiles::default().with("../other/x.rs", REFUND);
    for place in [
        "../other/x.rs",
        "../other/x.rs#validate",
        "/etc/x.rs",
        "src/../../x.rs",
    ] {
        let finding = run_single(place, &reader, &files);
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{place}");
        assert!(!finding.verdict.is_failure());
        assert!(finding.evidence.contains("outside"), "{}", finding.evidence);
    }
}

#[test]
fn a19_symbol_in_a_language_not_built_is_unchecked_with_the_language_name() {
    let reader = HandFacts::default();
    let files = HandFiles::default()
        .with("src/Main.kt", "class Main\n")
        .with("src/main.zig", "pub fn main() void {}\n");
    let kotlin = run_single("src/Main.kt#Main", &reader, &files);
    assert_eq!(kotlin.verdict, IntentVerdict::Unchecked);
    assert!(kotlin.evidence.contains("Kotlin"), "{}", kotlin.evidence);
    let unknown = run_single("src/main.zig#main", &reader, &files);
    assert_eq!(unknown.verdict, IntentVerdict::Unchecked);
    assert!(unknown.evidence.contains("zig"), "{}", unknown.evidence);
    let file_only = run_single("src/Main.kt", &reader, &files);
    assert_eq!(file_only.verdict, IntentVerdict::Convergence);
    assert_eq!(file_only.evidence, "src/Main.kt");
}

#[test]
fn a7_superseded_item_is_skipped() {
    let mut newer = make_item("s", "M2", &["src/refund.rs#validate"]);
    newer.supersedes = vec![String::from("urn:old:M1")];
    let older = make_item("old", "M1", &["src/gone.rs#vanished"]);
    let layer = make_layer(vec![older, newer]);
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let findings = run_check(&layer, &reader, &files);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].spec, "s");
    assert_eq!(findings[0].block, "M2");
}

#[test]
fn i3_findings_are_sorted_by_verdict_spec_block_number_and_place() {
    let layer = make_layer(vec![
        make_item("b", "M10", &["src/refund.rs", "src/a.rs"]),
        make_item("b", "M2", &["src/refund.rs"]),
        make_item("a", "M3", &["src/refund.rs"]),
        make_item("a", "M1", &["src/missing.rs", "../x.rs"]),
    ]);
    let reader = HandFacts::default();
    let files = HandFiles::default()
        .with("src/refund.rs", REFUND)
        .with("src/a.rs", "");
    let findings = run_check(&layer, &reader, &files);
    let order: Vec<(IntentVerdict, &str, &str, &str)> = findings
        .iter()
        .map(|finding| {
            (
                finding.verdict,
                finding.spec.as_str(),
                finding.block.as_str(),
                finding.place.as_str(),
            )
        })
        .collect();
    assert_eq!(
        order,
        vec![
            (IntentVerdict::Absence, "a", "M1", "src/missing.rs"),
            (IntentVerdict::Convergence, "a", "M3", "src/refund.rs"),
            (IntentVerdict::Convergence, "b", "M2", "src/refund.rs"),
            (IntentVerdict::Convergence, "b", "M10", "src/a.rs"),
            (IntentVerdict::Convergence, "b", "M10", "src/refund.rs"),
            (IntentVerdict::Unchecked, "a", "M1", "../x.rs"),
        ]
    );
    assert_eq!(findings, run_check(&layer, &reader, &files));
}

#[test]
fn f6_broken_bytes_are_read_as_replacement_characters() {
    let reader = HandFacts::default().with("src/refund.rs", &[(0, "function", "validate")]);
    let files =
        HandFiles::default().with_bytes("src/refund.rs", b"pub fn validate() { \"\xff\" }\n");
    let finding = run_single("src/refund.rs#validate", &reader, &files);
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "pub fn validate() { \"\u{fffd}\" }");
}

#[test]
fn f6_unreadable_file_is_absence_with_the_read_error() {
    let reader = HandFacts::default();
    let files = HandFiles::default().unreadable("src/refund.rs");
    let finding = run_single("src/refund.rs", &reader, &files);
    assert_eq!(finding.verdict, IntentVerdict::Absence);
    assert!(
        finding.evidence.contains("permission denied"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a20_absence_in_a_file_with_a_syntax_error_says_so() {
    let reader = HandFacts::default()
        .with("src/refund.rs", &[(2, "function", "validate")])
        .with_syntax_error("src/refund.rs");
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let layer = make_layer(vec![make_item(
        "s",
        "M1",
        &["src/refund.rs#validate", "src/refund.rs#refund"],
    )]);
    let findings = run_check(&layer, &reader, &files);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert!(
        findings[0].evidence.contains("syntax error"),
        "{}",
        findings[0].evidence
    );
    assert_eq!(findings[1].verdict, IntentVerdict::Convergence);
    assert!(!findings[1].evidence.contains("syntax error"));
}

#[test]
fn a20_reader_error_leaves_only_that_place_unchecked() {
    let reader = HandFacts::default()
        .with("src/refund.rs", &[(2, "function", "validate")])
        .failing("src/broken.rs");
    let files = HandFiles::default()
        .with("src/refund.rs", REFUND)
        .with("src/broken.rs", "fn x() {}\n");
    let layer = make_layer(vec![make_item(
        "s",
        "M1",
        &["src/broken.rs#x", "src/refund.rs#validate"],
    )]);
    let findings = run_check(&layer, &reader, &files);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Convergence);
    assert_eq!(findings[1].verdict, IntentVerdict::Unchecked);
    assert_eq!(findings[1].file, "src/broken.rs");
    assert!(
        findings[1].evidence.contains("grammar"),
        "{}",
        findings[1].evidence
    );
}

#[test]
fn a20_definitions_left_in_a_file_missing_a_brace_still_converge() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let source = "pub fn validate(amount: u64) -> bool {\n    amount > 0\n}\n\npub fn refund() {\n    let x = 1;\n";
    let files = HandFiles::default().with("src/refund.rs", source);
    let layer = make_layer(vec![make_item(
        "s",
        "M1",
        &["src/refund.rs#validate", "src/refund.rs#missing"],
    )]);
    let findings = check_intent_items(&layer, &reader, |path: &Path| files.read(path), COMMIT);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert!(
        findings[0].evidence.contains("syntax error"),
        "{}",
        findings[0].evidence
    );
    assert_eq!(findings[1].verdict, IntentVerdict::Convergence);
    assert_eq!(
        findings[1].evidence,
        "pub fn validate(amount: u64) -> bool {"
    );
}

fn make_relation(block: &str, from: &str, rel: &str, to: &str, places: &[&str]) -> DesignRelation {
    DesignRelation {
        spec: String::from("s"),
        block: block.to_owned(),
        from: from.to_owned(),
        rel: rel.to_owned(),
        to: to.to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
    }
}

fn run_relations<R: CodeReader>(
    relations: &[DesignRelation],
    map_text: &str,
    files: &HandFiles,
    reader: &R,
) -> Vec<IntentFinding> {
    let map = read_concept_text(map_text);
    let paths: Vec<String> = files.files.keys().cloned().collect();
    check_design_relations(
        relations,
        &map,
        Some(&paths),
        reader,
        |path: &Path| files.read(path),
        COMMIT,
    )
}

fn run_one_relation<R: CodeReader>(
    relation: DesignRelation,
    map_text: &str,
    files: &HandFiles,
    reader: &R,
) -> IntentFinding {
    let findings = run_relations(&[relation], map_text, files, reader);
    let mut relation_findings: Vec<IntentFinding> = findings
        .into_iter()
        .filter(|finding| !finding.block.is_empty())
        .collect();
    assert_eq!(relation_findings.len(), 1, "{relation_findings:?}");
    relation_findings.remove(0)
}

const ORDER_MAP: &str = "주문: src/order.rs\n환불 요청: src/refund.rs\n";

const ORDER: &str = "use crate::refund::RefundRequest;\n\npub fn order() {}\n";

const REFUND_TYPE: &str = "pub struct RefundRequest {\n    pub amount: u64,\n}\n";

fn make_order_reader(order_links: &[(usize, LinkKind, &str)]) -> HandFacts {
    let mut reader = HandFacts::default()
        .with("src/order.rs", &[(2, "function", "order")])
        .with("src/refund.rs", &[(0, "struct", "RefundRequest")]);
    if let Some(facts) = reader.facts.get_mut("src/order.rs") {
        facts.links = order_links
            .iter()
            .map(|(line, kind, text)| Link {
                line: *line,
                kind: *kind,
                text: (*text).to_owned(),
            })
            .collect();
    }
    reader
}

fn make_order_files(order: &str) -> HandFiles {
    HandFiles::default()
        .with("src/order.rs", order)
        .with("src/refund.rs", REFUND_TYPE)
}

#[test]
fn a3_import_line_converges_whatever_the_rel() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    let files = make_order_files(ORDER);
    for rel in ["has", "uses"] {
        let finding = run_one_relation(
            make_relation("M1", "주문", rel, "환불 요청", &[]),
            ORDER_MAP,
            &files,
            &reader,
        );
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{rel}");
        assert_eq!(finding.spec, "s");
        assert_eq!(finding.block, "M1");
        assert_eq!(finding.file, "src/order.rs");
        assert_eq!(finding.evidence, "use crate::refund::RefundRequest;");
        assert_eq!(finding.commit, COMMIT);
    }
}

#[test]
fn a3_code_name_defined_by_the_target_converges() {
    let mut reader = make_order_reader(&[]);
    if let Some(facts) = reader.facts.get_mut("src/order.rs") {
        facts.code_names = vec![NameAt {
            line: 2,
            name: String::from("RefundRequest"),
        }];
    }
    let files = make_order_files("fn a() {}\n\nfn order(r: RefundRequest) {}\n");
    let finding = run_one_relation(
        make_relation("M1", "주문", "has", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "fn order(r: RefundRequest) {}");
}

#[test]
fn a3_relation_without_the_line_is_absence() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::store::Store;")]);
    let files = make_order_files("use crate::store::Store;\n");
    let finding = run_one_relation(
        make_relation("M1", "주문", "has", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence);
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.file, "src/order.rs");
    assert!(
        finding.evidence.contains("환불 요청"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a3_relative_import_path_names_the_target_file() {
    let reader = HandFacts::default();
    let files = HandFiles::default()
        .with("web/order.rs", "use x;\nconst P: &str = \"./refund\";\n")
        .with("web/refund.rs", "");
    let mut reader = reader.with("web/order.rs", &[]);
    if let Some(facts) = reader.facts.get_mut("web/order.rs") {
        facts.links = vec![Link {
            line: 1,
            kind: LinkKind::StringPath,
            text: String::from("./refund"),
        }];
    }
    let finding = run_one_relation(
        make_relation("M1", "주문", "uses", "환불 요청", &[]),
        "주문: web/order.rs\n환불 요청: web/refund.rs\n",
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "const P: &str = \"./refund\";");
}

#[test]
fn a3_concept_missing_from_the_map_is_unchecked_with_candidates_from_at() {
    let reader = make_order_reader(&[]);
    let files = make_order_files(ORDER);
    let relations = [
        make_relation(
            "M1",
            "결제",
            "uses",
            "환불 요청",
            &["src/pay.rs#Pay", "src/pay.rs"],
        ),
        make_relation("M2", "주문", "has", "배송", &[]),
    ];
    let findings: Vec<IntentFinding> = run_relations(&relations, ORDER_MAP, &files, &reader)
        .into_iter()
        .filter(|finding| !finding.block.is_empty())
        .collect();
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|finding| finding.verdict == IntentVerdict::Unchecked)
    );
    assert!(findings.iter().all(|finding| !finding.verdict.is_failure()));
    assert_eq!(findings[0].block, "M1");
    assert!(
        findings[0].evidence.contains("결제: src/pay.rs (s)"),
        "{}",
        findings[0].evidence
    );
    assert_eq!(findings[1].block, "M2");
    assert!(
        findings[1].evidence.contains("배송"),
        "{}",
        findings[1].evidence
    );
    assert!(
        findings[1].evidence.contains("at 없음"),
        "{}",
        findings[1].evidence
    );
}

#[test]
fn a3_map_line_without_files_is_absence_at_the_map_line() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    let files = make_order_files(ORDER);
    let map = "주문: src/order.rs\n환불 요청: src/refund/ lib/refund.rs\n";
    let findings = run_relations(
        &[make_relation("M1", "주문", "has", "환불 요청", &[])],
        map,
        &files,
        &reader,
    );
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert_eq!(findings[0].file, CONCEPT_MAP_FILE);
    assert_eq!(findings[0].evidence, "환불 요청: src/refund/ lib/refund.rs");
    assert_eq!(findings[1].verdict, IntentVerdict::Unchecked);
    assert_eq!(findings[1].block, "M1");
}

#[test]
fn f7_file_on_two_map_lines_belongs_to_the_first_line() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    let files = make_order_files(ORDER);
    let relation = make_relation("M1", "주문", "has", "환불 요청", &[]);
    let swallowed = run_relations(
        std::slice::from_ref(&relation),
        "주문: src/*.rs\n환불 요청: src/refund.rs\n",
        &files,
        &reader,
    );
    assert_eq!(swallowed.len(), 1, "{swallowed:?}");
    assert_eq!(swallowed[0].verdict, IntentVerdict::Unchecked);
    assert!(
        swallowed[0].evidence.contains("환불 요청"),
        "{}",
        swallowed[0].evidence
    );
    let first_wins = run_relations(
        &[relation],
        "환불 요청: src/refund.rs\n주문: src/*.rs\n",
        &files,
        &reader,
    );
    assert_eq!(first_wins.len(), 1, "{first_wins:?}");
    assert_eq!(first_wins[0].verdict, IntentVerdict::Convergence);
}

fn run_parsed_order(reader: &AstGrepReader, order: &[u8]) -> IntentFinding {
    let files = HandFiles::default()
        .with_bytes("src/order.rs", order)
        .with("src/refund.rs", REFUND_TYPE);
    run_one_relation(
        make_relation("M1", "주문", "has", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        reader,
    )
}

#[test]
fn a9_import_turned_into_a_comment_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_parsed_order(
        &reader,
        b"// use crate::refund::RefundRequest;\n\npub fn order() {}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a9_name_inside_a_string_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_parsed_order(
        &reader,
        b"pub fn order() {\n    log(\"refund requested via RefundRequest\");\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a9_file_path_inside_a_string_converges() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_parsed_order(
        &reader,
        b"pub fn order() {\n    load(\"src/refund.rs\");\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "load(\"src/refund.rs\");");
}

#[test]
fn a9_real_import_converges_and_broken_bytes_are_read() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_parsed_order(
        &reader,
        b"use crate::refund::RefundRequest;\n\npub fn order() { let _ = \"\xff\"; }\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "use crate::refund::RefundRequest;");
}

const REFUND_SPEC: &str = "2026-12-10-refund";
const LEDGER_SPEC: &str = "2026-12-09-ledger";
const CHECK_FILE: &str = "tests/refund.rs";

fn make_invariant(spec: &str, block: &str) -> IntentEntry {
    let mut item = make_item(spec, block, &[]);
    item.title = String::from("환불 금액은 결제 금액을 넘지 않는다");
    item
}

fn make_acceptance(spec: &str, block: &str, covers: &[&str], checks: &[&str]) -> IntentEntry {
    let mut item = make_item(spec, block, &[]);
    item.covers = covers
        .iter()
        .map(|covered| format!("urn:{spec}:{covered}"))
        .collect();
    item.checks = checks.iter().map(|check| (*check).to_owned()).collect();
    item
}

fn make_refund_layer(checks: &[&str]) -> IntentLayer {
    make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], checks),
    ])
}

fn run_invariants(
    layer: &IntentLayer,
    files: &HandFiles,
    report: Option<&str>,
) -> Vec<IntentFinding> {
    let report = report.map(read_junit_report).transpose();
    assert!(report.is_ok(), "{report:?}");
    let report = report.ok().flatten();
    check_invariants(
        layer,
        |path: &Path| files.read(path),
        report.as_ref(),
        COMMIT,
    )
}

fn run_one_invariant(source: &str, report: Option<&str>) -> IntentFinding {
    let files = HandFiles::default().with(CHECK_FILE, source);
    let mut findings = run_invariants(&make_refund_layer(&[CHECK_FILE]), &files, report);
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings.remove(0)
}

#[test]
fn a4_test_name_starting_with_the_id_converges() {
    let finding = run_one_invariant("#[test]\nfn i3_refund_never_exceeds_payment() {\n}\n", None);
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.spec, REFUND_SPEC);
    assert_eq!(finding.block, "I3");
    assert_eq!(finding.file, CHECK_FILE);
    assert_eq!(finding.evidence, "fn i3_refund_never_exceeds_payment() {");
    assert_eq!(finding.commit, COMMIT);
}

#[test]
fn a4_as_i32_and_api3_call_are_absence() {
    let finding = run_one_invariant("let n = x as i32 as u64;\nfn api3_call() {}\n", None);
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.file, CHECK_FILE);
    assert!(!finding.evidence.contains("후보"), "{}", finding.evidence);
}

#[test]
fn a4_invariant_without_a_covering_acceptance_is_absence() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["D1"], &[CHECK_FILE]),
    ]);
    let files = HandFiles::default().with(CHECK_FILE, "fn i3_refund_caps() {}\n");
    let findings = run_invariants(&layer, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert!(
        findings[0].evidence.contains("I3"),
        "{}",
        findings[0].evidence
    );
}

#[test]
fn f3_manual_check_only_is_unchecked_with_the_acceptance_id() {
    let layer = make_refund_layer(&["수동: 화면에서 환불을 눌러 본다"]);
    let findings = run_invariants(&layer, &HandFiles::default(), None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Unchecked);
    assert!(!findings[0].verdict.is_failure());
    assert!(
        findings[0].evidence.contains("A4"),
        "{}",
        findings[0].evidence
    );
    assert!(
        findings[0].evidence.contains("수동:"),
        "{}",
        findings[0].evidence
    );
}

#[test]
fn d22_names_of_each_language_shape_converge() {
    for line in [
        "def test_i3_refund_never_exceeds_payment():",
        "@Test void refundI3NeverExceedsPayment() {",
        "func TestI3RefundNeverExceedsPayment(t *testing.T) {",
        "t.Run(\"I-3 환불은 결제를 넘지 않는다\", func(t *testing.T) {",
        "test('I-3 refund never exceeds payment', () => {",
        "@Test fun `I-3 refund never exceeds payment`() {",
        "fn i3_i5_refund_and_ledger() {",
        "void i3I5RefundAndLedger() {",
    ] {
        let finding = run_one_invariant(&format!("{line}\n"), None);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{line}");
        assert_eq!(finding.evidence, line);
    }
}

#[test]
fn d22_one_name_can_cover_two_invariants() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_invariant(REFUND_SPEC, "I5"),
        make_acceptance(REFUND_SPEC, "A4", &["I3", "I5"], &[CHECK_FILE]),
    ]);
    let files = HandFiles::default().with(CHECK_FILE, "void i3I5RefundAndLedger() {\n");
    let findings = run_invariants(&layer, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|finding| finding.verdict == IntentVerdict::Convergence)
    );
}

#[test]
fn d22_lines_that_are_not_test_names_are_absence() {
    for line in [
        "    \"I-3\",",
        "    \"i2\",",
        "make_block(\"I-3\", \"Refund\")",
        "\"invariant I-3 (2026-12-10-refund): x\"",
        "fn refund_i3x() {",
        "it('i3 refund never exceeds', () => {",
        "fn i30_refund() {",
    ] {
        let finding = run_one_invariant(&format!("{line}\n"), None);
        assert_eq!(finding.verdict, IntentVerdict::Absence, "{line}");
    }
}

#[test]
fn d22_findings_keep_the_first_line_and_count_the_rest() {
    let finding = run_one_invariant(
        "fn i3_refund_caps() {}\nfn i3_refund_rounds_down() {}\nfn i3_refund_once() {}\n",
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "fn i3_refund_caps() {} 외 2개");
}

#[test]
fn a15_name_outside_the_rule_is_a_candidate_under_absence() {
    let finding = run_one_invariant("fn refund_never_exceeds_payment_i3() {}\n", None);
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    let lines: Vec<&str> = finding.evidence.lines().collect();
    assert_eq!(lines.len(), 2, "{}", finding.evidence);
    assert!(
        lines[1].contains("fn refund_never_exceeds_payment_i3() {}"),
        "{}",
        lines[1]
    );
    assert!(lines[1].contains(CHECK_FILE), "{}", lines[1]);
    assert!(
        lines[1].contains("ID 뒤에 이름이 이어지지 않음"),
        "{}",
        lines[1]
    );
}

#[test]
fn a15_candidates_give_each_reason_and_stop_at_three() {
    let finding = run_one_invariant(
        "fn refund_i3x() {}\nit('i3 refund caps', () => {\nfn refund_i3() {}\n\"I-3\",\n",
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence);
    let lines: Vec<&str> = finding.evidence.lines().collect();
    assert_eq!(lines.len(), 4, "{}", finding.evidence);
    assert!(
        lines[1].contains("ID 뒤에 글자가 바로 붙음"),
        "{}",
        lines[1]
    );
    assert!(lines[2].contains("제목에서 소문자 i"), "{}", lines[2]);
    assert!(
        lines[3].contains("ID 뒤에 이름이 이어지지 않음"),
        "{}",
        lines[3]
    );
}

#[test]
fn a15_no_candidates_when_a_line_follows_the_rule() {
    let finding = run_one_invariant(
        "fn refund_never_exceeds_payment_i3() {}\nfn i3_refund_caps() {}\n",
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert!(!finding.evidence.contains("후보"), "{}", finding.evidence);
}

fn make_shared_layer() -> IntentLayer {
    make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE]),
        make_invariant(LEDGER_SPEC, "I3"),
        make_acceptance(LEDGER_SPEC, "A2", &["I3"], &[CHECK_FILE]),
    ])
}

fn find_spec<'a>(findings: &'a [IntentFinding], spec: &str) -> &'a IntentFinding {
    let found: Vec<&IntentFinding> = findings
        .iter()
        .filter(|finding| finding.spec == spec)
        .collect();
    assert_eq!(found.len(), 1, "{findings:?}");
    found[0]
}

#[test]
fn a13_same_id_of_two_specs_in_one_check_file_is_an_overlap() {
    let files = HandFiles::default().with(CHECK_FILE, "fn i3_refund_caps() {}\n");
    let findings = run_invariants(&make_shared_layer(), &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(finding.evidence.contains("겹침"), "{}", finding.evidence);
        assert!(finding.evidence.contains("slug"), "{}", finding.evidence);
        assert!(
            finding.evidence.contains(REFUND_SPEC),
            "{}",
            finding.evidence
        );
        assert!(
            finding.evidence.contains(LEDGER_SPEC),
            "{}",
            finding.evidence
        );
    }
}

#[test]
fn a13_slug_before_the_id_settles_the_overlap() {
    let files = HandFiles::default().with(CHECK_FILE, "fn refund_i3_caps() {}\n");
    let findings = run_invariants(&make_shared_layer(), &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let refund = find_spec(&findings, REFUND_SPEC);
    assert_eq!(refund.verdict, IntentVerdict::Convergence);
    assert_eq!(refund.evidence, "fn refund_i3_caps() {}");
    let ledger = find_spec(&findings, LEDGER_SPEC);
    assert_eq!(ledger.verdict, IntentVerdict::Absence);
    assert!(!ledger.evidence.contains("후보"), "{}", ledger.evidence);
}

fn make_report(cases: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n<testsuite name=\"vg\">\n{cases}</testsuite>\n</testsuites>\n"
    )
}

const CAPS: &str = "mod tests {\n    fn i3_refund_caps() {}\n}\n";

#[test]
fn a14_failed_testcase_is_an_invariant_violation() {
    let report = make_report(
        "<testcase name=\"refund::tests::i3_refund_caps\" classname=\"vg\"><failure message=\"x\">left &lt; right</failure></testcase>\n",
    );
    let finding = run_one_invariant(CAPS, Some(&report));
    assert_eq!(
        finding.verdict,
        IntentVerdict::InvariantViolation,
        "{finding:?}"
    );
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.verdict.read_name(), "Invariant violation");
    assert!(
        finding.evidence.contains("refund::tests::i3_refund_caps"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a14_one_failure_among_passes_is_a_violation() {
    let report = make_report(
        "<testcase name=\"test_i3_refund_caps[150]\"/>\n<testcase name=\"test_i3_refund_caps[100]\"><error/></testcase>\n",
    );
    let finding = run_one_invariant("def test_i3_refund_caps(asked):\n", Some(&report));
    assert_eq!(
        finding.verdict,
        IntentVerdict::InvariantViolation,
        "{finding:?}"
    );
    assert!(finding.evidence.contains("[100]"), "{}", finding.evidence);
    assert!(!finding.evidence.contains("[150]"), "{}", finding.evidence);
}

#[test]
fn a14_passed_testcase_says_the_report_passed() {
    let report = make_report(
        "<testcase name=\"refund::tests::i3_refund_caps\" classname=\"vg\" time=\"0.1\"></testcase>\n",
    );
    let finding = run_one_invariant(CAPS, Some(&report));
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert!(
        finding.evidence.contains("보고서 통과"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a14_go_and_jest_names_match_their_code_lines() {
    let go = make_report("<testcase name=\"TestRefund/I-3_환불은_결제를_넘지_않는다\"/>\n");
    let finding = run_one_invariant(
        "\tt.Run(\"I-3 환불은 결제를 넘지 않는다\", func(t *testing.T) {\n",
        Some(&go),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    let jest = make_report("<testcase name=\"refund I-3 refund never exceeds payment\"/>\n");
    let finding = run_one_invariant(
        "  test('I-3 refund never exceeds payment', () => {\n",
        Some(&jest),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
}

#[test]
fn a14_no_matching_testcase_is_absence() {
    let report = make_report("<testcase name=\"refund::tests::refund_rounds\"/>\n");
    let finding = run_one_invariant(CAPS, Some(&report));
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    assert!(
        finding.evidence.contains("보고서에 없음"),
        "{}",
        finding.evidence
    );
}

#[test]
fn d24_one_testcase_matching_two_specs_is_an_overlap() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &["tests/refund.rs"]),
        make_invariant(LEDGER_SPEC, "I3"),
        make_acceptance(LEDGER_SPEC, "A2", &["I3"], &["tests/ledger.rs"]),
    ]);
    let files = HandFiles::default()
        .with("tests/refund.rs", "fn i3_caps() {}\n")
        .with("tests/ledger.rs", "fn i3_caps() {}\n");
    let report = make_report("<testcase name=\"i3_caps\"/>\n");
    let findings = run_invariants(&layer, &files, Some(&report));
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(finding.evidence.contains("겹침"), "{}", finding.evidence);
    }
    let without_report = run_invariants(&layer, &files, None);
    assert!(
        without_report
            .iter()
            .all(|finding| finding.verdict == IntentVerdict::Convergence)
    );
}

#[test]
fn d24_junit_report_reads_cases_outcomes_and_entities() {
    let report = read_junit_report(&make_report(concat!(
        "<!-- <testcase name=\"hidden\"/> -->\n",
        "<testcase name=\"a &amp; b\" classname='c'><system-out><![CDATA[<failure/>]]></system-out></testcase>\n",
        "<testcase name=\"skipped one\"><skipped/></testcase>\n",
        "<testcase name=\"failed one\"><failure/></testcase>\n",
    )))
    .expect("the report is JUnit XML");
    let cases: Vec<(&str, &str, TestOutcome)> = report
        .cases
        .iter()
        .map(|case| (case.name.as_str(), case.classname.as_str(), case.outcome))
        .collect();
    assert_eq!(
        cases,
        vec![
            ("a & b", "c", TestOutcome::Passed),
            ("skipped one", "", TestOutcome::Skipped),
            ("failed one", "", TestOutcome::Failed),
        ]
    );
    assert_eq!(
        read_junit_report("<html></html>"),
        Err(TestReportError::NotJunit)
    );
    assert!(read_junit_report("<testsuite><testcase name=\"x").is_err());
}

#[test]
fn d12_check_intent_runs_places_relations_and_invariants_with_a_report() {
    let mut relation = make_item(REFUND_SPEC, "M1", &["src/refund.rs#validate"]);
    relation.fields = vec![
        (String::from("from"), String::from("주문")),
        (String::from("rel"), String::from("has")),
        (String::from("to"), String::from("환불 요청")),
    ];
    let mut layer = make_refund_layer(&[CHECK_FILE]);
    layer.items.push(relation);
    let mut reader =
        make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    if let Some(facts) = reader.facts.get_mut("src/refund.rs") {
        facts.definitions.push(Definition {
            line: 0,
            name: String::from("validate"),
            kind: String::from("function"),
        });
    }
    let files = make_order_files(ORDER).with(CHECK_FILE, CAPS);
    let map = read_concept_text(ORDER_MAP);
    let paths: Vec<String> = files.files.keys().cloned().collect();
    let report = make_report("<testcase name=\"i3_refund_caps\"><failure/></testcase>\n");
    let findings = check_intent(
        &layer,
        &map,
        Some(&paths),
        &reader,
        |path: &Path| files.read(path),
        Some(&report),
        COMMIT,
    )
    .expect("the report is JUnit XML");
    let order: Vec<(IntentVerdict, &str, &str)> = findings
        .iter()
        .map(|finding| {
            (
                finding.verdict,
                finding.block.as_str(),
                finding.place.as_str(),
            )
        })
        .collect();
    assert_eq!(
        order,
        vec![
            (
                IntentVerdict::InvariantViolation,
                "I3",
                "I3 환불 금액은 결제 금액을 넘지 않는다"
            ),
            (IntentVerdict::Convergence, "M1", "src/refund.rs#validate"),
            (IntentVerdict::Convergence, "M1", "주문 has 환불 요청"),
        ]
    );
    let broken = check_intent(
        &layer,
        &map,
        Some(&paths),
        &reader,
        |path: &Path| files.read(path),
        Some("not a report"),
        COMMIT,
    );
    assert_eq!(broken, Err(TestReportError::NotJunit));
}

#[test]
fn a18_dart_definition_and_import_converge() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let mut relation = make_item(REFUND_SPEC, "M1", &["lib/refund.dart#RefundRequest"]);
    relation.fields = vec![
        (String::from("from"), String::from("주문")),
        (String::from("rel"), String::from("has")),
        (String::from("to"), String::from("환불 요청")),
    ];
    let layer = make_layer(vec![relation]);
    let files = HandFiles::default()
        .with(
            "lib/order.dart",
            "import 'refund.dart';\n\nclass Order {}\n",
        )
        .with(
            "lib/refund.dart",
            "class RefundRequest {\n  final int amount = 0;\n}\n",
        );
    let map = read_concept_text("주문: lib/order.dart\n환불 요청: lib/refund.dart\n");
    let paths: Vec<String> = files.files.keys().cloned().collect();
    let findings = check_intent(
        &layer,
        &map,
        Some(&paths),
        &reader,
        |path: &Path| files.read(path),
        None,
        COMMIT,
    )
    .expect("no report is given");
    let shown: Vec<(IntentVerdict, &str, &str)> = findings
        .iter()
        .map(|finding| {
            (
                finding.verdict,
                finding.file.as_str(),
                finding.evidence.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            (
                IntentVerdict::Convergence,
                "lib/refund.dart",
                "class RefundRequest {"
            ),
            (
                IntentVerdict::Convergence,
                "lib/order.dart",
                "import 'refund.dart';"
            ),
        ]
    );
}

#[test]
fn a7_check_intent_skips_superseded_relations_places_and_invariants() {
    let mut old_relation = make_item("s", "M1", &["src/gone.rs#vanished"]);
    old_relation.fields = vec![
        (String::from("from"), String::from("주문")),
        (String::from("rel"), String::from("has")),
        (String::from("to"), String::from("사라진 개념")),
    ];
    let old_invariant = make_invariant("s", "I1");
    let mut newer = make_item("s", "M2", &["src/refund.rs#validate"]);
    newer.supersedes = vec![String::from("urn:s:M1"), String::from("urn:s:I1")];
    let layer = make_layer(vec![old_relation, old_invariant, newer]);
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let paths: Vec<String> = files.files.keys().cloned().collect();
    let findings = check_intent(
        &layer,
        &read_concept_text(""),
        Some(&paths),
        &reader,
        |path: &Path| files.read(path),
        None,
        COMMIT,
    )
    .expect("no report is given");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Convergence);
    assert_eq!(findings[0].block, "M2");
    assert_eq!(
        findings[0].evidence,
        "pub fn validate(amount: u64) -> bool {"
    );
}

#[test]
fn f4_unlisted_project_files_leave_map_lines_and_relations_unchecked() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    let files = make_order_files(ORDER);
    let map = read_concept_text("주문: src/order.rs\n환불 요청: src/refund.rs\n결제: src/pay/\n");
    let findings = check_design_relations(
        &[
            make_relation("M1", "주문", "has", "환불 요청", &[]),
            make_relation("M2", "장부", "records", "주문", &["src/ledger.rs"]),
        ],
        &map,
        None,
        &reader,
        |path: &Path| files.read(path),
        COMMIT,
    );
    let shown: Vec<(IntentVerdict, &str, &str, &str)> = findings
        .iter()
        .map(|finding| {
            (
                finding.verdict,
                finding.block.as_str(),
                finding.place.as_str(),
                finding.file.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            (IntentVerdict::Unchecked, "", "결제", CONCEPT_MAP_FILE),
            (IntentVerdict::Unchecked, "", "주문", CONCEPT_MAP_FILE),
            (IntentVerdict::Unchecked, "", "환불 요청", CONCEPT_MAP_FILE),
            (
                IntentVerdict::Unchecked,
                "M1",
                "주문 has 환불 요청",
                CONCEPT_MAP_FILE
            ),
            (
                IntentVerdict::Unchecked,
                "M2",
                "장부 records 주문",
                CONCEPT_MAP_FILE
            ),
        ],
        "{findings:?}"
    );
    for finding in &findings[..4] {
        assert!(
            finding
                .evidence
                .starts_with("git cannot list the project files"),
            "{finding:?}"
        );
    }
    assert!(
        findings[4].evidence.starts_with(
            "장부 is not in .vg/ontology/concepts; add a line like 장부: src/ledger.rs"
        ),
        "{:?}",
        findings[4]
    );
}
