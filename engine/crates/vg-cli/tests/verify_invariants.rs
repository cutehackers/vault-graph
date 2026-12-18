#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-09-refund";

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

fn run_vg(project: &Path, args: &[&str]) -> Run {
    let output = Command::new(VG)
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_git(project: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(project)
        .args(["-c", "user.name=vg", "-c", "user.email=vg@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "commit"]);
}

fn make_project(check_path: &str, test_source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), check_path, test_source);
    let blocks = vec![
        make_block("I3", "Refund never exceeds payment", &[]),
        make_block(
            "A4",
            "Refund cap tests",
            &[("covers", "I3"), ("check", check_path)],
        ),
    ];
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": blocks,
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let run = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    commit_all(dir.path());
    dir
}

fn make_block(id: &str, title: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": title,
        "text": format!("body of {id}"),
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "line": 5,
        "hash": "0a1b2c3d",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn find_invariant_line(out: &str) -> String {
    out.lines()
        .find(|line| line.contains(&format!("{SPEC}:I3")))
        .unwrap_or_default()
        .to_owned()
}

fn verify_with_report(project: &Path, report_xml: &str) -> Run {
    let report = project.join("junit.xml");
    fs::write(&report, report_xml).unwrap();
    run_vg(
        project,
        &["verify", "--test-report", report.to_str().unwrap()],
    )
}

struct DialectCase {
    name: &'static str,
    check_path: &'static str,
    test_source: &'static str,
    pass_xml: &'static str,
    fail_xml: &'static str,
    skip_xml: &'static str,
    missing_xml: &'static str,
}

#[test]
fn verifies_five_junit_xml_dialects_and_flags_missing_test_report() {
    let dialects = [
        DialectCase {
            name: "rust_nextest",
            check_path: "tests/refund.rs",
            test_source: "#[test]\nfn i3_refund_caps() { assert!(refund_ok()); }\n",
            pass_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"nextest-run\">\n  <testsuite name=\"shop::tests\" tests=\"1\">\n    <testcase name=\"tests::i3_refund_caps\" classname=\"shop::tests\" time=\"0.002\"/>\n  </testsuite>\n</testsuites>\n",
            fail_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"nextest-run\">\n  <testsuite name=\"shop::tests\" tests=\"1\" failures=\"1\">\n    <testcase name=\"tests::i3_refund_caps\" classname=\"shop::tests\" time=\"0.002\"><failure message=\"assert_eq failed\">left != right</failure></testcase>\n  </testsuite>\n</testsuites>\n",
            skip_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"nextest-run\">\n  <testsuite name=\"shop::tests\" tests=\"1\" skipped=\"1\">\n    <testcase name=\"tests::i3_refund_caps\" classname=\"shop::tests\"><skipped message=\"ignored\"/></testcase>\n  </testsuite>\n</testsuites>\n",
            missing_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"nextest-run\">\n  <testsuite name=\"shop::tests\" tests=\"1\">\n    <testcase name=\"tests::other_test\" classname=\"shop::tests\"/>\n  </testsuite>\n</testsuites>\n",
        },
        DialectCase {
            name: "ts_vitest_jest",
            check_path: "tests/refund.test.ts",
            test_source: "test('I-3 refund never exceeds payment', () => {\n  expect(refundAmount()).toBeLessThanOrEqual(100);\n});\n",
            pass_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"vitest tests\" tests=\"1\">\n  <testsuite name=\"tests/refund.test.ts\" tests=\"1\">\n    <testcase classname=\"tests/refund.test.ts\" name=\"refund &gt; I-3 refund never exceeds payment\" time=\"0.01\"/>\n  </testsuite>\n</testsuites>\n",
            fail_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"vitest tests\" tests=\"1\">\n  <testsuite name=\"tests/refund.test.ts\" tests=\"1\" failures=\"1\">\n    <testcase classname=\"tests/refund.test.ts\" name=\"refund &gt; I-3 refund never exceeds payment\" time=\"0.01\"><failure message=\"expected 150 to be &lt;= 100\"/></testcase>\n  </testsuite>\n</testsuites>\n",
            skip_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"vitest tests\" tests=\"1\">\n  <testsuite name=\"tests/refund.test.ts\" tests=\"1\" skipped=\"1\">\n    <testcase classname=\"tests/refund.test.ts\" name=\"refund &gt; I-3 refund never exceeds payment\"><skipped/></testcase>\n  </testsuite>\n</testsuites>\n",
            missing_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"vitest tests\" tests=\"1\">\n  <testsuite name=\"tests/refund.test.ts\" tests=\"1\">\n    <testcase classname=\"tests/refund.test.ts\" name=\"refund &gt; unrelated\"/>\n  </testsuite>\n</testsuites>\n",
        },
        DialectCase {
            name: "python_pytest",
            check_path: "tests/test_refund.py",
            test_source: "def test_i3_refund_caps(limit):\n    assert limit >= 0\n",
            pass_xml: "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites><testsuite name=\"pytest\" tests=\"2\">\n  <testcase classname=\"tests.test_refund\" name=\"test_i3_refund_caps[100]\" time=\"0.001\"/>\n  <testcase classname=\"tests.test_refund\" name=\"test_i3_refund_caps[200]\" time=\"0.001\"/>\n</testsuite></testsuites>\n",
            fail_xml: "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites><testsuite name=\"pytest\" tests=\"2\" failures=\"1\">\n  <testcase classname=\"tests.test_refund\" name=\"test_i3_refund_caps[100]\" time=\"0.001\"/>\n  <testcase classname=\"tests.test_refund\" name=\"test_i3_refund_caps[200]\" time=\"0.001\"><failure message=\"AssertionError\">assert 200 &lt;= 100</failure></testcase>\n</testsuite></testsuites>\n",
            skip_xml: "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites><testsuite name=\"pytest\" tests=\"1\" skipped=\"1\">\n  <testcase classname=\"tests.test_refund\" name=\"test_i3_refund_caps[100]\"><skipped type=\"pytest.skip\"/></testcase>\n</testsuite></testsuites>\n",
            missing_xml: "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites><testsuite name=\"pytest\" tests=\"1\">\n  <testcase classname=\"tests.test_refund\" name=\"test_other\"/>\n</testsuite></testsuites>\n",
        },
        DialectCase {
            name: "go_gotestsum",
            check_path: "refund_test.go",
            test_source: "package refund\n\nimport \"testing\"\n\nfunc TestRefund(t *testing.T) {\n\tt.Run(\"I-3 refund caps\", func(t *testing.T) {\n\t\tif exceeds() { t.Fail() }\n\t})\n}\n",
            pass_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites tests=\"1\">\n  <testsuite name=\"shop/refund\" tests=\"1\">\n    <testcase classname=\"shop/refund\" name=\"TestRefund/I-3_refund_caps\" time=\"0.00\"/>\n  </testsuite>\n</testsuites>\n",
            fail_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites tests=\"1\" failures=\"1\">\n  <testsuite name=\"shop/refund\" tests=\"1\" failures=\"1\">\n    <testcase classname=\"shop/refund\" name=\"TestRefund/I-3_refund_caps\" time=\"0.00\"><failure message=\"Failed\">refund exceeded</failure></testcase>\n  </testsuite>\n</testsuites>\n",
            skip_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites tests=\"1\">\n  <testsuite name=\"shop/refund\" tests=\"1\" skipped=\"1\">\n    <testcase classname=\"shop/refund\" name=\"TestRefund/I-3_refund_caps\"><skipped/></testcase>\n  </testsuite>\n</testsuites>\n",
            missing_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites tests=\"1\">\n  <testsuite name=\"shop/refund\" tests=\"1\">\n    <testcase classname=\"shop/refund\" name=\"TestRefund/Other\"/>\n  </testsuite>\n</testsuites>\n",
        },
        DialectCase {
            name: "java_junit5_parameterized",
            check_path: "src/test/java/RefundTest.java",
            test_source: "import org.junit.jupiter.params.ParameterizedTest;\nclass RefundTest {\n    @ParameterizedTest\n    void i3_refund_caps(int amount) { assertTrue(amount <= 100); }\n}\n",
            pass_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"RefundTest\" tests=\"2\" failures=\"0\" errors=\"0\" skipped=\"0\">\n  <testcase name=\"i3_refund_caps(int)[1]\" classname=\"RefundTest\" time=\"0.004\"/>\n  <testcase name=\"i3_refund_caps(int)[2]\" classname=\"RefundTest\" time=\"0.003\"/>\n</testsuite>\n",
            fail_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"RefundTest\" tests=\"2\" failures=\"1\" errors=\"0\" skipped=\"0\">\n  <testcase name=\"i3_refund_caps(int)[1]\" classname=\"RefundTest\" time=\"0.004\"/>\n  <testcase name=\"i3_refund_caps(int)[2]\" classname=\"RefundTest\" time=\"0.003\"><failure message=\"expected: &lt;true&gt; but was: &lt;false&gt;\"/></testcase>\n</testsuite>\n",
            skip_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"RefundTest\" tests=\"1\" skipped=\"1\">\n  <testcase name=\"i3_refund_caps(int)[1]\" classname=\"RefundTest\"><skipped message=\"disabled\"/></testcase>\n</testsuite>\n",
            missing_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"RefundTest\" tests=\"1\">\n  <testcase name=\"unrelated()\" classname=\"RefundTest\"/>\n</testsuite>\n",
        },
    ];

    for dialect in dialects {
        let dir = make_project(dialect.check_path, dialect.test_source);

        let no_report = run_vg(dir.path(), &["verify"]);
        assert_eq!(
            no_report.code,
            Some(0),
            "{}: {}{}",
            dialect.name,
            no_report.out,
            no_report.err
        );
        let no_report_line = find_invariant_line(&no_report.out);
        assert!(
            no_report_line.starts_with(&format!("Convergence\t{SPEC}:I3\t")),
            "{}: {no_report_line}",
            dialect.name
        );
        assert!(
            no_report_line.contains("(정적 검증: 단언문·대상도달 확인; --test-report 없음)"),
            "{}: {no_report_line}",
            dialect.name
        );

        let passed = verify_with_report(dir.path(), dialect.pass_xml);
        assert_eq!(
            passed.code,
            Some(0),
            "{}: {}{}",
            dialect.name,
            passed.out,
            passed.err
        );
        let pass_line = find_invariant_line(&passed.out);
        assert!(
            pass_line.starts_with(&format!("Convergence\t{SPEC}:I3\t"))
                && pass_line.contains("(보고서 통과)"),
            "{}: {pass_line}",
            dialect.name
        );

        let failed = verify_with_report(dir.path(), dialect.fail_xml);
        assert_eq!(
            failed.code,
            Some(1),
            "{}: {}{}",
            dialect.name,
            failed.out,
            failed.err
        );
        let fail_line = find_invariant_line(&failed.out);
        assert!(
            fail_line.starts_with(&format!("Invariant violation\t{SPEC}:I3\t")),
            "{}: {fail_line}",
            dialect.name
        );

        let skipped = verify_with_report(dir.path(), dialect.skip_xml);
        assert_eq!(
            skipped.code,
            Some(1),
            "{}: {}{}",
            dialect.name,
            skipped.out,
            skipped.err
        );
        let skip_line = find_invariant_line(&skipped.out);
        assert!(
            skip_line.starts_with(&format!("Absence\t{SPEC}:I3\t")) && skip_line.contains("건너뜀"),
            "{}: {skip_line}",
            dialect.name
        );

        let missing = verify_with_report(dir.path(), dialect.missing_xml);
        assert_eq!(
            missing.code,
            Some(1),
            "{}: {}{}",
            dialect.name,
            missing.out,
            missing.err
        );
        let missing_line = find_invariant_line(&missing.out);
        assert!(
            missing_line.starts_with(&format!("Absence\t{SPEC}:I3\t"))
                && missing_line.contains("보고서에 없음"),
            "{}: {missing_line}",
            dialect.name
        );
    }
}

#[test]
fn fails_before_checks_when_test_report_is_missing_or_invalid() {
    let dir = make_project("tests/refund.rs", "#[test]\nfn i3_refund_caps() {}\n");

    let missing = run_vg(
        dir.path(),
        &["verify", "--test-report", "does-not-exist.xml"],
    );
    assert_eq!(missing.code, Some(1), "{}{}", missing.out, missing.err);
    assert!(!missing.out.contains("## Intent layer"), "{}", missing.out);

    let invalid = dir.path().join("invalid.xml");
    fs::write(&invalid, "<html>not junit</html>").unwrap();
    let bad = run_vg(
        dir.path(),
        &["verify", "--test-report", invalid.to_str().unwrap()],
    );
    assert_eq!(bad.code, Some(1), "{}{}", bad.out, bad.err);
    assert!(!bad.out.contains("## Intent layer"), "{}", bad.out);
}

#[test]
fn intent_put_verify_checks_structural_invariants_without_tests() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod verify;\npub mod build;\n",
    );
    write_file(
        dir.path(),
        "src/verify/mod.rs",
        "pub fn run() -> bool { true }\n",
    );
    write_file(dir.path(), "src/build/mod.rs", "pub fn build() {}\n");

    let put = run_vg(
        dir.path(),
        &[
            "intent",
            "put",
            "--spec",
            SPEC,
            "--kind",
            "I",
            "--id",
            "I1",
            "--title",
            "verify forbids unsafe and build dependency",
            "--at",
            "src/verify/",
            "--verify",
            "ast_forbid: unsafe { $$$ }",
            "--verify",
            "forbid_link: src/verify -> src/build",
        ],
    );
    assert_eq!(put.code, Some(0), "{}{}", put.out, put.err);
    commit_all(dir.path());

    let clean = run_vg(dir.path(), &["verify"]);
    assert_eq!(clean.code, Some(0), "{}{}", clean.out, clean.err);
    assert!(clean.out.contains("Convergence\t"), "{}", clean.out);

    write_file(
        dir.path(),
        "src/verify/mod.rs",
        "use crate::build::build;\npub fn run() { unsafe { build(); } }\n",
    );
    let broken = run_vg(dir.path(), &["verify"]);
    assert_eq!(broken.code, Some(1), "{}{}", broken.out, broken.err);
    assert!(
        broken.out.contains("Invariant violation\t"),
        "{}",
        broken.out
    );
}

#[test]
fn verify_plan_outputs_only_tests_for_changed_invariant_targets() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod refund;\npub mod ledger;\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "src/ledger.rs",
        "pub fn post(amount: u64) -> u64 { amount }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use crate::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(150), 100); }\n",
    );
    write_file(
        dir.path(),
        "tests/ledger.rs",
        "use crate::ledger::post;\n#[test]\nfn keeps_amount() { assert_eq!(post(10), 10); }\n",
    );

    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Refund caps", &[("at", "src/refund.rs#refund")]),
            make_block("I2", "Ledger keeps amount", &[("at", "src/ledger.rs#post")]),
            make_block("A1", "Refund cap test", &[("covers", "I1"), ("check", "tests/refund.rs#caps_refund")]),
            make_block("A2", "Ledger test", &[("covers", "I2"), ("check", "tests/ledger.rs#keeps_amount")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(50) }\n",
    );
    let plan = run_vg(dir.path(), &["verify", "--plan", "--base", "HEAD"]);
    assert_eq!(plan.code, Some(0), "{}{}", plan.out, plan.err);
    let lines: Vec<&str> = plan.out.lines().collect();
    assert_eq!(lines, vec!["tests/refund.rs#caps_refund"]);
}

#[test]
fn trace_record_and_verify_detect_implementation_body_drift() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(dir.path(), "src/lib.rs", "pub mod refund;\n");
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
    );

    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Refund caps", &[("at", "src/refund.rs#refund")]),
            make_block("A1", "Refund cap test", &[("covers", "I1"), ("check", "tests/refund.rs#caps_refund")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    let recorded = run_vg(dir.path(), &["trace", "record"]);
    assert_eq!(recorded.code, Some(0), "{}{}", recorded.out, recorded.err);

    let clean = run_vg(dir.path(), &["verify"]);
    assert_eq!(clean.code, Some(0), "{}{}", clean.out, clean.err);
    assert!(
        clean
            .out
            .contains("Trace layer: 2 links, 0 drift, 0 past, 0 unchecked"),
        "{}",
        clean.out
    );

    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(500) }\n",
    );
    let drifted = run_vg(dir.path(), &["verify"]);
    assert_eq!(drifted.code, Some(0), "{}{}", drifted.out, drifted.err);
    assert!(
        drifted
            .out
            .contains("Trace layer: 2 links, 2 drift, 0 past, 0 unchecked"),
        "{}",
        drifted.out
    );
}

#[test]
fn verify_plan_includes_tests_when_callee_import_or_split_impl_changes() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\npub mod ledger;\n",
    );
    write_file(
        dir.path(),
        "src/cap.rs",
        "pub fn imported_cap(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::cap::imported_cap;\nfn local_floor(amount: u64) -> u64 { amount }\npub fn refund(amount: u64) -> u64 { local_floor(imported_cap(amount)) }\n",
    );
    write_file(dir.path(), "src/gate.rs", "pub struct Gate;\n");
    write_file(
        dir.path(),
        "src/gate_impl.rs",
        "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 10 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
    );
    write_file(
        dir.path(),
        "src/ledger.rs",
        "pub fn post(amount: u64) -> u64 { amount }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use app::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(150), 100); }\n",
    );
    write_file(
        dir.path(),
        "tests/gate.rs",
        "use app::gate::Gate;\n#[test]\nfn checks_gate() { assert!(Gate.allow(5)); }\n",
    );
    write_file(
        dir.path(),
        "tests/ledger.rs",
        "use app::ledger::post;\n#[test]\nfn keeps_amount() { assert_eq!(post(10), 10); }\n",
    );

    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Refund caps", &[("at", "src/refund.rs#refund")]),
            make_block("I2", "Gate checks", &[("at", "src/gate.rs#Gate")]),
            make_block("I3", "Ledger keeps amount", &[("at", "src/ledger.rs#post")]),
            make_block("A1", "Refund test", &[("covers", "I1"), ("check", "tests/refund.rs#caps_refund")]),
            make_block("A2", "Gate test", &[("covers", "I2"), ("check", "tests/gate.rs#checks_gate")]),
            make_block("A3", "Ledger test", &[("covers", "I3"), ("check", "tests/ledger.rs#keeps_amount")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::cap::imported_cap;\nfn local_floor(amount: u64) -> u64 { amount.max(1) }\npub fn refund(amount: u64) -> u64 { local_floor(imported_cap(amount)) }\n",
    );
    let local_plan = run_vg(dir.path(), &["verify", "--plan", "--base", "HEAD"]);
    assert_eq!(
        local_plan.code,
        Some(0),
        "{}{}",
        local_plan.out,
        local_plan.err
    );
    assert_eq!(
        local_plan.out.lines().collect::<Vec<_>>(),
        vec!["tests/refund.rs#caps_refund"]
    );

    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::cap::imported_cap;\nfn local_floor(amount: u64) -> u64 { amount }\npub fn refund(amount: u64) -> u64 { local_floor(imported_cap(amount)) }\n",
    );
    write_file(
        dir.path(),
        "src/cap.rs",
        "pub fn imported_cap(amount: u64) -> u64 { amount.min(50) }\n",
    );
    write_file(
        dir.path(),
        "src/gate_impl.rs",
        "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 99 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
    );
    let cross_plan = run_vg(dir.path(), &["verify", "--plan", "--base", "HEAD"]);
    assert_eq!(
        cross_plan.code,
        Some(0),
        "{}{}",
        cross_plan.out,
        cross_plan.err
    );
    assert_eq!(
        cross_plan.out.lines().collect::<Vec<_>>(),
        vec!["tests/gate.rs#checks_gate", "tests/refund.rs#caps_refund",]
    );
}

#[test]
fn trace_record_and_verify_detect_callee_and_split_impl_drift() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\n",
    );
    write_file(
        dir.path(),
        "src/cap.rs",
        "pub fn imported_cap(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "use crate::cap::imported_cap;\nfn local_floor(amount: u64) -> u64 { amount }\npub fn refund(amount: u64) -> u64 { local_floor(imported_cap(amount)) }\n",
    );
    write_file(dir.path(), "src/gate.rs", "pub struct Gate;\n");
    write_file(
        dir.path(),
        "src/gate_impl.rs",
        "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 10 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
    );
    write_file(
        dir.path(),
        "tests/gate.rs",
        "use app::gate::Gate;\n#[test]\nfn checks_gate() {\n    assert!(Gate.allow(5));\n}\n",
    );

    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Refund caps", &[("at", "src/refund.rs#refund")]),
            make_block("I2", "Gate checks", &[("at", "src/gate.rs#Gate")]),
            make_block("A1", "Refund test", &[("covers", "I1"), ("check", "tests/refund.rs#caps_refund")]),
            make_block("A2", "Gate test", &[("covers", "I2"), ("check", "tests/gate.rs#checks_gate")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    let recorded = run_vg(dir.path(), &["trace", "record"]);
    assert_eq!(recorded.code, Some(0), "{}{}", recorded.out, recorded.err);

    let clean = run_vg(dir.path(), &["verify"]);
    assert_eq!(clean.code, Some(0), "{}{}", clean.out, clean.err);
    assert!(
        clean
            .out
            .contains("Trace layer: 4 links, 0 drift, 0 past, 0 unchecked"),
        "{}",
        clean.out
    );

    write_file(
        dir.path(),
        "src/cap.rs",
        "pub fn imported_cap(amount: u64) -> u64 { amount.min(999) }\n",
    );
    write_file(
        dir.path(),
        "src/gate_impl.rs",
        "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 99 }\nimpl Gate { pub fn allow(&self, n: u64) -> bool { check_inner(n) } }\n",
    );
    let drifted = run_vg(dir.path(), &["verify"]);
    assert_eq!(drifted.code, Some(0), "{}{}", drifted.out, drifted.err);
    assert!(
        drifted
            .out
            .contains("Trace layer: 4 links, 4 drift, 0 past, 0 unchecked"),
        "{}",
        drifted.out
    );
}

#[test]
fn verify_checks_junit_report_freshness_with_warning_or_configured_failure() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(dir.path(), "src/lib.rs", "pub mod refund;\n");
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use app::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(150), 100); }\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I3", "Refund caps", &[("at", "src/refund.rs#refund")]),
            make_block("A4", "Refund cap test", &[("covers", "I3"), ("check", "tests/refund.rs#caps_refund")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    let report_path = dir.path().join("junit.xml");
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites><testsuite name=\"refund\" tests=\"1\">\n  <testcase name=\"caps_refund\" classname=\"refund\" time=\"0.001\"/>\n</testsuite></testsuites>\n";
    fs::write(&report_path, xml).unwrap();

    let old_time = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&report_path)
        .unwrap();
    file.set_modified(old_time).unwrap();
    drop(file);

    let warned = run_vg(
        dir.path(),
        &["verify", "--test-report", report_path.to_str().unwrap()],
    );
    assert_eq!(warned.code, Some(0), "{}{}", warned.out, warned.err);
    assert!(
        warned.out.contains("Warning: test report") && warned.out.contains("is older than"),
        "{}",
        warned.out
    );

    write_file(
        dir.path(),
        ".vg/config.toml",
        "[verify]\nfail_on_stale_report = true\n",
    );
    let failed = run_vg(
        dir.path(),
        &["verify", "--test-report", report_path.to_str().unwrap()],
    );
    assert_eq!(failed.code, Some(1), "{}{}", failed.out, failed.err);
    assert!(failed.out.contains("Stale report\t"), "{}", failed.out);
    assert!(
        !dir.path().join(".vg/cache/verified-commit").exists(),
        "stale report failure must not record verified commit"
    );

    let fresh_time = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    let fresh_file = fs::OpenOptions::new()
        .write(true)
        .open(&report_path)
        .unwrap();
    fresh_file.set_modified(fresh_time).unwrap();
    drop(fresh_file);

    commit_all(dir.path());
    let passed = run_vg(
        dir.path(),
        &["verify", "--test-report", report_path.to_str().unwrap()],
    );
    assert_eq!(passed.code, Some(0), "{}{}", passed.out, passed.err);
    assert!(
        !passed.out.contains("Warning: test report"),
        "{}",
        passed.out
    );
    assert!(!passed.out.contains("Stale report"), "{}", passed.out);
}

#[test]
fn verify_checks_junit_report_freshness_for_directory_targets() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(dir.path(), "src/lib.rs", "pub mod refund;\n");
    write_file(
        dir.path(),
        "src/refund/mod.rs",
        "pub fn refund(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "use app::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(150), 100); }\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I4", "Refund folder caps", &[("at", "src/refund/")]),
            make_block("A5", "Refund cap test", &[("covers", "I4"), ("check", "tests/refund.rs#caps_refund")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);

    write_file(
        dir.path(),
        ".vg/config.toml",
        "[verify]\nfail_on_stale_report = true\n",
    );
    commit_all(dir.path());

    let report_path = dir.path().join("junit.xml");
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites><testsuite name=\"refund\" tests=\"1\">\n  <testcase name=\"caps_refund\" classname=\"refund\" time=\"0.001\"/>\n</testsuite></testsuites>\n";
    fs::write(&report_path, xml).unwrap();
    let old_time = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&report_path)
        .unwrap();
    file.set_modified(old_time).unwrap();
    drop(file);

    let failed = run_vg(
        dir.path(),
        &["verify", "--test-report", report_path.to_str().unwrap()],
    );
    assert_eq!(failed.code, Some(1), "{}{}", failed.out, failed.err);
    assert!(failed.out.contains("Stale report\t"), "{}", failed.out);
    assert!(failed.out.contains("src/refund/mod.rs"), "{}", failed.out);
}

#[test]
fn verify_cli_supports_min_proof_topology_and_persistent_code_cache() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod alpha;\npub mod beta;\npub mod gamma;\npub mod bridge;\npub mod error;\n",
    );
    write_file(dir.path(), "src/error.rs", "pub struct AppError;\n");
    write_file(
        dir.path(),
        "src/bridge.rs",
        "use crate::gamma::Gamma;\npub fn relay() -> Gamma { Gamma }\n",
    );
    write_file(
        dir.path(),
        "src/alpha.rs",
        "use crate::bridge::relay;\nuse crate::error::AppError;\npub struct Beta;\npub fn run_alpha(_b: Beta) -> AppError { let _ = relay(); AppError }\n",
    );
    write_file(
        dir.path(),
        "src/beta.rs",
        "use crate::bridge::relay;\nuse crate::error::AppError;\npub struct Beta;\npub fn run_beta() -> AppError { let _ = relay(); AppError }\n",
    );
    write_file(
        dir.path(),
        "src/gamma.rs",
        "use crate::error::AppError;\npub struct Gamma;\npub fn run_gamma() -> AppError { AppError }\n",
    );
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "alpha: src/alpha.rs\nbeta: src/beta.rs\ngamma: src/gamma.rs\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("M1", "alpha uses beta", &[("from", "alpha"), ("rel", "uses"), ("to", "beta"), ("at", "src/alpha.rs")]),
            make_block("M2", "beta owns Beta", &[("from", "beta"), ("rel", "owns"), ("to", "beta"), ("at", "src/beta.rs#Beta")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    let no_cache = run_vg(dir.path(), &["verify", "--no-code-cache"]);
    assert_eq!(no_cache.code, Some(0), "{}{}", no_cache.out, no_cache.err);
    let cache_path = dir.path().join(".vg/cache/code-facts.idx");
    assert!(!cache_path.exists());
    assert!(!no_cache.out.contains("## Topology audit"));

    let first_topo = run_vg(dir.path(), &["verify", "--topology"]);
    assert_eq!(
        first_topo.code,
        Some(0),
        "{}{}",
        first_topo.out,
        first_topo.err
    );
    assert!(
        first_topo.out.contains("## Topology audit"),
        "{}",
        first_topo.out
    );
    assert!(
        first_topo.out.contains("Untracked hub\tsrc/bridge.rs\t"),
        "{}",
        first_topo.out
    );
    assert!(
        !first_topo.out.contains("Untracked hub\tsrc/error.rs\t"),
        "{}",
        first_topo.out
    );
    assert!(cache_path.is_file());
    let first_mtime = fs::metadata(&cache_path).unwrap().modified().unwrap();

    let second_topo = run_vg(dir.path(), &["verify", "--topology"]);
    assert_eq!(
        second_topo.code,
        Some(0),
        "{}{}",
        second_topo.out,
        second_topo.err
    );
    let second_mtime = fs::metadata(&cache_path).unwrap().modified().unwrap();
    assert_eq!(first_mtime, second_mtime);

    let strict = run_vg(dir.path(), &["verify", "--min-proof", "structural"]);
    assert_eq!(strict.code, Some(0), "{}{}", strict.out, strict.err);
    assert!(
        strict
            .out
            .contains("proof heuristic below min-proof structural"),
        "{}",
        strict.out
    );
    assert!(
        strict.out.contains("Intent layer: 0 failed, 1 unchecked"),
        "{}",
        strict.out
    );

    let invalid = run_vg(dir.path(), &["verify", "--min-proof", "bogus"]);
    assert_eq!(invalid.code, Some(1), "{}{}", invalid.out, invalid.err);
    assert!(
        invalid.err.contains("unknown --min-proof level"),
        "{}",
        invalid.err
    );
}

#[test]
fn verify_plan_catches_two_hop_imported_callee_and_ignores_unrelated_homonym() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod order;\npub mod mid;\npub mod leaf;\npub mod unrelated;\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::mid::step1;\npub fn process(raw: &str) -> u64 { step1(raw) }\n",
    );
    write_file(
        dir.path(),
        "src/mid.rs",
        "use crate::leaf::step2;\npub fn step1(raw: &str) -> u64 {\n    let parsed = raw.parse::<u64>().unwrap_or(0);\n    step2(parsed)\n}\n",
    );
    write_file(
        dir.path(),
        "src/leaf.rs",
        "pub fn step2(amount: u64) -> u64 { amount.min(100) }\n",
    );
    write_file(
        dir.path(),
        "src/unrelated.rs",
        "pub fn parse() -> u64 { 1 }\n",
    );
    write_file(
        dir.path(),
        "tests/order.rs",
        "use app::order::process;\n#[test]\nfn checks_order() { assert_eq!(process(\"150\"), 100); }\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Order caps parsed value", &[("at", "src/order.rs#process")]),
            make_block("A1", "Order cap test", &[("covers", "I1"), ("check", "tests/order.rs#checks_order")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    write_file(
        dir.path(),
        "src/unrelated.rs",
        "pub fn parse() -> u64 { 999 }\n",
    );
    let homonym_plan = run_vg(dir.path(), &["verify", "--plan"]);
    assert_eq!(
        homonym_plan.code,
        Some(0),
        "{}{}",
        homonym_plan.out,
        homonym_plan.err
    );
    assert!(homonym_plan.out.trim().is_empty(), "{}", homonym_plan.out);

    write_file(
        dir.path(),
        "src/leaf.rs",
        "pub fn step2(amount: u64) -> u64 { amount.min(999) }\n",
    );
    let two_hop_plan = run_vg(dir.path(), &["verify", "--plan"]);
    assert_eq!(
        two_hop_plan.code,
        Some(0),
        "{}{}",
        two_hop_plan.out,
        two_hop_plan.err
    );
    assert_eq!(
        two_hop_plan.out.trim(),
        "tests/order.rs#checks_order",
        "{}",
        two_hop_plan.out
    );
}

#[test]
fn verify_config_topology_and_custom_hop_trace_record_stay_consistent() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod order;\npub mod mid;\npub mod leaf;\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::mid::step1;\npub fn process(x: u64) -> u64 { step1(x) }\n",
    );
    write_file(
        dir.path(),
        "src/mid.rs",
        "use crate::leaf::step2;\npub fn step1(x: u64) -> u64 { step2(x) }\n",
    );
    write_file(
        dir.path(),
        "src/leaf.rs",
        "pub fn step2(x: u64) -> u64 { x.min(100) }\n",
    );
    write_file(
        dir.path(),
        "tests/order.rs",
        "use app::order::process;\n#[test]\nfn checks_order() { assert_eq!(process(150), 100); }\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I1", "Order caps value", &[("at", "src/order.rs#process")]),
            make_block("A1", "Order cap test", &[("covers", "I1"), ("check", "tests/order.rs#checks_order")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    write_file(
        dir.path(),
        ".vg/config.toml",
        "[verify]\ntier1_max_hops = 1\ntopology = true\n",
    );
    commit_all(dir.path());

    let recorded = run_vg(dir.path(), &["trace", "record"]);
    assert_eq!(recorded.code, Some(0), "{}{}", recorded.out, recorded.err);

    let verified = run_vg(dir.path(), &["verify"]);
    assert_eq!(verified.code, Some(0), "{}{}", verified.out, verified.err);
    assert!(
        verified.out.contains("## Topology audit"),
        "{}",
        verified.out
    );
    assert!(verified.out.contains("0 drift,"), "{}", verified.out);

    write_file(
        dir.path(),
        "src/leaf.rs",
        "pub fn step2(x: u64) -> u64 { x.min(999) }\n",
    );
    let still_alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        still_alive.code,
        Some(0),
        "{}{}",
        still_alive.out,
        still_alive.err
    );
    assert!(still_alive.out.contains("0 drift,"), "{}", still_alive.out);
}

#[test]
fn verify_topology_excludes_reversed_direction_detail_settlement_in_judgments() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    );
    write_file(dir.path(), "src/lib.rs", "pub mod zebra;\npub mod alpha;\n");
    write_file(dir.path(), "src/zebra.rs", "pub fn z1() {}\n");
    write_file(dir.path(), "src/alpha.rs", "pub fn a_fn() {}\n");
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "zebra: src/zebra*.rs\nalpha: src/alpha.rs\n",
    );
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("D1", "Alpha runs", &[("at", "src/alpha.rs#a_fn")]),
        ],
    });
    let input = dir.path().join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let imported = run_vg(
        dir.path(),
        &["intent", "import", &input.display().to_string()],
    );
    fs::remove_file(&input).unwrap();
    assert_eq!(imported.code, Some(0), "{}{}", imported.out, imported.err);
    commit_all(dir.path());

    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod zebra;\npub mod zebra_two;\npub mod zebra_three;\npub mod alpha;\n",
    );
    write_file(
        dir.path(),
        "src/zebra.rs",
        "use crate::alpha::a_fn;\npub fn z1() { a_fn(); }\n",
    );
    write_file(
        dir.path(),
        "src/zebra_two.rs",
        "use crate::alpha::a_fn;\npub fn z4() { a_fn(); }\n",
    );
    write_file(
        dir.path(),
        "src/zebra_three.rs",
        "use crate::alpha::a_fn;\npub fn z5() { a_fn(); }\n",
    );
    let listed = run_vg(dir.path(), &["new-links"]);
    assert_eq!(listed.code, Some(0), "{}{}", listed.out, listed.err);
    assert!(listed.out.contains("zebra -> alpha"), "{}", listed.out);
    let settled = run_vg(dir.path(), &["new-links", "settle", "--detail", "1"]);
    assert_eq!(settled.code, Some(0), "{}{}", settled.out, settled.err);
    commit_all(dir.path());

    let verified = run_vg(dir.path(), &["verify", "--topology"]);
    assert_eq!(verified.code, Some(0), "{}{}", verified.out, verified.err);
    assert!(
        verified.out.contains("## Topology audit"),
        "{}",
        verified.out
    );
    assert!(
        !verified.out.contains("Undeclared coupling"),
        "{}",
        verified.out
    );
}
