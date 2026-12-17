#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const SPEC: &str = "2026-12-10-refund";

fn put_fake_claude_first_on_path() -> std::ffi::OsString {
    static PATH: std::sync::OnceLock<std::ffi::OsString> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fake-claude-links");
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("claude");
        if !script.exists() {
            let temp = folder.join(format!("claude.{}", std::process::id()));
            std::fs::write(&temp, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
            std::fs::rename(&temp, &script).unwrap();
        }
        let rest = std::env::var_os("PATH").unwrap_or_default();
        std::env::join_paths(std::iter::once(folder).chain(std::env::split_paths(&rest))).unwrap()
    })
    .clone()
}

fn run_vg(project: &Path, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vg"))
        .args(args)
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("PATH", put_fake_claude_first_on_path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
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
    String::from_utf8(output.stdout).unwrap()
}

fn write(dir: &Path, path: &str, text: &str) {
    let full = dir.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn make_block(id: &str, title: &str) -> Value {
    json!({
        "id": id,
        "kind": &id[..1],
        "title": title,
        "text": "body",
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "line": 5,
        "hash": "aa",
        "fields": [],
    })
}

fn import_spec(project: &Path, work: Value) {
    let export = json!({
        "format": 1,
        "spec": SPEC,
        "file": format!("docs/specs/{SPEC}/spec.html"),
        "blocks": [
            make_block("I3", "Refund never exceeds the payment"),
            make_block("D2", "Refunds go through the ledger"),
            make_block("M12", "Order has refund requests"),
        ],
        "work": work,
    });
    run_vg(project, &["intent", "import", "-"], &export.to_string());
}

fn make_repository() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    run_vg(dir.path(), &["init"], "");
    write(dir.path(), "src/unused.rs", "fn unused() {}\n");
    write(dir.path(), "README.md", "refunds\n");
    git(dir.path(), &["add", "src/unused.rs", "README.md"]);
    git(dir.path(), &["commit", "-q", "-m", "start"]);
    dir
}

fn open_file(project: &Path, session: &str, path: &str) -> String {
    run_vg(
        project,
        &["hook", "pre-tool"],
        &json!({
            "session_id": session,
            "cwd": project,
            "tool_name": "Read",
            "tool_input": { "file_path": path },
        })
        .to_string(),
    )
}

fn start_session(project: &Path) {
    run_vg(
        project,
        &["hook", "session-start"],
        &json!({ "session_id": "start", "cwd": project }).to_string(),
    );
}

fn settle_session(project: &Path) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let status =
            std::fs::read_to_string(project.join(".vg/cache/trace-status")).unwrap_or_default();
        if status.contains("state done\n") {
            break;
        }
        assert!(
            std::time::Instant::now() < until,
            "the recorder never finished: {status}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let notice = open_file(project, "settle", "README.md");
    assert!(notice.contains("trace recording finished"), "{notice}");
}

fn make_work_record_repository() -> tempfile::TempDir {
    let dir = make_repository();
    import_spec(
        dir.path(),
        json!([{ "items": ["I3", "D2", "M12"], "files": ["src/refund.rs", "./src/unused.rs"] }]),
    );
    write(dir.path(), "src/refund.rs", "fn validate() {}\n");
    git(dir.path(), &["add", "src/refund.rs"]);
    git(dir.path(), &["add", "-f", ".vg/ontology/intent"]);
    git(dir.path(), &["commit", "-q", "-m", "refunds"]);
    dir
}

#[test]
fn a_work_record_links_its_invariants_and_decisions_to_the_files_that_changed() {
    let dir = make_work_record_repository();
    start_session(dir.path());
    settle_session(dir.path());
    let out = open_file(dir.path(), "w1", "src/refund.rs");
    let invariant = out.find(&format!("invariant I3 ({SPEC})"));
    let decision = out.find(&format!("decision D2 ({SPEC})"));
    assert!(invariant.is_some() && decision.is_some(), "{out}");
    assert!(invariant < decision, "{out}");
    assert!(!out.contains("M12"), "{out}");
    let unused = open_file(dir.path(), "w1", "src/unused.rs");
    assert!(!unused.contains("Approved spec items"), "{unused}");
    assert_eq!(git(dir.path(), &["status", "--short"]), "");

    std::fs::remove_dir_all(dir.path().join(".vg/cache")).unwrap();
    assert_eq!(open_file(dir.path(), "w2", "src/refund.rs"), out);
    start_session(dir.path());
    settle_session(dir.path());
    assert_eq!(open_file(dir.path(), "w3", "src/refund.rs"), out);
}

#[test]
fn an_implements_line_links_the_files_of_its_own_commit() {
    let dir = make_repository();
    import_spec(dir.path(), json!([]));
    git(dir.path(), &["switch", "-q", "-c", "feature"]);
    write(dir.path(), "src/pay.rs", "fn pay() {}\n");
    git(dir.path(), &["add", "src/pay.rs"]);
    git(
        dir.path(),
        &[
            "commit",
            "-q",
            "-m",
            &format!("pay\n\nImplements: {SPEC}:I3, {SPEC}:I99"),
        ],
    );
    write(dir.path(), "src/other.rs", "fn other() {}\n");
    git(dir.path(), &["add", "src/other.rs"]);
    git(dir.path(), &["commit", "-q", "-m", "other"]);
    git(dir.path(), &["switch", "-q", "main"]);
    git(
        dir.path(),
        &["merge", "-q", "--no-ff", "-m", "merge feature", "feature"],
    );
    start_session(dir.path());
    let out = open_file(dir.path(), "t1", "src/pay.rs");
    assert!(out.contains(&format!("invariant I3 ({SPEC})")), "{out}");
    assert!(!out.contains("I99"), "{out}");
    let other = open_file(dir.path(), "t1", "src/other.rs");
    assert!(!other.contains("Approved spec items"), "{other}");
}

#[test]
fn a_squashed_implements_line_links_the_files_of_the_squash_commit() {
    let dir = make_repository();
    import_spec(dir.path(), json!([]));
    write(dir.path(), "src/pay.rs", "fn pay() {}\n");
    git(dir.path(), &["add", "src/pay.rs"]);
    git(
        dir.path(),
        &[
            "commit",
            "-q",
            "-m",
            &format!("pay (#3)\n\nImplements: {SPEC}:D2"),
        ],
    );
    start_session(dir.path());
    let out = open_file(dir.path(), "q1", "src/pay.rs");
    assert!(out.contains(&format!("decision D2 ({SPEC})")), "{out}");
}

#[test]
fn a_renamed_file_keeps_its_links_and_a_removed_file_drops_them() {
    let dir = make_work_record_repository();
    start_session(dir.path());
    std::fs::create_dir_all(dir.path().join("src/refunds")).unwrap();
    git(dir.path(), &["mv", "src/refund.rs", "src/refunds/mod.rs"]);
    git(dir.path(), &["commit", "-q", "-m", "move refunds"]);
    let moved = open_file(dir.path(), "r1", "src/refunds/mod.rs");
    assert!(moved.contains(&format!("invariant I3 ({SPEC})")), "{moved}");
    let old = open_file(dir.path(), "r1", "src/refund.rs");
    assert!(!old.contains("Approved spec items"), "{old}");

    git(dir.path(), &["rm", "-q", "src/refunds/mod.rs"]);
    git(dir.path(), &["commit", "-q", "-m", "drop refunds"]);
    let gone = open_file(dir.path(), "r2", "src/refunds/mod.rs");
    assert!(!gone.contains("Approved spec items"), "{gone}");
    let cache = std::fs::read_to_string(dir.path().join(".vg/cache/intent-links")).unwrap();
    assert!(!cache.contains("src/refund"), "{cache}");
}

#[test]
fn without_a_default_branch_only_code_locations_are_told() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "trunk"]);
    run_vg(dir.path(), &["init"], "");
    import_spec(dir.path(), json!([]));
    write(dir.path(), "src/pay.rs", "fn pay() {}\n");
    git(dir.path(), &["add", "src/pay.rs"]);
    git(
        dir.path(),
        &[
            "commit",
            "-q",
            "-m",
            &format!("pay\n\nImplements: {SPEC}:I3"),
        ],
    );
    start_session(dir.path());
    let out = open_file(dir.path(), "b1", "src/pay.rs");
    assert!(!out.contains("Approved spec items"), "{out}");
    assert!(!dir.path().join(".vg/cache/intent-links").exists());
}

fn read_record_branch(project: &Path) -> Option<String> {
    vg_store::Store::open(project)
        .read_config()
        .unwrap()
        .trace
        .branch
}

#[test]
fn setup_writes_the_named_branch_and_a_later_setup_keeps_it() {
    let dir = make_repository();
    let out = run_vg(dir.path(), &["setup", "--branch", "release"], "");
    assert!(out.contains("record branch: release"), "{out}");
    assert_eq!(read_record_branch(dir.path()).as_deref(), Some("release"));
    let again = run_vg(dir.path(), &["setup"], "");
    assert!(again.contains("record branch: release"), "{again}");
    assert_eq!(read_record_branch(dir.path()).as_deref(), Some("release"));
}

#[test]
fn setup_without_a_branch_writes_the_branch_it_finds() {
    let dir = make_repository();
    let out = run_vg(dir.path(), &["setup"], "");
    assert!(out.contains("record branch: main"), "{out}");
    assert_eq!(read_record_branch(dir.path()).as_deref(), Some("main"));
}

#[test]
fn setup_without_a_branch_to_find_writes_none_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "trunk"]);
    let out = run_vg(dir.path(), &["setup"], "");
    assert!(out.contains("vg setup --branch"), "{out}");
    assert_eq!(read_record_branch(dir.path()), None);
}

#[test]
fn a_commit_only_on_the_set_branch_is_linked_and_a_new_branch_rebuilds_the_links() {
    let dir = make_repository();
    import_spec(dir.path(), json!([]));
    git(dir.path(), &["switch", "-q", "-c", "release"]);
    write(dir.path(), "src/pay.rs", "fn pay() {}\n");
    git(dir.path(), &["add", "src/pay.rs"]);
    git(
        dir.path(),
        &[
            "commit",
            "-q",
            "-m",
            &format!("pay\n\nImplements: {SPEC}:I3"),
        ],
    );
    run_vg(dir.path(), &["setup", "--branch", "release"], "");
    start_session(dir.path());
    let out = open_file(dir.path(), "s1", "src/pay.rs");
    assert!(out.contains(&format!("invariant I3 ({SPEC})")), "{out}");
    let cache = std::fs::read_to_string(dir.path().join(".vg/cache/intent-links")).unwrap();
    assert!(
        cache.lines().next().unwrap().contains(" release "),
        "{cache}"
    );

    run_vg(dir.path(), &["setup", "--branch", "main"], "");
    assert_eq!(read_record_branch(dir.path()).as_deref(), Some("main"));
    let after = open_file(dir.path(), "s2", "src/pay.rs");
    assert!(!after.contains("Approved spec items"), "{after}");
    let cache = std::fs::read_to_string(dir.path().join(".vg/cache/intent-links")).unwrap();
    assert!(cache.lines().next().unwrap().contains(" main "), "{cache}");
    assert!(!cache.contains("src/pay.rs"), "{cache}");
}

#[test]
fn a_set_branch_that_git_does_not_have_leaves_the_links_alone() {
    let dir = make_repository();
    import_spec(dir.path(), json!([]));
    let out = run_vg(dir.path(), &["setup", "--branch", "nowhere"], "");
    assert!(out.contains("nowhere"), "{out}");
    assert_eq!(read_record_branch(dir.path()).as_deref(), Some("nowhere"));
    start_session(dir.path());
    open_file(dir.path(), "n1", "src/unused.rs");
    assert!(!dir.path().join(".vg/cache/intent-links").exists());
}
