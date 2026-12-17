#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use vg_model::trace::write_trace_lines;
use vg_model::{IntentId, TraceLink};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-14-refund";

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
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        code: output.status.code(),
    }
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn write_file(project: &Path, path: &str, text: &str) {
    let full = project.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn commit_all(project: &Path) -> String {
    run_git(project, &["add", "-A"]);
    run_git(project, &["commit", "-q", "--allow-empty", "-m", "step"]);
    run_git(project, &["rev-parse", "HEAD"])
}

fn make_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), "README.md", "refunds\n");
    commit_all(dir.path());
    dir
}

fn make_block(id: &str, kind: &str, title: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": kind,
        "title": title,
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

fn import_blocks(project: &Path, blocks: Vec<Value>) {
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

fn read_trace_section(out: &str) -> Vec<&str> {
    out.split("## Trace layer")
        .nth(1)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains('\t'))
        .collect()
}

fn find_last_line(out: &str) -> &str {
    out.lines().rfind(|line| !line.trim().is_empty()).unwrap()
}

#[test]
fn verify_converges_through_multi_hop_rust_and_ts_barrels_and_survives_cycles() {
    let dir = make_project();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod api;\npub mod mid;\npub mod order;\npub mod refund;\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::api::PayReq;\n\npub struct Order {\n    pub req: PayReq,\n}\n",
    );
    write_file(
        dir.path(),
        "src/api.rs",
        "pub use crate::mid::MiddleReq as PayReq;\n",
    );
    write_file(
        dir.path(),
        "src/mid.rs",
        "pub use crate::refund::RefundRequest as MiddleReq;\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest {\n    pub amount: u64,\n}\n",
    );
    write_file(
        dir.path(),
        "web/order.ts",
        "import { PayReq } from \"./barrel\";\n\nexport class WebOrder {\n  req!: PayReq;\n}\n",
    );
    write_file(dir.path(), "web/barrel.ts", "export * from \"./inner\";\n");
    write_file(
        dir.path(),
        "web/inner.ts",
        "export { RefundRequest as PayReq } from \"./refund\";\n",
    );
    write_file(
        dir.path(),
        "web/refund.ts",
        "export interface RefundRequest {\n  amount: number;\n}\n",
    );
    write_file(
        dir.path(),
        "web/cycle_a.ts",
        "export * from \"./cycle_b\";\n",
    );
    write_file(
        dir.path(),
        "web/cycle_b.ts",
        "export * from \"./cycle_a\";\n",
    );
    write_file(
        dir.path(),
        "web/orphan.ts",
        "import { Missing } from \"./cycle_a\";\nexport class Orphan {}\n",
    );
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "주문: src/order.rs\n환불: src/refund.rs\n웹주문: web/order.ts\n웹환불: web/refund.ts\n고아: web/orphan.ts\n",
    );
    import_blocks(
        dir.path(),
        vec![
            make_block(
                "M1",
                "M",
                "주문 uses 환불",
                &[
                    ("from", "주문"),
                    ("rel", "uses"),
                    ("to", "환불"),
                    ("at", "src/order.rs#Order"),
                ],
            ),
            make_block(
                "M2",
                "M",
                "웹주문 uses 웹환불",
                &[
                    ("from", "웹주문"),
                    ("rel", "uses"),
                    ("to", "웹환불"),
                    ("at", "web/order.ts#WebOrder"),
                ],
            ),
            make_block(
                "M3",
                "M",
                "고아 uses 웹환불",
                &[
                    ("from", "고아"),
                    ("rel", "uses"),
                    ("to", "웹환불"),
                    ("at", "web/orphan.ts#Orphan"),
                ],
            ),
        ],
    );
    commit_all(dir.path());

    let run = run_vg(dir.path(), &["verify"]);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(
        run.out.contains(&format!(
            "Convergence\t{SPEC}:M1\tsrc/order.rs\tuse crate::api::PayReq; via src/api.rs -> src/mid.rs"
        )),
        "{}",
        run.out
    );
    assert!(
        run.out.contains(&format!(
            "Convergence\t{SPEC}:M2\tweb/order.ts\timport {{ PayReq }} from \"./barrel\"; via web/barrel.ts -> web/inner.ts"
        )),
        "{}",
        run.out
    );
    assert!(
        run.out
            .contains(&format!("Absence\t{SPEC}:M3\tweb/orphan.ts")),
        "{}",
        run.out
    );
}

#[test]
fn verify_ast_drift_keeps_refactored_code_alive_and_detects_real_drift() {
    let dir = make_project();
    write_file(
        dir.path(),
        "Cargo.toml",
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(
        dir.path(),
        "src/lib.rs",
        "pub mod order;\npub mod refund;\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest;\n\npub fn validate(amount: u64) -> bool {\n    amount > 0\n}\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::refund::RefundRequest;\n\npub struct Order;\n\npub fn submit(r: RefundRequest) -> bool {\n    let _ = r;\n    true\n}\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "#[test]\nfn i1_refund_positive() {\n    assert!(refund_positive());\n}\n",
    );
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "주문: src/order.rs\n환불: src/refund.rs\n",
    );
    import_blocks(
        dir.path(),
        vec![
            make_block(
                "D1",
                "D",
                "validate refund",
                &[("at", "src/refund.rs#validate")],
            ),
            make_block("I1", "I", "refund positive", &[]),
            make_block(
                "A1",
                "A",
                "positive test",
                &[("covers", "I1"), ("check", "tests/refund.rs")],
            ),
            make_block(
                "M1",
                "M",
                "주문 uses 환불",
                &[
                    ("from", "주문"),
                    ("rel", "uses"),
                    ("to", "환불"),
                    ("at", "src/order.rs#Order"),
                ],
            ),
        ],
    );
    commit_all(dir.path());
    let record = run_vg(dir.path(), &["trace", "record"]);
    assert_eq!(record.code, Some(0), "{}{}", record.out, record.err);

    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest;\n\npub fn validate(\n    total_cents: u128,\n) -> bool {\n    total_cents > 0\n}\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "use crate::refund::{\n    RefundRequest,\n};\n\npub struct Order;\n\npub fn submit(\n    req: RefundRequest,\n) -> bool {\n    let _ = req;\n    true\n}\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "#[test]\nasync fn i1_refund_positive() {\n    assert!(refund_positive());\n}\n",
    );

    let alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(alive.code, Some(0), "{}{}", alive.out, alive.err);
    assert!(read_trace_section(&alive.out).is_empty(), "{}", alive.out);
    assert_eq!(
        find_last_line(&alive.out),
        "Trace layer: 4 links, 0 drift, 0 past, 0 unchecked"
    );

    write_file(
        dir.path(),
        "src/refund.rs",
        "pub struct RefundRequest;\n\npub fn validate_renamed(total_cents: u128) -> bool {\n    total_cents > 0\n}\n",
    );
    write_file(
        dir.path(),
        "src/order.rs",
        "pub struct Order;\n\npub fn submit() -> bool {\n    true\n}\n",
    );
    write_file(
        dir.path(),
        "tests/refund.rs",
        "#[test]\nfn other_test() {\n    assert!(refund_positive());\n}\n",
    );

    let drifted = run_vg(dir.path(), &["verify"]);
    assert_eq!(drifted.code, Some(1), "{}{}", drifted.out, drifted.err);
    let lines = read_trace_section(&drifted.out);
    assert_eq!(lines.len(), 3, "{}", drifted.out);
    assert_eq!(
        find_last_line(&drifted.out),
        "Trace layer: 4 links, 3 drift, 0 past, 0 unchecked"
    );
}

#[test]
fn verify_falls_back_to_line_comparison_for_unsupported_language_trace_links() {
    let dir = make_project();
    write_file(
        dir.path(),
        "src/Refund.kt",
        "fun validate(amount: Int) {}\n",
    );
    import_blocks(
        dir.path(),
        vec![make_block(
            "D1",
            "D",
            "kotlin refund",
            &[("at", "src/Refund.kt#validate")],
        )],
    );
    let commit = commit_all(dir.path());
    write_file(
        dir.path(),
        &format!(".vg/ontology/trace/{SPEC}.jsonl"),
        &write_trace_lines(&[TraceLink {
            item: IntentId::make(SPEC, "D1").unwrap(),
            place: "src/Refund.kt#validate".to_owned(),
            file: "src/Refund.kt".to_owned(),
            evidence_line: "fun validate(amount: Int) {}".to_owned(),
            commit,
            target_hash: String::new(),
        }]),
    );

    let alive = run_vg(dir.path(), &["verify"]);
    assert_eq!(alive.code, Some(0), "{}{}", alive.out, alive.err);
    assert_eq!(
        find_last_line(&alive.out),
        "Trace layer: 1 links, 0 drift, 0 past, 0 unchecked"
    );

    write_file(
        dir.path(),
        "src/Refund.kt",
        "fun validate(amount: Long) {}\n",
    );
    let drifted = run_vg(dir.path(), &["verify"]);
    assert_eq!(drifted.code, Some(0), "{}{}", drifted.out, drifted.err);
    let lines = read_trace_section(&drifted.out);
    assert_eq!(lines.len(), 1, "{}", drifted.out);
    assert_eq!(
        find_last_line(&drifted.out),
        "Trace layer: 1 links, 1 drift, 0 past, 0 unchecked"
    );
}
