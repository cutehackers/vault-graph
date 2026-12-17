#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::time::{Duration, Instant};

use vg_model::IntentId;
use vg_model::trace::{TraceLink, write_trace_lines};
use vg_store::{Sharing, Store, StoreError, read_trace_text};

const SPEC: &str = "2026-12-09-refund";
const OTHER: &str = "2026-12-10-ledger";
const COMMIT_A: &str = "0123456789abcdef0123456789abcdef01234567";
const COMMIT_B: &str = "fedcba9876543210fedcba9876543210fedcba98";

fn make_store(sharing: Sharing) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(sharing).unwrap();
    (dir, store)
}

fn make_link(spec: &str, block: &str, place: &str, line: &str, commit: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make(spec, block).unwrap(),
        place: place.into(),
        file: place.split('#').next().unwrap().into(),
        evidence_line: line.into(),
        commit: commit.into(),
        target_hash: String::new(),
    }
}

fn make_links() -> Vec<TraceLink> {
    vec![
        make_link(
            SPEC,
            "M2",
            "src/refund.rs#Refund",
            "pub struct Refund {",
            COMMIT_B,
        ),
        make_link(
            SPEC,
            "I1",
            "tests/refund.rs",
            "fn refund_once() {",
            COMMIT_A,
        ),
        make_link(
            SPEC,
            "M2",
            "src/refund.rs#refund",
            "pub fn refund() {",
            COMMIT_A,
        ),
    ]
}

fn make_traces(entries: Vec<(&str, Vec<TraceLink>)>) -> BTreeMap<String, Vec<TraceLink>> {
    entries
        .into_iter()
        .map(|(spec, links)| (spec.to_owned(), links))
        .collect()
}

fn read_folder(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return files;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        files.insert(
            path.file_name().unwrap().to_string_lossy().into_owned(),
            fs::read(&path).unwrap(),
        );
    }
    files
}

fn read_ignore(store: &Store) -> String {
    fs::read_to_string(store.locate_root().join(".gitignore")).unwrap()
}

#[test]
fn each_spec_gets_one_jsonl_file_under_ontology_trace() {
    let (_dir, store) = make_store(Sharing::Team);
    let ledger = vec![make_link(
        OTHER,
        "D1",
        "src/ledger.rs",
        "src/ledger.rs",
        COMMIT_A,
    )];
    store
        .write_traces(&make_traces(vec![
            (SPEC, make_links()),
            (OTHER, ledger.clone()),
        ]))
        .unwrap();
    let folder = store.locate_root().join("ontology").join("trace");
    assert_eq!(store.locate_trace_folder(), folder);
    assert_eq!(
        store.locate_trace_file(SPEC),
        folder.join(format!("{SPEC}.jsonl"))
    );
    let files = read_folder(&folder);
    assert_eq!(
        files.keys().cloned().collect::<Vec<_>>(),
        vec![format!("{SPEC}.jsonl"), format!("{OTHER}.jsonl")]
    );
    assert_eq!(
        files[&format!("{SPEC}.jsonl")],
        write_trace_lines(&make_links()).into_bytes()
    );
    assert_eq!(
        files[&format!("{OTHER}.jsonl")],
        write_trace_lines(&ledger).into_bytes()
    );
    assert_eq!(
        store.list_trace_files().unwrap(),
        vec![
            store.locate_trace_file(SPEC),
            store.locate_trace_file(OTHER)
        ]
    );
}

#[test]
fn written_links_are_read_back_sorted() {
    let (_dir, store) = make_store(Sharing::Team);
    store
        .write_traces(&make_traces(vec![(SPEC, make_links())]))
        .unwrap();
    let mut expected = make_links();
    expected.sort();
    assert_eq!(store.read_trace_file(SPEC).unwrap(), expected);
    let text = fs::read_to_string(store.locate_trace_file(SPEC)).unwrap();
    assert_eq!(
        read_trace_text(&store.locate_trace_file(SPEC), &text).unwrap(),
        expected
    );
}

#[test]
fn the_same_links_in_any_order_give_the_same_bytes() {
    let (_dir, store) = make_store(Sharing::Team);
    store
        .write_traces(&make_traces(vec![(SPEC, make_links())]))
        .unwrap();
    let first = fs::read(store.locate_trace_file(SPEC)).unwrap();
    let mut reversed = make_links();
    reversed.reverse();
    store
        .write_traces(&make_traces(vec![(SPEC, reversed)]))
        .unwrap();
    assert_eq!(fs::read(store.locate_trace_file(SPEC)).unwrap(), first);
}

#[test]
fn a_whole_file_is_replaced_and_a_spec_without_links_has_no_file() {
    let (_dir, store) = make_store(Sharing::Team);
    store
        .write_traces(&make_traces(vec![(SPEC, make_links())]))
        .unwrap();
    let one = vec![make_link(
        SPEC,
        "I1",
        "tests/refund.rs",
        "fn refund_once() {",
        COMMIT_B,
    )];
    store
        .write_traces(&make_traces(vec![(SPEC, one.clone())]))
        .unwrap();
    assert_eq!(store.read_trace_file(SPEC).unwrap(), one);
    store
        .write_traces(&make_traces(vec![(SPEC, Vec::new()), (OTHER, Vec::new())]))
        .unwrap();
    assert!(!store.locate_trace_file(SPEC).exists());
    assert!(!store.locate_trace_file(OTHER).exists());
    assert_eq!(store.read_trace_file(SPEC).unwrap(), Vec::new());
    assert!(store.list_trace_files().unwrap().is_empty());
}

#[test]
fn a_held_lock_fails_after_two_seconds_and_leaves_the_files() {
    let (_dir, store) = make_store(Sharing::Team);
    store
        .write_traces(&make_traces(vec![(SPEC, make_links())]))
        .unwrap();
    let before = fs::read(store.locate_trace_file(SPEC)).unwrap();
    let holder = OpenOptions::new()
        .write(true)
        .open(store.locate_root().join(".lock"))
        .unwrap();
    holder.try_lock().unwrap();
    let started = Instant::now();
    let result = store.write_traces(&make_traces(vec![
        (SPEC, Vec::new()),
        (
            OTHER,
            vec![make_link(OTHER, "D1", "src/ledger.rs", "x", COMMIT_A)],
        ),
    ]));
    assert!(matches!(result, Err(StoreError::Busy { .. })), "{result:?}");
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(fs::read(store.locate_trace_file(SPEC)).unwrap(), before);
    assert!(!store.locate_trace_file(OTHER).exists());
}

#[test]
fn a_broken_trace_jsonl_file_is_reported_as_unreadable() {
    let (_dir, store) = make_store(Sharing::Team);
    let path = store.locate_trace_file(SPEC);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{not valid json\n").unwrap();
    let error = store.read_trace_file(SPEC).unwrap_err();
    assert!(matches!(error, StoreError::JsonLine { .. }), "{error:?}");
}

#[test]
fn the_trace_ignore_line_is_added_once_and_other_lines_stay() {
    let (_dir, store) = make_store(Sharing::Team);
    let old = "sessions/\ncache/\n.lock\nlocal.toml\nontology/log/\nontology/proposed/\nontology/held/\nnotes/\n# kept by hand";
    fs::write(store.locate_root().join(".gitignore"), old).unwrap();
    assert!(store.ignore_trace_folder().unwrap());
    assert_eq!(read_ignore(&store), format!("{old}\nontology/trace/\n"));
    assert!(!store.ignore_trace_folder().unwrap());
}

#[test]
fn the_record_branch_is_unset_by_default_and_written_into_config() {
    let (_dir, store) = make_store(Sharing::Team);
    assert_eq!(store.read_config().unwrap().trace.branch, None);
    store.write_record_branch("release").unwrap();
    assert_eq!(
        store.read_config().unwrap().trace.branch.as_deref(),
        Some("release")
    );
    store.write_record_branch("main").unwrap();
    assert_eq!(
        store.read_config().unwrap().trace.branch.as_deref(),
        Some("main")
    );
}

#[test]
fn writing_the_record_branch_keeps_the_other_settings() {
    let (_dir, store) = make_store(Sharing::Team);
    fs::write(store.locate_config(), "[hooks]\nremind_to_record = false\n").unwrap();
    store.write_record_branch("release").unwrap();
    let config = store.read_config().unwrap();
    assert!(!config.hooks.remind_to_record);
    assert_eq!(config.trace.branch.as_deref(), Some("release"));
}

#[test]
fn a_broken_config_is_not_overwritten_by_the_record_branch() {
    let (_dir, store) = make_store(Sharing::Team);
    fs::write(store.locate_config(), "[hooks\n").unwrap();
    let error = store.write_record_branch("release").unwrap_err();
    assert!(matches!(error, StoreError::Config { .. }), "{error:?}");
    assert_eq!(
        fs::read_to_string(store.locate_config()).unwrap(),
        "[hooks\n"
    );
}
