#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use vg_model::{IntentId, TraceLink};
use vg_store::{Sharing, Store};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-10-refund";
const OLD_SPEC: &str = "2026-11-01-refund";
const FILE: &str = "src/refund.rs";
const SOURCE: &str = "pub struct Refund {\n    pub amount: u8,\n}\n\npub const LIMIT: u8 = 3;\n\npub fn validate(refund: &Refund) -> bool {\n    refund.amount <= LIMIT\n}\n";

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

fn run_why(project: &Path, target: &str) -> String {
    let run = run_vg(project, &["why", target]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    run.out
}

fn git(dir: &Path, args: &[&str]) -> String {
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
    let path = project.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn commit_all(project: &Path, message: &str) -> String {
    git(project, &["add", "-A"]);
    git(project, &["commit", "-q", "--allow-empty", "-m", message]);
    git(project, &["rev-parse", "HEAD"])
}

fn make_block(spec: &str, id: &str, fields: &[(&str, &str)]) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": format!("title of {id} in {spec}"),
        "text": format!("body of {id}"),
        "file": format!("docs/specs/{spec}/spec.html"),
        "line": 5,
        "hash": "0a1b2c3d",
        "fields": fields
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value, "line": 6 }))
            .collect::<Vec<_>>(),
    })
}

fn import(project: &Path, spec: &str, blocks: Vec<Value>, work: Value) {
    let export = json!({
        "format": 1,
        "spec": spec,
        "file": format!("docs/specs/{spec}/spec.html"),
        "blocks": blocks,
        "work": work,
    });
    let input = project.join("export.json");
    fs::write(&input, export.to_string()).unwrap();
    let run = run_vg(project, &["intent", "import", &input.display().to_string()]);
    fs::remove_file(&input).unwrap();
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
}

fn import_the_specs(project: &Path) {
    import(
        project,
        OLD_SPEC,
        vec![
            make_block(OLD_SPEC, "I1", &[("by", "assumption (old limit)")]),
            make_block(OLD_SPEC, "D4", &[("by", "assumption"), ("replaces", "D9")]),
            make_block(OLD_SPEC, "D9", &[("by", "person")]),
        ],
        json!([{ "items": ["I1", "D4"], "files": [FILE, "src/gone.rs"] }]),
    );
    import(
        project,
        SPEC,
        vec![
            make_block(SPEC, "I1", &[("by", "person (2026-12-09 keep the limit)")]),
            make_block(SPEC, "I2", &[("by", "person")]),
            make_block(SPEC, "I3", &[("by", "person")]),
            make_block(SPEC, "I4", &[("by", "person")]),
            make_block(
                SPEC,
                "D2",
                &[
                    ("by", "person (2026-12-10 one check)"),
                    ("status", "decided"),
                    ("replaces", "2026-11-01-refund:D4"),
                ],
            ),
            make_block(SPEC, "D3", &[("by", "assumption")]),
            make_block(
                SPEC,
                "M1",
                &[
                    ("from", "Refund"),
                    ("rel", "uses"),
                    ("to", "Limit"),
                    ("at", "src/refund.rs#validate"),
                ],
            ),
            make_block(SPEC, "M2", &[("at", "src/refund.rs#Refund")]),
        ],
        json!([{ "items": ["I1", "I2", "I3", "I4", "D2", "D3"], "files": [FILE] }]),
    );
}

fn make_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), FILE, SOURCE);
    dir
}

fn make_project() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(Sharing::Team).unwrap();
    write_file(dir.path(), FILE, SOURCE);
    let commit = commit_all(dir.path(), "add the refund check");
    import_the_specs(dir.path());
    (dir, commit)
}

fn read_folder(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn find_at(out: &str, wanted: &str) -> usize {
    out.find(wanted)
        .unwrap_or_else(|| panic!("{wanted:?} is not in:\n{out}"))
}

fn has_a_line_number(out: &str) -> bool {
    let letters: Vec<char> = out.chars().collect();
    letters
        .windows(2)
        .any(|pair| pair[0] == ':' && pair[1].is_ascii_digit())
        || out.to_lowercase().contains("line ")
}

fn write_the_trace(project: &Path, spec: &str, block: &str, commit: &str) {
    let link = TraceLink {
        item: IntentId::make(spec, block).unwrap(),
        place: FILE.to_owned(),
        file: FILE.to_owned(),
        evidence_line: "pub const LIMIT: u8 = 3;".to_owned(),
        commit: commit.to_owned(),
        target_hash: String::new(),
    };
    Store::open(project)
        .write_traces(&BTreeMap::from([(spec.to_owned(), vec![link])]))
        .unwrap();
}

#[test]
fn a13_a_file_prints_its_invariants_decisions_and_relations_and_writes_nothing() {
    let (dir, _) = make_project();
    fs::remove_file(dir.path().join(".vg/config.toml")).unwrap();
    let before = read_folder(&dir.path().join(".vg"));
    let out = run_why(dir.path(), FILE);
    assert_eq!(
        out,
        "Invariants\n\
         - I1 (2026-12-10-refund): title of I1 in 2026-12-10-refund\n  \
           by: person (2026-12-09 keep the limit)\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         - I2 (2026-12-10-refund): title of I2 in 2026-12-10-refund\n  \
           by: person\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         - I3 (2026-12-10-refund): title of I3 in 2026-12-10-refund\n  \
           by: person\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         - I4 (2026-12-10-refund): title of I4 in 2026-12-10-refund\n  \
           by: person\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         - I1 (2026-11-01-refund): title of I1 in 2026-11-01-refund\n  \
           by: assumption (old limit)\n  \
           source: docs/specs/2026-11-01-refund/spec.html\n\
         Decisions\n\
         - D2 (2026-12-10-refund): title of D2 in 2026-12-10-refund\n  \
           by: person (2026-12-10 one check)\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n  \
           replaces: D4 (2026-11-01-refund): title of D4 in 2026-11-01-refund\n  \
           replaces: D9 (2026-11-01-refund): title of D9 in 2026-11-01-refund\n\
         - D3 (2026-12-10-refund): title of D3 in 2026-12-10-refund\n  \
           by: assumption\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         Design relations\n\
         - M1 (2026-12-10-refund): title of M1 in 2026-12-10-refund\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n\
         - M2 (2026-12-10-refund): title of M2 in 2026-12-10-refund\n  \
           source: docs/specs/2026-12-10-refund/spec.html\n"
    );
    assert!(!has_a_line_number(&out), "{out}");
    assert_eq!(run_why(dir.path(), FILE), out);
    let absolute = dir.path().join(FILE).display().to_string();
    assert_eq!(run_why(dir.path(), &absolute), out);
    assert!(run_why(dir.path(), &format!("{FILE}:8")).starts_with("Definition: validate\n"));
    assert_eq!(read_folder(&dir.path().join(".vg")), before);
}

#[test]
fn a13_a_file_with_nothing_prints_one_line_and_ends_with_0() {
    let (dir, _) = make_project();
    let run = run_vg(dir.path(), &["why", "src/none.rs"]);
    assert_eq!(run.code, Some(0), "{}", run.err);
    assert_eq!(run.out, "No approved spec item is tied to src/none.rs\n");
    assert_eq!(
        run_why(dir.path(), "README.md:1"),
        "Cannot read README.md\nNo approved spec item is tied to README.md\n"
    );
}

#[test]
fn a14_a_line_prints_its_definition_and_commit_and_the_items_closest_to_them_first() {
    let (dir, commit) = make_project();
    let out = run_why(dir.path(), &format!("{FILE}:8"));
    let short = &commit[..7];
    assert!(
        out.starts_with(&format!(
            "Definition: validate\nCommit: {short} add the refund check\n\nPromises of this line\nDesign relations\n- M1 (2026-12-10-refund): title of M1 in 2026-12-10-refund\n  source: docs/specs/2026-12-10-refund/spec.html\n\nOther promises of this file\nInvariants\n- I1 (2026-12-10-refund)"
        )),
        "{out}"
    );
    assert_eq!(out.matches("- M1 (").count(), 1, "{out}");
    assert!(find_at(&out, "- M2 (") > find_at(&out, "Other promises of this file"));
    assert!(!has_a_line_number(&out), "{out}");
    write_the_trace(dir.path(), OLD_SPEC, "I1", &commit);
    let out = run_why(dir.path(), &format!("{FILE}:8"));
    let other = find_at(&out, "Other promises of this file");
    assert!(find_at(&out, "- I1 (2026-11-01-refund)") < other, "{out}");
    assert!(find_at(&out, "- M1 (2026-12-10-refund)") < other, "{out}");
    assert!(find_at(&out, "- I1 (2026-12-10-refund)") > other, "{out}");
    assert!(
        find_at(
            &out,
            "Promises of this line\nInvariants\n- I1 (2026-11-01-refund)"
        ) < other,
        "{out}"
    );
    let out = run_why(dir.path(), &format!("{FILE}:2"));
    assert!(
        out.starts_with(&format!(
            "Definition: Refund > amount\nCommit: {short} add the refund check\n\nPromises of this line\nInvariants\n- I1 (2026-11-01-refund)"
        )),
        "{out}"
    );
    assert!(find_at(&out, "- M2 (") < find_at(&out, "Other promises of this file"));
}

#[test]
fn a14_a_line_outside_any_definition_or_not_committed_drops_only_its_own_line() {
    let (dir, commit) = make_project();
    let short = &commit[..7];
    let out = run_why(dir.path(), &format!("{FILE}:4"));
    assert!(
        out.starts_with(&format!(
            "Commit: {short} add the refund check\n\nOther promises of this file\nInvariants\n"
        )),
        "{out}"
    );
    assert!(!out.contains("Definition:"), "{out}");
    assert!(!out.contains("Promises of this line"), "{out}");
    assert_eq!(out.matches("\n- ").count(), 9, "{out}");
    write_file(
        dir.path(),
        FILE,
        &format!("{SOURCE}\npub fn settle() -> u8 {{\n    LIMIT\n}}\n"),
    );
    let out = run_why(dir.path(), &format!("{FILE}:12"));
    assert!(
        out.starts_with("Definition: settle\n\nOther promises of this file\nInvariants\n"),
        "{out}"
    );
    assert!(!out.contains("Commit:"), "{out}");
    assert_eq!(out.matches("\n- ").count(), 9, "{out}");
}

#[test]
fn a14_a_line_past_the_end_or_a_file_that_cannot_be_read_says_so_and_prints_the_file() {
    let (dir, _) = make_project();
    let whole = run_why(dir.path(), FILE);
    let run = run_vg(dir.path(), &["why", &format!("{FILE}:99")]);
    assert_eq!(run.code, Some(0), "{}", run.err);
    assert_eq!(
        run.out,
        format!("Line 99 is past the end of {FILE}\n{whole}")
    );
    let run = run_vg(dir.path(), &["why", "src/gone.rs:3"]);
    assert_eq!(run.code, Some(0), "{}", run.err);
    assert_eq!(
        run.out,
        "Cannot read src/gone.rs\nInvariants\n- I1 (2026-11-01-refund): title of I1 in 2026-11-01-refund\n  by: assumption (old limit)\n  source: docs/specs/2026-11-01-refund/spec.html\n"
    );
}

#[test]
fn a14_a_folder_without_git_drops_the_commit_and_keeps_the_rest() {
    let dir = make_folder();
    import_the_specs(dir.path());
    let run = run_vg(dir.path(), &["why", &format!("{FILE}:8")]);
    assert_eq!(run.code, Some(0), "{}", run.err);
    assert!(
        run.out.starts_with(
            "Definition: validate\n\nPromises of this line\nDesign relations\n- M1 (2026-12-10-refund)"
        ),
        "{}",
        run.out
    );
    assert!(!run.out.contains("Commit:"), "{}", run.out);
    assert!(
        run.out
            .contains("\nOther promises of this file\nInvariants\n")
    );
}
