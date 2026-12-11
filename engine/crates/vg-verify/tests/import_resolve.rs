#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use vg_store::read_concept_text;
use vg_verify::{
    AstGrepReader, DesignRelation, IntentFinding, IntentVerdict, check_design_relations,
};

const EXAMPLE_SUFFIX: &str = ".example";
const COMMIT: &str = "abc1234";

fn collect(folder: &Path, root: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(folder).expect("the folder is readable") {
        let path = entry.expect("the entry is readable").path();
        if path.is_dir() {
            collect(&path, root, files);
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("the file is under the example")
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(name) = relative.strip_suffix(EXAMPLE_SUFFIX) {
            files.insert(
                name.to_owned(),
                std::fs::read(&path).expect("the file is readable"),
            );
        }
    }
}

fn load_project(language: &str) -> BTreeMap<String, Vec<u8>> {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/import_resolve")
        .join(language);
    let mut files = BTreeMap::new();
    collect(&root, &root, &mut files);
    files
}

fn check(language: &str, map: &str, pairs: &[(&str, &str)]) -> Vec<IntentFinding> {
    let files = load_project(language);
    let paths: Vec<String> = files.keys().cloned().collect();
    let relations: Vec<DesignRelation> = pairs
        .iter()
        .enumerate()
        .map(|(at, (from, to))| DesignRelation {
            spec: String::from("s"),
            block: format!("M{}", at + 1),
            from: (*from).to_owned(),
            rel: String::from("uses"),
            to: (*to).to_owned(),
            places: Vec::new(),
        })
        .collect();
    let reader = AstGrepReader::load().expect("the outline rules of every built language load");
    let mut findings = check_design_relations(
        &relations,
        &read_concept_text(map),
        Some(&paths),
        &reader,
        |path: &Path| {
            files
                .get(&path.to_string_lossy().into_owned())
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        },
        COMMIT,
    );
    findings.retain(|finding| !finding.block.is_empty());
    findings.sort_by_key(|finding| finding.block[1..].parse::<usize>().unwrap_or_default());
    assert_eq!(findings.len(), pairs.len(), "{findings:?}");
    findings
}

fn assert_verdicts(findings: &[IntentFinding], wanted: &[IntentVerdict]) {
    let verdicts: Vec<IntentVerdict> = findings.iter().map(|finding| finding.verdict).collect();
    assert_eq!(verdicts, wanted, "{findings:#?}");
}

use IntentVerdict::{Absence, Convergence, Unchecked};

#[test]
fn a21_rust_imports_resolve_through_the_module_tree_and_workspace_crates() {
    let map = "주문: src/order.rs\n환불: src/refund.rs\n다른: src/other.rs\n같은 이름: src/same_name.rs\n묶음: src/glob.rs\n안쪽: src/nested/\n결제: crates/pay/\n결제 사용: src/uses_pay.rs\n깨짐: src/broken.rs\n변형: src/variant.rs\n";
    let findings = check(
        "rust",
        map,
        &[
            ("주문", "환불"),
            ("같은 이름", "환불"),
            ("같은 이름", "다른"),
            ("묶음", "환불"),
            ("안쪽", "환불"),
            ("결제 사용", "결제"),
            ("깨짐", "환불"),
            ("변형", "환불"),
        ],
    );
    assert_verdicts(
        &findings,
        &[
            Convergence,
            Absence,
            Convergence,
            Convergence,
            Convergence,
            Convergence,
            Unchecked,
            Convergence,
        ],
    );
    assert!(
        findings[6]
            .evidence
            .contains("crate::gone::Thing points to no file"),
        "{}",
        findings[6].evidence
    );
    assert_eq!(findings[0].evidence, "use crate::refund::RefundRequest;");
    assert_eq!(findings[2].evidence, "use crate::other::Error;");
}

#[test]
fn a21_typescript_imports_resolve_relative_paths_aliases_and_workspace_packages() {
    let map = "주문: src/order.ts\n환불: src/refund.ts\n별칭: src/alias.ts\n밖: src/outside.ts\n깨짐: src/broken.ts\n결제 사용: src/uses_pay.ts\n결제: packages/pay/\n";
    let findings = check(
        "typescript",
        map,
        &[
            ("주문", "환불"),
            ("별칭", "환불"),
            ("밖", "환불"),
            ("깨짐", "환불"),
            ("결제 사용", "결제"),
        ],
    );
    assert_verdicts(
        &findings,
        &[Convergence, Convergence, Absence, Unchecked, Convergence],
    );
    assert!(
        findings[3]
            .evidence
            .contains("the alias @/gone points to no file"),
        "{}",
        findings[3].evidence
    );
}

#[test]
fn a21_python_imports_resolve_in_source_roots_and_relative_packages() {
    let map = "주문: src/shop/order.py\n환불: src/shop/refund.py\n상대: src/shop/relative.py\n모듈: src/shop/module.py\n밖: src/shop/outside.py\n깨짐: src/shop/broken.py\n상대 깨짐: src/shop/broken_relative.py\n";
    let findings = check(
        "python",
        map,
        &[
            ("주문", "환불"),
            ("상대", "환불"),
            ("모듈", "환불"),
            ("밖", "환불"),
            ("깨짐", "환불"),
            ("상대 깨짐", "환불"),
        ],
    );
    assert_verdicts(
        &findings,
        &[
            Convergence,
            Convergence,
            Convergence,
            Absence,
            Unchecked,
            Unchecked,
        ],
    );
}

#[test]
fn a21_go_imports_resolve_through_the_module_path_to_a_package_folder() {
    let map = "주문: order/\n환불: refund/refund.go\n밖: outside/\n깨짐: broken/\n";
    let findings = check(
        "go",
        map,
        &[("주문", "환불"), ("밖", "환불"), ("깨짐", "환불")],
    );
    assert_verdicts(&findings, &[Convergence, Absence, Unchecked]);
    assert_eq!(findings[0].evidence, "\"example.com/shop/refund\"");
}

#[test]
fn a21_java_imports_resolve_by_package_path_not_by_class_name() {
    let map = "주문: src/main/java/shop/order/\n환불: src/main/java/shop/refund/\n다른: src/main/java/shop/other/\n같은 이름: src/main/java/shop/same/\n별표: src/main/java/shop/star/\n깨짐: src/main/java/shop/broken/\n";
    let findings = check(
        "java",
        map,
        &[
            ("주문", "환불"),
            ("같은 이름", "환불"),
            ("같은 이름", "다른"),
            ("별표", "환불"),
            ("깨짐", "환불"),
        ],
    );
    assert_verdicts(
        &findings,
        &[Convergence, Absence, Convergence, Convergence, Unchecked],
    );
}

#[test]
fn a21_dart_imports_resolve_package_uris_through_pubspec() {
    let map = "주문: lib/order.dart\n환불: lib/refund.dart\n상대: lib/relative.dart\n밖: lib/outside.dart\n깨짐: lib/broken.dart\n";
    let findings = check(
        "dart",
        map,
        &[
            ("주문", "환불"),
            ("상대", "환불"),
            ("밖", "환불"),
            ("깨짐", "환불"),
        ],
    );
    assert_verdicts(&findings, &[Convergence, Convergence, Absence, Unchecked]);
}
