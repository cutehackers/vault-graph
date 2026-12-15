use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use vg_store::{IntentEntry, IntentLayer};
use vg_verify::{
    CodeReadError, CodeReader, FileFacts, IntentFinding, IntentVerdict, LanguageSupport, NameAt,
    check_invariants, read_junit_report,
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
            .map(|(line, name)| NameAt {
                line: *line,
                name: (*name).to_owned(),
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
        "fn keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
        "fn rounds_down() {} 외 1개 (이름만 확인; --test-report 없음)"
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
        "fn i3_refund_caps() {} (이름만 확인; --test-report 없음)"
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
        "fn i3_refund_caps() {} 외 1개 (이름만 확인; --test-report 없음)"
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
            "fn a4_keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
        "fn keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
        "fn keeps_the_order() {} 외 1개 (이름만 확인; --test-report 없음)"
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
        "fn refund_a4_keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
            "fn i3_keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
        "fn a4_keeps_the_order() {} (이름만 확인; --test-report 없음)"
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
        "no test in tests/refund.rs, tests/ledger.rs starts with I3, is named in the evidence of A4, A6, or starts with a4_, a6_"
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
