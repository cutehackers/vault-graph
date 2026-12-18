use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{ConceptMap, IntentEntry, IntentLayer};
use vg_verify::{
    AstGrepReader, CodeReadError, CodeReader, FileFacts, IntentFinding, IntentVerdict,
    LanguageSupport, PlanOptions, ScipIndex, TestFact, check_invariants,
    check_invariants_with_assertions, check_invariants_with_options, check_structural_invariants,
    list_impacted_tests, list_impacted_tests_with_options, read_junit_report,
};

const COMMIT: &str = "abc1234";
const REFUND_SPEC: &str = "2026-12-10-refund";
const LEDGER_SPEC: &str = "2026-12-09-ledger";
const CHECK_FILE: &str = "tests/refund.rs";
const OTHER_FILE: &str = "tests/ledger.rs";
const REFUND_INTENT_FILE: &str = ".vg/ontology/intent/2026-12-10-refund.json";

#[derive(Default)]
struct HandFacts {
    facts: BTreeMap<String, FileFacts>,
}

impl HandFacts {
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
}

impl CodeReader for HandFacts {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("rs") => LanguageSupport::Compiled("Rust"),
            _ => LanguageSupport::Unknown,
        }
    }

    fn read_facts(&self, path: &Path, _source: &str) -> Result<FileFacts, CodeReadError> {
        let key = path.to_string_lossy().into_owned();
        Ok(self.facts.get(&key).cloned().unwrap_or_default())
    }
}

#[derive(Default)]
struct HandFiles {
    files: BTreeMap<String, Vec<u8>>,
}

impl HandFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.as_bytes().to_vec());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files
            .get(&path.to_string_lossy().into_owned())
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))
    }
}

fn make_invariant(spec: &str, block: &str) -> IntentEntry {
    IntentEntry {
        iri: format!("urn:{spec}:{block}"),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: String::from("I"),
        title: String::from("환불 금액은 결제 금액을 넘지 않는다"),
        ..IntentEntry::default()
    }
}

fn make_acceptance(
    spec: &str,
    block: &str,
    covers: &[&str],
    checks: &[&str],
    evidence: Option<&str>,
) -> IntentEntry {
    IntentEntry {
        iri: format!("urn:{spec}:{block}"),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: String::from("A"),
        covers: covers
            .iter()
            .map(|covered| format!("urn:{spec}:{covered}"))
            .collect(),
        checks: checks.iter().map(|check| (*check).to_owned()).collect(),
        fields: evidence
            .map(|value| (String::from("evidence"), value.to_owned()))
            .into_iter()
            .collect(),
        ..IntentEntry::default()
    }
}

fn make_layer(items: Vec<IntentEntry>) -> IntentLayer {
    IntentLayer {
        items,
        ..IntentLayer::default()
    }
}

fn make_refund_layer(evidence: Option<&str>) -> IntentLayer {
    make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], evidence),
    ])
}

fn make_source(tests: &[&str]) -> String {
    tests
        .iter()
        .map(|name| format!("fn {name}() {{}}\n"))
        .collect()
}

fn make_check(path: &str, tests: &[&str]) -> (HandFacts, HandFiles) {
    let numbered: Vec<(usize, &str)> = tests.iter().copied().enumerate().collect();
    (
        HandFacts::default().with_tests(path, &numbered),
        HandFiles::default().with(path, &make_source(tests)),
    )
}

fn run_invariants(
    layer: &IntentLayer,
    reader: &HandFacts,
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

fn run_refund(evidence: Option<&str>, tests: &[&str], report: Option<&str>) -> IntentFinding {
    let (reader, files) = make_check(CHECK_FILE, tests);
    let mut findings = run_invariants(&make_refund_layer(evidence), &reader, &files, report);
    assert_eq!(findings.len(), 1, "{findings:?}");
    findings.remove(0)
}

fn find_spec<'a>(findings: &'a [IntentFinding], spec: &str) -> &'a IntentFinding {
    let found: Vec<&IntentFinding> = findings
        .iter()
        .filter(|finding| finding.spec == spec)
        .collect();
    assert_eq!(found.len(), 1, "{findings:?}");
    found[0]
}

fn make_report(cases: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n<testsuite name=\"vg\">\n{cases}</testsuite>\n</testsuites>\n"
    )
}

#[test]
fn a8_test_named_in_the_evidence_converges_with_its_line() {
    let finding = run_refund(
        Some("tests/refund.rs: keeps_the_order (bake-verify.log: ok)"),
        &["rounds_down", "keeps_the_order"],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(finding.block, "I3");
    assert_eq!(finding.file, CHECK_FILE);
    assert_eq!(
        finding.evidence,
        "fn keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    assert_eq!(finding.line, "fn keeps_the_order() {}");
    assert_eq!(finding.commit, COMMIT);
}

#[test]
fn a8_evidence_with_several_files_and_names_counts_each_named_test() {
    let finding = run_refund(
        Some(
            "engine/other.rs: other_name (bake-verify.log: ok); tests/refund.rs: keeps_the_order, rounds_down",
        ),
        &["rounds_down", "keeps_the_order", "not_named"],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "fn rounds_down() {} 외 1개 (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a8_name_matching_only_in_part_is_not_evidence() {
    for evidence in [
        "tests/refund.rs: keeps_the_order_twice",
        "tests/refund.rs: it_keeps_the_order",
        "tests/refund.rs: keeps_the_order2",
        "tests/refund.rs: keeps_the",
    ] {
        let finding = run_refund(Some(evidence), &["keeps_the_order"], None);
        assert_eq!(finding.verdict, IntentVerdict::Absence, "{evidence}");
        assert!(finding.verdict.is_failure());
    }
}

#[test]
fn a8_name_at_the_edges_of_the_evidence_is_whole() {
    for evidence in [
        "keeps_the_order",
        "tests/refund.rs: keeps_the_order, rounds_down",
        "tests/refund.rs: rounds_down,keeps_the_order;",
        "refund::tests::keeps_the_order()",
    ] {
        let finding = run_refund(Some(evidence), &["keeps_the_order"], None);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{evidence}");
    }
}

#[test]
fn a8_test_name_starting_with_the_invariant_id_converges_as_before() {
    let without = run_refund(None, &["i3_refund_caps"], None);
    assert_eq!(without.verdict, IntentVerdict::Convergence, "{without:?}");
    assert_eq!(
        without.evidence,
        "fn i3_refund_caps() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    assert_eq!(without.line, "fn i3_refund_caps() {}");
    let with = run_refund(
        Some("tests/refund.rs: keeps_the_order"),
        &["i3_refund_caps", "keeps_the_order"],
        None,
    );
    assert_eq!(with.verdict, IntentVerdict::Convergence, "{with:?}");
    assert_eq!(
        with.evidence,
        "fn i3_refund_caps() {} 외 1개 (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a8_failed_report_case_of_a_named_test_is_an_invariant_violation() {
    let report = make_report(
        "<testcase name=\"refund::keeps_the_order\" classname=\"vg\"><failure message=\"x\">left</failure></testcase>\n",
    );
    let finding = run_refund(
        Some("tests/refund.rs: keeps_the_order"),
        &["keeps_the_order"],
        Some(&report),
    );
    assert_eq!(
        finding.verdict,
        IntentVerdict::InvariantViolation,
        "{finding:?}"
    );
    assert!(
        finding.evidence.contains("refund::keeps_the_order"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a8_passed_report_case_of_a_named_test_converges() {
    let report = make_report("<testcase name=\"refund::keeps_the_order\" classname=\"vg\"/>\n");
    let finding = run_refund(
        Some("tests/refund.rs: keeps_the_order"),
        &["keeps_the_order"],
        Some(&report),
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert!(
        finding.evidence.contains("보고서 통과"),
        "{}",
        finding.evidence
    );
}

#[test]
fn a8_evidence_of_another_acceptance_block_is_not_read() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], None),
        make_acceptance(
            REFUND_SPEC,
            "A5",
            &["D1"],
            &[CHECK_FILE],
            Some("tests/refund.rs: keeps_the_order"),
        ),
    ]);
    let (reader, files) = make_check(CHECK_FILE, &["keeps_the_order"]);
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence, "{findings:?}");
}

#[test]
fn a8_invariant_without_a_covering_acceptance_is_absence() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["D1"],
            &[CHECK_FILE],
            Some("tests/refund.rs: a4_keeps_the_order"),
        ),
    ]);
    let (reader, files) = make_check(CHECK_FILE, &["a4_keeps_the_order"]);
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence, "{findings:?}");
    assert_eq!(findings[0].file, REFUND_INTENT_FILE);
}

#[test]
fn a8_manual_check_only_is_unchecked_whatever_the_evidence() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["수동: 화면에서 환불을 눌러 본다"],
            Some("수동: 눌러 보았다"),
        ),
    ]);
    let findings = run_invariants(&layer, &HandFacts::default(), &HandFiles::default(), None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Unchecked,
        "{findings:?}"
    );
    assert!(!findings[0].verdict.is_failure());
}

#[test]
fn a9_empty_shortened_and_manual_evidence_fall_back_to_the_acceptance_id() {
    for evidence in [
        None,
        Some(""),
        Some("tests/refund.rs: a4_… and a6_…"),
        Some("수동: 화면에서 확인했다"),
        Some("tests/refund.rs: a4_name_that_is_gone"),
    ] {
        let finding = run_refund(evidence, &["rounds_down", "a4_keeps_the_order"], None);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{evidence:?}");
        assert_eq!(finding.file, CHECK_FILE);
        assert_eq!(
            finding.evidence,
            "fn a4_keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
        );
    }
}

#[test]
fn a9_acceptance_id_follows_the_token_rule_of_the_invariant_id() {
    for name in [
        "a4_keeps_the_order",
        "test_a4_keeps_the_order",
        "refundA4KeepsTheOrder",
        "TestA4KeepsTheOrder",
        "A-4 keeps the order",
        "refund_a4_keeps_the_order",
        "a4_a6_keeps_the_order",
    ] {
        let finding = run_refund(None, &[name], None);
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{name}");
    }
    for name in [
        "a40_keeps_the_order",
        "a5_keeps_the_order",
        "data4_keeps_the_order",
        "keeps_the_order_a4",
        "payment_a4_keeps_the_order",
        "a4x_keeps_the_order",
    ] {
        let finding = run_refund(None, &[name], None);
        assert_eq!(finding.verdict, IntentVerdict::Absence, "{name}");
    }
}

#[test]
fn a9_acceptance_id_is_not_used_when_the_evidence_names_a_test() {
    let finding = run_refund(
        Some("tests/refund.rs: keeps_the_order"),
        &["a4_rounds_down", "keeps_the_order"],
        None,
    );
    assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    assert_eq!(
        finding.evidence,
        "fn keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a9_each_covering_acceptance_block_is_settled_on_its_own() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &[CHECK_FILE],
            Some("tests/refund.rs: keeps_the_order"),
        ),
        make_acceptance(REFUND_SPEC, "A6", &["I3"], &[OTHER_FILE], None),
    ]);
    let reader = HandFacts::default()
        .with_tests(CHECK_FILE, &[(0, "keeps_the_order"), (1, "a4_rounds_down")])
        .with_tests(OTHER_FILE, &[(0, "a6_posts_once"), (1, "a4_elsewhere")]);
    let files = HandFiles::default()
        .with(
            CHECK_FILE,
            &make_source(&["keeps_the_order", "a4_rounds_down"]),
        )
        .with(OTHER_FILE, &make_source(&["a6_posts_once", "a4_elsewhere"]));
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );
    assert_eq!(
        findings[0].evidence,
        "fn keeps_the_order() {} 외 1개 (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    let report = make_report(
        "<testcase name=\"keeps_the_order\"/>\n<testcase name=\"a6_posts_once\"><failure/></testcase>\n",
    );
    let failed = run_invariants(&layer, &reader, &files, Some(&report));
    assert_eq!(
        failed[0].verdict,
        IntentVerdict::InvariantViolation,
        "{failed:?}"
    );
    assert!(
        failed[0].evidence.contains("a6_posts_once"),
        "{}",
        failed[0].evidence
    );
}

fn make_shared_layer(refund_evidence: Option<&str>) -> IntentLayer {
    make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], refund_evidence),
        make_invariant(LEDGER_SPEC, "I1"),
        make_acceptance(LEDGER_SPEC, "A4", &["I1"], &[CHECK_FILE], None),
    ])
}

#[test]
fn a9_two_specs_sharing_a_test_by_the_acceptance_id_are_both_unchecked() {
    let (reader, files) = make_check(CHECK_FILE, &["a4_keeps_the_order"]);
    let findings = run_invariants(&make_shared_layer(None), &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(!finding.verdict.is_failure());
        assert!(finding.evidence.contains("겹침"), "{}", finding.evidence);
        assert!(
            finding.evidence.contains("fn a4_keeps_the_order() {}"),
            "{}",
            finding.evidence
        );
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
        assert!(
            finding.evidence.contains("refund_a4_…"),
            "{}",
            finding.evidence
        );
    }
}

#[test]
fn a9_slug_before_the_acceptance_id_gives_the_test_to_that_spec() {
    let (reader, files) = make_check(CHECK_FILE, &["refund_a4_keeps_the_order"]);
    let findings = run_invariants(&make_shared_layer(None), &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let refund = find_spec(&findings, REFUND_SPEC);
    assert_eq!(refund.verdict, IntentVerdict::Convergence, "{refund:?}");
    assert_eq!(
        refund.evidence,
        "fn refund_a4_keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
    let ledger = find_spec(&findings, LEDGER_SPEC);
    assert_eq!(ledger.verdict, IntentVerdict::Absence, "{ledger:?}");
}

#[test]
fn a9_test_named_in_the_evidence_is_not_an_overlap() {
    let (reader, files) = make_check(CHECK_FILE, &["i3_keeps_the_order"]);
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &[CHECK_FILE],
            Some("tests/refund.rs: i3_keeps_the_order"),
        ),
        make_invariant(LEDGER_SPEC, "I3"),
        make_acceptance(
            LEDGER_SPEC,
            "A2",
            &["I3"],
            &[CHECK_FILE],
            Some("tests/refund.rs: i3_keeps_the_order"),
        ),
    ]);
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
        assert_eq!(
            finding.evidence,
            "fn i3_keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
        );
    }
    let report = make_report("<testcase name=\"i3_keeps_the_order\"/>\n");
    let reported = run_invariants(&layer, &reader, &files, Some(&report));
    for finding in &reported {
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    }
}

#[test]
fn a9_spec_naming_the_shared_test_in_its_evidence_stays_convergence() {
    let (reader, files) = make_check(CHECK_FILE, &["a4_keeps_the_order"]);
    let layer = make_shared_layer(Some("tests/refund.rs: a4_keeps_the_order"));
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let refund = find_spec(&findings, REFUND_SPEC);
    assert_eq!(refund.verdict, IntentVerdict::Convergence, "{refund:?}");
    assert_eq!(
        refund.evidence,
        "fn a4_keeps_the_order() {} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
    );
}

#[test]
fn a9_report_case_shared_by_the_acceptance_id_across_files_is_an_overlap() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], None),
        make_invariant(LEDGER_SPEC, "I1"),
        make_acceptance(LEDGER_SPEC, "A4", &["I1"], &[OTHER_FILE], None),
    ]);
    let reader = HandFacts::default()
        .with_tests(CHECK_FILE, &[(0, "a4_caps")])
        .with_tests(OTHER_FILE, &[(0, "a4_caps")]);
    let files = HandFiles::default()
        .with(CHECK_FILE, &make_source(&["a4_caps"]))
        .with(OTHER_FILE, &make_source(&["a4_caps"]));
    let plain = run_invariants(&layer, &reader, &files, None);
    for finding in &plain {
        assert_eq!(finding.verdict, IntentVerdict::Convergence, "{finding:?}");
    }
    let report = make_report("<testcase name=\"a4_caps\"/>\n");
    let findings = run_invariants(&layer, &reader, &files, Some(&report));
    assert_eq!(findings.len(), 2, "{findings:?}");
    for finding in &findings {
        assert_eq!(finding.verdict, IntentVerdict::Unchecked, "{finding:?}");
        assert!(finding.evidence.contains("겹침"), "{}", finding.evidence);
    }
}

#[test]
fn a9_absence_text_names_all_three_ways() {
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], None),
        make_acceptance(
            REFUND_SPEC,
            "A6",
            &["I3"],
            &[OTHER_FILE],
            Some("tests/ledger.rs: gone_name"),
        ),
    ]);
    let reader = HandFacts::default()
        .with_tests(CHECK_FILE, &[(0, "rounds_down")])
        .with_tests(OTHER_FILE, &[(0, "posts_once")]);
    let files = HandFiles::default()
        .with(CHECK_FILE, &make_source(&["rounds_down"]))
        .with(OTHER_FILE, &make_source(&["posts_once"]));
    let findings = run_invariants(&layer, &reader, &files, None);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].verdict, IntentVerdict::Absence, "{findings:?}");
    assert_eq!(findings[0].file, CHECK_FILE);
    assert_eq!(
        findings[0].evidence,
        "no test in tests/refund.rs, tests/ledger.rs matches path#test_name, has a vg:I3 tag, is named in the evidence of A4, A6, or starts with a4_, a6_"
    );
}

#[test]
fn a9_findings_carry_no_line_number() {
    let finding = run_refund(None, &["rounds_down", "a4_keeps_the_order"], None);
    assert!(!finding.evidence.contains(":1"), "{}", finding.evidence);
    assert!(!finding.line.contains(":1"), "{}", finding.line);
}

#[test]
fn junit_parameterized_nested_suffix_and_parenthesized_source_names_match() {
    let nested_pass = make_report(
        "<testcase name=\"i3_refund_caps(int)[1]\" classname=\"RefundTest\"/>\n<testcase name=\"i3_refund_caps(int)[2]\" classname=\"RefundTest\"/>\n",
    );
    let pass_finding = run_refund(None, &["i3_refund_caps"], Some(&nested_pass));
    assert_eq!(
        pass_finding.verdict,
        IntentVerdict::Convergence,
        "{pass_finding:?}"
    );
    assert!(pass_finding.evidence.contains("보고서 통과"));

    let nested_fail = make_report(
        "<testcase name=\"i3_refund_caps(int)[1]\" classname=\"RefundTest\"/>\n<testcase name=\"i3_refund_caps(int)[2]\" classname=\"RefundTest\"><failure message=\"boom\"/></testcase>\n",
    );
    let fail_finding = run_refund(None, &["i3_refund_caps"], Some(&nested_fail));
    assert_eq!(
        fail_finding.verdict,
        IntentVerdict::InvariantViolation,
        "{fail_finding:?}"
    );
    assert!(fail_finding.evidence.contains("i3_refund_caps(int)[2]"));

    let paren_source =
        make_report("<testcase name=\"I-3 refund (v1)\" classname=\"refund.spec.ts\"/>\n");
    let paren_files =
        HandFiles::default().with("tests/refund.rs", "test(\"I-3 refund (v1)\", () => {});\n");
    let paren_reader =
        HandFacts::default().with_tests("tests/refund.rs", &[(0, "I-3 refund (v1)")]);
    let paren_findings = run_invariants(
        &make_refund_layer(None),
        &paren_reader,
        &paren_files,
        Some(&paren_source),
    );
    assert_eq!(paren_findings[0].verdict, IntentVerdict::Convergence);
}

#[test]
fn explicit_check_binding_and_comment_tags_converge_without_prefixes() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["tests/refund.rs#rejects_refund_exceeding_order"],
            None,
        ),
    ]);
    let files = HandFiles::default().with(
        CHECK_FILE,
        "#[test]\nfn rejects_refund_exceeding_order() {\n    let ok = process_refund(100, 150);\n    assert!(ok.is_err());\n}\n",
    );
    let findings = check_invariants(&layer, &reader, |p| files.read(p), None, COMMIT);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );

    let tagged_layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(REFUND_SPEC, "A4", &["I3"], &[CHECK_FILE], None),
    ]);
    let tagged_files = HandFiles::default().with(
        CHECK_FILE,
        "// vg:I3\n#[test]\nfn natural_domain_name() {\n    assert!(check_cap(150));\n}\n",
    );
    let tagged_findings = check_invariants(
        &tagged_layer,
        &reader,
        |p| tagged_files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(tagged_findings.len(), 1, "{tagged_findings:?}");
    assert_eq!(
        tagged_findings[0].verdict,
        IntentVerdict::Convergence,
        "{tagged_findings:?}"
    );
}

#[test]
fn empty_skipped_assertionless_and_trivial_tests_are_blocked() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["tests/refund.rs#target_test"],
            None,
        ),
    ]);

    let empty_files = HandFiles::default().with(CHECK_FILE, "#[test]\nfn target_test() {}\n");
    let empty = check_invariants(&layer, &reader, |p| empty_files.read(p), None, COMMIT);
    assert_eq!(
        empty[0].verdict,
        IntentVerdict::InvariantViolation,
        "{empty:?}"
    );

    let ignored_files = HandFiles::default().with(
        CHECK_FILE,
        "#[test]\n#[ignore]\nfn target_test() {\n    assert!(refund_ok());\n}\n",
    );
    let ignored = check_invariants(&layer, &reader, |p| ignored_files.read(p), None, COMMIT);
    assert_eq!(ignored[0].verdict, IntentVerdict::Absence, "{ignored:?}");

    let no_assert_files = HandFiles::default().with(
        CHECK_FILE,
        "#[test]\nfn target_test() {\n    let _x = process_refund(100, 150);\n}\n",
    );
    let no_assert = check_invariants(&layer, &reader, |p| no_assert_files.read(p), None, COMMIT);
    assert_eq!(
        no_assert[0].verdict,
        IntentVerdict::InvariantViolation,
        "{no_assert:?}"
    );

    let trivial_files = HandFiles::default().with(
        CHECK_FILE,
        "#[test]\nfn target_test() {\n    assert!(true);\n}\n",
    );
    let trivial = check_invariants(&layer, &reader, |p| trivial_files.read(p), None, COMMIT);
    assert_eq!(
        trivial[0].verdict,
        IntentVerdict::InvariantViolation,
        "{trivial:?}"
    );
}

#[test]
fn one_hop_assertion_and_extra_assertions_config_are_accepted() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let layer = make_layer(vec![
        make_invariant(REFUND_SPEC, "I3"),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["tests/refund.rs#target_test"],
            None,
        ),
    ]);
    let one_hop_files = HandFiles::default().with(
        CHECK_FILE,
        "fn verify_cap(x: u64) {\n    assert!(x <= 100);\n}\n#[test]\nfn target_test() {\n    verify_cap(50);\n}\n",
    );
    let one_hop = check_invariants(&layer, &reader, |p| one_hop_files.read(p), None, COMMIT);
    assert_eq!(
        one_hop[0].verdict,
        IntentVerdict::Convergence,
        "{one_hop:?}"
    );

    let custom_files = HandFiles::default().with(
        CHECK_FILE,
        "#[test]\nfn target_test() {\n    expect_refund_ok(50);\n}\n",
    );
    let without_extra = check_invariants(&layer, &reader, |p| custom_files.read(p), None, COMMIT);
    assert_eq!(
        without_extra[0].verdict,
        IntentVerdict::InvariantViolation,
        "{without_extra:?}"
    );
    let extra = vec![String::from("expect_refund_ok")];
    let with_extra = check_invariants_with_assertions(
        &layer,
        &reader,
        |p| custom_files.read(p),
        None,
        COMMIT,
        &extra,
    );
    assert_eq!(
        with_extra[0].verdict,
        IntentVerdict::Convergence,
        "{with_extra:?}"
    );
}

#[test]
fn tier_one_reachability_checks_target_implementation_and_flags_fake_tests() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod refund;\npub use refund::process_refund;\n")
        .with(
            "src/refund.rs",
            "pub fn process_refund(amount: u64) -> bool { amount <= 100 }\n",
        )
        .with(
            "tests/refund.rs",
            "use shop::process_refund;\n#[test]\nfn unrelated_math() {\n    let x = 2;\n    assert!(x > 1);\n}\n#[test]\nfn caps_refund() {\n    assert!(process_refund(50));\n}\n",
        );
    let project_files: Vec<String> = files.files.keys().cloned().collect();
    let mut invariant = make_invariant(REFUND_SPEC, "I3");
    invariant.places = vec![String::from("src/refund.rs#process_refund")];

    let fake_layer = make_layer(vec![
        invariant.clone(),
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["tests/refund.rs#unrelated_math"],
            None,
        ),
    ]);
    let fake_findings = check_invariants_with_options(
        &fake_layer,
        Some(&project_files),
        &reader,
        |p| files.read(p),
        None,
        COMMIT,
        None,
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

    let real_layer = make_layer(vec![
        invariant,
        make_acceptance(
            REFUND_SPEC,
            "A4",
            &["I3"],
            &["tests/refund.rs#caps_refund"],
            None,
        ),
    ]);
    let real_findings = check_invariants_with_options(
        &real_layer,
        Some(&project_files),
        &reader,
        |p| files.read(p),
        None,
        COMMIT,
        None,
        &[],
    );
    assert_eq!(
        real_findings[0].verdict,
        IntentVerdict::Convergence,
        "{real_findings:?}"
    );
}

#[test]
fn track_a_structural_invariants_verify_ast_and_links_directly() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod verify;\npub mod build;\n")
        .with(
            "src/verify/gate.rs",
            "use crate::build::builder;\npub fn check() {\n    unsafe { builder(); }\n}\n",
        )
        .with("src/build/mod.rs", "pub fn builder() {}\n");
    let project_files: Vec<String> = files.files.keys().cloned().collect();

    let mut ast_forbid = make_invariant(REFUND_SPEC, "I1");
    ast_forbid.places = vec![String::from("src/verify/")];
    ast_forbid.verifies = vec![String::from("ast_forbid: unsafe { $$$ }")];

    let mut ast_require = make_invariant(REFUND_SPEC, "I2");
    ast_require.places = vec![String::from("src/verify/gate.rs")];
    ast_require.verifies = vec![String::from("ast_require: pub fn check() { $$$ }")];

    let mut forbid_link = make_invariant(REFUND_SPEC, "I3");
    forbid_link.verifies = vec![String::from("forbid_link: src/verify -> src/build")];

    let mut require_link = make_invariant(REFUND_SPEC, "I4");
    require_link.verifies = vec![String::from("require_link: src/verify -> src/build")];

    let layer = make_layer(vec![ast_forbid, ast_require, forbid_link, require_link]);
    let findings = check_structural_invariants(
        &layer,
        &ConceptMap::default(),
        Some(&project_files),
        &reader,
        &|p| files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(findings.len(), 4, "{findings:?}");
    let by_block = |block: &str| findings.iter().find(|f| f.block == block).unwrap();
    assert_eq!(by_block("I1").verdict, IntentVerdict::InvariantViolation);
    assert_eq!(by_block("I2").verdict, IntentVerdict::Convergence);
    assert_eq!(by_block("I3").verdict, IntentVerdict::InvariantViolation);
    assert_eq!(by_block("I4").verdict, IntentVerdict::Convergence);
}

#[test]
fn list_impacted_tests_filters_to_changed_target_symbols() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_a = make_invariant(REFUND_SPEC, "I1");
    inv_a.places = vec![String::from("src/refund.rs#refund")];
    let mut inv_b = make_invariant(REFUND_SPEC, "I2");
    inv_b.places = vec![String::from("src/ledger.rs#post")];
    let acc_a = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#caps_refund"],
        None,
    );
    let acc_b = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/ledger.rs#posts_once"],
        None,
    );
    let layer = make_layer(vec![inv_a, inv_b, acc_a, acc_b]);

    let base = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
        )
        .with(
            "src/ledger.rs",
            "pub fn post(n: u64) -> u64 { n }\npub fn untouched_other() -> u64 { 1 }\n",
        );
    let head = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(amount: u64) -> u64 { amount.min(200) }\n",
        )
        .with(
            "src/ledger.rs",
            "pub fn post(n: u64) -> u64 {\n    // whitespace and comment only\n    n\n}\npub fn untouched_other() -> u64 { 99 }\n",
        )
        .with(
            "tests/refund.rs",
            "#[test]\nfn caps_refund() { assert_eq!(1, 2); }\n",
        )
        .with(
            "tests/ledger.rs",
            "#[test]\nfn posts_once() { assert_eq!(1, 2); }\n",
        );

    let planned = list_impacted_tests(&layer, &reader, |p| head.read(p), |p| base.read(p));
    assert_eq!(planned, vec![String::from("tests/refund.rs#caps_refund")]);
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

fn encode_scip_occurrence(line: usize, symbol: &str, roles: i32) -> Vec<u8> {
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

fn encode_scip_impl_relationship(symbol: &str) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    push_varint_field(&mut out, 3, 1);
    out
}

fn encode_scip_symbol(symbol: &str, relationships: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    for relationship in relationships {
        push_bytes_field(&mut out, 4, relationship);
    }
    out
}

fn encode_scip_document(path: &str, occurrences: &[Vec<u8>], symbols: &[Vec<u8>]) -> Vec<u8> {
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

fn encode_scip_index(documents: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_bytes_field(&mut out, 1, b"metadata");
    for document in documents {
        push_bytes_field(&mut out, 2, document);
    }
    out
}

#[test]
fn list_impacted_tests_tracks_same_file_callee_and_ignores_unrelated_fields() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_a = make_invariant(REFUND_SPEC, "I1");
    inv_a.places = vec![String::from("src/refund.rs#refund")];
    let mut inv_b = make_invariant(REFUND_SPEC, "I2");
    inv_b.places = vec![String::from("src/ledger.rs#post")];
    let acc_a = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#caps_refund"],
        None,
    );
    let acc_b = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/ledger.rs#posts_once"],
        None,
    );
    let layer = make_layer(vec![inv_a, inv_b, acc_a, acc_b]);

    let base = HandFiles::default()
        .with(
            "src/refund.rs",
            "fn calc_cap(amount: u64) -> u64 { amount.min(100) }\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n",
        )
        .with(
            "src/ledger.rs",
            "pub struct Entry { pub amount: u64 }\npub fn post(amount: u64) -> u64 { amount }\n",
        );
    let head = HandFiles::default()
        .with(
            "src/refund.rs",
            "fn calc_cap(amount: u64) -> u64 { amount.min(250) }\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n",
        )
        .with(
            "src/ledger.rs",
            "pub struct Entry { pub amount: i64 }\npub fn post(amount: u64) -> u64 { amount }\n",
        )
        .with(
            "tests/refund.rs",
            "#[test]\nfn caps_refund() { assert_eq!(1, 2); }\n",
        )
        .with(
            "tests/ledger.rs",
            "#[test]\nfn posts_once() { assert_eq!(1, 2); }\n",
        );

    let planned = list_impacted_tests(&layer, &reader, |p| head.read(p), |p| base.read(p));
    assert_eq!(planned, vec![String::from("tests/refund.rs#caps_refund")]);
}

#[test]
fn list_impacted_tests_with_options_tracks_imported_callees_and_split_impls() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_a = make_invariant(REFUND_SPEC, "I1");
    inv_a.places = vec![String::from("src/refund.rs#refund")];
    let mut inv_b = make_invariant(REFUND_SPEC, "I2");
    inv_b.places = vec![String::from("src/gate.rs#Gate")];
    let mut inv_c = make_invariant(REFUND_SPEC, "I3");
    inv_c.places = vec![String::from("src/ledger.rs#post")];
    let acc_a = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#caps_refund"],
        None,
    );
    let acc_b = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/gate.rs#checks_gate"],
        None,
    );
    let acc_c = make_acceptance(
        REFUND_SPEC,
        "A3",
        &["I3"],
        &["tests/ledger.rs#posts_once"],
        None,
    );
    let layer = make_layer(vec![inv_a, inv_b, inv_c, acc_a, acc_b, acc_c]);

    let files_list = vec![
        String::from("Cargo.toml"),
        String::from("src/lib.rs"),
        String::from("src/cap.rs"),
        String::from("src/refund.rs"),
        String::from("src/gate.rs"),
        String::from("src/gate_impl.rs"),
        String::from("src/ledger.rs"),
        String::from("tests/refund.rs"),
        String::from("tests/gate.rs"),
        String::from("tests/ledger.rs"),
    ];
    let base = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\npub mod ledger;\n")
        .with("src/cap.rs", "pub fn calc_cap(amount: u64) -> u64 { amount.min(100) }\n")
        .with("src/refund.rs", "use crate::cap::calc_cap;\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n")
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 10 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
        )
        .with("src/ledger.rs", "pub fn post(amount: u64) -> u64 { amount }\n");
    let head = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\npub mod ledger;\n")
        .with("src/cap.rs", "pub fn calc_cap(amount: u64) -> u64 { amount.min(300) }\n")
        .with("src/refund.rs", "use crate::cap::calc_cap;\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n")
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 20 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
        )
        .with("src/ledger.rs", "pub fn post(amount: u64) -> u64 { amount }\n")
        .with("tests/refund.rs", "#[test]\nfn caps_refund() { assert_eq!(1, 2); }\n")
        .with("tests/gate.rs", "#[test]\nfn checks_gate() { assert_eq!(1, 2); }\n")
        .with("tests/ledger.rs", "#[test]\nfn posts_once() { assert_eq!(1, 2); }\n");

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |p| head.read(p),
        |p| base.read(p),
        PlanOptions {
            head_files: Some(&files_list),
            base_files: Some(&files_list),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert_eq!(
        planned,
        vec![
            String::from("tests/gate.rs#checks_gate"),
            String::from("tests/refund.rs#caps_refund"),
        ]
    );
}

#[test]
fn list_impacted_tests_with_options_tracks_scip_references_and_implementations() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_a = make_invariant(REFUND_SPEC, "I1");
    inv_a.places = vec![String::from("src/refund.rs#refund")];
    let mut inv_b = make_invariant(REFUND_SPEC, "I2");
    inv_b.places = vec![String::from("src/ledger.rs#post")];
    let acc_a = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#caps_refund"],
        None,
    );
    let acc_b = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/ledger.rs#posts_once"],
        None,
    );
    let layer = make_layer(vec![inv_a, inv_b, acc_a, acc_b]);

    let files_list = vec![
        String::from("Cargo.toml"),
        String::from("src/lib.rs"),
        String::from("src/refund.rs"),
        String::from("src/policy.rs"),
        String::from("src/strict.rs"),
        String::from("src/ledger.rs"),
        String::from("src/audit.rs"),
        String::from("tests/refund.rs"),
        String::from("tests/ledger.rs"),
    ];
    let base = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod refund;\npub mod policy;\npub mod strict;\npub mod ledger;\npub mod audit;\n")
        .with(
            "src/refund.rs",
            "pub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\n",
        )
        .with("src/policy.rs", "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n")
        .with(
            "src/strict.rs",
            "pub struct StrictPolicy;\nimpl StrictPolicy { pub fn cap(&self, amount: u64) -> u64 { amount.min(100) } }\n",
        )
        .with("src/ledger.rs", "pub fn post(n: u64) -> u64 {\n    crate::audit::mark(n)\n}\n")
        .with("src/audit.rs", "pub fn mark(n: u64) -> u64 { n }\n");
    let head = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod refund;\npub mod policy;\npub mod strict;\npub mod ledger;\npub mod audit;\n")
        .with(
            "src/refund.rs",
            "pub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\n",
        )
        .with("src/policy.rs", "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n")
        .with(
            "src/strict.rs",
            "pub struct StrictPolicy;\nimpl StrictPolicy { pub fn cap(&self, amount: u64) -> u64 { amount.min(500) } }\n",
        )
        .with(
            "src/ledger.rs",
            "pub fn post(n: u64) -> u64 {\n    // shifted comment only\n    crate::audit::mark(n)\n}\n",
        )
        .with("src/audit.rs", "pub fn mark(n: u64) -> u64 { n }\n")
        .with("tests/refund.rs", "#[test]\nfn caps_refund() { assert_eq!(1, 2); }\n")
        .with("tests/ledger.rs", "#[test]\nfn posts_once() { assert_eq!(1, 2); }\n");

    let scip = ScipIndex::decode(&encode_scip_index(&[
        encode_scip_document(
            "src/refund.rs",
            &[encode_scip_occurrence(
                1,
                "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                0,
            )],
            &[],
        ),
        encode_scip_document(
            "src/policy.rs",
            &[encode_scip_occurrence(
                0,
                "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                1,
            )],
            &[],
        ),
        encode_scip_document(
            "src/strict.rs",
            &[encode_scip_occurrence(
                1,
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                1,
            )],
            &[encode_scip_symbol(
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                &[encode_scip_impl_relationship(
                    "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                )],
            )],
        ),
        encode_scip_document(
            "src/ledger.rs",
            &[encode_scip_occurrence(
                2,
                "rust-analyzer cargo pkg 0.1.0 Audit#mark().",
                0,
            )],
            &[],
        ),
        encode_scip_document(
            "src/audit.rs",
            &[encode_scip_occurrence(
                0,
                "rust-analyzer cargo pkg 0.1.0 Audit#mark().",
                1,
            )],
            &[],
        ),
    ]))
    .unwrap();

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |p| head.read(p),
        |p| base.read(p),
        PlanOptions {
            head_files: Some(&files_list),
            base_files: Some(&files_list),
            scip: Some(&scip),
            ..PlanOptions::default()
        },
    );
    assert_eq!(planned, vec![String::from("tests/refund.rs#caps_refund")]);
}

#[test]
fn list_impacted_tests_with_options_ignores_unrelated_unimported_symbols_matching_local_names() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_a = make_invariant(REFUND_SPEC, "I1");
    inv_a.places = vec![String::from("src/refund.rs#refund")];
    let acc_a = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#caps_refund"],
        None,
    );
    let layer = make_layer(vec![inv_a, acc_a]);

    let files_list = vec![
        String::from("Cargo.toml"),
        String::from("src/lib.rs"),
        String::from("src/other.rs"),
        String::from("src/refund.rs"),
        String::from("tests/refund.rs"),
    ];
    let base = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod other;\npub mod refund;\n")
        .with(
            "src/other.rs",
            "pub struct OtherType;\npub fn amount(value: u64) -> u64 { value + 1 }\n",
        )
        .with(
            "src/refund.rs",
            "use crate::other::OtherType;\npub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
        );
    let head = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod other;\npub mod refund;\n")
        .with(
            "src/other.rs",
            "pub struct OtherType;\npub fn amount(value: u64) -> u64 { value + 999 }\n",
        )
        .with(
            "src/refund.rs",
            "use crate::other::OtherType;\npub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
        )
        .with(
            "tests/refund.rs",
            "#[test]\nfn caps_refund() { assert_eq!(1, 2); }\n",
        );

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |p| head.read(p),
        |p| base.read(p),
        PlanOptions {
            head_files: Some(&files_list),
            base_files: Some(&files_list),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert!(planned.is_empty(), "{planned:?}");
}

#[test]
fn cross_file_test_helpers_propagate_assertions_and_reachability_in_rust_and_ts() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod refund;\n")
        .with(
            "src/refund.rs",
            "pub fn process_refund(amount: u64) -> bool { amount <= 100 }\n",
        )
        .with(
            "tests/common/mod.rs",
            "use shop::refund::process_refund;\npub fn verify_refund_cap(limit: u64) {\n    assert!(process_refund(limit));\n}\n",
        )
        .with(
            "tests/refund.rs",
            "mod common;\n#[test]\nfn delegates_to_common_module() {\n    common::verify_refund_cap(50);\n}\n",
        )
        .with(
            "src/ledger.ts",
            "export function postEntry(amount: number): number { return amount; }\n",
        )
        .with(
            "tests/test_utils.ts",
            "import { postEntry } from '../src/ledger';\nexport function checkEntry(n: number) {\n  expect(postEntry(n)).toBe(n);\n}\n",
        )
        .with(
            "tests/ledger.test.ts",
            "import { checkEntry } from './test_utils';\ntest('delegates to ts helper', () => {\n  checkEntry(10);\n});\n",
        );
    let project_files: Vec<String> = files.files.keys().cloned().collect();

    let mut rust_inv = make_invariant(REFUND_SPEC, "I1");
    rust_inv.places = vec![String::from("src/refund.rs#process_refund")];
    let rust_acc = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#delegates_to_common_module"],
        None,
    );

    let mut ts_inv = make_invariant(REFUND_SPEC, "I2");
    ts_inv.places = vec![String::from("src/ledger.ts#postEntry")];
    let ts_acc = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/ledger.test.ts#delegates to ts helper"],
        None,
    );

    let layer = make_layer(vec![rust_inv, rust_acc, ts_inv, ts_acc]);
    let findings = check_invariants_with_options(
        &layer,
        Some(&project_files),
        &reader,
        |p| files.read(p),
        None,
        COMMIT,
        None,
        &[],
    );
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );
    assert_eq!(
        findings[1].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );
}

#[test]
fn scoped_tier_one_rejects_unrelated_same_named_calls_and_unused_file_imports() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod refund;\npub mod decoy;\n")
        .with(
            "src/refund.rs",
            "pub struct RefundLimit { pub max: u64 }\npub fn check() -> bool { true }\n",
        )
        .with(
            "src/decoy.rs",
            "pub struct Decoy;\nimpl Decoy { pub fn check(&self) -> bool { true } }\n",
        )
        .with(
            "tests/refund.rs",
            "use shop::refund::RefundLimit;\nuse shop::decoy::Decoy;\n#[test]\nfn fake_with_unrelated_symbol() {\n    let _limit = RefundLimit { max: 100 };\n    assert!(Decoy.check());\n}\n#[test]\nfn unused_import_in_same_file() {\n    assert!(Decoy.check());\n}\n",
        );
    let project_files: Vec<String> = files.files.keys().cloned().collect();

    let mut symbol_inv = make_invariant(REFUND_SPEC, "I1");
    symbol_inv.places = vec![String::from("src/refund.rs#check")];
    let symbol_acc = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/refund.rs#fake_with_unrelated_symbol"],
        None,
    );

    let mut file_inv = make_invariant(REFUND_SPEC, "I2");
    file_inv.places = vec![String::from("src/refund.rs")];
    let file_acc = make_acceptance(
        REFUND_SPEC,
        "A2",
        &["I2"],
        &["tests/refund.rs#unused_import_in_same_file"],
        None,
    );

    let layer = make_layer(vec![symbol_inv, symbol_acc, file_inv, file_acc]);
    let findings = check_invariants_with_options(
        &layer,
        Some(&project_files),
        &reader,
        |p| files.read(p),
        None,
        COMMIT,
        None,
        &[],
    );
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Unchecked,
        "{findings:?}"
    );
    assert_eq!(
        findings[1].verdict,
        IntentVerdict::Unchecked,
        "{findings:?}"
    );
}

#[test]
fn transitive_forbid_link_catches_indirect_and_reexport_chains_and_ast_forbid_skips_test_modules() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
        )
        .with(
            "src/lib.rs",
            "pub mod verify;\npub mod middle;\npub mod bridge;\npub mod build;\npub mod cycle_a;\npub mod cycle_b;\n",
        )
        .with(
            "src/verify/gate.rs",
            "use crate::middle::forward;\npub fn check(x: Option<i32>) -> i32 {\n    forward();\n    x.unwrap_or(0)\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn allows_unwrap_in_unit_tests() {\n        let value = Some(1).unwrap();\n        assert_eq!(value, 1);\n    }\n}\n#[cfg(all(test, unix))]\nmod unix_tests {\n    #[test]\n    fn also_skipped() {\n        let _ = Some(2).unwrap();\n    }\n}\n",
        )
        .with("src/middle.rs", "pub use crate::bridge::touch;\npub fn forward() { touch(); }\n")
        .with("src/bridge.rs", "use crate::build::builder;\npub fn touch() { builder(); }\n")
        .with("src/build/mod.rs", "pub fn builder() {}\n")
        .with("src/cycle_a.rs", "use crate::cycle_b::ping;\npub fn start() { ping(); }\n")
        .with("src/cycle_b.rs", "use crate::cycle_a::start;\npub fn ping() {}\n");
    let project_files: Vec<String> = files.files.keys().cloned().collect();

    let mut forbid_chain = make_invariant(REFUND_SPEC, "I1");
    forbid_chain.verifies = vec![String::from("forbid_link: src/verify -> src/build")];

    let mut forbid_cycle = make_invariant(REFUND_SPEC, "I2");
    forbid_cycle.verifies = vec![String::from("forbid_link: src/cycle_a.rs -> src/build")];

    let mut ast_forbid_clean = make_invariant(REFUND_SPEC, "I3");
    ast_forbid_clean.places = vec![String::from("src/verify/")];
    ast_forbid_clean.verifies = vec![String::from("ast_forbid: $X.unwrap()")];

    let layer = make_layer(vec![forbid_chain, forbid_cycle, ast_forbid_clean]);
    let findings = check_structural_invariants(
        &layer,
        &ConceptMap::default(),
        Some(&project_files),
        &reader,
        &|p| files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(findings.len(), 3, "{findings:?}");
    let by_block = |block: &str| findings.iter().find(|f| f.block == block).unwrap();
    assert_eq!(by_block("I1").verdict, IntentVerdict::InvariantViolation);
    assert!(
        by_block("I1").evidence.contains("via "),
        "{:?}",
        by_block("I1")
    );
    assert_eq!(by_block("I2").verdict, IntentVerdict::Convergence);
    assert_eq!(by_block("I3").verdict, IntentVerdict::Convergence);

    let prod_files = HandFiles::default().with(
        "src/verify/gate.rs",
        "#[cfg(not(test))]\npub fn unsafe_prod(x: Option<i32>) -> i32 { x.unwrap() }\n",
    );
    let prod_list: Vec<String> = prod_files.files.keys().cloned().collect();
    let mut prod_rule = make_invariant(REFUND_SPEC, "I4");
    prod_rule.places = vec![String::from("src/verify/")];
    prod_rule.verifies = vec![String::from("ast_forbid: $X.unwrap()")];
    let prod_findings = check_structural_invariants(
        &make_layer(vec![prod_rule]),
        &ConceptMap::default(),
        Some(&prod_list),
        &reader,
        &|p| prod_files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(prod_findings[0].verdict, IntentVerdict::InvariantViolation);
}

#[test]
fn vg_verify_manifest_never_depends_on_build_or_reason() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("read vg-verify Cargo.toml");
    assert!(!manifest.contains("vg-build"), "{manifest}");
    assert!(!manifest.contains("vg-reason"), "{manifest}");
}

#[test]
fn ast_forbid_skips_file_level_test_configuration_and_checks_any_configuration() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "src/tests_only.rs",
            "#![cfg(test)]\npub fn allow_in_test_file() {\n    let _ = Some(1).unwrap();\n}\n",
        )
        .with(
            "src/bench_and_test.rs",
            "#[cfg(any(test, feature = \"bench\"))]\npub fn catch_in_bench() {\n    let _ = Some(2).unwrap();\n}\n",
        );
    let list_only = vec![String::from("src/tests_only.rs")];
    let mut skip_rule = make_invariant(REFUND_SPEC, "I1");
    skip_rule.places = vec![String::from("src/tests_only.rs")];
    skip_rule.verifies = vec![String::from("ast_forbid: $X.unwrap()")];
    let skip_findings = check_structural_invariants(
        &make_layer(vec![skip_rule]),
        &ConceptMap::default(),
        Some(&list_only),
        &reader,
        &|p| files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(
        skip_findings[0].verdict,
        IntentVerdict::Convergence,
        "{skip_findings:?}"
    );

    let list_bench = vec![String::from("src/bench_and_test.rs")];
    let mut bench_rule = make_invariant(REFUND_SPEC, "I2");
    bench_rule.places = vec![String::from("src/bench_and_test.rs")];
    bench_rule.verifies = vec![String::from("ast_forbid: $X.unwrap()")];
    let bench_findings = check_structural_invariants(
        &make_layer(vec![bench_rule]),
        &ConceptMap::default(),
        Some(&list_bench),
        &reader,
        &|p| files.read(p),
        None,
        COMMIT,
    );
    assert_eq!(
        bench_findings[0].verdict,
        IntentVerdict::InvariantViolation,
        "{bench_findings:?}"
    );
}

#[test]
fn rust_self_alias_and_commented_mod_resolve_cross_file_helpers() {
    let reader = AstGrepReader::load().expect("outline rules load");
    let files = HandFiles::default()
        .with(
            "Cargo.toml",
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n",
        )
        .with("src/lib.rs", "pub mod refund;\n")
        .with(
            "src/refund.rs",
            "pub fn process_refund(amount: u64) -> bool { amount <= 100 }\n",
        )
        .with(
            "tests/common/mod.rs",
            "use shop::refund::process_refund;\npub fn verify_refund_cap(limit: u64) {\n    assert!(process_refund(limit));\n}\n",
        )
        .with(
            "tests/mod_alias.rs",
            "mod common; // shared assertions\nuse self::common::{self as common_mod};\n#[test]\nfn calls_self_alias() {\n    common_mod::verify_refund_cap(50);\n}\n",
        );
    let project_files: Vec<String> = files.files.keys().cloned().collect();
    let mut inv = make_invariant(REFUND_SPEC, "I1");
    inv.places = vec![String::from("src/refund.rs#process_refund")];
    let acc = make_acceptance(
        REFUND_SPEC,
        "A1",
        &["I1"],
        &["tests/mod_alias.rs#calls_self_alias"],
        None,
    );
    let findings = check_invariants_with_options(
        &make_layer(vec![inv, acc]),
        Some(&project_files),
        &reader,
        |p| files.read(p),
        None,
        COMMIT,
        None,
        &[],
    );
    assert_eq!(
        findings[0].verdict,
        IntentVerdict::Convergence,
        "{findings:?}"
    );
}
