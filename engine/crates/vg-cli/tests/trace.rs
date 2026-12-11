#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs::{self, File, OpenOptions};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use vg_model::TraceLink;
use vg_store::{Sharing, Store, read_trace_text};

const VG: &str = env!("CARGO_BIN_EXE_vg");
const SPEC: &str = "2026-12-11-refund";
const OTHER: &str = "2026-12-11-order";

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

fn at(id: &str, place: &str) -> Value {
    make_block(id, &[("at", place)])
}

fn import(project: &Path, spec: &str, blocks: Vec<Value>) {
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

fn make_project(sharing: Sharing) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    Store::open(dir.path()).init(sharing).unwrap();
    write_file(dir.path(), "README.md", "refunds\n");
    commit_all(dir.path(), "start");
    dir
}

fn make_team_project() -> tempfile::TempDir {
    make_project(Sharing::Team)
}

fn record(project: &Path) -> Run {
    run_vg(project, &["trace", "record"])
}

fn record_ok(project: &Path) -> String {
    let run = record(project);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    run.out
}

fn locate_trace(project: &Path, spec: &str) -> std::path::PathBuf {
    project
        .join(".vg/ontology/trace")
        .join(format!("{spec}.ttl"))
}

fn read_trace(project: &Path, spec: &str) -> Option<String> {
    fs::read_to_string(locate_trace(project, spec)).ok()
}

fn read_links(project: &Path, spec: &str) -> Vec<TraceLink> {
    read_trace(project, spec)
        .map(|text| read_trace_text(Path::new("trace.ttl"), &text).unwrap())
        .unwrap_or_default()
}

fn find_link<'a>(links: &'a [TraceLink], place: &str) -> &'a TraceLink {
    links
        .iter()
        .find(|link| link.place == place)
        .unwrap_or_else(|| panic!("no link for {place} in {links:?}"))
}

fn read_cache(project: &Path, name: &str) -> Option<String> {
    fs::read_to_string(project.join(".vg/cache").join(name)).ok()
}

fn assert_lines_are_in_their_commits(project: &Path, links: &[TraceLink]) {
    for link in links {
        let text = git(
            project,
            &["show", &format!("{}:{}", link.commit, link.file)],
        );
        assert!(
            text.lines().any(|line| line.trim() == link.evidence_line),
            "{link:?} not in\n{text}"
        );
    }
}

fn hold_lock(path: &Path) -> File {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .unwrap();
    file.lock().unwrap();
    file
}

#[test]
fn a2_work_branch_and_work_folder_are_not_recorded_until_the_merge_commit() {
    let dir = make_team_project();
    import(
        dir.path(),
        SPEC,
        vec![
            at("M1", "src/refund.rs#validate"),
            at("M2", "src/refund.rs#missing"),
        ],
    );
    write_file(dir.path(), ".vg/ontology/concepts", "환불: src/refund.rs\n");
    commit_all(dir.path(), "spec");
    git(dir.path(), &["switch", "-q", "-c", "feature"]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "refund");
    record_ok(dir.path());
    assert_eq!(read_trace(dir.path(), SPEC), None);

    git(dir.path(), &["switch", "-q", "main"]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    record_ok(dir.path());
    assert_eq!(read_trace(dir.path(), SPEC), None);
    fs::remove_file(dir.path().join("src/refund.rs")).unwrap();

    git(
        dir.path(),
        &["merge", "-q", "--no-ff", "-m", "merge feature", "feature"],
    );
    let merge = git(dir.path(), &["rev-parse", "HEAD"]);
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1, "{links:?}");
    let link = find_link(&links, "src/refund.rs#validate");
    assert_eq!(link.commit, merge);
    assert_eq!(link.file, "src/refund.rs");
    assert_eq!(link.evidence_line, "pub fn validate() {}");
    let text = read_trace(dir.path(), SPEC).unwrap();
    assert!(
        !text.contains("concepts") && !text.contains("환불"),
        "{text}"
    );
    assert_lines_are_in_their_commits(dir.path(), &links);
}

#[test]
fn a3_two_clones_and_a_rebuild_write_the_same_bytes_and_keep_the_iri() {
    let origin = make_team_project();
    import(
        origin.path(),
        SPEC,
        vec![at("M1", "src/refund.rs#validate")],
    );
    write_file(origin.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(origin.path(), "refund");
    record_ok(origin.path());
    let before = read_links(origin.path(), SPEC);
    write_file(
        origin.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    let changed = commit_all(origin.path(), "amount");
    record_ok(origin.path());
    let after = read_links(origin.path(), SPEC);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].commit, changed);
    assert_eq!(after[0].make_iri(), before[0].make_iri());

    let clones = tempfile::tempdir().unwrap();
    let source = format!("file://{}", origin.path().display());
    let mut texts = Vec::new();
    for name in ["a", "b"] {
        let clone = clones.path().join(name);
        git(
            clones.path(),
            &["clone", "-q", &source, clone.to_str().unwrap()],
        );
        record_ok(&clone);
        texts.push(read_trace(&clone, SPEC).unwrap());
        assert_eq!(git(&clone, &["status", "--short"]), "");
    }
    assert_eq!(texts[0], texts[1]);
    assert_eq!(texts[0], read_trace(origin.path(), SPEC).unwrap());

    let first = clones.path().join("a");
    fs::remove_dir_all(first.join(".vg/cache")).unwrap();
    fs::remove_dir_all(first.join(".vg/ontology/trace")).unwrap();
    record_ok(&first);
    assert_eq!(read_trace(&first, SPEC).unwrap(), texts[0]);
}

#[test]
fn a5_a_place_naming_only_a_file_is_counted_and_not_recorded() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "refund");
    let out = record_ok(dir.path());
    assert!(out.contains("1 without an evidence line"), "{out}");
    assert_eq!(read_trace(dir.path(), SPEC), None);
}

#[test]
fn a6_same_line_keeps_the_first_commit_a_new_line_moves_it_and_a_gone_line_stays() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let first = commit_all(dir.path(), "first");
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    commit_all(dir.path(), "second");
    record_ok(dir.path());
    assert_eq!(read_links(dir.path(), SPEC)[0].commit, first);

    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    let third = commit_all(dir.path(), "third");
    write_file(dir.path(), "src/refund.rs", "pub fn gone() {}\n");
    commit_all(dir.path(), "fourth");
    let out = record_ok(dir.path());
    assert!(out.contains("1 links changed"), "{out}");
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].commit, third);
    assert_eq!(links[0].evidence_line, "pub fn validate(amount: u32) {}");
    assert_lines_are_in_their_commits(dir.path(), &links);

    import(
        dir.path(),
        SPEC,
        vec![
            at("M1", "src/refund.rs#validate"),
            make_block("M2", &[("at", "src/refund.rs#gone"), ("replaces", "M1")]),
        ],
    );
    commit_all(dir.path(), "replace");
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(find_link(&links, "src/refund.rs#validate").commit, third);
}

#[test]
fn a9_team_judges_each_commit_with_its_own_intent() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#validate")]);
    write_file(
        dir.path(),
        "src/a.rs",
        "pub fn validate() {}\npub fn check() {}\npub fn later() {}\n",
    );
    let first = commit_all(dir.path(), "first");
    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#check")]);
    let second = commit_all(dir.path(), "second");
    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#later")]);
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(find_link(&links, "src/a.rs#validate").commit, first);
    assert_eq!(find_link(&links, "src/a.rs#check").commit, second);
}

#[test]
fn d10_a_team_history_without_intent_checks_no_commit_until_intent_arrives() {
    let dir = make_team_project();
    write_file(dir.path(), "src/a.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    write_file(
        dir.path(),
        "src/a.rs",
        "pub fn validate() {}\npub fn check() {}\n",
    );
    commit_all(dir.path(), "second");
    let out = record_ok(dir.path());
    assert!(out.contains("recorded 0 commits"), "{out}");
    assert!(read_trace(dir.path(), SPEC).is_none());

    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#check")]);
    let arrived = commit_all(dir.path(), "intent");
    let out = record_ok(dir.path());
    assert!(out.contains("recorded 1 commits"), "{out}");
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links[0].commit, arrived);
}

#[test]
fn a9_solo_records_the_first_tip_with_the_folder_intent_and_sharing_rebuilds() {
    let dir = make_project(Sharing::Solo);
    write_file(dir.path(), "src/a.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    write_file(dir.path(), "src/a.rs", "pub fn validate(amount: u32) {}\n");
    let second = commit_all(dir.path(), "second");
    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#validate")]);
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].commit, second);

    Store::open(dir.path()).init(Sharing::Team).unwrap();
    let shared = commit_all(dir.path(), "share");
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].commit, shared);
}

#[test]
fn a11_a_shallow_clone_records_nothing() {
    let origin = make_team_project();
    import(
        origin.path(),
        SPEC,
        vec![at("M1", "src/refund.rs#validate")],
    );
    write_file(origin.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(origin.path(), "refund");
    write_file(origin.path(), "src/other.rs", "pub fn other() {}\n");
    commit_all(origin.path(), "other");
    let clones = tempfile::tempdir().unwrap();
    let shallow = clones.path().join("shallow");
    let source = format!("file://{}", origin.path().display());
    git(
        clones.path(),
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &source,
            shallow.to_str().unwrap(),
        ],
    );
    let run = record(&shallow);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(run.err.contains("git fetch --unshallow"), "{}", run.err);
    assert_eq!(read_trace(&shallow, SPEC), None);

    let run = run_vg(&shallow, &["trace", "record", "--background"]);
    assert_eq!((run.out.as_str(), run.err.as_str()), ("", ""));
    let status = read_cache(&shallow, "trace-status").unwrap();
    assert!(status.contains("state failed"), "{status}");
    assert!(status.contains("unshallow"), "{status}");
    assert_eq!(read_trace(&shallow, SPEC), None);
}

#[test]
fn a12_rewritten_history_rebuilds_without_the_lost_commit() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let first = commit_all(dir.path(), "first");
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    let lost = commit_all(dir.path(), "lost");
    record_ok(dir.path());
    assert_eq!(read_links(dir.path(), SPEC)[0].commit, lost);

    git(dir.path(), &["reset", "-q", "--hard", &first]);
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    commit_all(dir.path(), "other");
    record_ok(dir.path());
    let text = read_trace(dir.path(), SPEC).unwrap();
    assert!(!text.contains(&lost), "{text}");
    assert_eq!(read_links(dir.path(), SPEC)[0].commit, first);
}

#[test]
fn a13_a_held_store_lock_writes_nothing_and_fails_after_two_seconds() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    record_ok(dir.path());
    let trace = read_trace(dir.path(), SPEC).unwrap();
    let tip = read_cache(dir.path(), "trace-tip").unwrap();
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    commit_all(dir.path(), "second");

    let lock = hold_lock(&dir.path().join(".vg/.lock"));
    let start = Instant::now();
    let run = record(dir.path());
    let waited = start.elapsed();
    drop(lock);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(waited >= Duration::from_secs(2), "{waited:?}");
    assert_eq!(read_trace(dir.path(), SPEC).unwrap(), trace);
    assert_eq!(read_cache(dir.path(), "trace-tip").unwrap(), tip);
}

#[test]
fn a14_an_old_team_ignore_list_gets_only_the_trace_line() {
    let dir = make_team_project();
    let old = "sessions/\ncache/\n.lock\nlocal.toml\nontology/log/\nontology/proposed/\nontology/held/\nnotes/\n";
    write_file(dir.path(), ".vg/.gitignore", old);
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "refund");
    record_ok(dir.path());
    assert!(read_trace(dir.path(), SPEC).is_some());
    assert_eq!(
        fs::read_to_string(dir.path().join(".vg/.gitignore")).unwrap(),
        format!("{old}ontology/trace/\n")
    );
    assert_eq!(git(dir.path(), &["status", "--short"]), "M .vg/.gitignore");
}

#[test]
fn a15_a_broken_intent_file_skips_only_its_spec_and_names_it_with_the_commit() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    import(dir.path(), OTHER, vec![at("M1", "src/order.rs#place")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    write_file(dir.path(), "src/order.rs", "pub fn place() {}\n");
    let first = commit_all(dir.path(), "first");
    write_file(
        dir.path(),
        &format!(".vg/ontology/intent/{OTHER}.ttl"),
        "this is not turtle <\n",
    );
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    write_file(dir.path(), "src/order.rs", "pub fn place(id: u32) {}\n");
    let broken = commit_all(dir.path(), "broken");
    let out = record_ok(dir.path());
    assert_eq!(read_links(dir.path(), SPEC)[0].commit, broken);
    let other = read_links(dir.path(), OTHER);
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].commit, first);
    let named: Vec<&str> = out
        .lines()
        .filter(|line| line.contains(OTHER) && line.contains(&broken))
        .collect();
    assert_eq!(named.len(), 1, "{out}");
}

#[test]
fn a16_squash_and_rebase_merges_record_only_hashes_of_the_record_branch() {
    let dir = make_team_project();
    import(
        dir.path(),
        SPEC,
        vec![
            at("M1", "src/refund.rs#validate"),
            at("M2", "src/b.rs#make"),
        ],
    );
    commit_all(dir.path(), "spec");
    record_ok(dir.path());

    git(dir.path(), &["switch", "-q", "-c", "squashed"]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let draft = commit_all(dir.path(), "draft");
    write_file(
        dir.path(),
        "src/refund.rs",
        "pub fn validate(amount: u32) {}\n",
    );
    let polish = commit_all(dir.path(), "polish");
    git(dir.path(), &["switch", "-q", "main"]);
    git(dir.path(), &["merge", "-q", "--squash", "squashed"]);
    let squash = commit_all(dir.path(), "squash");

    git(dir.path(), &["switch", "-q", "-c", "rebased", "HEAD~1"]);
    write_file(dir.path(), "src/b.rs", "pub fn make() {}\n");
    let old_make = commit_all(dir.path(), "make");
    write_file(dir.path(), "src/c.rs", "pub fn c() {}\n");
    let old_c = commit_all(dir.path(), "c");
    git(dir.path(), &["rebase", "-q", "main"]);
    git(dir.path(), &["switch", "-q", "main"]);
    git(dir.path(), &["merge", "-q", "--ff-only", "rebased"]);
    let new_make = git(dir.path(), &["rev-parse", "HEAD~1"]);

    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(find_link(&links, "src/refund.rs#validate").commit, squash);
    assert_eq!(find_link(&links, "src/b.rs#make").commit, new_make);
    let text = read_trace(dir.path(), SPEC).unwrap();
    for gone in [draft, polish, old_make, old_c] {
        assert!(!text.contains(&gone), "{text}");
    }
}

#[test]
fn a17_a_renamed_file_gets_a_new_link_and_keeps_the_old_one() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/a.rs#validate")]);
    write_file(dir.path(), "src/a.rs", "pub fn validate() {}\n");
    let first = commit_all(dir.path(), "first");
    git(dir.path(), &["mv", "src/a.rs", "src/b.rs"]);
    import(dir.path(), SPEC, vec![at("M1", "src/b.rs#validate")]);
    let moved = commit_all(dir.path(), "move");
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 2, "{links:?}");
    assert_eq!(find_link(&links, "src/a.rs#validate").commit, first);
    assert_eq!(find_link(&links, "src/b.rs#validate").commit, moved);
    assert_ne!(links[0].make_iri(), links[1].make_iri());
}

#[test]
fn a18_a_commit_with_an_absent_item_still_records_the_converged_one() {
    let dir = make_team_project();
    import(
        dir.path(),
        SPEC,
        vec![
            at("M1", "src/refund.rs#validate"),
            at("M2", "src/refund.rs#missing"),
        ],
    );
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "half");
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].place, "src/refund.rs#validate");

    let run = run_vg(
        dir.path(),
        &["trace", "record", "--test-report", "junit.xml"],
    );
    assert_eq!(run.code, Some(2), "{}{}", run.out, run.err);
}

#[test]
fn a25_the_configured_branch_is_recorded_and_a_change_rebuilds() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    commit_all(dir.path(), "spec");
    git(dir.path(), &["switch", "-q", "-c", "release"]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let released = commit_all(dir.path(), "release");
    git(dir.path(), &["switch", "-q", "main"]);
    let store = Store::open(dir.path());
    store.write_record_branch("release").unwrap();
    record_ok(dir.path());
    let links = read_links(dir.path(), SPEC);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].commit, released);

    store.write_record_branch("main").unwrap();
    record_ok(dir.path());
    assert_eq!(read_trace(dir.path(), SPEC), None);
}

#[test]
fn a26_a_held_recorder_lock_ends_at_once_and_leaves_the_status() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    record_ok(dir.path());
    let status = read_cache(dir.path(), "trace-status").unwrap();
    assert!(status.contains("state done"), "{status}");
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    commit_all(dir.path(), "second");

    let lock = hold_lock(&dir.path().join(".vg/cache/trace-lock"));
    let run = record(dir.path());
    let background = run_vg(dir.path(), &["trace", "record", "--background"]);
    drop(lock);
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(run.err.contains("already recording"), "{}", run.err);
    assert_eq!((background.out.as_str(), background.err.as_str()), ("", ""));
    assert_eq!(read_cache(dir.path(), "trace-status").unwrap(), status);
}

#[test]
fn f1_without_a_record_branch_the_command_names_what_it_tried_and_fails() {
    let dir = make_team_project();
    git(dir.path(), &["branch", "-m", "main", "trunk"]);
    let run = record(dir.path());
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    for name in ["origin/HEAD", "origin/main", "main", "master"] {
        assert!(run.err.contains(name), "{}", run.err);
    }
    let status = read_cache(dir.path(), "trace-status").unwrap();
    assert!(status.contains("state failed"), "{status}");

    Store::open(dir.path())
        .write_record_branch("release")
        .unwrap();
    let run = record(dir.path());
    assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    assert!(run.err.contains("release"), "{}", run.err);
}

#[test]
fn the_background_run_prints_nothing_and_leaves_done_in_the_status() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    let first = commit_all(dir.path(), "first");
    let run = run_vg(dir.path(), &["trace", "record", "--background"]);
    assert_eq!(run.code, Some(0));
    assert_eq!((run.out.as_str(), run.err.as_str()), ("", ""));
    let status = read_cache(dir.path(), "trace-status").unwrap();
    assert!(status.contains("state done"), "{status}");
    assert!(status.contains(&format!("commit {first}")), "{status}");
    assert_eq!(read_links(dir.path(), SPEC).len(), 1);
}

#[test]
fn the_summary_counts_commits_and_changed_links() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    commit_all(dir.path(), "second");
    let out = record_ok(dir.path());
    assert!(
        out.contains("recorded 2 commits of main: 1 links changed, 0 without an evidence line"),
        "{out}"
    );
    let out = record_ok(dir.path());
    assert!(
        out.contains("recorded 0 commits of main: 0 links changed"),
        "{out}"
    );
}

#[test]
fn f6_a_trace_file_broken_by_hand_is_rebuilt_to_the_same_bytes() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    record_ok(dir.path());
    let original = read_trace(dir.path(), SPEC).unwrap();
    let broken: String = original
        .lines()
        .filter(|line| !line.contains("vg:evidenceLine"))
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(locate_trace(dir.path(), SPEC), &broken).unwrap();
    let out = record_ok(dir.path());
    assert!(out.contains("rebuilt from the start"), "{out}");
    assert_eq!(read_trace(dir.path(), SPEC).unwrap(), original);

    let emptied = original.replace("\"pub fn validate() {}\"", "\"\"");
    assert_ne!(emptied, original);
    fs::write(locate_trace(dir.path(), SPEC), &emptied).unwrap();
    record_ok(dir.path());
    assert_eq!(read_trace(dir.path(), SPEC).unwrap(), original);
}

#[test]
fn a8_a_hand_removed_evidence_line_fails_verify_is_named_by_doctor_and_record_restores_it() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    record_ok(dir.path());
    let original = read_trace(dir.path(), SPEC).unwrap();
    let broken: String = original
        .lines()
        .filter(|line| !line.contains("vg:evidenceLine"))
        .map(|line| format!("{line}\n"))
        .collect();
    fs::write(locate_trace(dir.path(), SPEC), &broken).unwrap();
    let shown = format!(".vg/ontology/trace/{SPEC}.ttl");

    let verify = run_vg(dir.path(), &["verify"]);
    assert_eq!(verify.code, Some(1), "{}{}", verify.out, verify.err);
    assert!(
        verify
            .out
            .contains(&format!("Broken trace\t{SPEC}:\t{shown}\t")),
        "{}",
        verify.out
    );

    let doctor = run_vg(dir.path(), &["doctor"]);
    let named: Vec<&str> = doctor
        .out
        .lines()
        .filter(|line| line.contains(&shown))
        .collect();
    assert!(!named.is_empty(), "{}", doctor.out);
    assert!(doctor.out.contains("vg trace record"), "{}", doctor.out);
    assert_eq!(doctor.code, Some(1), "{}{}", doctor.out, doctor.err);

    record_ok(dir.path());
    assert_eq!(read_trace(dir.path(), SPEC).unwrap(), original);
    let verify = run_vg(dir.path(), &["verify"]);
    assert!(!verify.out.contains("Broken trace"), "{}", verify.out);
}

fn assert_both_show(project: &Path, texts: &[&str]) {
    let status = run_vg(project, &["trace", "status"]);
    assert_eq!(status.code, Some(0), "{}{}", status.out, status.err);
    let doctor = run_vg(project, &["doctor"]);
    for text in texts {
        assert!(status.out.contains(text), "{text} not in\n{}", status.out);
        assert!(doctor.out.contains(text), "{text} not in\n{}", doctor.out);
    }
}

#[test]
fn a24_trace_status_and_doctor_show_done_failed_and_running() {
    let dir = make_team_project();
    import(dir.path(), SPEC, vec![at("M1", "src/refund.rs#validate")]);
    write_file(dir.path(), "src/refund.rs", "pub fn validate() {}\n");
    commit_all(dir.path(), "first");
    write_file(dir.path(), "src/other.rs", "pub fn other() {}\n");
    let tip = commit_all(dir.path(), "second");
    let none = run_vg(dir.path(), &["trace", "status"]);
    assert_eq!(none.code, Some(0), "{}{}", none.out, none.err);
    assert!(none.out.contains("not recorded yet"), "{}", none.out);

    record_ok(dir.path());
    assert_both_show(
        dir.path(),
        &[
            "trace record: done",
            &format!("last commit {tip}"),
            "2 commits recorded",
        ],
    );

    git(dir.path(), &["branch", "-m", "main", "trunk"]);
    assert_eq!(record(dir.path()).code, Some(1));
    assert_both_show(
        dir.path(),
        &[
            "trace record: failed",
            &format!("last commit {tip}"),
            "0 commits recorded",
            "error: nothing was recorded: no record branch is set",
        ],
    );
    let doctor = run_vg(dir.path(), &["doctor"]);
    assert!(
        doctor.out.contains(
            "no record branch is set and none of origin/HEAD, origin/main, origin/master, main, master is in this repository"
        ),
        "{}",
        doctor.out
    );

    write_file(
        dir.path(),
        ".vg/cache/trace-status",
        &format!(
            "vg-trace-status 1\nstate running\nprocess {}\ncount 0\n",
            std::process::id()
        ),
    );
    assert_both_show(
        dir.path(),
        &[
            "trace record: running",
            "last commit none",
            "0 commits recorded",
        ],
    );
}

fn make_hand_link(spec: &str, block: &str, place: &str, file: &str, line: &str) -> TraceLink {
    TraceLink {
        item: vg_model::IntentId::make(spec, block).unwrap(),
        place: place.to_owned(),
        file: file.to_owned(),
        evidence_line: line.to_owned(),
        commit: String::new(),
    }
}

fn write_links(project: &Path, spec: &str, links: &[TraceLink]) {
    let commit = git(project, &["rev-parse", "HEAD"]);
    let links: Vec<TraceLink> = links
        .iter()
        .cloned()
        .map(|link| TraceLink {
            commit: commit.clone(),
            ..link
        })
        .collect();
    let path = locate_trace(project, spec);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vg_model::trace::write_trace_file(&links)).unwrap();
}

fn read_trace_folder(project: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(project.join(".vg/ontology/trace"))
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read(&path).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

fn show(project: &Path, target: &str) -> String {
    let run = run_vg(project, &["trace", "show", target]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    run.out
}

fn read_short_head(project: &Path) -> String {
    git(project, &["rev-parse", "HEAD"])[..7].to_owned()
}

#[test]
fn a10_show_prints_the_links_of_a_file_with_their_states() {
    let dir = make_team_project();
    write_file(dir.path(), "src/refund.rs", "    pub fn validate() {}\n");
    import(
        dir.path(),
        SPEC,
        vec![
            at("D1", "src/refund.rs#validate"),
            at("D2", "src/refund.rs#gone"),
        ],
    );
    commit_all(dir.path(), "refund");
    write_links(
        dir.path(),
        SPEC,
        &[
            make_hand_link(
                SPEC,
                "D1",
                "src/refund.rs#validate",
                "src/refund.rs",
                "pub fn validate() {}",
            ),
            make_hand_link(
                SPEC,
                "D2",
                "src/refund.rs#gone",
                "src/refund.rs",
                "pub fn gone() {}",
            ),
            make_hand_link(
                SPEC,
                "D2",
                "src/other.rs#gone",
                "src/other.rs",
                "fn gone() {}",
            ),
        ],
    );
    let head = read_short_head(dir.path());
    let expected = format!(
        "Alive\t{SPEC}:D1\tsrc/refund.rs\tpub fn validate() {{}} (commit {head})\n\
         Drift\t{SPEC}:D2\tsrc/refund.rs\tpub fn gone() {{}} (commit {head})\n"
    );
    assert_eq!(show(dir.path(), "src/refund.rs"), expected);
    assert_eq!(show(dir.path(), "./src/refund.rs"), expected);
    let full = dir.path().join("src/refund.rs").display().to_string();
    assert_eq!(show(dir.path(), &full), expected);
    assert_eq!(
        show(dir.path(), "src/none.rs"),
        "no trace links for src/none.rs\n"
    );
    assert_eq!(
        show(dir.path(), &format!("{SPEC}:D9")),
        format!("no trace links for {SPEC}:D9\n")
    );
}

#[test]
fn a10_show_follows_replaced_items_back_to_their_recorded_lines() {
    let dir = make_team_project();
    write_file(dir.path(), "src/new.rs", "fn c() {}\n");
    import(dir.path(), OTHER, vec![at("D1", "src/old.rs#a")]);
    import(
        dir.path(),
        SPEC,
        vec![
            make_block(
                "D1",
                &[("at", "src/mid.rs#b"), ("replaces", &format!("{OTHER}:D1"))],
            ),
            make_block("D2", &[("at", "src/new.rs#c"), ("replaces", "D1")]),
        ],
    );
    commit_all(dir.path(), "specs");
    write_links(
        dir.path(),
        OTHER,
        &[make_hand_link(
            OTHER,
            "D1",
            "src/old.rs#a",
            "src/old.rs",
            "fn a() {}",
        )],
    );
    write_links(
        dir.path(),
        SPEC,
        &[
            make_hand_link(SPEC, "D1", "src/mid.rs#b", "src/mid.rs", "fn b() {}"),
            make_hand_link(SPEC, "D2", "src/new.rs#c", "src/new.rs", "fn c() {}"),
        ],
    );
    let head = read_short_head(dir.path());
    let expected = format!(
        "Alive\t{SPEC}:D2\tsrc/new.rs\tfn c() {{}} (commit {head})\n\
         Past\t{SPEC}:D1\tsrc/mid.rs\tfn b() {{}} (commit {head})\n\
         Past\t{OTHER}:D1\tsrc/old.rs\tfn a() {{}} (commit {head})\n"
    );
    assert_eq!(show(dir.path(), &format!("{SPEC}:D2")), expected);
    fs::remove_file(
        dir.path()
            .join(".vg/ontology/intent")
            .join(format!("{OTHER}.ttl")),
    )
    .unwrap();
    assert_eq!(show(dir.path(), &format!("{SPEC}:D2")), expected);
    let replaced = show(dir.path(), &format!("{SPEC}:d1"));
    assert_eq!(
        replaced,
        format!(
            "{SPEC}:D1 is replaced by {SPEC}:D2\n\
             Past\t{SPEC}:D1\tsrc/mid.rs\tfn b() {{}} (commit {head})\n\
             Past\t{OTHER}:D1\tsrc/old.rs\tfn a() {{}} (commit {head})\n"
        )
    );
}

#[test]
fn f8_show_ends_on_items_that_replace_each_other_and_fails_without_a_store() {
    let dir = make_team_project();
    import(
        dir.path(),
        SPEC,
        vec![
            make_block("D5", &[("at", "src/a.rs#a"), ("replaces", "D6")]),
            make_block("D6", &[("at", "src/b.rs#b"), ("replaces", "D5")]),
        ],
    );
    commit_all(dir.path(), "specs");
    write_links(
        dir.path(),
        SPEC,
        &[
            make_hand_link(SPEC, "D5", "src/a.rs#a", "src/a.rs", "fn a() {}"),
            make_hand_link(SPEC, "D6", "src/b.rs#b", "src/b.rs", "fn b() {}"),
        ],
    );
    let out = show(dir.path(), &format!("{SPEC}:D5"));
    assert_eq!(out.matches("fn a() {}").count(), 1, "{out}");
    assert_eq!(out.matches("fn b() {}").count(), 1, "{out}");
    let empty = tempfile::tempdir().unwrap();
    for args in [&["trace", "show", "src/a.rs"][..], &["trace", "places"][..]] {
        let run = run_vg(empty.path(), args);
        assert_eq!(run.code, Some(1), "{}{}", run.out, run.err);
    }
}

fn make_places_project() -> tempfile::TempDir {
    let dir = make_team_project();
    write_file(
        dir.path(),
        "src/refund/a.rs",
        "pub struct Refund;\nuse crate::pay::Pay;\n",
    );
    write_file(dir.path(), "src/refund/b.rs", "fn other() {}\n");
    write_file(dir.path(), "src/other.rs", "fn loose() {}\n");
    write_file(
        dir.path(),
        ".vg/ontology/concepts",
        "refund: src/refund/\npay: src/pay/\n",
    );
    import(
        dir.path(),
        SPEC,
        vec![
            at("D1", "src/refund/a.rs#Refund"),
            at("D2", "src/refund/b.rs#lost"),
            at("D3", "src/other.rs#loose"),
            make_block("M1", &[("from", "refund"), ("rel", "uses"), ("to", "pay")]),
        ],
    );
    commit_all(dir.path(), "places");
    write_links(
        dir.path(),
        SPEC,
        &[
            make_hand_link(
                SPEC,
                "D1",
                "src/refund/a.rs#Refund",
                "src/refund/a.rs",
                "pub struct Refund;",
            ),
            make_hand_link(
                SPEC,
                "D2",
                "src/refund/b.rs#lost",
                "src/refund/b.rs",
                "fn lost() {}",
            ),
            make_hand_link(
                SPEC,
                "D3",
                "src/other.rs#loose",
                "src/other.rs",
                "fn loose() {}",
            ),
            make_hand_link(
                SPEC,
                "D9",
                "src/refund/a.rs#Past",
                "src/refund/a.rs",
                "pub struct Refund;",
            ),
            make_hand_link(
                SPEC,
                "M1",
                "refund uses pay",
                "src/refund/a.rs",
                "use crate::pay::Pay;",
            ),
        ],
    );
    dir
}

#[test]
fn a11_places_lists_only_living_places_by_concept_and_json_says_the_same() {
    let dir = make_places_project();
    let run = run_vg(dir.path(), &["trace", "places"]);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    assert_eq!(
        run.out,
        format!(
            "refund\tsrc/refund/a.rs\t{SPEC}:M1\tuse crate::pay::Pay;\n\
             refund\tsrc/refund/a.rs#Refund\t{SPEC}:D1\tpub struct Refund;\n\
             unmapped\tsrc/other.rs#loose\t{SPEC}:D3\tfn loose() {{}}\n"
        )
    );
    assert_eq!(run_vg(dir.path(), &["trace", "places"]).out, run.out);
    let json = run_vg(dir.path(), &["trace", "places", "--json"]);
    assert_eq!(json.code, Some(0), "{}{}", json.out, json.err);
    let places: Value = serde_json::from_str(&json.out).unwrap();
    let places = places.as_array().unwrap();
    assert_eq!(places.len(), run.out.lines().count());
    assert_eq!(
        places[1],
        json!({
            "concept": "refund",
            "place": "src/refund/a.rs#Refund",
            "item": format!("{SPEC}:D1"),
            "evidence_line": "pub struct Refund;",
        })
    );
}

fn run_hook(project: &Path, input: &Value) {
    use std::io::Write as _;
    let mut child = Command::new(VG)
        .args(["hook", "pre-tool"])
        .current_dir(project)
        .env("VG_PERSONAL_DIR", project.join("no-personal"))
        .env("VG_NO_UPDATE_CHECK", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("recorded line"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn a2_no_command_or_hook_changes_a_byte_of_the_trace_folder() {
    let dir = make_places_project();
    git(dir.path(), &["switch", "-q", "-c", "work"]);
    let mut links = read_links(dir.path(), SPEC);
    links.push(TraceLink {
        commit: "f".repeat(40),
        ..make_hand_link(
            SPEC,
            "D1",
            "src/refund/a.rs#Refund",
            "src/refund/c.rs",
            "pub struct Refund;",
        )
    });
    fs::write(
        locate_trace(dir.path(), SPEC),
        vg_model::trace::write_trace_file(&links),
    )
    .unwrap();
    let before = read_trace_folder(dir.path());
    let verify = run_vg(dir.path(), &["verify"]);
    assert!(
        verify
            .out
            .contains("Trace layer: 6 links, 1 drift, 1 past, 1 unchecked"),
        "{}{}",
        verify.out,
        verify.err
    );
    run_vg(dir.path(), &["doctor"]);
    show(dir.path(), "src/refund/a.rs");
    show(dir.path(), &format!("{SPEC}:D2"));
    run_vg(dir.path(), &["trace", "places"]);
    run_vg(dir.path(), &["trace", "places", "--json"]);
    run_hook(
        dir.path(),
        &json!({
            "session_id": "a2",
            "tool_name": "Read",
            "tool_input": { "file_path": "src/refund/b.rs" },
        }),
    );
    assert_eq!(read_trace_folder(dir.path()), before);
}
