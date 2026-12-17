#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::{
    AstGrepReader, IntentVerdict, TraceState, check_intent, is_trace_evidence_alive,
    judge_trace_links, judge_trace_links_with_reader, list_promised_places,
};

const SPEC: &str = "2026-12-10-refund";
const OLD_SPEC: &str = "2026-11-01-refund";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_COMMIT: &str = "89abcdef0123456789abcdef0123456789abcdef";

#[derive(Default)]
struct HandFiles {
    texts: BTreeMap<String, String>,
    failing: Vec<String>,
    reads: RefCell<Vec<String>>,
}

impl HandFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.texts.insert(path.to_owned(), text.to_owned());
        self
    }

    fn failing(mut self, path: &str) -> Self {
        self.failing.push(path.to_owned());
        self
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let path = path.to_string_lossy().into_owned();
        self.reads.borrow_mut().push(path.clone());
        if self.failing.contains(&path) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"));
        }
        self.texts
            .get(&path)
            .map(|text| text.clone().into_bytes())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no file"))
    }
}

fn make_iri(spec: &str, block: &str) -> String {
    IntentId::make(spec, block).unwrap().format_iri()
}

fn make_item(spec: &str, block: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: make_iri(spec, block),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: block.get(..1).unwrap_or_default().to_owned(),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..IntentEntry::default()
    }
}

fn make_relation(spec: &str, block: &str, from: &str, rel: &str, to: &str) -> IntentEntry {
    let mut item = make_item(spec, block, &[]);
    item.fields = [("from", from), ("rel", rel), ("to", to)]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    item
}

fn make_layer(items: Vec<IntentEntry>) -> IntentLayer {
    IntentLayer {
        items,
        ..IntentLayer::default()
    }
}

fn make_link(spec: &str, block: &str, place: &str, file: &str, line: &str) -> TraceLink {
    TraceLink {
        item: IntentId::make(spec, block).unwrap(),
        place: place.to_owned(),
        file: file.to_owned(),
        evidence_line: line.to_owned(),
        commit: COMMIT.to_owned(),
        target_hash: String::new(),
    }
}

fn judge(links: &[TraceLink], layer: &IntentLayer, files: &HandFiles) -> Vec<TraceState> {
    judge_trace_links(links, layer, &[], |path: &Path| files.read(path), |_| true)
        .into_iter()
        .map(|judgment| judgment.state)
        .collect()
}

fn make_refund_layer() -> IntentLayer {
    make_layer(vec![make_item(SPEC, "D1", &["src/refund.rs#refund"])])
}

fn make_refund_link() -> TraceLink {
    make_link(
        SPEC,
        "D1",
        "src/refund.rs#refund",
        "src/refund.rs",
        "pub fn refund(amount: u64) {",
    )
}

#[test]
fn keeps_a_link_alive_when_only_the_indent_changed() {
    let files = HandFiles::default().with(
        "src/refund.rs",
        "mod inner {\n\t    pub fn refund(amount: u64) {  \n    }\n}\n",
    );
    assert_eq!(
        judge(&[make_refund_link()], &make_refund_layer(), &files),
        [TraceState::Alive]
    );
}

#[test]
fn reports_drift_when_one_character_changed() {
    let alive = HandFiles::default().with("src/refund.rs", "pub fn refund(amount: u32) {\n}\n");
    assert_eq!(
        judge(&[make_refund_link()], &make_refund_layer(), &alive),
        [TraceState::Alive]
    );
    let renamed =
        HandFiles::default().with("src/refund.rs", "pub fn refund_v2(amount: u32) {\n}\n");
    assert_eq!(
        judge(&[make_refund_link()], &make_refund_layer(), &renamed),
        [TraceState::Drift]
    );
}

#[test]
fn reports_drift_for_a_missing_file_and_says_so() {
    let files = HandFiles::default();
    let judgments = judge_trace_links(
        &[make_refund_link()],
        &make_refund_layer(),
        &[],
        |path: &Path| files.read(path),
        |_| true,
    );
    assert_eq!(judgments[0].state, TraceState::Drift);
    assert!(judgments[0].is_file_missing);
}

#[test]
fn reports_drift_for_a_file_that_cannot_be_read() {
    let files = HandFiles::default()
        .with("src/refund.rs", "pub fn refund(amount: u64) {\n")
        .failing("src/refund.rs");
    let judgments = judge_trace_links(
        &[make_refund_link()],
        &make_refund_layer(),
        &[],
        |path: &Path| files.read(path),
        |_| true,
    );
    assert_eq!(judgments[0].state, TraceState::Drift);
    assert!(!judgments[0].is_file_missing);
}

#[test]
fn keeps_a_link_alive_until_the_last_copy_of_the_line_goes() {
    let line = "pub fn refund(amount: u64) {";
    let both = HandFiles::default().with("src/refund.rs", &format!("{line}\n}}\n{line}\n}}\n"));
    let one = HandFiles::default().with("src/refund.rs", &format!("}}\n{line}\n}}\n"));
    let none = HandFiles::default().with("src/refund.rs", "}\n}\n");
    let layer = make_refund_layer();
    assert_eq!(
        judge(&[make_refund_link()], &layer, &both),
        [TraceState::Alive]
    );
    assert_eq!(
        judge(&[make_refund_link()], &layer, &one),
        [TraceState::Alive]
    );
    assert_eq!(
        judge(&[make_refund_link()], &layer, &none),
        [TraceState::Drift]
    );
}

#[test]
fn does_not_read_a_file_outside_the_project() {
    let layer = make_layer(vec![make_item(SPEC, "D1", &["a", "b"])]);
    let files = HandFiles::default();
    let links = [
        make_link(SPEC, "D1", "a", "../x.rs", "fn x() {"),
        make_link(SPEC, "D1", "b", "/etc/x.rs", "fn x() {"),
    ];
    assert_eq!(
        judge(&links, &layer, &files),
        [TraceState::Unchecked, TraceState::Unchecked]
    );
    assert!(files.reads.borrow().is_empty());
}

#[test]
fn counts_links_the_spec_no_longer_promises_as_past() {
    let mut newer = make_item(SPEC, "D2", &["src/b.rs#Foo"]);
    newer.supersedes = vec![make_iri(SPEC, "D1")];
    let layer = make_layer(vec![
        make_item(SPEC, "D1", &["src/old.rs#Old"]),
        newer,
        make_item(SPEC, "D3", &["src/b.rs#Foo"]),
    ]);
    let files = HandFiles::default();
    let links = [
        make_link(SPEC, "D1", "src/old.rs#Old", "src/old.rs", "struct Old;"),
        make_link(
            OLD_SPEC,
            "D9",
            "src/gone.rs#Gone",
            "src/gone.rs",
            "struct Gone;",
        ),
        make_link(SPEC, "D3", "src/a.rs#Foo", "src/a.rs", "struct Foo;"),
    ];
    assert_eq!(
        judge(&links, &layer, &files),
        [TraceState::Past, TraceState::Past, TraceState::Past]
    );
    assert!(files.reads.borrow().is_empty());
}

#[test]
fn reports_the_old_place_as_drift_until_the_spec_changes() {
    let layer = make_layer(vec![make_item(SPEC, "D3", &["src/a.rs#Foo"])]);
    let links = [make_link(
        SPEC,
        "D3",
        "src/a.rs#Foo",
        "src/a.rs",
        "struct Foo;",
    )];
    assert_eq!(
        judge(&links, &layer, &HandFiles::default()),
        [TraceState::Drift]
    );
}

#[test]
fn counts_a_moved_link_as_past_while_the_new_one_lives() {
    let layer = make_layer(vec![make_relation(SPEC, "M1", "refund", "uses", "payment")]);
    let place = "refund uses payment";
    let links = [
        make_link(SPEC, "M1", place, "src/a.rs", "use crate::payment;"),
        make_link(SPEC, "M1", place, "src/b.rs", "use crate::payment::Pay;"),
    ];
    let moved = HandFiles::default()
        .with("src/a.rs", "fn a() {}\n")
        .with("src/b.rs", "use crate::payment::Pay;\n");
    assert_eq!(
        judge(&links, &layer, &moved),
        [TraceState::Past, TraceState::Alive]
    );
    let both_gone = HandFiles::default()
        .with("src/a.rs", "fn a() {}\n")
        .with("src/b.rs", "fn b() {}\n");
    assert_eq!(
        judge(&links, &layer, &both_gone),
        [TraceState::Drift, TraceState::Drift]
    );
}

#[test]
fn leaves_a_link_unchecked_when_its_commit_is_not_an_ancestor() {
    let files = HandFiles::default().with("src/refund.rs", "fn other() {}\n");
    let mut ahead = make_refund_link();
    ahead.commit = OTHER_COMMIT.to_owned();
    let asked = RefCell::new(Vec::new());
    let layer = make_layer(vec![make_item(
        SPEC,
        "D1",
        &["src/refund.rs#refund", "src/refund.rs#again"],
    )]);
    let mut second = ahead.clone();
    second.place = "src/refund.rs#again".to_owned();
    let judgments = judge_trace_links(
        &[ahead, second, make_refund_link()],
        &layer,
        &[],
        |path: &Path| files.read(path),
        |commit| {
            asked.borrow_mut().push(commit.to_owned());
            commit == COMMIT
        },
    );
    let states: Vec<TraceState> = judgments.iter().map(|judgment| judgment.state).collect();
    assert_eq!(
        states,
        [
            TraceState::Unchecked,
            TraceState::Unchecked,
            TraceState::Drift
        ]
    );
    assert_eq!(*asked.borrow(), [OTHER_COMMIT, COMMIT]);
    assert_eq!(*files.reads.borrow(), ["src/refund.rs"]);
}

#[test]
fn leaves_links_of_a_spec_with_a_broken_intent_file_unchecked() {
    let layer = make_layer(Vec::new());
    let judgments = judge_trace_links(
        &[make_refund_link()],
        &layer,
        &[SPEC.to_owned()],
        |_: &Path| Err(io::Error::new(io::ErrorKind::NotFound, "no file")),
        |_| true,
    );
    assert_eq!(judgments[0].state, TraceState::Unchecked);
}

#[test]
fn promises_the_places_the_checks_report() {
    let mut invariant = make_item(SPEC, "I3", &[]);
    invariant.title = String::from("환불 금액은 결제 금액을 넘지 않는다");
    let mut replaced_by = make_item(SPEC, "D5", &["src/new.rs#New"]);
    replaced_by.supersedes = vec![make_iri(SPEC, "D4")];
    let layer = make_layer(vec![
        make_item(SPEC, "D1", &["src/refund.rs#refund", "./src/refund.rs"]),
        make_item(SPEC, "D4", &["src/old.rs#Old"]),
        replaced_by,
        make_relation(SPEC, "M1", "refund", "uses", "payment"),
        make_relation(SPEC, "M2", "refund", "uses", ""),
        invariant,
        make_item(SPEC, "I", &[]),
        make_item(SPEC, "A1", &[]),
    ]);
    let map = read_concept_text("refund: src/refund/\n");
    let reader = AstGrepReader::load().unwrap();
    let findings = check_intent(
        &layer,
        &map,
        Some(&[]),
        &reader,
        |_: &Path| Err(io::Error::new(io::ErrorKind::NotFound, "no file")),
        None,
        COMMIT,
    )
    .unwrap();
    let reported: BTreeSet<(String, String, String)> = findings
        .into_iter()
        .filter(|finding| !finding.block.is_empty())
        .map(|finding| (finding.spec, finding.block, finding.place))
        .collect();
    let promised: BTreeSet<(String, String, String)> = list_promised_places(&layer)
        .into_iter()
        .map(|place| (place.spec, place.block, place.place))
        .collect();
    assert_eq!(promised, reported);
    assert_eq!(promised.len(), 5);
}

#[test]
fn ast_drift_keeps_formatted_symbols_imports_and_tests_alive_and_detects_real_drift() {
    let reader = AstGrepReader::load().unwrap();
    let mut invariant = make_item(SPEC, "I3", &[]);
    invariant.title = "refund caps".to_owned();
    let mut acceptance = make_item(SPEC, "A1", &[]);
    acceptance.covers = vec![invariant.iri.clone()];
    acceptance.checks = vec!["src/refund_test.ts".to_owned()];

    let mut relation = make_relation(SPEC, "M1", "order", "uses", "refund");
    relation.places = vec!["src/order.rs#Order".to_owned()];
    let mut to_item = make_relation(SPEC, "M2", "refund", "owns", "ledger");
    to_item.places = vec!["src/refund.rs#RefundRequest".to_owned()];

    let layer = make_layer(vec![
        make_item(SPEC, "D1", &["src/refund.rs#refund"]),
        invariant,
        acceptance,
        relation,
        to_item,
    ]);

    let links = vec![
        make_link(
            SPEC,
            "D1",
            "src/refund.rs#refund",
            "src/refund.rs",
            "pub fn refund(a: u64) {",
        ),
        make_link(
            SPEC,
            "I3",
            "I3 refund caps",
            "src/refund_test.ts",
            "it(\"I-3 refund caps\", () => {",
        ),
        make_link(
            SPEC,
            "M1",
            "order uses refund",
            "src/order.rs",
            "pub fn take(r: RefundRequest) {",
        ),
        make_link(
            SPEC,
            "M1",
            "src/order.rs#Order",
            "src/order.rs",
            "pub struct Order {",
        ),
    ];

    let refactored = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(\n    amount: u32,\n    currency: &str,\n) {\n}\n",
        )
        .with(
            "src/refund_test.ts",
            "it(\"I-3 refund caps\", async () => {\n  await Promise.resolve();\n});\n",
        )
        .with(
            "src/order.rs",
            "pub struct Order {\n    pub id: u64,\n}\n\npub fn take(\n    req: RefundRequest,\n) {\n}\n",
        );
    let alive_states: Vec<TraceState> = judge_trace_links_with_reader(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| refactored.read(path),
        |_| true,
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(alive_states, [TraceState::Alive; 4]);

    let drifted = HandFiles::default()
        .with("src/refund.rs", "pub fn renamed_refund(amount: u32) {}\n")
        .with(
            "src/refund_test.ts",
            "it(\"refund\", () => {});\nit.skip(\"I-3 refund caps\", () => {});\n",
        )
        .with(
            "src/order.rs",
            "pub struct Order {}\npub struct RefundRequest;\npub fn take(req: OtherType) {}\n",
        );
    let drift_states: Vec<TraceState> = judge_trace_links_with_reader(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| drifted.read(path),
        |_| true,
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        drift_states,
        [
            TraceState::Drift,
            TraceState::Drift,
            TraceState::Drift,
            TraceState::Alive
        ]
    );
}

#[test]
fn is_trace_evidence_alive_handles_hook_mode_imports_and_unsupported_fallback() {
    let reader = AstGrepReader::load().unwrap();

    assert!(is_trace_evidence_alive(
        &reader,
        "src/order.rs",
        "pub fn first(\n    req: RefundRequest,\n) {}\n",
        "M",
        "order uses refund",
        "pub fn first(r: RefundRequest) {",
        None,
    ));
    assert!(!is_trace_evidence_alive(
        &reader,
        "src/order.rs",
        "pub fn first(req: OtherType) {}\n",
        "M",
        "order uses refund",
        "pub fn first(r: RefundRequest) {",
        None,
    ));
    assert!(is_trace_evidence_alive(
        &reader,
        "src/order.ts",
        "import {\n  Order,\n  RefundRequest as Req,\n} from \"./refund\";\n",
        "M",
        "order uses refund",
        "import { RefundRequest } from \"./refund\";",
        None,
    ));
    assert!(!is_trace_evidence_alive(
        &reader,
        "src/order.ts",
        "import { Order } from \"./refund\";\n",
        "M",
        "order uses refund",
        "import { RefundRequest } from \"./refund\";",
        None,
    ));
    assert!(!is_trace_evidence_alive(
        &reader,
        "src/refund.kt",
        "fun refund(amount: Int) {}\n",
        "D",
        "src/refund.kt#refund",
        "fun refund(amount: Long) {",
        None,
    ));
    assert!(is_trace_evidence_alive(
        &reader,
        "src/refund.kt",
        "fun refund(amount: Long) {\n}\n",
        "D",
        "src/refund.kt#refund",
        "fun refund(amount: Long) {",
        None,
    ));
    assert!(!is_trace_evidence_alive(
        &reader,
        "src/refund.rs",
        "pub fn refund(amount: u32) {\nfn broken( {\n",
        "D",
        "src/refund.rs#refund",
        "pub fn refund(amount: u64) {",
        None,
    ));
    assert!(!is_trace_evidence_alive(
        &reader,
        "src/refund.rs",
        "pub fn refund() {}\n",
        "D",
        "src/refund.rs",
        "",
        None,
    ));
}

#[test]
fn target_hash_keeps_comment_and_whitespace_edits_alive_and_detects_body_drift() {
    let reader = AstGrepReader::load().unwrap();
    let mut layer = make_layer(vec![make_item(SPEC, "I1", &["src/refund.rs#refund"]), {
        let mut item = make_item(SPEC, "A1", &[]);
        item.covers = vec![make_iri(SPEC, "I1")];
        item.checks = vec!["tests/refund.rs#caps_refund".to_owned()];
        item
    }]);
    layer.items[0].title = "refund stays within limit".to_owned();

    let project_files = vec!["src/refund.rs".to_owned(), "tests/refund.rs".to_owned()];
    let original = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(amount: u64) -> u64 {\n    amount.min(100)\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use crate::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        );

    let findings = check_intent(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
    )
    .unwrap();
    let converged: Vec<_> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .collect();
    assert!(!converged.is_empty(), "{findings:?}");
    assert!(
        converged
            .iter()
            .all(|finding| !finding.target_hash.is_empty())
    );

    let links: Vec<TraceLink> = converged
        .iter()
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();

    let reformatted = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(amount: u64) -> u64 {\n    // comment ignored by canonical body hash\n    amount.min(100)\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use crate::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        );
    let reformatted_states: Vec<TraceState> = judge_trace_links_with_reader(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| reformatted.read(path),
        |_| true,
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(reformatted_states, vec![TraceState::Alive; links.len()]);

    let modified_body = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub fn refund(amount: u64) -> u64 {\n    amount.min(999)\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use crate::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        );
    let body_drift_states: Vec<TraceState> = judge_trace_links_with_reader(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| modified_body.read(path),
        |_| true,
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(body_drift_states, vec![TraceState::Drift; links.len()]);

    let legacy_links: Vec<TraceLink> = links
        .into_iter()
        .map(|mut link| {
            link.target_hash.clear();
            link
        })
        .collect();
    let legacy_states: Vec<TraceState> = judge_trace_links_with_reader(
        &legacy_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| modified_body.read(path),
        |_| true,
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(legacy_states, vec![TraceState::Alive; legacy_links.len()]);
}
