#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::{Command, Output};

fn run_git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

fn run_vg(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .arg("--project")
        .arg(dir)
        .env("VG_PERSONAL_DIR", dir.join("none"))
        .output()
        .unwrap()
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

fn push_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    push_varint(out, (u64::from(field) << 3) | 2);
    push_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn push_string_field(out: &mut Vec<u8>, field: u32, text: &str) {
    push_bytes_field(out, field, text.as_bytes());
}

fn push_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    push_varint(out, u64::from(field) << 3);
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

fn encode_index(documents: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for document in documents {
        push_bytes_field(&mut out, 2, document);
    }
    out
}

fn create_scip_repo(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vg-scip-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join(".vg/ontology/intent")).unwrap();
    std::fs::write(dir.join(".vg/ontology/format"), "2\n").unwrap();
    std::fs::write(
        dir.join(".vg/ontology/frame.toml"),
        "[[kinds]]\nid = \"verify-layer\"\nlabel = \"Verify layer\"\ndescription = \"Verify layer\"\n\n[[kinds]]\nid = \"build-layer\"\nlabel = \"Build layer\"\ndescription = \"Build layer\"\n\n[[relations]]\nid = \"depends-on\"\npredicate = \"depends on\"\nfrom = \"verify-layer\"\nto = \"build-layer\"\nforbidden = true\ndescription = \"Verify must not call build\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(".vg/ontology/entities.jsonl"),
        "{\"id\":\"verify\",\"label\":\"verify\",\"aliases\":[],\"kinds\":[\"verify-layer\"],\"anchors\":[\"src/verify.rs\"],\"evidence\":{\"source\":{\"kind\":\"document\",\"path\":\"README.md\"},\"quote\":\"verify\"}}\n{\"id\":\"build\",\"label\":\"build\",\"aliases\":[],\"kinds\":[\"build-layer\"],\"anchors\":[\"src/build.rs\"],\"evidence\":{\"source\":{\"kind\":\"document\",\"path\":\"README.md\"},\"quote\":\"build\"}}\n",
    )
    .unwrap();
    std::fs::write(dir.join(".vg/ontology/facts.jsonl"), "").unwrap();
    std::fs::write(dir.join(".vg/ontology/rules.jsonl"), "").unwrap();
    std::fs::write(dir.join("README.md"), "verify and build\n").unwrap();
    std::fs::write(
        dir.join(".vg/ontology/intent/2026-12-15-scip.json"),
        r#"{
  "format": 1,
  "spec": "2026-12-15-scip",
  "file": "docs/scip.md",
  "blocks": [
    {
      "id": "M1",
      "kind": "M",
      "title": "caller calls store",
      "text": "caller calls store",
      "file": "docs/scip.md",
      "line": 1,
      "hash": "00000001",
      "fields": [
        { "name": "from", "value": "caller", "line": 2 },
        { "name": "rel", "value": "calls", "line": 3 },
        { "name": "to", "value": "store", "line": 4 },
        { "name": "at", "value": "src/caller.rs", "line": 5 }
      ]
    },
    {
      "id": "M2",
      "kind": "M",
      "title": "store owns store",
      "text": "store owns store",
      "file": "docs/scip.md",
      "line": 6,
      "hash": "00000002",
      "fields": [
        { "name": "from", "value": "store", "line": 7 },
        { "name": "rel", "value": "owns", "line": 8 },
        { "name": "to", "value": "store", "line": 9 },
        { "name": "at", "value": "src/store.rs", "line": 10 }
      ]
    },
    {
      "id": "M3",
      "kind": "M",
      "title": "verify reads store",
      "text": "verify reads store",
      "file": "docs/scip.md",
      "line": 11,
      "hash": "00000003",
      "fields": [
        { "name": "from", "value": "verify", "line": 12 },
        { "name": "rel", "value": "reads", "line": 13 },
        { "name": "to", "value": "store", "line": 14 },
        { "name": "at", "value": "src/verify.rs", "line": 15 }
      ]
    },
    {
      "id": "M4",
      "kind": "M",
      "title": "build writes store",
      "text": "build writes store",
      "file": "docs/scip.md",
      "line": 16,
      "hash": "00000004",
      "fields": [
        { "name": "from", "value": "build", "line": 17 },
        { "name": "rel", "value": "writes", "line": 18 },
        { "name": "to", "value": "store", "line": 19 },
        { "name": "at", "value": "src/build.rs", "line": 20 }
      ]
    }
  ]
}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/caller.rs"),
        "pub fn run(store: &impl std::fmt::Debug) {\n    let _ = store.read_intent_layer();\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/store.rs"),
        "pub struct Store;\nimpl Store {\n    pub fn read_intent_layer(&self) {}\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/verify.rs"), "pub fn check() {}\n").unwrap();
    std::fs::write(
        dir.join("src/build.rs"),
        "pub struct Builder;\nimpl Builder {\n    pub fn run_build(&self) {}\n}\n",
    )
    .unwrap();
    run_git(&dir, &["init", "-b", "main"]);
    run_git(&dir, &["config", "user.email", "test@example.com"]);
    run_git(&dir, &["config", "user.name", "Test"]);
    run_git(&dir, &["add", "."]);
    run_git(&dir, &["commit", "-m", "initial"]);
    dir
}

#[test]
fn verify_auto_detects_scip_and_rejects_corrupt_explicit_scip() {
    let dir = create_scip_repo("auto");

    let without_scip = run_vg(&dir, &["verify"]);
    let stdout = String::from_utf8_lossy(&without_scip.stdout);
    let stderr = String::from_utf8_lossy(&without_scip.stderr);
    assert!(
        without_scip.status.success(),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("Unchecked\t2026-12-15-scip:M1"),
        "stdout:\n{stdout}"
    );

    let sym = "rust-analyzer cargo app 0.1.0 Store#read_intent_layer().";
    let scip_bytes = encode_index(&[
        encode_document("src/caller.rs", &[encode_occurrence(1, sym, 0)]),
        encode_document("src/store.rs", &[encode_occurrence(2, sym, 1)]),
    ]);
    std::fs::create_dir_all(dir.join(".vg/cache")).unwrap();
    std::fs::write(dir.join(".vg/cache/index.scip"), &scip_bytes).unwrap();

    let with_auto = run_vg(&dir, &["verify"]);
    assert!(with_auto.status.success());
    let auto_stdout = String::from_utf8_lossy(&with_auto.stdout);
    assert!(auto_stdout.contains(
        "Convergence\t2026-12-15-scip:M1\tsrc/caller.rs\tlet _ = store.read_intent_layer();"
    ));

    let bad_path = dir.join("bad.scip");
    std::fs::write(&bad_path, [0x00]).unwrap();
    let bad_explicit = run_vg(&dir, &["verify", "--scip", bad_path.to_str().unwrap()]);
    assert!(!bad_explicit.status.success());
    let bad_stderr = String::from_utf8_lossy(&bad_explicit.stderr);
    assert!(bad_stderr.contains("not a valid SCIP index"));

    std::fs::write(dir.join(".vg/cache/index.scip"), [0x00]).unwrap();
    let corrupt_auto = run_vg(&dir, &["verify"]);
    assert!(corrupt_auto.status.success());
    let corrupt_stderr = String::from_utf8_lossy(&corrupt_auto.stderr);
    assert!(corrupt_stderr.contains("warning: ignoring unreadable SCIP index"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_with_scip_fails_on_forbidden_indirect_call() {
    let dir = create_scip_repo("forbidden");
    std::fs::write(
        dir.join("src/verify.rs"),
        "pub fn check(builder: &impl std::fmt::Debug) {\n    let _ = builder.run_build();\n}\n",
    )
    .unwrap();

    let build_sym = "rust-analyzer cargo app 0.1.0 Builder#run_build().";
    let scip_bytes = encode_index(&[
        encode_document("src/verify.rs", &[encode_occurrence(1, build_sym, 0)]),
        encode_document("src/build.rs", &[encode_occurrence(2, build_sym, 1)]),
    ]);
    let scip_path = dir.join("custom.scip");
    std::fs::write(&scip_path, &scip_bytes).unwrap();

    let output = run_vg(&dir, &["verify", "--scip", scip_path.to_str().unwrap()]);
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains(
            "Forbidden link\tconcepts:verify -> build\tsrc/verify.rs\tlet _ = builder.run_build();"
        ),
        "stdout:\n{stdout}\nstderr:\n{stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
