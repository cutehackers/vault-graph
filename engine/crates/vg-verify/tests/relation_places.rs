#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::{
    AstGrepReader, DesignRelation, IntentFinding, IntentVerdict, check_design_relations,
    check_intent,
};

const COMMIT: &str = "abc1234";
const LIB: &str = "pub mod bridge;\npub mod far;\npub mod order;\npub mod pay;\npub mod refund;\n";
const REFUND: &str = "pub struct RefundRequest {\n    pub amount: u64,\n}\n";
const NO_MAP: &str = "";

#[derive(Clone, Default)]
struct Files {
    files: BTreeMap<String, String>,
}

impl Files {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.to_owned());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files
            .get(&path.to_string_lossy().into_owned())
            .map(|text| text.as_bytes().to_vec())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }
}

fn make_crate(order: &str) -> Files {
    Files::default()
        .with("src/lib.rs", LIB)
        .with("src/order.rs", order)
        .with("src/refund.rs", REFUND)
}

fn make_relation(block: &str, from: &str, to: &str, places: &[&str]) -> DesignRelation {
    DesignRelation {
        spec: String::from("s"),
        block: block.to_owned(),
        from: from.to_owned(),
        rel: String::from("has"),
        to: to.to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
    }
}

fn run(relations: &[DesignRelation], map_text: &str, files: &Files) -> Vec<IntentFinding> {
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let paths: Vec<String> = files.files.keys().cloned().collect();
    let findings = check_design_relations(
        relations,
        &read_concept_text(map_text),
        Some(&paths),
        &reader,
        |path: &Path| files.read(path),
        COMMIT,
    );
    for finding in &findings {
        assert!(
            !finding.evidence.contains("add a line like"),
            "{}",
            finding.evidence
        );
        assert!(!has_line_number(&finding.evidence), "{}", finding.evidence);
        assert!(!has_line_number(&finding.line), "{}", finding.line);
    }
    findings
}

fn has_line_number(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_end_matches([',', ';', ')']);
        word.rsplit_once(':').is_some_and(|(path, number)| {
            path.contains('.') && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
        })
    })
}

fn find_block<'a>(findings: &'a [IntentFinding], block: &str) -> &'a IntentFinding {
    let found: Vec<&IntentFinding> = findings
        .iter()
        .filter(|finding| finding.block == block)
        .collect();
    assert_eq!(found.len(), 1, "{block}: {findings:?}");
    found[0]
}

fn list_blocks(findings: &[IntentFinding]) -> Vec<&str> {
    findings
        .iter()
        .map(|finding| finding.block.as_str())
        .collect()
}

fn make_order_and_refund(order_at: &[&str]) -> [DesignRelation; 2] {
    [
        make_relation("M1", "주문", "환불 요청", order_at),
        make_relation("M2", "환불 요청", "결제", &["src/refund.rs#RefundRequest"]),
    ]
}

#[test]
fn a10_at_places_alone_converge_without_a_concept_map() {
    let files = make_crate(
        "pub struct Order {\n    pub refund: Option<crate::refund::RefundRequest>,\n}\n",
    );
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    assert_eq!(list_blocks(&findings), vec!["M1"], "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Convergence);
    assert_eq!(findings[0].place, "주문 has 환불 요청");
    assert_eq!(findings[0].file, "src/order.rs");
    assert_eq!(
        findings[0].evidence,
        "pub refund: Option<crate::refund::RefundRequest>,"
    );
    assert_eq!(findings[0].line, findings[0].evidence);
    assert_eq!(findings[0].commit, COMMIT);
}

#[test]
fn a10_one_file_with_the_places_of_two_concepts_is_judged() {
    let shop = "pub struct Order {\n    pub refund: Refund,\n}\n\npub struct Refund;\n";
    let files = Files::default().with("src/shop.rs", shop);
    let relations = [
        make_relation("M1", "주문", "환불 요청", &["src/shop.rs#Order"]),
        make_relation("M2", "환불 요청", "주문", &["src/shop.rs#Refund"]),
    ];
    let findings = run(&relations, NO_MAP, &files);
    let uses = find_block(&findings, "M1");
    assert_eq!(uses.verdict, IntentVerdict::Convergence, "{uses:?}");
    assert_eq!(uses.file, "src/shop.rs");
    assert_eq!(uses.evidence, "pub refund: Refund,");
    let only_defined = find_block(&findings, "M2");
    assert_eq!(
        only_defined.verdict,
        IntentVerdict::Unchecked,
        "{only_defined:?}"
    );
    assert!(only_defined.line.is_empty(), "{only_defined:?}");
}

#[test]
fn a10_files_of_a_map_line_join_the_places() {
    let files = make_crate("use crate::refund::RefundRequest;\n\npub struct Order;\n");
    let relations = [make_relation(
        "M1",
        "주문",
        "환불 요청",
        &["src/order.rs#Order"],
    )];
    let without_map = run(&relations, NO_MAP, &files);
    assert!(without_map.is_empty(), "{without_map:?}");
    let with_map = run(&relations, "환불 요청: src/refund.rs\n", &files);
    let finding = find_block(&with_map, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "use crate::refund::RefundRequest;");
    let both = [
        make_relation("M1", "주문", "환불 요청", &[]),
        make_relation("M2", "환불 요청", "결제", &["src/refund.rs#RefundRequest"]),
    ];
    let from_in_map = run(&both, "주문: src/order.rs\n", &files);
    let finding = find_block(&from_in_map, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
}

#[test]
fn a10_relation_of_a_concept_with_itself_has_no_line() {
    let files = make_crate("pub struct Order;\n");
    let with_at = [make_relation("M1", "주문", "주문", &["src/order.rs#Order"])];
    assert!(run(&with_at, NO_MAP, &files).is_empty());
    let without_at = [make_relation("M1", "주문", "주문", &[])];
    assert!(run(&without_at, NO_MAP, &files).is_empty());
}

#[test]
fn a10_concept_without_a_place_gives_no_line_or_one_unchecked_line_without_at() {
    let files = make_crate("pub struct Order;\n");
    let with_at = [make_relation("M1", "주문", "배송", &["src/order.rs#Order"])];
    assert!(run(&with_at, NO_MAP, &files).is_empty());
    let without_at = [
        make_relation("M1", "주문", "배송", &[]),
        make_relation("M2", "주문", "환불 요청", &[]),
        make_relation("M3", "환불 요청", "결제", &["src/refund.rs#RefundRequest"]),
    ];
    let findings = run(&without_at, NO_MAP, &files);
    assert_eq!(list_blocks(&findings), vec!["M1", "M2"], "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(!finding.verdict.is_failure());
        assert!(finding.evidence.contains("주문"), "{}", finding.evidence);
        assert!(finding.evidence.contains("at 없음"), "{}", finding.evidence);
        assert!(finding.line.is_empty(), "{finding:?}");
    }
    assert!(
        findings[0].evidence.contains("배송"),
        "{}",
        findings[0].evidence
    );
    assert!(
        !findings[1].evidence.contains("환불 요청 has no place"),
        "{}",
        findings[1].evidence
    );
}

#[test]
fn a10_check_intent_judges_relations_of_m_blocks_without_a_map() {
    let make_item = |block: &str, from: &str, to: &str, place: &str| IntentEntry {
        iri: format!("urn:s:{block}"),
        spec: String::from("s"),
        block: block.to_owned(),
        kind: String::from("M"),
        places: vec![place.to_owned()],
        fields: vec![
            (String::from("from"), from.to_owned()),
            (String::from("rel"), String::from("has")),
            (String::from("to"), to.to_owned()),
        ],
        ..IntentEntry::default()
    };
    let layer = IntentLayer {
        items: vec![
            make_item("M1", "주문", "환불 요청", "src/order.rs#Order"),
            make_item("M2", "환불 요청", "주문", "src/refund.rs#RefundRequest"),
        ],
        ..IntentLayer::default()
    };
    let files = make_crate("use crate::refund::RefundRequest;\n\npub struct Order;\n");
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let paths: Vec<String> = files.files.keys().cloned().collect();
    let findings = check_intent(
        &layer,
        &read_concept_text(NO_MAP),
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
                finding.block.as_str(),
                finding.place.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![
            (IntentVerdict::Convergence, "M1", "src/order.rs#Order"),
            (IntentVerdict::Convergence, "M1", "주문 has 환불 요청"),
            (
                IntentVerdict::Convergence,
                "M2",
                "src/refund.rs#RefundRequest"
            ),
            (IntentVerdict::Unchecked, "M2", "환불 요청 has 주문"),
        ],
        "{findings:?}"
    );
}

#[test]
fn a11_name_use_in_a_place_file_of_from_converges_on_that_line() {
    let files = make_crate(
        "pub struct Order;\n\npub fn refund(order: &Order) -> crate::refund::RefundRequest {\n    todo!()\n}\n",
    );
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "pub fn refund(order: &Order) -> crate::refund::RefundRequest {"
    );
    assert_eq!(finding.line, finding.evidence);
}

#[test]
fn a11_definition_line_alone_is_no_name_use() {
    let both = "pub struct Order;\n\npub struct RefundRequest;\n";
    let files = Files::default().with("src/order.rs", both);
    let relations = [
        make_relation("M1", "주문", "환불 요청", &["src/order.rs#Order"]),
        make_relation("M2", "환불 요청", "결제", &["src/order.rs#RefundRequest"]),
    ];
    let findings = run(&relations, NO_MAP, &files);
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
    assert!(
        finding.evidence.contains("환불 요청"),
        "{}",
        finding.evidence
    );
    assert!(finding.line.is_empty());
    let used = Files::default().with(
        "src/order.rs",
        "pub struct Order;\n\npub struct RefundRequest;\n\nimpl RefundRequest {}\n\npub fn take(r: RefundRequest) {}\n",
    );
    let findings = run(&relations, NO_MAP, &used);
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "pub fn take(r: RefundRequest) {}");
}

#[test]
fn a11_import_of_a_place_file_of_to_converges() {
    let files = make_crate("use crate::refund::*;\n\npub struct Order;\n");
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
    assert_eq!(finding.evidence, "use crate::refund::*;");
    assert_eq!(finding.line, "use crate::refund::*;");
}

#[test]
fn a11_name_use_is_found_before_an_import_and_the_first_path_and_line_wins() {
    let files = make_crate(
        "use crate::refund::*;\n\npub struct Order;\n\npub fn first(r: RefundRequest) {}\n\npub fn second(r: RefundRequest) {}\n",
    )
    .with(
        "src/pay.rs",
        "pub fn pay(r: crate::refund::RefundRequest) {}\n",
    );
    let findings = run(
        &make_order_and_refund(&["src/pay.rs#pay", "src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
    assert_eq!(finding.evidence, "pub fn first(r: RefundRequest) {}");
}

const BOTH_MAPPED: &str = "주문: src/order.rs\n환불 요청: src/refund.rs\n";
const NAMING_BRIDGE: &str = "pub fn bridge(r: crate::far::RefundRequest) {}\n";

#[test]
fn a11_import_through_one_file_that_uses_the_name_converges_and_names_the_file() {
    let files = make_crate("use crate::bridge::bridge;\n\npub struct Order;\n")
        .with("src/bridge.rs", NAMING_BRIDGE);
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
    assert_eq!(
        finding.evidence,
        "use crate::bridge::bridge; via src/bridge.rs"
    );
    assert_eq!(finding.line, "use crate::bridge::bridge;");
}

#[test]
fn a11_file_that_only_imports_or_exports_again_is_no_bridge() {
    for bridge in [
        "use crate::refund::*;\n\npub fn bridge() {}\n",
        "pub use crate::refund::RefundRequest;\n\npub fn bridge() {}\n",
    ] {
        let files = make_crate("use crate::bridge::bridge;\n\npub struct Order;\n")
            .with("src/bridge.rs", bridge);
        let findings = run(
            &make_order_and_refund(&["src/order.rs#Order"]),
            BOTH_MAPPED,
            &files,
        );
        let finding = find_block(&findings, "M1");
        assert_eq!(
            finding.verdict,
            IntentVerdict::Absence,
            "{bridge}: {finding:?}"
        );
    }
    let files = make_crate("use crate::bridge::bridge;\n\npub struct Order;\n").with(
        "src/bridge.rs",
        "use crate::far::far;\n\npub fn bridge() {}\n",
    );
    let symbol_less = [
        make_relation("M1", "주문", "환불 요청", &["src/order.rs#Order"]),
        make_relation("M2", "환불 요청", "결제", &["src/refund.rs"]),
    ];
    let findings = run(&symbol_less, BOTH_MAPPED, &files);
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a11_import_through_two_files_is_absence_when_the_map_has_both_concepts() {
    let files = make_crate("use crate::far::far;\n\npub struct Order;\n")
        .with(
            "src/far.rs",
            "use crate::bridge::bridge;\n\npub fn far() {}\n",
        )
        .with("src/bridge.rs", NAMING_BRIDGE);
    let relations = make_order_and_refund(&["src/order.rs#Order"]);
    let findings = run(&relations, BOTH_MAPPED, &files);
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
    assert!(finding.verdict.is_failure());
    assert_eq!(finding.file, "src/order.rs");
    assert!(
        finding.evidence.contains("환불 요청") && finding.evidence.contains("src/refund.rs"),
        "{}",
        finding.evidence
    );
    assert!(
        !finding.evidence.contains("only from at"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a11_nothing_found_without_map_lines_for_both_concepts_is_unchecked() {
    let files = make_crate("use crate::far::far;\n\npub struct Order;\n")
        .with(
            "src/far.rs",
            "use crate::bridge::bridge;\n\npub fn far() {}\n",
        )
        .with("src/bridge.rs", NAMING_BRIDGE);
    let relations = make_order_and_refund(&["src/order.rs#Order"]);
    for (map, named, unnamed) in [
        (NO_MAP, vec!["주문", "환불 요청"], vec![]),
        ("주문: src/order.rs\n", vec!["환불 요청"], vec!["주문"]),
        (
            "환불 요청: src/refund.rs\n",
            vec!["주문"],
            vec!["환불 요청"],
        ),
    ] {
        let findings = run(&relations, map, &files);
        let finding = find_block(&findings, "M1");
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(
            finding
                .evidence
                .starts_with("no line in src/order.rs uses or links to 환불 요청 (src/refund.rs)"),
            "{}",
            finding.evidence
        );
        for concept in named {
            assert!(
                finding
                    .evidence
                    .contains(&format!("the places of {concept} come only from at")),
                "{}",
                finding.evidence
            );
        }
        for concept in unnamed {
            assert!(
                !finding
                    .evidence
                    .contains(&format!("the places of {concept} come only from at")),
                "{}",
                finding.evidence
            );
        }
    }
}

#[test]
fn a11_unresolved_import_without_evidence_is_unchecked() {
    let files = make_crate("use crate::gone::Thing;\n\npub struct Order;\n");
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert!(
        finding.evidence.contains("cannot resolve") && finding.evidence.contains("crate::gone"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a11_from_files_that_cannot_be_read_are_unchecked() {
    let files = make_crate("pub struct Order;\n").with("app/Order.kt", "class Order\n");
    let missing = run(
        &make_order_and_refund(&["src/gone.rs#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&missing, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert!(
        finding.evidence.contains("src/gone.rs does not exist"),
        "{}",
        finding.evidence
    );
    let kotlin = run(
        &make_order_and_refund(&["app/Order.kt#Order"]),
        NO_MAP,
        &files,
    );
    let finding = find_block(&kotlin, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert!(finding.evidence.contains("Kotlin"), "{}", finding.evidence);
}

#[test]
fn a11_same_file_without_a_symbol_of_to_is_unchecked() {
    let files = make_crate("pub struct Order;\n\npub struct Refund;\n");
    let relations = [
        make_relation("M1", "주문", "환불 요청", &["src/order.rs#Order"]),
        make_relation("M2", "환불 요청", "결제", &["src/order.rs"]),
    ];
    let findings = run(&relations, NO_MAP, &files);
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
    assert!(
        finding.evidence.contains("src/order.rs") && finding.evidence.contains("환불 요청"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a11_to_without_a_readable_place_file_is_unchecked() {
    let files = make_crate("pub struct Order;\n").with("docs/refund.md", "# refund\n");
    for (place, reason) in [
        ("other/lib/refund.ts#exportRefund", "can be read"),
        ("docs/refund.md", "no file in a language"),
    ] {
        let relations = [
            make_relation("M1", "주문", "환불 요청", &["src/order.rs#Order"]),
            make_relation("M2", "환불 요청", "결제", &[place]),
        ];
        let findings = run(&relations, NO_MAP, &files);
        let finding = find_block(&findings, "M1");
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(
            finding.evidence.contains("환불 요청") && finding.evidence.contains(reason),
            "{}",
            finding.evidence
        );
    }
}

const EXPORTING_LIB: &str = "pub mod order;\nmod refund;\n\npub use refund::{RefundRequest, run, send_refund};\n\npub fn list_orders() {}\n";
const EXPORTED_REFUND: &str = "pub struct RefundRequest {\n    pub amount: u64,\n}\n\npub fn send_refund() {}\n\npub fn run() {}\n";

fn judge_exported(order: &str) -> IntentFinding {
    let files = Files::default()
        .with("src/lib.rs", EXPORTING_LIB)
        .with("src/order.rs", order)
        .with("src/refund.rs", EXPORTED_REFUND);
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        BOTH_MAPPED,
        &files,
    );
    find_block(&findings, "M1").clone()
}

#[test]
fn a20_name_of_a_to_file_imported_through_one_exporting_file_converges() {
    let finding = judge_exported(
        "use crate::send_refund;\n\npub struct Order;\n\npub fn close() {\n    send_refund();\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.file, "src/order.rs");
    assert_eq!(finding.line, "send_refund();");
    assert_eq!(finding.evidence, "send_refund(); via src/lib.rs");
}

#[test]
fn a20_name_on_an_import_line_alone_converges_on_that_line() {
    let finding = judge_exported("pub use crate::send_refund;\n\npub struct Order;\n");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.line, "pub use crate::send_refund;");
    assert_eq!(
        finding.evidence,
        "pub use crate::send_refund; via src/lib.rs"
    );
}

#[test]
fn a20_import_of_an_exporting_file_without_a_name_of_a_to_file_is_no_evidence() {
    let finding = judge_exported(
        "use crate::list_orders;\n\npub struct Order;\n\npub fn close() {\n    list_orders();\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a20_name_of_a_to_file_without_a_path_to_it_is_no_evidence() {
    let finding = judge_exported(
        "pub struct Order;\n\npub fn close() {\n    let send_refund = 1;\n    let _ = send_refund;\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a20_name_that_a_from_file_also_defines_is_no_evidence() {
    let finding = judge_exported(
        "use crate::list_orders;\n\npub struct Order;\n\npub fn send_refund() {}\n\npub fn close() {\n    send_refund();\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a20_name_shorter_than_four_letters_is_no_evidence() {
    let finding =
        judge_exported("use crate::run;\n\npub struct Order;\n\npub fn close() {\n    run();\n}\n");
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a20_inline_path_to_a_name_of_a_to_file_converges() {
    let direct = judge_exported(
        "pub struct Order;\n\npub fn close() {\n    crate::refund::send_refund();\n}\n",
    );
    assert_eq!(direct.verdict, IntentVerdict::Convergence, "{direct:?}");
    assert_eq!(direct.evidence, "crate::refund::send_refund();");
    assert_eq!(direct.line, direct.evidence);
    let exported =
        judge_exported("pub struct Order;\n\npub fn close() {\n    crate::send_refund();\n}\n");
    assert_eq!(exported.verdict, IntentVerdict::Convergence, "{exported:?}");
    assert_eq!(exported.line, "crate::send_refund();");
    assert_eq!(exported.evidence, "crate::send_refund(); via src/lib.rs");
    let elsewhere =
        judge_exported("pub struct Order;\n\npub fn close() {\n    other::send_refund();\n}\n");
    assert_eq!(elsewhere.verdict, IntentVerdict::Absence, "{elsewhere:?}");
}

#[test]
fn a20_name_of_a_to_file_that_no_import_or_path_names_is_no_evidence() {
    let finding = judge_exported(
        "use crate::list_orders;\n\npub struct Order;\n\npub fn close() {\n    let send_refund = 1;\n    list_orders(send_refund);\n}\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

#[test]
fn a20_name_that_a_to_file_only_extends_is_no_evidence() {
    let files = Files::default()
        .with(
            "src/lib.rs",
            "mod ledger;\npub mod order;\nmod refund;\n\npub use ledger::Ledger;\npub use refund::RefundRequest;\n",
        )
        .with("src/ledger.rs", "pub struct Ledger;\n")
        .with(
            "src/order.rs",
            "use crate::Ledger;\n\npub struct Order {\n    pub ledger: Ledger,\n}\n",
        )
        .with(
            "src/refund.rs",
            "pub struct RefundRequest;\n\nimpl crate::Ledger {\n    pub fn list_refunds(&self) {}\n}\n",
        );
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        BOTH_MAPPED,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Absence, "{finding:?}");
}

fn judge_through(lib: &str, refund: &str) -> IntentFinding {
    let files = Files::default()
        .with("src/lib.rs", lib)
        .with(
            "src/order.rs",
            "use crate::Entry;\n\npub struct Order {\n    pub entry: Entry,\n}\n",
        )
        .with("src/ledger.rs", "pub struct Entry;\n")
        .with("src/refund.rs", refund);
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        BOTH_MAPPED,
        &files,
    );
    find_block(&findings, "M1").clone()
}

#[test]
fn a20_same_name_exported_from_another_file_is_no_evidence() {
    let finding = judge_through(
        "mod ledger;\npub mod order;\nmod refund;\n\npub use ledger::Entry;\npub use refund::RefundRequest;\n",
        "pub struct RefundRequest;\n\nstruct Entry;\n",
    );
    assert_ne!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
}

#[test]
fn a20_name_exported_by_a_glob_of_the_to_file_converges() {
    let finding = judge_through(
        "pub mod order;\nmod refund;\n\npub use refund::*;\n",
        "pub struct RefundRequest;\n\npub struct Entry;\n",
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.evidence, "pub entry: Entry, via src/lib.rs");
}

#[test]
fn multi_hop_rust_reexports_track_aliases_and_list_intermediate_hops() {
    let files = Files::default()
        .with(
            "src/lib.rs",
            "pub mod api;\npub mod mid;\npub mod order;\npub mod refund;\n",
        )
        .with(
            "src/order.rs",
            "use crate::api::PayReq;\n\npub struct Order {\n    pub req: PayReq,\n}\n",
        )
        .with("src/api.rs", "pub use crate::mid::MiddleReq as PayReq;\n")
        .with(
            "src/mid.rs",
            "pub use crate::refund::RefundRequest as MiddleReq;\n",
        )
        .with("src/refund.rs", REFUND);
    let findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        BOTH_MAPPED,
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "use crate::api::PayReq; via src/api.rs -> src/mid.rs"
    );
    assert_eq!(finding.line, "use crate::api::PayReq;");
}

#[test]
fn multi_hop_typescript_barrel_reexports_converge_across_wildcards_and_aliases() {
    let files = Files::default()
        .with(
            "src/order.ts",
            "import { PayReq } from \"./barrel\";\n\nexport class Order {\n  req!: PayReq;\n}\n",
        )
        .with(
            "src/barrel.ts",
            "export { MiddleReq as PayReq } from \"./mid\";\n",
        )
        .with(
            "src/mid.ts",
            "export type { RefundRequest as MiddleReq } from \"./deep\";\n",
        )
        .with("src/deep.ts", "export * from \"./refund\";\n")
        .with(
            "src/refund.ts",
            "export interface RefundRequest {\n  amount: number;\n}\n",
        );
    let relations = [
        make_relation("M1", "주문", "환불 요청", &["src/order.ts#Order"]),
        make_relation("M2", "환불 요청", "결제", &["src/refund.ts#RefundRequest"]),
    ];
    let findings = run(
        &relations,
        "주문: src/order.ts\n환불 요청: src/refund.ts\n",
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "import { PayReq } from \"./barrel\"; via src/barrel.ts -> src/mid.ts -> src/deep.ts"
    );
}

#[test]
fn multi_hop_python_package_init_reexports_converge() {
    let files = Files::default()
        .with("pyproject.toml", "[project]\nname = \"shop\"\n")
        .with(
            "src/shop/order.py",
            "from shop.api import PayReq\n\nclass Order:\n    pass\n",
        )
        .with(
            "src/shop/api/__init__.py",
            "from .mid import MiddleReq as PayReq\n",
        )
        .with(
            "src/shop/api/mid/__init__.py",
            "from shop.refund import RefundRequest as MiddleReq\n",
        )
        .with("src/shop/refund.py", "class RefundRequest:\n    pass\n");
    let relations = [
        make_relation("M1", "주문", "환불 요청", &["src/shop/order.py#Order"]),
        make_relation(
            "M2",
            "환불 요청",
            "결제",
            &["src/shop/refund.py#RefundRequest"],
        ),
    ];
    let findings = run(
        &relations,
        "주문: src/shop/order.py\n환불 요청: src/shop/refund.py\n",
        &files,
    );
    let finding = find_block(&findings, "M1");
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "from shop.api import PayReq via src/shop/api/__init__.py -> src/shop/api/mid/__init__.py"
    );
}

#[test]
fn circular_reexports_in_rust_typescript_and_python_terminate_cleanly() {
    let rust_files = Files::default()
        .with(
            "src/lib.rs",
            "pub mod a;\npub mod b;\npub mod order;\npub mod refund;\n",
        )
        .with(
            "src/order.rs",
            "use crate::a::Entry;\n\npub struct Order;\n",
        )
        .with("src/a.rs", "pub use crate::b::*;\n")
        .with("src/b.rs", "pub use crate::a::*;\n")
        .with(
            "src/refund.rs",
            "pub struct RefundRequest;\n\npub struct Entry;\n",
        );
    let rust_findings = run(
        &make_order_and_refund(&["src/order.rs#Order"]),
        BOTH_MAPPED,
        &rust_files,
    );
    assert_eq!(
        find_block(&rust_findings, "M1").verdict,
        IntentVerdict::Absence
    );

    let ts_files = Files::default()
        .with(
            "src/order.ts",
            "import { Entry } from \"./a\";\n\nexport class Order {}\n",
        )
        .with("src/a.ts", "export * from \"./b\";\n")
        .with("src/b.ts", "export * from \"./a\";\n")
        .with(
            "src/refund.ts",
            "export interface RefundRequest {}\nexport interface Entry {}\n",
        );
    let ts_relations = [
        make_relation("M1", "주문", "환불 요청", &["src/order.ts#Order"]),
        make_relation("M2", "환불 요청", "결제", &["src/refund.ts#RefundRequest"]),
    ];
    let ts_findings = run(
        &ts_relations,
        "주문: src/order.ts\n환불 요청: src/refund.ts\n",
        &ts_files,
    );
    assert_eq!(
        find_block(&ts_findings, "M1").verdict,
        IntentVerdict::Absence
    );

    let py_files = Files::default()
        .with("src/shop/__init__.py", "")
        .with(
            "src/shop/order.py",
            "from .a import Entry\n\nclass Order:\n    pass\n",
        )
        .with("src/shop/a/__init__.py", "from ..b import *\n")
        .with("src/shop/b/__init__.py", "from ..a import *\n")
        .with(
            "src/shop/refund.py",
            "class RefundRequest:\n    pass\n\nclass Entry:\n    pass\n",
        );
    let py_relations = [
        make_relation("M1", "주문", "환불 요청", &["src/shop/order.py#Order"]),
        make_relation(
            "M2",
            "환불 요청",
            "결제",
            &["src/shop/refund.py#RefundRequest"],
        ),
    ];
    let py_findings = run(
        &py_relations,
        "주문: src/shop/order.py\n환불 요청: src/shop/refund.py\n",
        &py_files,
    );
    assert_eq!(
        find_block(&py_findings, "M1").verdict,
        IntentVerdict::Absence
    );
}
