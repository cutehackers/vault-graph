use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::code_facts::DefinitionScope;
use vg_verify::{
    AstGrepReader, CONCEPT_MAP_FILE, CodeReadError, CodeReader, Definition, DesignRelation,
    FileFacts, IntentFinding, IntentVerdict, LanguageSupport, Link, LinkKind, ProjectState,
    ProofStrength, TestFact, TestOutcome, TestReportError, check_design_relations, check_intent,
    check_intent_items, check_invariants, find_new_links, read_junit_report,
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
                    scope: DefinitionScope::TopLevel,
                    ..Definition::default()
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

    fn with_tests(mut self, path: &str, tests: &[(usize, &str)]) -> Self {
        self.facts.entry(path.to_owned()).or_default().tests = tests
            .iter()
            .map(|(line, name)| TestFact {
                line: *line,
                end_line: *line,
                name: (*name).to_owned(),
                has_assertion: true,
                statement_count: 1,
                ..TestFact::default()
            })
            .collect();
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

#[derive(Clone, Default)]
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

fn run_check<R: CodeReader>(
    layer: &IntentLayer,
    reader: &R,
    files: &HandFiles,
) -> Vec<IntentFinding> {
    check_intent_items(layer, reader, |path: &Path| files.read(path), COMMIT)
}

fn run_single<R: CodeReader>(place: &str, reader: &R, files: &HandFiles) -> IntentFinding {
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
            proof: ProofStrength::Structural,
            spec: String::from("s"),
            block: String::from("M1"),
            place: String::from("src/refund.rs#validate"),
            file: String::from("src/refund.rs"),
            evidence: String::from("pub fn validate(amount: u64) -> bool {"),
            line: String::from("pub fn validate(amount: u64) -> bool {"),
            commit: String::from(COMMIT),
            target_hash: String::new(),
        }
    );
    assert_eq!(finding.verdict.read_name(), "Convergence");
    assert!(!finding.verdict.is_failure());
}

#[test]
fn a1_go_type_in_a_type_group_shows_its_own_line() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let source = "package refund\n\ntype (\n\tRefundID string\n\tRefundNote string\n)\n";
    let files = HandFiles::default().with("refund/refund.go", source);
    let finding = run_single("refund/refund.go#RefundID", &reader, &files);
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "RefundID string");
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

fn make_link(line: usize, kind: LinkKind, text: &str) -> Link {
    let target = match kind {
        LinkKind::Import => text.trim_start_matches("use ").trim_end_matches(';'),
        LinkKind::StringPath => text,
    };
    Link {
        line,
        end_line: line,
        kind,
        text: text.to_owned(),
        targets: vec![target.to_owned()],
    }
}

fn make_order_reader(order_links: &[(usize, LinkKind, &str)]) -> HandFacts {
    let mut reader = HandFacts::default()
        .with("src/order.rs", &[(2, "function", "order")])
        .with("src/refund.rs", &[(0, "struct", "RefundRequest")]);
    if let Some(facts) = reader.facts.get_mut("src/order.rs") {
        facts.links = order_links
            .iter()
            .map(|(line, kind, text)| make_link(*line, *kind, text))
            .collect();
    }
    reader
}

fn make_order_files(order: &str) -> HandFiles {
    HandFiles::default()
        .with("src/lib.rs", "pub mod order;\npub mod refund;\n")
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
fn a3_shared_method_name_new_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let files = HandFiles::default()
        .with("src/lib.rs", "pub mod order;\n")
        .with(
            "src/order.rs",
            "use crate::factory::new;\n\npub struct Order;\n\nimpl Order {\n    pub fn new() -> Self {\n        Order\n    }\n}\n",
        )
        .with("src/factory.rs", "pub fn new() {}\n")
        .with("src/refund.rs", SHARED_NEW_REFUND);
    let finding = run_one_relation(
        make_relation("M1", "주문", "has", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

const SHARED_NEW_REFUND: &str = "pub struct RefundRequest;\n\nimpl RefundRequest {\n    pub fn new() -> Self {\n        RefundRequest\n    }\n}\n";

#[test]
fn a3_shared_method_name_new_is_no_new_link() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let order =
        "pub struct Order;\n\nimpl Order {\n    pub fn new() -> Self {\n        Order\n    }\n}\n";
    let base = HandFiles::default().with("src/refund.rs", SHARED_NEW_REFUND);
    let files = base.clone().with("src/order.rs", order);
    let links = find_links_since(&reader, ORDER_MAP, &files, &base, &["src/order.rs"]);
    assert!(links.is_empty(), "{links:?}");
    let importing = "use crate::refund::RefundRequest;\n";
    let files = files.with("src/order.rs", importing);
    let links = find_links_since(&reader, ORDER_MAP, &files, &base, &["src/order.rs"]);
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].evidence, importing.trim());
}

fn find_links_since<R: CodeReader>(
    reader: &R,
    map_text: &str,
    now: &HandFiles,
    base: &HandFiles,
    changed: &[&str],
) -> Vec<vg_verify::NewLink> {
    let now_paths: Vec<String> = now.files.keys().cloned().collect();
    let base_paths: Vec<String> = base.files.keys().cloned().collect();
    let changed: Vec<String> = changed.iter().map(|path| (*path).to_owned()).collect();
    find_new_links(
        &make_layer(Vec::new()),
        &read_concept_text(map_text),
        &changed,
        ProjectState {
            files: &now_paths,
            read_file: |path: &Path| now.read(path),
        },
        ProjectState {
            files: &base_paths,
            read_file: |path: &Path| base.read(path),
        },
        reader,
    )
}

fn make_folder_files(order: &str) -> HandFiles {
    HandFiles::default()
        .with("src/order/README.md", "# 주문\n")
        .with("src/order/logo.png", "png")
        .with("src/order/mod.rs", order)
        .with("src/lib.rs", "pub mod order;\npub mod refund;\n")
        .with("src/refund.rs", REFUND_TYPE)
}

fn make_folder_reader(order_links: &[(usize, LinkKind, &str)]) -> HandFacts {
    let mut reader = HandFacts::default()
        .with("src/order/mod.rs", &[])
        .with("src/refund.rs", &[(0, "struct", "RefundRequest")]);
    if let Some(facts) = reader.facts.get_mut("src/order/mod.rs") {
        facts.links = order_links
            .iter()
            .map(|(line, kind, text)| make_link(*line, *kind, text))
            .collect();
    }
    reader
}

const FOLDER_MAP: &str = "주문: src/order/\n환불 요청: src/refund.rs\n";

#[test]
fn a3_unreadable_files_in_a_concept_folder_are_skipped() {
    let relation = make_relation("M1", "주문", "has", "환불 요청", &[]);
    let linked = run_one_relation(
        relation.clone(),
        FOLDER_MAP,
        &make_folder_files(ORDER),
        &make_folder_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]),
    );
    assert_eq!(linked.verdict, IntentVerdict::Convergence, "{linked:?}");
    assert_eq!(linked.file, "src/order/mod.rs");
    let unlinked = run_one_relation(
        relation.clone(),
        FOLDER_MAP,
        &make_folder_files("pub fn order() {}\n"),
        &make_folder_reader(&[]),
    );
    assert_eq!(unlinked.verdict, IntentVerdict::Absence, "{unlinked:?}");
    assert_eq!(unlinked.file, "src/order/mod.rs");
    let files = HandFiles::default()
        .with("src/order/README.md", "# 주문\n")
        .with("src/order/logo.png", "png")
        .with("src/refund.rs", REFUND_TYPE);
    let unread = run_one_relation(relation, FOLDER_MAP, &files, &make_folder_reader(&[]));
    assert_eq!(unread.verdict, IntentVerdict::Unchecked, "{unread:?}");
    assert!(unread.evidence.contains("README.md"), "{}", unread.evidence);
}
#[test]
fn a3_relation_without_the_line_is_absence() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::store::Store;")]);
    let files =
        make_order_files("use crate::store::Store;\n").with("src/store.rs", "pub struct Store;\n");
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
        .with("web/order.rs", "use x;\nconst P: &str = \"./refund.rs\";\n")
        .with("web/refund.rs", "");
    let mut reader = reader.with("web/order.rs", &[]);
    if let Some(facts) = reader.facts.get_mut("web/order.rs") {
        facts.links = vec![make_link(1, LinkKind::StringPath, "./refund.rs")];
    }
    let finding = run_one_relation(
        make_relation("M1", "주문", "uses", "환불 요청", &[]),
        "주문: web/order.rs\n환불 요청: web/refund.rs\n",
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(finding.evidence, "const P: &str = \"./refund.rs\";");
}

#[test]
fn a3_concept_missing_from_the_map_is_unchecked_without_a_map_line_suggestion() {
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
        findings[0].evidence.contains("src/pay.rs does not exist"),
        "{}",
        findings[0].evidence
    );
    assert!(
        findings
            .iter()
            .all(|finding| !finding.evidence.contains("add a line like")),
        "{findings:?}"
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
const REFUND_INTENT_FILE: &str = ".vg/ontology/intent/2026-12-10-refund.json";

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

fn run_invariants<R: CodeReader>(
    layer: &IntentLayer,
    reader: &R,
    files: &HandFiles,
    report: Option<&str>,
) -> Vec<IntentFinding> {
    let report = report.map(read_junit_report).transpose();
    assert!(report.is_ok(), "{report:?}");
    let report = report.ok().flatten();
    check_invariants(
        layer,
        reader,
        |path: &Path| files.read(path),
        report.as_ref(),
        COMMIT,
    )
}

fn run_one_invariant(source: &str, tests: &[(usize, &str)], report: Option<&str>) -> IntentFinding {
    let files = HandFiles::default().with(CHECK_FILE, source);
    let reader = HandFacts::default().with_tests(CHECK_FILE, tests);
    let mut findings = run_invariants(&make_refund_layer(&[CHECK_FILE]), &reader, &files, report);
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings.remove(0)
}

#[test]
fn a4_test_name_starting_with_the_id_converges() {
    let finding = run_one_invariant(
        "#[test]\nfn i3_refund_never_exceeds_payment() {\n}\n",
        &[(1, "i3_refund_never_exceeds_payment")],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.spec, REFUND_SPEC);
    assert_eq!(finding.block, "I3");
    assert_eq!(finding.file, CHECK_FILE);
    assert_eq!(
        finding.evidence,
        "fn i3_refund_never_exceeds_payment() { (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    assert_eq!(finding.line, "fn i3_refund_never_exceeds_payment() {");
    assert_eq!(finding.commit, COMMIT);
}

#[test]
fn a4_as_i32_and_api3_call_are_absence() {
    let finding = run_one_invariant(
        "let n = x as i32 as u64;\n#[test]\nfn api3_call() {}\n",
        &[(2, "api3_call")],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.file, CHECK_FILE);
    assert!(!finding.evidence.contains("후보"), "{}", finding.evidence);
}

fn run_parsed_invariant(reader: &AstGrepReader, source: &str) -> IntentFinding {
    let files = HandFiles::default().with(CHECK_FILE, source);
    let mut findings = run_invariants(&make_refund_layer(&[CHECK_FILE]), reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings.remove(0)
}

#[test]
fn a4_id_only_in_a_comment_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding =
        run_parsed_invariant(&reader, "// i3_refund_caps\n#[test]\nfn refund_caps() {}\n");
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a4_id_in_a_string_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_parsed_invariant(
        &reader,
        "#[test]\nfn refund_caps() {\n    let name = \"i3_refund_caps\";\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a4_id_in_a_helper_function_is_absence_and_in_a_test_converges() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let helper = run_parsed_invariant(&reader, "fn i3_refund_caps() {}\n");
    assert_eq!(helper.verdict, IntentVerdict::Absence, "{helper:?}");
    let test = run_parsed_invariant(
        &reader,
        "#[test]\nfn i3_refund_caps() { assert!(refund_ok()); }\n",
    );
    assert_eq!(test.verdict, IntentVerdict::Convergence, "{test:?}");
    assert_eq!(test.file, CHECK_FILE);
    assert_eq!(
        test.evidence,
        "fn i3_refund_caps() { assert!(refund_ok()); } (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    assert_eq!(test.line, "fn i3_refund_caps() { assert!(refund_ok()); }");
}

#[test]
fn d23_prefix_other_than_the_slug_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let other = run_parsed_invariant(
        &reader,
        "#[test]\nfn payment_i3_caps() { assert!(refund_ok()); }\n",
    );
    assert_eq!(other.verdict, IntentVerdict::Absence, "{other:?}");
    let slug = run_parsed_invariant(
        &reader,
        "#[test]\nfn refund_i3_caps() { assert!(refund_ok()); }\n",
    );
    assert_eq!(slug.verdict, IntentVerdict::Convergence, "{slug:?}");
    let dashed = run_one_invariant(
        "test('refund-I-3 caps', () => {\n",
        &[(0, "refund-I-3 caps")],
        None,
    );
    assert_eq!(dashed.verdict, IntentVerdict::Convergence, "{dashed:?}");
}

#[test]
fn d22_go_subtest_title_converges_through_the_parser() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let check = "refund_test.go";
    let files = HandFiles::default().with(
        check,
        "package refund

import \"testing\"

func TestRefund(t *testing.T) {
	t.Run(\"I-3 refund never exceeds\", func(t *testing.T) {
		if exceeds() { t.Fail() }
	})
}
",
    );
    let mut findings = run_invariants(&make_refund_layer(&[check]), &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let finding = findings.remove(0);
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.block, "I3");
    assert_eq!(finding.file, check);
    assert_eq!(
        finding.evidence,
        "t.Run(\"I-3 refund never exceeds\", func(t *testing.T) { (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a3_same_name_imported_from_a_package_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let files = HandFiles::default()
        .with(
            "web/order.ts",
            "import { RefundRequest } from \"@shop/api\";\n",
        )
        .with(
            "refund/refund.go",
            "package refund\n\ntype (\n\tRefundID string\n\tRefundRequest string\n)\n",
        );
    let finding = run_one_relation(
        make_relation("M1", "주문", "has", "환불 요청", &[]),
        "주문: web/order.ts\n환불 요청: refund/refund.go\n",
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn d12_check_file_in_an_unknown_language_is_unchecked() {
    let check = "tests/refund.md";
    let files = HandFiles::default().with(check, "# i3_refund_caps\n");
    let findings = run_invariants(
        &make_refund_layer(&[check]),
        &HandFacts::default(),
        &files,
        None,
    );
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Unchecked,
        "{findings:?}"
    );
    assert_eq!(findings[0].file, check);
    assert!(
        findings[0].evidence.contains(".md"),
        "{}",
        findings[0].evidence
    );
}

#[test]
fn i1_invariant_without_a_check_file_names_the_intent_file() {
    let findings = run_invariants(
        &make_refund_layer(&[]),
        &HandFacts::default(),
        &HandFiles::default(),
        None,
    );
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert_eq!(findings[0].file, REFUND_INTENT_FILE);
}

#[test]
fn i1_place_without_a_file_names_the_intent_file() {
    let layer = make_layer(vec![make_item(REFUND_SPEC, "M1", &["#validate"])]);
    let findings = run_check(&layer, &HandFacts::default(), &HandFiles::default());
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Unchecked);
    assert_eq!(findings[0].file, REFUND_INTENT_FILE);
}

#[test]
fn a4_invariant_without_a_covering_acceptance_is_absence() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["D1"], &[CHECK_FILE]),
    ]);
    let files = HandFiles::default().with(CHECK_FILE, "fn i3_refund_caps() {}\n");
    let reader = HandFacts::default().with_tests(CHECK_FILE, &[(0, "i3_refund_caps")]);
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence);
    assert_eq!(findings[0].file, REFUND_INTENT_FILE);
    assert!(
        findings[0].evidence.contains("I3"),
        "{}",
        findings[0].evidence
    );
}

#[test]
fn f3_manual_check_only_is_unchecked_with_the_acceptance_id() {
    let layer = make_refund_layer(&["수동: 화면에서 환불을 눌러 본다"]);
    let findings = run_invariants(&layer, &HandFacts::default(), &HandFiles::default(), None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Unchecked);
    assert_eq!(findings[0].file, REFUND_INTENT_FILE);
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
    for (line, name) in [
        (
            "def test_i3_refund_never_exceeds_payment():",
            "test_i3_refund_never_exceeds_payment",
        ),
        (
            "@Test void refundI3NeverExceedsPayment() {",
            "refundI3NeverExceedsPayment",
        ),
        (
            "func TestI3RefundNeverExceedsPayment(t *testing.T) {",
            "TestI3RefundNeverExceedsPayment",
        ),
        (
            "t.Run(\"I-3 환불은 결제를 넘지 않는다\", func(t *testing.T) {",
            "I-3 환불은 결제를 넘지 않는다",
        ),
        (
            "test('I-3 refund never exceeds payment', () => {",
            "I-3 refund never exceeds payment",
        ),
        (
            "@Test fun `I-3 refund never exceeds payment`() {",
            "I-3 refund never exceeds payment",
        ),
        ("fn i3_i5_refund_and_ledger() {", "i3_i5_refund_and_ledger"),
        ("void i3I5RefundAndLedger() {", "i3I5RefundAndLedger"),
    ] {
        let finding = run_one_invariant(&format!("{line}\n"), &[(0, name)], None);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{line}");
        assert_eq!(
            finding.evidence,
            format!("{line} (정적 검증: 단언문·대상도달 확인; --test-report 없음)")
        );
        assert_eq!(finding.line, line);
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
    let reader = HandFacts::default().with_tests(CHECK_FILE, &[(0, "i3I5RefundAndLedger")]);
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|finding| finding.verdict == IntentVerdict::Convergence)
    );
}

#[test]
fn d22_lines_that_are_not_test_names_are_absence() {
    for (line, name) in [
        ("fn refund_i3x() {", "refund_i3x"),
        (
            "it('i3 refund never exceeds', () => {",
            "i3 refund never exceeds",
        ),
        ("fn i30_refund() {", "i30_refund"),
        ("fn payment_i3_caps() {", "payment_i3_caps"),
    ] {
        let finding = run_one_invariant(&format!("{line}\n"), &[(0, name)], None);
        assert_eq!(finding.verdict, IntentVerdict::Absence, "{line}");
    }
}

#[test]
fn d22_findings_keep_the_first_line_and_count_the_rest() {
    let finding = run_one_invariant(
        "fn i3_refund_caps() {}\nfn i3_refund_rounds_down() {}\nfn i3_refund_once() {}\n",
        &[
            (0, "i3_refund_caps"),
            (1, "i3_refund_rounds_down"),
            (2, "i3_refund_once"),
        ],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence);
    assert_eq!(
        finding.evidence,
        "fn i3_refund_caps() {} 외 2개 (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a15_name_outside_the_rule_is_a_candidate_under_absence() {
    let finding = run_one_invariant(
        "fn refund_never_exceeds_payment_i3() {}\n",
        &[(0, "refund_never_exceeds_payment_i3")],
        None,
    );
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
        "fn refund_i3x() {}\nit('i3 refund caps', () => {\nfn refund_i3() {}\nfn payment_i3() {}\n",
        &[
            (0, "refund_i3x"),
            (1, "i3 refund caps"),
            (2, "refund_i3"),
            (3, "payment_i3"),
        ],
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
        &[
            (0, "refund_never_exceeds_payment_i3"),
            (1, "i3_refund_caps"),
        ],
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
    let reader = HandFacts::default().with_tests(CHECK_FILE, &[(0, "i3_refund_caps")]);
    let findings = run_invariants(&make_shared_layer(), &reader, &files, None);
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
    let reader = HandFacts::default().with_tests(CHECK_FILE, &[(0, "refund_i3_caps")]);
    let findings = run_invariants(&make_shared_layer(), &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let refund = find_spec(&findings, REFUND_SPEC);
    assert_eq!(refund.verdict, IntentVerdict::Convergence);
    assert_eq!(
        refund.evidence,
        "fn refund_i3_caps() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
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

const CAPS_TESTS: &[(usize, &str)] = &[(1, "i3_refund_caps")];

#[test]
fn a14_failed_testcase_is_an_invariant_violation() {
    let report = make_report(
        "<testcase name=\"refund::tests::i3_refund_caps\" classname=\"vg\"><failure message=\"x\">left &lt; right</failure></testcase>\n",
    );
    let finding = run_one_invariant(CAPS, CAPS_TESTS, Some(&report));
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
    let finding = run_one_invariant(
        "def test_i3_refund_caps(asked):\n",
        &[(0, "test_i3_refund_caps")],
        Some(&report),
    );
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
    let finding = run_one_invariant(CAPS, CAPS_TESTS, Some(&report));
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
        &[(0, "I-3 환불은 결제를 넘지 않는다")],
        Some(&go),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    let jest = make_report("<testcase name=\"refund I-3 refund never exceeds payment\"/>\n");
    let finding = run_one_invariant(
        "  test('I-3 refund never exceeds payment', () => {\n",
        &[(0, "I-3 refund never exceeds payment")],
        Some(&jest),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
}

#[test]
fn a14_no_matching_testcase_is_absence() {
    let report = make_report("<testcase name=\"refund::tests::refund_rounds\"/>\n");
    let finding = run_one_invariant(CAPS, CAPS_TESTS, Some(&report));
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
    let reader = HandFacts::default()
        .with_tests("tests/refund.rs", &[(0, "i3_caps")])
        .with_tests("tests/ledger.rs", &[(0, "i3_caps")]);
    let report = make_report("<testcase name=\"i3_caps\"/>\n");
    let findings = run_invariants(&layer, &reader, &files, Some(&report));
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(finding.evidence.contains("겹침"), "{}", finding.evidence);
    }
    let without_report = run_invariants(&layer, &reader, &files, None);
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
            scope: DefinitionScope::TopLevel,
            ..Definition::default()
        });
    }
    let reader = reader.with_tests(CHECK_FILE, CAPS_TESTS);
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
    for finding in &findings {
        assert!(
            finding
                .evidence
                .starts_with("git cannot list the project files"),
            "{finding:?}"
        );
    }
}

const SCREEN_MAP: &str = "화면: web/screen.ts\n환불: web/refund/\n";

fn make_screen_files(screen: &str) -> HandFiles {
    HandFiles::default()
        .with("web/other/index.ts", "export const o = 1;\n")
        .with("web/screen.ts", screen)
        .with("web/refund/index.ts", "export const refund = 1;\n")
}

fn find_screen_links(reader: &AstGrepReader, screen: &str) -> Vec<vg_verify::NewLink> {
    let files = make_screen_files(screen);
    let base = HandFiles::default().with("web/refund/index.ts", "export const refund = 1;\n");
    find_links_since(reader, SCREEN_MAP, &files, &base, &["web/screen.ts"])
}

#[test]
fn a3_relative_import_to_another_folder_index_is_absence() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_one_relation(
        make_relation("M3", "화면", "uses", "환불", &[]),
        SCREEN_MAP,
        &make_screen_files("import { o } from './other/index';\n"),
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn f18_import_of_a_missing_file_leaves_the_relation_unchecked() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let files = HandFiles::default()
        .with("web/screen.ts", "import { o } from './gone';\n")
        .with("web/refund/index.ts", "export const refund = 1;\n");
    let finding = run_one_relation(
        make_relation("M3", "화면", "uses", "환불", &[]),
        SCREEN_MAP,
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert!(
        finding.evidence.contains("./gone points to no file"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a3_package_named_like_a_target_folder_is_absence_outside_go() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let files = HandFiles::default()
        .with("web/screen.ts", "import x from '@acme/refund';\n")
        .with("refund/index.ts", "export const o = 1;\n");
    let finding = run_one_relation(
        make_relation("M3", "화면", "uses", "환불", &[]),
        "화면: web/screen.ts\n환불: refund/\n",
        &files,
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a3_relative_import_to_the_target_index_converges() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let finding = run_one_relation(
        make_relation("M3", "화면", "uses", "환불", &[]),
        SCREEN_MAP,
        &make_screen_files("import { o } from './refund/index';\n"),
        &reader,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "import { o } from './refund/index';");
}

#[test]
fn a22_relative_import_to_another_folder_index_is_named_by_that_file() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let links = find_screen_links(&reader, "import { o } from './other/index';\n");
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].to, "web/other/index.ts");
    let links = find_screen_links(&reader, "import { o } from './refund/index';\n");
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].to, "환불");
}

const GROUPED_MAP: &str = "주문: src/order.rs\n결제: src/payment.rs\n";

const GROUPED_ORDER: &str = "use crate::{\n    payment::Payment,\n    store::Store,\n};\n";

fn find_grouped_links(reader: &AstGrepReader, added_text: &str) -> Vec<vg_verify::NewLink> {
    let base_order: String = GROUPED_ORDER
        .lines()
        .filter(|line| line.trim() != added_text)
        .map(|line| format!("{line}\n"))
        .collect();
    let base = HandFiles::default()
        .with("src/order.rs", &base_order)
        .with("src/payment.rs", "pub struct Payment;\n")
        .with("src/store.rs", "pub struct Store;\n");
    let files = base.clone().with("src/order.rs", GROUPED_ORDER);
    find_links_since(reader, GROUPED_MAP, &files, &base, &["src/order.rs"])
}

#[test]
fn f4_inner_line_of_a_grouped_import_is_a_new_link() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let links = find_grouped_links(&reader, "payment::Payment,");
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].from, "주문");
    assert_eq!(links[0].to, "결제");
    assert_eq!(links[0].evidence, "payment::Payment,");
}

#[test]
fn a22_inner_line_of_a_grouped_import_to_a_file_outside_the_map_is_named_by_that_file() {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let links = find_grouped_links(&reader, "store::Store,");
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].from, "주문");
    assert_eq!(links[0].to, "src/store.rs");
    assert_eq!(links[0].evidence, "store::Store,");
}

fn has_source_line(source: &str, line: &str) -> bool {
    source.lines().any(|source_line| source_line.trim() == line)
}

#[test]
fn d2_definition_line_fills_the_line_and_a_file_place_leaves_it_empty() {
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let symbol = run_single("src/refund.rs#validate", &reader, &files);
    assert_eq!(symbol.line, "pub fn validate(amount: u64) -> bool {");
    assert!(has_source_line(REFUND, &symbol.line), "{symbol:?}");
    let file = run_single("src/refund.rs", &reader, &files);
    assert_eq!(file.verdict, IntentVerdict::Convergence, "{file:?}");
    assert_eq!(file.evidence, "src/refund.rs");
    assert_eq!(file.line, "");
}

#[test]
fn d2_missing_definition_and_missing_file_leave_the_line_empty() {
    let reader = HandFacts::default().with("src/refund.rs", &[(2, "function", "validate")]);
    let files = HandFiles::default().with("src/refund.rs", REFUND);
    let missing = run_single("src/refund.rs#refund", &reader, &files);
    assert_eq!(missing.verdict, IntentVerdict::Absence, "{missing:?}");
    assert_eq!(missing.line, "");
    let gone = run_single("src/gone.rs#refund", &reader, &files);
    assert_eq!(gone.verdict, IntentVerdict::Absence, "{gone:?}");
    assert_eq!(gone.line, "");
}

#[test]
fn i3_first_test_line_carries_no_count_or_report_words() {
    let source = "mod tests {\n    fn i3_refund_caps() {}\n    fn i3_refund_once() {}\n}\n";
    let report = make_report(
        "<testcase name=\"refund::tests::i3_refund_caps\"/>\n<testcase name=\"refund::tests::i3_refund_once\"/>\n",
    );
    let finding = run_one_invariant(
        source,
        &[(1, "i3_refund_caps"), (2, "i3_refund_once")],
        Some(&report),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert!(finding.evidence.contains("외 1개"), "{}", finding.evidence);
    assert!(
        finding.evidence.contains("보고서 통과"),
        "{}",
        finding.evidence
    );
    assert_eq!(finding.line, "fn i3_refund_caps() {}");
    assert!(has_source_line(source, &finding.line), "{finding:?}");
}

#[test]
fn d2_invariant_without_a_test_leaves_the_line_empty() {
    let finding = run_one_invariant("fn refund_caps() {}\n", &[(0, "refund_caps")], None);
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    assert_eq!(finding.line, "");
}

#[test]
fn d2_import_line_fills_the_line_and_absence_leaves_it_empty() {
    let reader = make_order_reader(&[(0, LinkKind::Import, "use crate::refund::RefundRequest;")]);
    let files = make_order_files(ORDER);
    let found = run_one_relation(
        make_relation("M1", "주문", "uses", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        &reader,
    );
    assert_eq!(found.verdict, IntentVerdict::Convergence, "{found:?}");
    assert_eq!(found.line, "use crate::refund::RefundRequest;");
    assert!(has_source_line(ORDER, &found.line), "{found:?}");
    let unlinked = make_order_reader(&[]);
    let absent = run_one_relation(
        make_relation("M1", "주문", "uses", "환불 요청", &[]),
        ORDER_MAP,
        &files,
        &unlinked,
    );
    assert_eq!(absent.verdict, IntentVerdict::Absence, "{absent:?}");
    assert_eq!(absent.line, "");
}
