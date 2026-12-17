#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use vg_model::trace::write_trace_lines;
use vg_model::{IntentId, TraceLink};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-09-refund";

struct Run {
    out: String,
    err: String,
    code: Option<i32>,
}

fn run_vg_with_path(project: &Path, args: &[&str], path: Option<&Path>) -> Run {
    let mut command = Command::new(VG);
    command
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1");
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let output = command.output().unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_vg(project: &Path, args: &[&str]) -> Run {
    run_vg_with_path(project, args, None)
}

fn run_git(project: &Path, args: &[&str]) -> String {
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
    String::from_utf8(output.stdout).unwrap()
}

fn commit_all(project: &Path) {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "change"]);
}

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    commit_all(dir.path());
    dir
}

fn write_file(project: &Path, path: &str, text: &str) {
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn make_block(id: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": format!("title of {id}"),
        "text": format!("body of {id}"),
        "file": "docs/specs/spec.html",
        "line": 5,
        "hash": "0a1b2c3d",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn import(project: &Path, blocks: Vec<Value>) {
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": blocks,
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let run = run_vg(project, &["intent", "import", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
}

fn import_place(project: &Path, place: &str) {
    import(project, vec![make_block("M1", &[("at", place)])]);
}

fn read_section(out: &str) -> Vec<&str> {
    out.split("## Intent layer")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains('\t'))
        .collect()
}

fn find_last_line(out: &str) -> &str {
    out.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
}

#[test]
fn a1_defined_function_converges_and_a_renamed_one_is_absence_with_exit_one() {
    let dir = make_project();
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate() -> bool {\n    true\n}\n",
    );
    import_place(dir.path(), "src/refund.rs#validate");
    commit_all(dir.path());
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        read_section(&run.out),
        vec![format!(
            "Convergence\t{SPEC}:M1\tsrc/refund.rs\tpub fn validate() -> bool {{"
        )]
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn check() -> bool {\n    true\n}\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(
        read_section(&run.out),
        vec![format!(
            "Absence\t{SPEC}:M1\tsrc/refund.rs\tsrc/refund.rs defines no validate"
        )]
    );
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
}

#[test]
fn a1_impl_line_alone_converges_for_the_type() {
    let dir = make_project();
    write_file(
        dir.path(),
        "src/store.rs",
        "impl Store {\n    fn open() {}\n}\n",
    );
    import_place(dir.path(), "src/store.rs#Store");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        read_section(&run.out),
        vec![format!(
            "Convergence\t{SPEC}:M1\tsrc/store.rs\timpl Store {{"
        )]
    );
}

#[test]
fn a2_missing_file_is_absence_and_a_place_outside_is_unchecked_and_counted() {
    let dir = make_project();
    import_place(dir.path(), "src/refund.rs#validate");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(
        read_section(&run.out),
        vec![format!(
            "Absence\t{SPEC}:M1\tsrc/refund.rs\tsrc/refund.rs does not exist"
        )]
    );
    import_place(dir.path(), "../other/x.rs");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let section = read_section(&run.out);
    assert_eq!(section.len(), 1, "{}", run.out);
    assert!(
        section[0].starts_with(&format!("Unchecked\t{SPEC}:M1\t")),
        "{}",
        run.out
    );
    assert!(section[0].contains("outside the project"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 0 failed, 1 unchecked"
    );
}

#[test]
fn a7_without_intent_the_output_has_no_intent_section() {
    let dir = make_project();
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Intent layer"), "{}", run.out);
    fs::create_dir_all(dir.path().join(".vg/ontology/intent")).unwrap();
    let empty = run_vg(dir.path(), &["verify"]);
    assert_eq!(empty.code, Some(0), "{}{}", empty.out, empty.err);
    assert_eq!(empty.out, run.out);
}

#[test]
fn a7_broken_intent_file_is_a_failure_naming_it_and_others_are_still_checked() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    import_place(dir.path(), "src/refund.rs#validate");
    write_file(
        dir.path(),
        ".vg/ontology/intent/2026-12-01-bad.json",
        "{ not json\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let section = read_section(&run.out);
    assert_eq!(section.len(), 2, "{}", run.out);
    assert!(!section[0].contains("line 1"), "{}", section[0]);
    assert!(!section[0].contains("column"), "{}", section[0]);
    assert!(
        section[0].starts_with(
            "Broken intent\t2026-12-01-bad:\t.vg/ontology/intent/2026-12-01-bad.json\t"
        ),
        "{}",
        run.out
    );
    assert_eq!(
        section[1],
        format!("Convergence\t{SPEC}:M1\tsrc/refund.rs\tpub fn validate() {{}}")
    );
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
}

#[test]
fn a7_superseded_block_gives_no_finding() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/gone.rs#vanished")]),
            make_block(
                "M2",
                &[("at", "src/refund.rs#validate"), ("replaces", "M1")],
            ),
        ],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        read_section(&run.out),
        vec![format!(
            "Convergence\t{SPEC}:M2\tsrc/refund.rs\tpub fn validate() {{}}"
        )]
    );
}

fn has_line_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes
        .windows(2)
        .any(|pair| pair[0] == b':' && pair[1].is_ascii_digit())
}

#[test]
fn a8_lines_have_four_tab_fields_no_line_numbers_same_bytes_and_write_nothing() {
    let dir = make_project();
    write_file(
        dir.path(),
        "src/refund.rs",
        "\n\n    pub fn validate() {}  \n",
    );
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/refund.rs#validate")]),
            make_block("M2", &[("at", "src/refund.rs#missing, src/refund.rs:3-4")]),
            make_block("M10", &[("at", "../other/x.rs")]),
        ],
    );
    commit_all(dir.path());
    let first = run_vg(dir.path(), &["verify"]);
    let second = run_vg(dir.path(), &["verify"]);
    assert_eq!(first.code, Some(1), "{}{}", first.out, first.err);
    assert_eq!(first.out, second.out);
    assert_eq!(run_git(dir.path(), &["status", "--short"]), "");
    let section = read_section(&first.out);
    assert_eq!(
        section,
        vec![
            format!("Absence\t{SPEC}:M2\tsrc/refund.rs\tsrc/refund.rs defines no missing"),
            format!("Convergence\t{SPEC}:M1\tsrc/refund.rs\tpub fn validate() {{}}"),
            format!("Convergence\t{SPEC}:M2\tsrc/refund.rs\tsrc/refund.rs"),
            format!("Unchecked\t{SPEC}:M10\t../other/x.rs\t../other/x.rs is outside the project"),
        ]
    );
    for line in &section {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 4, "{line}");
        assert!(!has_line_number(fields[2]), "{line}");
        assert!(!has_line_number(fields[3]), "{line}");
    }
    let intent_part = first.out.split("## Intent layer").nth(1).unwrap();
    assert!(!has_line_number(intent_part), "{intent_part}");
}

fn find_git() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .map(|dir| dir.join("git"))
        .find(|candidate| candidate.is_file())
        .unwrap()
}

#[test]
fn a10_only_git_on_path_and_untracked_files_are_evidence() {
    let dir = make_project();
    let bin = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(find_git(), bin.path().join("git")).unwrap();
    import(
        dir.path(),
        vec![make_block(
            "M1",
            &[
                ("from", "주문"),
                ("rel", "has"),
                ("to", "환불 요청"),
                ("at", "src/refund.rs#validate"),
            ],
        )],
    );
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "주문: src/order.rs\n환불 요청: src/refund.rs\n",
    );
    commit_all(dir.path());
    write_file(dir.path(), "src/order.rs", "use crate::refund::validate;\n");
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let run = run_vg_with_path(dir.path(), &["verify"], Some(bin.path()));
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let section = read_section(&run.out);
    assert!(
        section.contains(
            &format!("Convergence\t{SPEC}:M1\tsrc/refund.rs\tpub fn validate() {{}}").as_str()
        ),
        "{}",
        run.out
    );
    assert!(
        section
            .iter()
            .any(|line| line.starts_with(&format!("Convergence\t{SPEC}:M1\tsrc/order.rs\t"))),
        "{}",
        run.out
    );
    assert!(
        section.iter().all(|line| line.starts_with("Convergence\t")),
        "{}",
        run.out
    );
}

#[test]
fn a3_map_line_without_files_is_printed_with_the_concept_name() {
    let dir = make_project();
    import_place(dir.path(), "src/refund.rs");
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir.path(), ".vg/ontology/concepts", "결제: src/pay/\n");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(
        read_section(&run.out)
            .contains(&"Absence\tconcepts:결제\t.vg/ontology/concepts\t결제: src/pay/"),
        "{}",
        run.out
    );
}

#[test]
fn d19_bad_map_line_is_printed_and_counted_as_a_failure() {
    let dir = make_project();
    import_place(dir.path(), "src/refund.rs");
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "주문: src/[o]rder.rs\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(
        read_section(&run.out)
            .iter()
            .any(|line| line.starts_with("Bad map line\t")),
        "{}",
        run.out
    );
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
}

fn make_branch_with_new_link(dir: &Path) {
    write_file(
        dir,
        ".vg/ontology/concepts",
        "환불 요청: src/refund.rs\n결제: src/payment.rs\n",
    );
    write_file(dir, "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir, "src/payment.rs", "pub struct Payment;\n");
    write_file(dir, "src/report.rs", "pub fn print() {}\n");
    import_place(dir, "src/refund.rs");
    commit_all(dir);
    run_git(dir, &["checkout", "-q", "-b", "feature"]);
    write_file(
        dir,
        "src/refund.rs",
        "use crate::payment::Payment;\n\npub fn validate() {}\n",
    );
    write_file(
        dir,
        "src/report.rs",
        "use crate::payment::Payment;\n\npub fn print() {}\n",
    );
    commit_all(dir);
}

#[test]
fn a6_added_link_between_concepts_without_a_relation_is_divergence_and_exit_zero() {
    let dir = make_project();
    make_branch_with_new_link(dir.path());
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let divergences: Vec<&str> = read_section(&run.out)
        .into_iter()
        .filter(|line| line.starts_with("Divergence\t"))
        .collect();
    assert_eq!(
        divergences,
        vec!["Divergence\tconcepts:환불 요청 -> 결제\tsrc/refund.rs\tuse crate::payment::Payment;"],
        "{}",
        run.out
    );
    assert!(!run.out.contains("src/report.rs"), "{}", run.out);
    assert!(!run.out.contains("New links not checked"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 0 failed, 0 unchecked"
    );
}

#[test]
fn a6_new_file_not_yet_added_to_git_gives_divergence() {
    let dir = make_project();
    make_branch_with_new_link(dir.path());
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "환불 요청: src/refund/\n결제: src/payment.rs\n",
    );
    write_file(
        dir.path(),
        "src/refund/extra.rs",
        "use crate::payment::Payment;\n",
    );
    let run = run_vg(dir.path(), &["verify", "--base", "HEAD"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(
        run.out.contains(
            "Divergence\tconcepts:환불 요청 -> 결제\tsrc/refund/extra.rs\tuse crate::payment::Payment;"
        ),
        "{}",
        run.out
    );
}

#[test]
fn a6_relation_in_a_spec_or_an_explicit_base_at_head_gives_no_divergence() {
    let dir = make_project();
    make_branch_with_new_link(dir.path());
    let at_head = run_vg(dir.path(), &["verify", "--base", "HEAD"]);
    assert_eq!(at_head.code, Some(0), "{}{}", at_head.out, at_head.err);
    assert!(!at_head.out.contains("Divergence"), "{}", at_head.out);
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/refund.rs")]),
            make_block(
                "M2",
                &[("from", "결제"), ("rel", "is used by"), ("to", "환불 요청")],
            ),
        ],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert!(!run.out.contains("Divergence"), "{}", run.out);
}

#[test]
fn a6_unknown_base_prints_one_reason_line_and_checks_the_rest() {
    let dir = make_project();
    make_branch_with_new_link(dir.path());
    let run = run_vg(dir.path(), &["verify", "--base", "no-such-branch"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let reasons: Vec<&str> = run
        .out
        .lines()
        .filter(|line| line.starts_with("New links not checked: "))
        .collect();
    assert_eq!(reasons.len(), 1, "{}", run.out);
    assert!(reasons[0].contains("no-such-branch"), "{}", run.out);
    assert!(
        read_section(&run.out)
            .contains(&format!("Convergence\t{SPEC}:M1\tsrc/refund.rs\tsrc/refund.rs").as_str()),
        "{}",
        run.out
    );
}

#[test]
fn f4_outside_git_prints_a_reason_and_map_checks_are_unchecked() {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "결제: src/pay/\n환불 요청: src/refund.rs\n",
    );
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/refund.rs#validate")]),
            make_block(
                "M2",
                &[("from", "환불 요청"), ("rel", "uses"), ("to", "결제")],
            ),
        ],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let section = read_section(&run.out);
    assert!(
        section.contains(
            &format!("Convergence\t{SPEC}:M1\tsrc/refund.rs\tpub fn validate() {{}}").as_str()
        ),
        "{}",
        run.out
    );
    assert!(
        section.iter().any(|line| line
            .starts_with("Unchecked\tconcepts:결제\t.vg/ontology/concepts\tgit cannot list")),
        "{}",
        run.out
    );
    assert!(
        section.iter().any(|line| line.starts_with(&format!(
            "Unchecked\t{SPEC}:M2\t.vg/ontology/concepts\tgit cannot list"
        ))),
        "{}",
        run.out
    );
    assert!(
        !section.iter().any(|line| line.starts_with("Absence")),
        "{}",
        run.out
    );
    let reasons = run
        .out
        .lines()
        .filter(|line| line.starts_with("New links not checked: "))
        .count();
    assert_eq!(reasons, 1, "{}", run.out);
}

fn import_invariant(project: &Path) {
    import(
        project,
        vec![
            make_block("I3", &[]),
            make_block("A4", &[("covers", "I3"), ("check", "tests/refund.rs")]),
        ],
    );
    write_file(
        project,
        "tests/refund.rs",
        "mod tests {\n    #[test]\n    fn i3_refund_caps() { assert!(refund_ok()); }\n}\n",
    );
}

fn write_report(project: &Path, cases: &str) -> String {
    let path = project.join("junit.xml");
    fs::write(
        &path,
        format!("<?xml version=\"1.0\"?>\n<testsuites>\n<testsuite name=\"vg\">\n{cases}</testsuite>\n</testsuites>\n"),
    )
    .unwrap();
    path.display().to_string()
}

fn find_invariant_line(out: &str) -> String {
    let lines: Vec<&str> = read_section(out)
        .into_iter()
        .filter(|line| line.contains(&format!("\t{SPEC}:I3\t")))
        .collect();
    assert_eq!(lines.len(), 1, "{out}");
    lines[0].to_owned()
}

#[test]
fn a14_failed_report_case_is_an_invariant_violation_naming_it_with_exit_one() {
    let dir = make_project();
    import_invariant(dir.path());
    let report = write_report(
        dir.path(),
        "<testcase name=\"refund::tests::i3_refund_caps\"><failure message=\"x\"/></testcase>\n",
    );
    let run = run_vg(dir.path(), &["verify", "--test-report", &report]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let line = find_invariant_line(&run.out);
    assert!(
        line.starts_with(&format!(
            "Invariant violation\t{SPEC}:I3\ttests/refund.rs\t"
        )),
        "{line}"
    );
    assert!(line.contains("refund::tests::i3_refund_caps"), "{line}");
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
}

#[test]
fn a14_passed_report_case_converges_and_a_missing_name_is_absence() {
    let dir = make_project();
    import_invariant(dir.path());
    let passed = write_report(
        dir.path(),
        "<testcase name=\"refund::tests::i3_refund_caps\"/>\n",
    );
    let run = run_vg(dir.path(), &["verify", "--test-report", &passed]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let line = find_invariant_line(&run.out);
    assert!(line.starts_with("Convergence\t"), "{line}");
    assert!(line.contains("보고서 통과"), "{line}");
    let other = write_report(dir.path(), "<testcase name=\"ledger::tests::balance\"/>\n");
    let run = run_vg(dir.path(), &["verify", "--test-report", &other]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let line = find_invariant_line(&run.out);
    assert!(line.starts_with("Absence\t"), "{line}");
    assert!(line.contains("보고서에 없음"), "{line}");
}

#[test]
fn f11_missing_or_unreadable_report_prints_one_failure_line_and_exits_one() {
    let dir = make_project();
    import_invariant(dir.path());
    let missing = dir.path().join("no-such-report.xml").display().to_string();
    let run = run_vg(dir.path(), &["verify", "--test-report", &missing]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(run.err.lines().count(), 1, "{}", run.err);
    assert!(run.err.contains("no-such-report.xml"), "{}", run.err);
    let broken = dir.path().join("broken.xml");
    fs::write(&broken, "this is not xml").unwrap();
    let broken = broken.display().to_string();
    let run = run_vg(dir.path(), &["verify", "--test-report", &broken]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(run.err.lines().count(), 1, "{}", run.err);
    assert!(run.err.contains("JUnit XML"), "{}", run.err);
    assert!(!run.out.contains("## Intent layer"), "{}", run.out);
}

#[test]
fn a4_test_name_with_the_id_converges_without_starting_a_test_process() {
    let dir = make_project();
    import_invariant(dir.path());
    commit_all(dir.path());
    let bin = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(find_git(), bin.path().join("git")).unwrap();
    let marker = dir.path().join("test-process-started");
    for tool in ["cargo", "npm", "pytest", "go"] {
        let script = bin.path().join(tool);
        fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        let mut permissions = fs::metadata(&script).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
        fs::set_permissions(&script, permissions).unwrap();
    }
    let run = run_vg_with_path(dir.path(), &["verify"], Some(bin.path()));
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        find_invariant_line(&run.out),
        format!(
            "Convergence\t{SPEC}:I3\ttests/refund.rs\tfn i3_refund_caps() {{ assert!(refund_ok()); }} (정적 검증: 단언문·대상도달 확인; --test-report 없음)"
        )
    );
    assert!(!marker.exists());
}

#[test]
fn a3_relation_converges_on_a_link_line_and_a_concept_without_a_place_gets_no_line() {
    let dir = make_project();
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "주문: src/order.rs\n환불 요청: src/refund.rs\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::refund::RefundRequest;\n\npub fn order() {}\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest {\n    pub amount: u64,\n}\n",
    );
    write_file(dir.path(), "src/ledger.rs", "pub struct Ledger;\n");
    import(
        dir.path(),
        vec![
            make_block(
                "M1",
                &[("from", "주문"), ("rel", "has"), ("to", "환불 요청")],
            ),
            make_block(
                "M2",
                &[
                    ("from", "장부"),
                    ("rel", "records"),
                    ("to", "배송"),
                    ("at", "src/ledger.rs#Ledger"),
                ],
            ),
        ],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("add a line like"), "{}", run.out);
    let section = read_section(&run.out);
    assert!(
        section.contains(
            &format!("Convergence\t{SPEC}:M1\tsrc/order.rs\tuse crate::refund::RefundRequest;")
                .as_str()
        ),
        "{}",
        run.out
    );
    let ledger_lines: Vec<&&str> = section
        .iter()
        .filter(|line| line.contains(&format!("{SPEC}:M2\t")))
        .collect();
    assert_eq!(
        ledger_lines,
        vec![&format!("Convergence\t{SPEC}:M2\tsrc/ledger.rs\tpub struct Ledger;").as_str()],
        "{}",
        run.out
    );
    write_file(dir.path(), "src/order.rs", "pub fn order() {}\n");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(
        read_section(&run.out)
            .iter()
            .any(|line| line.starts_with(&format!("Absence\t{SPEC}:M1\tsrc/order.rs\t"))),
        "{}",
        run.out
    );
}

#[test]
fn a10_without_a_concept_map_verify_prints_relation_lines_from_at() {
    let dir = make_project();
    assert!(!dir.path().join(".vg/ontology/concepts").exists());
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod ledger;\npub mod order;\npub mod refund;\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "pub struct Order {\n    pub refund: Option<crate::refund::RefundRequest>,\n}\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest {\n    pub amount: u64,\n}\n",
    );
    write_file(dir.path(), "src/ledger.rs", "pub struct Ledger;\n");
    let relate = |id: &str, from: &str, to: &str, at: &str| {
        let mut fields = vec![("from", from), ("rel", "has"), ("to", to)];
        if !at.is_empty() {
            fields.push(("at", at));
        }
        make_block(id, &fields)
    };
    import(
        dir.path(),
        vec![
            relate("M1", "주문", "환불 요청", "src/order.rs#Order"),
            relate("M2", "환불 요청", "장부", "src/refund.rs#RefundRequest"),
            relate("M3", "장부", "장부", "src/ledger.rs#Ledger"),
            relate("M4", "장부", "배송", "src/ledger.rs#Ledger"),
            relate("M5", "배송", "주문", ""),
        ],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("add a line like"), "{}", run.out);
    let section = read_section(&run.out);
    let relation_lines: Vec<&str> = section
        .iter()
        .copied()
        .filter(|line| !line.contains("\tpub struct "))
        .collect();
    assert_eq!(
        relation_lines,
        vec![
            format!(
                "Convergence\t{SPEC}:M1\tsrc/order.rs\tpub refund: Option<crate::refund::RefundRequest>,"
            ),
            format!(
                "Unchecked\t{SPEC}:M2\tsrc/refund.rs\tno line in src/refund.rs uses or links to 장부 (src/ledger.rs); the places of 환불 요청 come only from at; the places of 장부 come only from at"
            ),
            format!(
                "Unchecked\t{SPEC}:M5\t.vg/ontology/intent/{SPEC}.json\t배송 has no place in an at or in .vg/ontology/concepts; at 없음"
            ),
        ],
        "{}",
        run.out
    );
    assert!(
        section.iter().all(|line| !has_line_number(line)),
        "{}",
        run.out
    );
    assert!(!run.out.contains("Divergence"), "{}", run.out);
}

fn record_trace(project: &Path) -> String {
    let run = run_vg(project, &["trace", "record"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    fs::read_to_string(
        project
            .join(".vg/ontology/trace")
            .join(format!("{SPEC}.jsonl")),
    )
    .unwrap()
}

fn find_broken_trace_lines(out: &str) -> Vec<&str> {
    read_section(out)
        .into_iter()
        .filter(|line| line.starts_with("Broken trace\t"))
        .collect()
}

#[test]
fn a8_a_trace_without_its_evidence_line_is_a_broken_trace_failure_without_line_numbers() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    import_place(dir.path(), "src/refund.rs#validate");
    commit_all(dir.path());
    let original = record_trace(dir.path());
    let good = run_vg(dir.path(), &["verify"]);
    assert_eq!(good.code, Some(0), "{}{}", good.out, good.err);
    assert!(
        find_broken_trace_lines(&good.out).is_empty(),
        "{}",
        good.out
    );
    fs::remove_dir_all(dir.path().join(".vg/ontology/trace")).unwrap();
    let without = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        without.out,
        good.out
            .split("\n## Trace layer")
            .next()
            .unwrap_or_default()
    );

    let broken = original.replace(
        "\"evidence_line\":\"pub fn validate() {}\"",
        "\"evidence_line\":\"\"",
    );
    assert_ne!(broken, original);
    write_file(
        dir.path(),
        &format!(".vg/ontology/trace/{SPEC}.jsonl"),
        &broken,
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(run_vg(dir.path(), &["verify"]).out, run.out);
    let lines = find_broken_trace_lines(&run.out);
    assert!(!lines.is_empty(), "{}", run.out);
    for line in &lines {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 4, "{line}");
        assert_eq!(fields[1], format!("{SPEC}:"));
        assert_eq!(fields[2], format!(".vg/ontology/trace/{SPEC}.jsonl"));
        assert!(!has_line_number(fields[3]), "{line}");
    }
    assert!(
        run.out.contains(&format!(
            "Intent layer: {} failed, 0 unchecked",
            lines.len()
        )),
        "{}",
        run.out
    );
}

#[test]
fn f6_a_trace_that_is_not_turtle_fails_verify_even_without_intent() {
    let dir = make_project();
    write_file(
        dir.path(),
        &format!(".vg/ontology/trace/{SPEC}.jsonl"),
        "{ not json\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let lines = find_broken_trace_lines(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(lines[0].starts_with(&format!(
        "Broken trace\t{SPEC}:\t.vg/ontology/trace/{SPEC}.jsonl\t"
    )));
    assert!(!has_line_number(lines[0]), "{}", lines[0]);
}

fn make_branch_with_three_new_links(dir: &Path) {
    write_file(
        dir,
        ".vg/ontology/concepts",
        "환불 요청: src/refund.rs\n결제: src/payment.rs\n보고: src/report.rs\n주문: src/order.rs\n",
    );
    write_file(dir, "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir, "src/payment.rs", "pub struct Payment;\n");
    write_file(dir, "src/report.rs", "pub struct Report;\n");
    write_file(dir, "src/order.rs", "pub struct Order;\n");
    import_place(dir, "src/refund.rs");
    commit_all(dir);
    run_git(dir, &["checkout", "-q", "-b", "feature"]);
    write_file(
        dir,
        "src/refund.rs",
        "use crate::payment::Payment;\nuse crate::report::Report;\nuse crate::order::Order;\n\npub fn validate() {}\n",
    );
    commit_all(dir);
}

fn run_pre_tool(project: &Path) -> (String, Option<i32>) {
    use std::io::Write as _;
    let mut child = Command::new(VG)
        .args(["hook", "pre-tool"])
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({
        "session_id": "s1",
        "tool_name": "Bash",
        "tool_input": { "command": "git push origin main" },
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        output.status.code(),
    )
}

fn settle_first_to_spec_and_second_as_detail(dir: &Path) {
    let shown = run_vg(dir, &["new-links"]);
    assert_eq!(shown.code, Some(0), "{}{}", shown.out, shown.err);
    assert!(
        shown.out.contains("1. 환불 요청 -> 결제 in src/refund.rs"),
        "{}",
        shown.out
    );
    assert!(shown.out.contains("2. 환불 요청 -> 보고"), "{}", shown.out);
    assert!(shown.out.contains("3. 환불 요청 -> 주문"), "{}", shown.out);
    let settled = run_vg(
        dir,
        &["new-links", "settle", "--spec", "1", "--detail", "2"],
    );
    assert_eq!(settled.code, Some(0), "{}{}", settled.out, settled.err);
}

fn list_divergences(out: &str) -> Vec<&str> {
    read_section(out)
        .into_iter()
        .filter(|line| line.starts_with("Divergence\t"))
        .collect()
}

fn list_count_lines(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|line| line.starts_with("New links: "))
        .collect()
}

fn read_vg_files(project: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders = vec![project.join(".vg")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                files.push((path, bytes));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn a1_new_links_never_change_the_exit_code_or_the_tool_call_verdict() {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    let verdict_before = run_pre_tool(dir.path());
    let unanswered = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        unanswered.code,
        Some(0),
        "{}{}",
        unanswered.out,
        unanswered.err
    );
    assert_eq!(
        list_divergences(&unanswered.out).len(),
        3,
        "{}",
        unanswered.out
    );
    settle_first_to_spec_and_second_as_detail(dir.path());
    let answered = run_vg(dir.path(), &["verify"]);
    assert_eq!(answered.code, Some(0), "{}{}", answered.out, answered.err);
    assert_eq!(run_pre_tool(dir.path()), verdict_before);
}

#[test]
fn a13_settled_and_waiting_pairs_leave_divergence_and_one_count_line_follows() {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    let before = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        list_count_lines(&before.out),
        vec![
            "New links: 3 to settle, 0 waiting for a spec change, 0 hidden as implementation detail. Settle them with vg new-links"
        ],
        "{}",
        before.out
    );
    settle_first_to_spec_and_second_as_detail(dir.path());
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        list_divergences(&run.out),
        vec!["Divergence\tconcepts:환불 요청 -> 주문\tsrc/refund.rs\tuse crate::order::Order;"],
        "{}",
        run.out
    );
    assert_eq!(
        list_count_lines(&run.out),
        vec![
            "New links: 1 to settle, 1 waiting for a spec change, 1 hidden as implementation detail. Settle them with vg new-links"
        ],
        "{}",
        run.out
    );
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 0 failed, 0 unchecked"
    );
}

#[test]
fn a13_no_count_line_when_all_three_counts_are_zero() {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    let run = run_vg(dir.path(), &["verify", "--base", "HEAD"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(list_count_lines(&run.out).is_empty(), "{}", run.out);
    assert!(list_divergences(&run.out).is_empty(), "{}", run.out);
}

#[test]
fn a13_settled_pair_outside_the_concept_map_gets_its_own_line() {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    settle_first_to_spec_and_second_as_detail(dir.path());
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "환불 요청: src/refund.rs\n결제: src/payment.rs\n주문: src/order.rs\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(
        run.out
            .lines()
            .any(|line| line == "Settled link not in the concept map: 환불 요청 -> 보고"),
        "{}",
        run.out
    );
    for line in list_divergences(&run.out) {
        assert_eq!(line.split('\t').count(), 4, "{line}");
    }
}

fn locate_verified_commit(project: &Path) -> PathBuf {
    project.join(".vg/cache/verified-commit")
}

fn read_verified_commit(project: &Path) -> Option<String> {
    fs::read_to_string(locate_verified_commit(project)).ok()
}

fn read_head(project: &Path) -> String {
    run_git(project, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn list_vg_files_but_verified_commit(project: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let verified = locate_verified_commit(project);
    read_vg_files(project)
        .into_iter()
        .filter(|(path, _)| *path != verified)
        .collect()
}

fn make_clean_passing_project() -> tempfile::TempDir {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    settle_first_to_spec_and_second_as_detail(dir.path());
    commit_all(dir.path());
    dir
}

#[test]
fn a5_clean_passing_verify_writes_head_and_nothing_else() {
    let dir = make_clean_passing_project();
    let files = list_vg_files_but_verified_commit(dir.path());
    let status = run_git(dir.path(), &["status", "--short"]);
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        read_verified_commit(dir.path()).as_deref().map(str::trim),
        Some(read_head(dir.path()).as_str())
    );
    assert_eq!(list_vg_files_but_verified_commit(dir.path()), files);
    assert_eq!(run_git(dir.path(), &["status", "--short"]), status);
}

#[test]
fn a5_failed_verify_leaves_the_verified_commit_alone() {
    let dir = make_project();
    import_place(dir.path(), "src/refund.rs#validate");
    commit_all(dir.path());
    let files = read_vg_files(dir.path());
    let status = run_git(dir.path(), &["status", "--short", "--ignored"]);
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(read_verified_commit(dir.path()), None);
    assert_eq!(read_vg_files(dir.path()), files);
    assert_eq!(
        run_git(dir.path(), &["status", "--short", "--ignored"]),
        status
    );
}

#[test]
fn a5_edited_or_new_code_file_leaves_the_verified_commit_alone() {
    let dir = make_clean_passing_project();
    let first = run_vg(dir.path(), &["verify"]);
    assert_eq!(first.code, Some(0), "{}{}", first.out, first.err);
    let verified = read_verified_commit(dir.path()).unwrap();
    write_file(dir.path(), "src/payment.rs", "pub struct Payment(u8);\n");
    commit_all(dir.path());
    write_file(dir.path(), "src/payment.rs", "pub struct Payment(u16);\n");
    let files = read_vg_files(dir.path());
    let edited = run_vg(dir.path(), &["verify"]);
    assert_eq!(edited.code, Some(0), "{}{}", edited.out, edited.err);
    assert_eq!(read_verified_commit(dir.path()), Some(verified.clone()));
    assert_eq!(read_vg_files(dir.path()), files);
    run_git(dir.path(), &["checkout", "-q", "--", "src/payment.rs"]);
    write_file(dir.path(), "src/extra.rs", "pub struct Extra;\n");
    let added = run_vg(dir.path(), &["verify"]);
    assert_eq!(added.code, Some(0), "{}{}", added.out, added.err);
    assert_eq!(read_verified_commit(dir.path()), Some(verified));
}

#[test]
fn a5_ignored_files_and_changes_under_vg_do_not_count_as_changed_code() {
    let dir = make_clean_passing_project();
    write_file(dir.path(), ".gitignore", "build/\n");
    commit_all(dir.path());
    write_file(dir.path(), "build/out.txt", "output\n");
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "환불 요청: src/refund.rs\n결제: src/payment.rs\n보고: src/report.rs\n주문: src/order.rs\n검토: src/payment.rs\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        read_verified_commit(dir.path()).as_deref().map(str::trim),
        Some(read_head(dir.path()).as_str())
    );
}

#[test]
fn a10_diff_has_the_unnumbered_new_link_section_and_verify_summary_does_not() {
    let dir = make_project();
    make_branch_with_three_new_links(dir.path());
    settle_first_to_spec_and_second_as_detail(dir.path());
    let diff = run_vg(dir.path(), &["diff"]);
    assert_eq!(diff.code, Some(0), "{}{}", diff.out, diff.err);
    let section = diff
        .out
        .split("### New links outside the specs")
        .nth(1)
        .unwrap_or_else(|| panic!("{}", diff.out));
    let lines: Vec<&str> = section
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(
        lines,
        vec![
            "(1)",
            "Frame not checked:",
            "From 환불 요청",
            "- 환불 요청 -> 주문 in src/refund.rs: use crate::order::Order; (no entity is named 환불 요청; no entity is named 주문)",
            "Waiting for a spec change: 1. Hidden as implementation detail: 1.",
        ],
        "{}",
        diff.out
    );
    let verify = run_vg(dir.path(), &["verify"]);
    assert!(
        !verify.out.contains("New links outside the specs"),
        "{}",
        verify.out
    );
    assert_eq!(
        verify.out.matches("환불 요청 -> 주문").count(),
        1,
        "{}",
        verify.out
    );
    assert_eq!(
        list_divergences(&verify.out),
        vec!["Divergence\tconcepts:환불 요청 -> 주문\tsrc/refund.rs\tuse crate::order::Order;"]
    );
}

const OTHER_SPEC: &str = "2026-12-10-ledger";
const UNKNOWN_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn import_spec(project: &Path, spec: &str, blocks: Vec<Value>) {
    let export = json!({
        "format": 1,
        "spec": spec,
        "file": format!("docs/specs/{spec}/spec.html"),
        "blocks": blocks,
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let run = run_vg(project, &["intent", "import", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
}

fn make_link(spec: &str, block: &str, place: &str, line: &str, commit: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make(spec, block).unwrap(),
        place: place.to_owned(),
        file: place.split('#').next().unwrap().to_owned(),
        evidence_line: line.to_owned(),
        commit: commit.to_owned(),
        target_hash: String::new(),
    }
}

fn write_trace(project: &Path, spec: &str, links: &[TraceLink]) {
    write_file(
        project,
        &format!(".vg/ontology/trace/{spec}.jsonl"),
        &write_trace_lines(links),
    );
}

fn read_trace_folder(project: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(project.join(".vg/ontology/trace"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read(&path).unwrap(),
            )
        })
        .collect()
}

fn read_trace_section(out: &str) -> Vec<&str> {
    out.split("## Trace layer")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains('\t'))
        .collect()
}

fn find_intent_summary(out: &str) -> &str {
    out.lines()
        .find(|line| line.starts_with("Intent layer: "))
        .unwrap_or_default()
}

fn make_five_links(project: &Path) -> String {
    let names = ["one", "two", "three", "four", "five"];
    let mut blocks = Vec::new();
    for (index, name) in names.iter().enumerate() {
        write_file(
            project,
            &format!("src/{name}.rs"),
            &format!("pub fn {name}() {{}}\n"),
        );
        blocks.push(make_block(
            &format!("M{}", index + 1),
            &[("at", &format!("src/{name}.rs#{name}"))],
        ));
    }
    import(project, blocks);
    commit_all(project);
    record_trace(project);
    run_git(project, &["rev-parse", "HEAD"]).trim()[..7].to_owned()
}

#[test]
fn a1_three_changed_lines_of_five_links_are_three_drift_lines_and_exit_zero() {
    let dir = make_project();
    let commit = make_five_links(dir.path());
    let alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(alive.code, Some(0), "{}{}", alive.out, alive.err);
    assert!(read_trace_section(&alive.out).is_empty(), "{}", alive.out);
    assert_eq!(
        find_last_line(&alive.out),
        "Trace layer: 5 links, 0 drift, 0 past, 0 unchecked"
    );
    let before = read_trace_folder(dir.path());
    for name in ["five", "one", "three"] {
        write_file(
            dir.path(),
            &format!("src/{name}.rs"),
            &format!("pub fn {name}(amount: u64) {{}}\n"),
        );
    }
    let ast_alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        ast_alive.code,
        Some(0),
        "{}{}",
        ast_alive.out,
        ast_alive.err
    );
    assert_eq!(
        find_last_line(&ast_alive.out),
        "Trace layer: 5 links, 0 drift, 0 past, 0 unchecked"
    );
    for name in ["five", "one", "three"] {
        write_file(
            dir.path(),
            &format!("src/{name}.rs"),
            &format!("pub fn {name}(amount: u64) {{}}\nfn broken( {{\n"),
        );
    }
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 3, "{}", run.out);
    for (line, (block, name)) in lines
        .iter()
        .zip([("M1", "one"), ("M3", "three"), ("M5", "five")])
    {
        let cells: Vec<&str> = line.split('\t').collect();
        assert_eq!(cells.len(), 4, "{line}");
        assert_eq!(cells[0], "Drift");
        assert_eq!(cells[1], format!("{SPEC}:{block}"));
        assert_eq!(cells[2], format!("src/{name}.rs"));
        assert!(
            cells[3].starts_with(&format!("pub fn {name}() {{}} (commit {commit})")),
            "{line}"
        );
        assert!(!cells[3].contains("does not exist"), "{line}");
    }
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 5 links, 3 drift, 0 past, 0 unchecked"
    );
    assert_eq!(
        find_intent_summary(&run.out),
        find_intent_summary(&alive.out)
    );
    assert_eq!(
        find_intent_summary(&run.out),
        "Intent layer: 0 failed, 0 unchecked"
    );
    assert!(
        run.out.find("## Intent layer").unwrap() < run.out.find("## Trace layer").unwrap(),
        "{}",
        run.out
    );

    fs::remove_file(dir.path().join("src/one.rs")).unwrap();
    let run = run_vg(dir.path(), &["verify"]);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 3, "{}", run.out);
    assert_eq!(
        lines[0],
        format!(
            "Drift\t{SPEC}:M1\tsrc/one.rs\tpub fn one() {{}} (commit {commit}); src/one.rs does not exist"
        )
    );
    assert_eq!(
        find_intent_summary(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(run.err.contains("1 check(s) failed"), "{}", run.err);
    run_vg(dir.path(), &["doctor"]);
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn a4_a_changed_signature_shows_the_current_line_and_a_removed_definition_does_not() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "fn refund(a: u8) {}\n");
    import_place(dir.path(), "src/refund.rs#refund");
    commit_all(dir.path());
    record_trace(dir.path());
    write_file(dir.path(), "src/refund.rs", "fn refund(a: u8, b: u8) {}\n");
    let ast_alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        ast_alive.code,
        Some(0),
        "{}{}",
        ast_alive.out,
        ast_alive.err
    );
    assert!(
        read_trace_section(&ast_alive.out).is_empty(),
        "{}",
        ast_alive.out
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "fn refund(a: u8, b: u8) {}\nfn broken( {\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(
        lines[0].starts_with(&format!(
            "Drift\t{SPEC}:M1\tsrc/refund.rs\tfn refund(a: u8) {{}} (commit "
        )),
        "{}",
        lines[0]
    );
    assert!(
        lines[0].ends_with(") | now: fn refund(a: u8, b: u8) {}"),
        "{}",
        lines[0]
    );
    assert_eq!(lines[0].split('\t').count(), 4, "{}", lines[0]);

    write_file(dir.path(), "src/refund.rs", "fn other() {}\n");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(!lines[0].contains("now:"), "{}", lines[0]);
    assert!(lines[0].ends_with(')'), "{}", lines[0]);
}

#[test]
fn a5_replaced_removed_and_moved_links_are_past_and_the_old_place_drifts_until_at_changes() {
    let dir = make_project();
    write_file(dir.path(), "src/one.rs", "pub fn one() {}\n");
    write_file(dir.path(), "src/a.rs", "pub struct Foo;\n");
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/one.rs#one")]),
            make_block("M3", &[("at", "src/a.rs#Foo")]),
        ],
    );
    import_spec(
        dir.path(),
        OTHER_SPEC,
        vec![make_block("M1", &[("at", "src/other.rs#other")])],
    );
    commit_all(dir.path());
    record_trace(dir.path());
    let before = read_trace_folder(dir.path());
    assert_eq!(before.len(), 2);

    write_file(
        dir.path(),
        "src/one.rs",
        "pub fn one(amount: u64) {}\nfn broken( {\n",
    );
    write_file(
        dir.path(),
        "src/other.rs",
        "pub fn other(amount: u64) {}\nfn broken( {\n",
    );
    fs::rename(dir.path().join("src/a.rs"), dir.path().join("src/b.rs")).unwrap();
    let run = run_vg(dir.path(), &["verify"]);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 3, "{}", run.out);
    assert!(
        lines.iter().any(|line| line.starts_with(&format!(
            "Drift\t{SPEC}:M3\tsrc/a.rs\tpub struct Foo; (commit "
        )) && line.ends_with("; src/a.rs does not exist")),
        "{}",
        run.out
    );
    assert!(
        run.out
            .contains("Trace layer: 3 links, 3 drift, 0 past, 0 unchecked"),
        "{}",
        run.out
    );

    import(
        dir.path(),
        vec![
            make_block("M1", &[("at", "src/one.rs#one")]),
            make_block("M2", &[("at", "src/one.rs#one"), ("replaces", "M1")]),
            make_block("M3", &[("at", "src/b.rs#Foo")]),
        ],
    );
    fs::remove_file(
        dir.path()
            .join(format!(".vg/ontology/intent/{OTHER_SPEC}.json")),
    )
    .unwrap();
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(read_trace_section(&run.out).is_empty(), "{}", run.out);
    assert!(!run.out.contains("Drift"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 3 links, 0 drift, 3 past, 0 unchecked"
    );
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn a7_a_link_of_a_commit_not_yet_received_is_unchecked_until_main_is_merged() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn refund(a: u8) {}\n");
    import_place(dir.path(), "src/refund.rs#refund");
    commit_all(dir.path());
    run_git(dir.path(), &["branch", "work"]);
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(a: u8, b: u8) {}\n",
    );
    commit_all(dir.path());
    let recorded = record_trace(dir.path());
    assert!(
        recorded.contains("pub fn refund(a: u8, b: u8) {}"),
        "{recorded}"
    );
    run_git(dir.path(), &["checkout", "-q", "work"]);
    assert_eq!(
        fs::read_to_string(dir.path().join("src/refund.rs")).unwrap(),
        "pub fn refund(a: u8) {}\n"
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Drift"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 0 drift, 0 past, 1 unchecked"
    );

    run_git(dir.path(), &["merge", "-q", "main"]);
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 0 drift, 0 past, 0 unchecked"
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund() {}\nfn broken( {\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(read_trace_section(&run.out).len(), 1, "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 1 drift, 0 past, 0 unchecked"
    );

    write_trace(
        dir.path(),
        SPEC,
        &[make_link(
            SPEC,
            "M1",
            "src/refund.rs#refund",
            "pub fn refund(a: u8, b: u8) {}",
            UNKNOWN_COMMIT,
        )],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Drift"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 0 drift, 0 past, 1 unchecked"
    );
}

#[test]
fn a7_a_trace_with_many_commits_is_judged_like_one_with_few() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn refund(a: u8) {}\n");
    import_place(dir.path(), "src/refund.rs#refund");
    commit_all(dir.path());
    run_git(dir.path(), &["branch", "work"]);
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund(a: u8, b: u8) {}\n",
    );
    commit_all(dir.path());
    let received = run_git(dir.path(), &["rev-parse", "HEAD"])
        .trim()
        .to_owned();
    let mut links = vec![make_link(
        SPEC,
        "M1",
        "src/refund.rs#refund",
        "pub fn refund(a: u8, b: u8) {}",
        &received,
    )];
    for n in 0..40 {
        links.push(make_link(
            SPEC,
            "M1",
            &format!("src/old{n}.rs#gone"),
            "fn gone() {}",
            &format!("{n:040x}"),
        ));
    }
    write_trace(dir.path(), SPEC, &links);
    run_git(dir.path(), &["checkout", "-q", "work"]);
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Drift"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 41 links, 0 drift, 40 past, 1 unchecked"
    );

    run_git(dir.path(), &["merge", "-q", "main"]);
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 41 links, 0 drift, 40 past, 0 unchecked"
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn refund() {}\nfn broken( {\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 41 links, 1 drift, 40 past, 0 unchecked"
    );
}

#[test]
fn f4_outside_git_every_link_is_judged_by_its_line() {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), "src/refund.rs", "pub fn refund(a: u8) {}\n");
    import_place(dir.path(), "src/refund.rs#refund");
    write_trace(
        dir.path(),
        SPEC,
        &[make_link(
            SPEC,
            "M1",
            "src/refund.rs#refund",
            "pub fn refund(a: u8) {}",
            UNKNOWN_COMMIT,
        )],
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 0 drift, 0 past, 0 unchecked"
    );
    write_file(dir.path(), "src/refund.rs", "pub fn other(a: u16) {}\n");
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(
        lines[0].starts_with(&format!(
            "Drift\t{SPEC}:M1\tsrc/refund.rs\tpub fn refund(a: u8) {{}} (commit 0123456)"
        )),
        "{}",
        lines[0]
    );
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 1 drift, 0 past, 0 unchecked"
    );
}

#[test]
fn a8_without_a_trace_file_verify_and_doctor_say_nothing_of_trace_or_drift() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    import_place(dir.path(), "src/refund.rs#validate");
    commit_all(dir.path());
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert!(!run.out.contains("Trace"), "{}", run.out);
    assert!(!run.out.contains("Drift"), "{}", run.out);
    assert_eq!(
        find_last_line(&run.out),
        "Intent layer: 0 failed, 0 unchecked"
    );
    let doctor = run_vg(dir.path(), &["doctor"]);
    assert!(!doctor.out.contains("Trace"), "{}", doctor.out);
    assert!(!doctor.out.contains("Drift"), "{}", doctor.out);

    record_trace(dir.path());
    let recorded = run_vg(dir.path(), &["verify"]);
    assert_eq!(recorded.code, Some(0), "{}{}", recorded.out, recorded.err);
    assert_eq!(
        recorded.out,
        format!(
            "{}\n## Trace layer\n\nTrace layer: 1 links, 0 drift, 0 past, 0 unchecked\n",
            run.out
        )
    );
    let quiet = run_vg(dir.path(), &["doctor"]);
    assert!(!quiet.out.contains("Drift"), "{}", quiet.out);
}

#[test]
fn a8_one_broken_trace_file_leaves_the_drift_of_the_other_spec() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir.path(), "src/ledger.rs", "pub fn post() {}\n");
    import_place(dir.path(), "src/refund.rs#validate");
    import_spec(
        dir.path(),
        OTHER_SPEC,
        vec![make_block("M1", &[("at", "src/ledger.rs#post")])],
    );
    commit_all(dir.path());
    record_trace(dir.path());
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(a: u8) {}\nfn broken( {\n",
    );
    write_file(
        dir.path(),
        "src/ledger.rs",
        "pub fn post(a: u8) {}\nfn broken( {\n",
    );
    write_file(
        dir.path(),
        &format!(".vg/ontology/trace/{OTHER_SPEC}.jsonl"),
        "{ not json\n",
    );
    let before = read_trace_folder(dir.path());
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert_eq!(find_broken_trace_lines(&run.out).len(), 1, "{}", run.out);
    assert_eq!(
        find_intent_summary(&run.out),
        "Intent layer: 1 failed, 0 unchecked"
    );
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(
        lines[0].starts_with(&format!("Drift\t{SPEC}:M1\tsrc/refund.rs\t")),
        "{}",
        lines[0]
    );
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 1 links, 1 drift, 0 past, 0 unchecked"
    );
    run_vg(dir.path(), &["doctor"]);
    assert_eq!(read_trace_folder(dir.path()), before);
}

#[test]
fn a8_links_of_a_spec_with_a_broken_intent_file_are_unchecked_not_past() {
    let dir = make_project();
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir.path(), "src/ledger.rs", "pub fn post() {}\n");
    import_place(dir.path(), "src/refund.rs#validate");
    import_spec(
        dir.path(),
        OTHER_SPEC,
        vec![make_block("M1", &[("at", "src/ledger.rs#post")])],
    );
    commit_all(dir.path());
    record_trace(dir.path());
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(a: u8) {}\nfn broken( {\n",
    );
    write_file(
        dir.path(),
        "src/ledger.rs",
        "pub fn post(a: u8) {}\nfn broken( {\n",
    );
    write_file(
        dir.path(),
        &format!(".vg/ontology/intent/{SPEC}.json"),
        "{ not json\n",
    );
    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    let lines = read_trace_section(&run.out);
    assert_eq!(lines.len(), 1, "{}", run.out);
    assert!(
        lines[0].starts_with(&format!("Drift\t{OTHER_SPEC}:M1\tsrc/ledger.rs\t")),
        "{}",
        lines[0]
    );
    assert_eq!(
        find_last_line(&run.out),
        "Trace layer: 2 links, 1 drift, 0 past, 1 unchecked"
    );
}
