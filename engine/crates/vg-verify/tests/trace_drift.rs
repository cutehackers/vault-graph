#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, read_concept_text};
use vg_verify::{
    AstGrepReader, IntentVerdict, PlanOptions, ScipIndex, TraceJudgeOptions, TraceState,
    check_intent, check_intent_with_scip, is_trace_evidence_alive, judge_trace_links,
    judge_trace_links_with_options, judge_trace_links_with_reader,
    list_impacted_tests_with_options, list_promised_places,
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

fn push_tag(out: &mut Vec<u8>, field: u32, wire_type: u8) {
    push_varint(out, (u64::from(field) << 3) | u64::from(wire_type));
}

fn push_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    push_tag(out, field, 2);
    push_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn push_string_field(out: &mut Vec<u8>, field: u32, text: &str) {
    push_bytes_field(out, field, text.as_bytes());
}

fn push_varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
    push_tag(out, field, 0);
    push_varint(out, value);
}

fn encode_scip_occurrence(line: usize, symbol: &str, roles: i32) -> Vec<u8> {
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

fn encode_scip_impl_relationship(symbol: &str) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    push_varint_field(&mut out, 3, 1);
    out
}

fn encode_scip_symbol(symbol: &str, relationships: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, symbol);
    for relationship in relationships {
        push_bytes_field(&mut out, 4, relationship);
    }
    out
}

fn encode_scip_document(path: &str, occurrences: &[Vec<u8>], symbols: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_string_field(&mut out, 1, path);
    for occurrence in occurrences {
        push_bytes_field(&mut out, 2, occurrence);
    }
    for symbol in symbols {
        push_bytes_field(&mut out, 3, symbol);
    }
    out
}

fn encode_scip_index(documents: &[Vec<u8>]) -> ScipIndex {
    let mut out = Vec::new();
    push_bytes_field(&mut out, 1, b"metadata");
    for document in documents {
        push_bytes_field(&mut out, 2, document);
    }
    ScipIndex::decode(&out).unwrap()
}

fn build_recorded_links(findings: &[vg_verify::IntentFinding]) -> Vec<TraceLink> {
    findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect()
}

#[test]
fn target_hash_detects_same_file_callee_and_ignores_unrelated_or_field_edits() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv.title = "refund stays within limit".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/refund.rs#caps_refund".to_owned()];
    let layer = make_layer(vec![inv, acc]);

    let project_files = vec!["src/refund.rs".to_owned(), "tests/refund.rs".to_owned()];
    let original = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub struct Order { pub amount: u64 }\nfn calc_cap(amount: u64) -> u64 { amount.min(100) }\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\npub fn unrelated() -> u64 { 1 }\n",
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
    let links = build_recorded_links(&findings);
    assert!(!links.is_empty());

    let unrelated_and_field_changed = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub struct Order { pub amount: i64 }\nfn calc_cap(amount: u64) -> u64 { amount.min(100) }\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\npub fn unrelated() -> u64 { 999 }\n",
        )
        .with(
            "tests/refund.rs",
            "use crate::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        );
    let alive_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| unrelated_and_field_changed.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(alive_states, vec![TraceState::Alive; links.len()]);

    let callee_changed = HandFiles::default()
        .with(
            "src/refund.rs",
            "pub struct Order { pub amount: u64 }\nfn calc_cap(amount: u64) -> u64 { amount.min(500) }\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\npub fn unrelated() -> u64 { 1 }\n",
        )
        .with(
            "tests/refund.rs",
            "use crate::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        );
    let drift_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| callee_changed.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(drift_states, vec![TraceState::Drift; links.len()]);
}

#[test]
fn target_hash_detects_cross_file_import_callee_and_split_impl_edits() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_callee = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv_callee.title = "refund uses imported cap".to_owned();
    let mut acc_callee = make_item(SPEC, "A1", &[]);
    acc_callee.covers = vec![make_iri(SPEC, "I1")];
    acc_callee.checks = vec!["tests/refund.rs#caps_refund".to_owned()];

    let mut inv_gate = make_item(SPEC, "I2", &["src/gate.rs#Gate"]);
    inv_gate.title = "gate enforces rule".to_owned();
    let mut acc_gate = make_item(SPEC, "A2", &[]);
    acc_gate.covers = vec![make_iri(SPEC, "I2")];
    acc_gate.checks = vec!["tests/gate.rs#checks_gate".to_owned()];

    let layer = make_layer(vec![inv_callee, acc_callee, inv_gate, acc_gate]);
    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/cap.rs".to_owned(),
        "src/refund.rs".to_owned(),
        "src/gate.rs".to_owned(),
        "src/gate_impl.rs".to_owned(),
        "tests/refund.rs".to_owned(),
        "tests/gate.rs".to_owned(),
    ];
    let original = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\n")
        .with(
            "src/cap.rs",
            "pub fn calc_cap(amount: u64) -> u64 { amount.min(100) }\npub fn untouched() -> u64 { 1 }\n",
        )
        .with(
            "src/refund.rs",
            "use crate::cap::calc_cap;\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n",
        )
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 10 }\nimpl Gate {\n    pub fn allow(&self, n: u64) -> bool { check_inner(n) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        )
        .with(
            "tests/gate.rs",
            "use app::gate::Gate;\n#[test]\nfn checks_gate() {\n    assert!(Gate.allow(5));\n}\n",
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
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| {
            matches!(finding.block.as_str(), "I1" | "I2")
                && finding.verdict == IntentVerdict::Convergence
        })
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, &finding.block).unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 4, "{links:?}");

    let edited_import_and_split_callee = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod cap;\npub mod refund;\npub mod gate;\npub mod gate_impl;\n")
        .with(
            "src/cap.rs",
            "pub fn calc_cap(amount: u64) -> u64 { amount.min(999) }\npub fn untouched() -> u64 { 1 }\n",
        )
        .with(
            "src/refund.rs",
            "use crate::cap::calc_cap;\npub fn refund(amount: u64) -> u64 { calc_cap(amount) }\n",
        )
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nfn check_inner(n: u64) -> bool { n <= 999 }\nimpl Gate {\n    pub fn allow(&self, n: u64) -> bool { check_inner(n) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(150), 100);\n}\n",
        )
        .with(
            "tests/gate.rs",
            "use app::gate::Gate;\n#[test]\nfn checks_gate() {\n    assert!(Gate.allow(5));\n}\n",
        );

    let drift_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| edited_import_and_split_callee.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(drift_states, vec![TraceState::Drift; links.len()]);
}

#[test]
fn target_hash_tracks_scip_callees_and_avoids_false_drift_without_scip() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv.title = "refund calls policy trait".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/refund.rs#caps_refund".to_owned()];
    let layer = make_layer(vec![inv, acc]);

    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/refund.rs".to_owned(),
        "src/policy.rs".to_owned(),
        "src/strict.rs".to_owned(),
        "tests/refund.rs".to_owned(),
    ];
    let original = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod refund;\npub mod policy;\npub mod strict;\n")
        .with(
            "src/refund.rs",
            "pub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\n",
        )
        .with(
            "src/policy.rs",
            "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
        )
        .with(
            "src/strict.rs",
            "pub struct StrictPolicy;\nimpl StrictPolicy {\n    pub fn cap(&self, amount: u64) -> u64 { amount.min(100) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(&app::strict::StrictPolicy, 150), 100);\n}\n",
        );

    let scip = encode_scip_index(&[
        encode_scip_document(
            "src/refund.rs",
            &[encode_scip_occurrence(
                1,
                "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                0,
            )],
            &[],
        ),
        encode_scip_document(
            "src/policy.rs",
            &[encode_scip_occurrence(
                0,
                "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                1,
            )],
            &[],
        ),
        encode_scip_document(
            "src/strict.rs",
            &[encode_scip_occurrence(
                2,
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                1,
            )],
            &[encode_scip_symbol(
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                &[encode_scip_impl_relationship(
                    "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                )],
            )],
        ),
    ]);

    let tier1_findings = check_intent(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
    )
    .unwrap();
    let tier1_links = build_recorded_links(&tier1_findings);
    assert!(
        tier1_links
            .iter()
            .all(|link| !link.target_hash.contains('+')),
        "{tier1_links:?}"
    );
    let tier1_with_scip_states: Vec<TraceState> = judge_trace_links_with_options(
        &tier1_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| original.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        tier1_with_scip_states,
        vec![TraceState::Alive; tier1_links.len()]
    );

    let scip_findings = check_intent_with_scip(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
        Some(&scip),
    )
    .unwrap();
    let scip_links = build_recorded_links(&scip_findings);
    assert!(
        scip_links.iter().all(|link| link.target_hash.contains('+')),
        "{scip_links:?}"
    );

    let modified_impl = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with("src/lib.rs", "pub mod refund;\npub mod policy;\npub mod strict;\n")
        .with(
            "src/refund.rs",
            "pub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\n",
        )
        .with(
            "src/policy.rs",
            "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
        )
        .with(
            "src/strict.rs",
            "pub struct StrictPolicy;\nimpl StrictPolicy {\n    pub fn cap(&self, amount: u64) -> u64 { amount.min(999) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(&app::strict::StrictPolicy, 150), 100);\n}\n",
        );

    let drift_with_scip: Vec<TraceState> = judge_trace_links_with_options(
        &scip_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| modified_impl.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(drift_with_scip, vec![TraceState::Drift; scip_links.len()]);

    let alive_without_scip: Vec<TraceState> = judge_trace_links_with_options(
        &scip_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| modified_impl.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        alive_without_scip,
        vec![TraceState::Alive; scip_links.len()]
    );
}

#[test]
fn target_hash_filters_unused_imported_names_supports_reexported_types_enums_and_avoids_sibling_impls()
 {
    let reader = AstGrepReader::load().unwrap();
    let mut inv_refund = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv_refund.title = "refund uses reexported gate".to_owned();
    let mut acc_refund = make_item(SPEC, "A1", &[]);
    acc_refund.covers = vec![make_iri(SPEC, "I1")];
    acc_refund.checks = vec!["tests/refund.rs#caps_refund".to_owned()];

    let mut inv_mode = make_item(SPEC, "I2", &["src/mode.rs#Mode"]);
    inv_mode.title = "mode enum has split impl".to_owned();
    let mut acc_mode = make_item(SPEC, "A2", &[]);
    acc_mode.covers = vec![make_iri(SPEC, "I2")];
    acc_mode.checks = vec!["tests/mode.rs#checks_mode".to_owned()];

    let mut inv_strict = make_item(SPEC, "I3", &["src/strict.rs#cap"]);
    inv_strict.title = "strict policy caps amount".to_owned();
    let mut acc_strict = make_item(SPEC, "A3", &[]);
    acc_strict.covers = vec![make_iri(SPEC, "I3")];
    acc_strict.checks = vec!["tests/strict.rs#checks_strict".to_owned()];

    let layer = make_layer(vec![
        inv_refund, acc_refund, inv_mode, acc_mode, inv_strict, acc_strict,
    ]);

    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/other.rs".to_owned(),
        "src/gate.rs".to_owned(),
        "src/gate_impl.rs".to_owned(),
        "src/refund.rs".to_owned(),
        "src/mode.rs".to_owned(),
        "src/mode_impl.rs".to_owned(),
        "src/policy.rs".to_owned(),
        "src/strict.rs".to_owned(),
        "src/lenient.rs".to_owned(),
        "tests/refund.rs".to_owned(),
        "tests/mode.rs".to_owned(),
        "tests/strict.rs".to_owned(),
    ];

    let original = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with(
            "src/lib.rs",
            "pub mod other;\npub mod gate;\npub mod gate_impl;\npub mod refund;\npub mod mode;\npub mod mode_impl;\npub mod policy;\npub mod strict;\npub mod lenient;\npub use crate::gate::Gate;\n",
        )
        .with(
            "src/other.rs",
            "pub struct OtherType;\npub fn amount(value: u64) -> u64 { value + 1 }\n",
        )
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nimpl Gate {\n    pub fn allow(&self, amount: u64) -> bool { amount <= 100 }\n}\n",
        )
        .with(
            "src/refund.rs",
            "use crate::Gate;\nuse crate::other::OtherType;\npub fn refund(gate: &Gate, amount: u64) -> u64 {\n    if gate.allow(amount) { amount } else { 100 }\n}\n",
        )
        .with("src/mode.rs", "pub enum Mode { Strict, Lenient }\n")
        .with(
            "src/mode_impl.rs",
            "use crate::mode::Mode;\nimpl Mode {\n    pub fn is_strict(&self) -> bool { matches!(self, Mode::Strict) }\n}\n",
        )
        .with(
            "src/policy.rs",
            "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
        )
        .with(
            "src/strict.rs",
            "use crate::policy::Policy;\npub struct StrictPolicy;\nimpl Policy for StrictPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(100) }\n}\n",
        )
        .with(
            "src/lenient.rs",
            "use crate::policy::Policy;\npub struct LenientPolicy;\nimpl Policy for LenientPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(500) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(&app::Gate, 150), 100);\n}\n",
        )
        .with(
            "tests/mode.rs",
            "use app::mode::Mode;\n#[test]\nfn checks_mode() {\n    assert!(Mode::Strict.is_strict());\n}\n",
        )
        .with(
            "tests/strict.rs",
            "use app::policy::Policy;\n#[test]\nfn checks_strict() {\n    assert_eq!(app::strict::StrictPolicy.cap(150), 100);\n}\n",
        );

    let scip = encode_scip_index(&[
        encode_scip_document(
            "src/policy.rs",
            &[encode_scip_occurrence(
                0,
                "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                1,
            )],
            &[],
        ),
        encode_scip_document(
            "src/strict.rs",
            &[encode_scip_occurrence(
                3,
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                1,
            )],
            &[encode_scip_symbol(
                "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().",
                &[encode_scip_impl_relationship(
                    "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                )],
            )],
        ),
        encode_scip_document(
            "src/lenient.rs",
            &[encode_scip_occurrence(
                3,
                "rust-analyzer cargo pkg 0.1.0 LenientPolicy#cap().",
                1,
            )],
            &[encode_scip_symbol(
                "rust-analyzer cargo pkg 0.1.0 LenientPolicy#cap().",
                &[encode_scip_impl_relationship(
                    "rust-analyzer cargo pkg 0.1.0 Policy#cap().",
                )],
            )],
        ),
    ]);

    let findings = check_intent_with_scip(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
        Some(&scip),
    )
    .unwrap();

    let collect_links = |block: &str| -> Vec<TraceLink> {
        findings
            .iter()
            .filter(|finding| {
                finding.block == block && finding.verdict == IntentVerdict::Convergence
            })
            .map(|finding| TraceLink {
                item: IntentId::make(SPEC, block).unwrap(),
                place: finding.place.clone(),
                file: finding.file.clone(),
                evidence_line: finding.line.clone(),
                commit: COMMIT.to_owned(),
                target_hash: finding.target_hash.clone(),
            })
            .collect()
    };

    let refund_links = collect_links("I1");
    let mode_links = collect_links("I2");
    let strict_links = collect_links("I3");
    assert!(!refund_links.is_empty());
    assert!(!mode_links.is_empty());
    assert!(!strict_links.is_empty());

    let noise_edited = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with(
            "src/lib.rs",
            "pub mod other;\npub mod gate;\npub mod gate_impl;\npub mod refund;\npub mod mode;\npub mod mode_impl;\npub mod policy;\npub mod strict;\npub mod lenient;\npub use crate::gate::Gate;\n",
        )
        .with(
            "src/other.rs",
            "pub struct OtherType;\npub fn amount(value: u64) -> u64 { value + 999 }\n",
        )
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nimpl Gate {\n    pub fn allow(&self, amount: u64) -> bool { amount <= 100 }\n}\n",
        )
        .with(
            "src/refund.rs",
            "use crate::Gate;\nuse crate::other::OtherType;\npub fn refund(gate: &Gate, amount: u64) -> u64 {\n    if gate.allow(amount) { amount } else { 100 }\n}\n",
        )
        .with("src/mode.rs", "pub enum Mode { Strict, Lenient }\n")
        .with(
            "src/mode_impl.rs",
            "use crate::mode::Mode;\nimpl Mode {\n    pub fn is_strict(&self) -> bool { matches!(self, Mode::Strict) }\n}\n",
        )
        .with(
            "src/policy.rs",
            "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
        )
        .with(
            "src/strict.rs",
            "use crate::policy::Policy;\npub struct StrictPolicy;\nimpl Policy for StrictPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(100) }\n}\n",
        )
        .with(
            "src/lenient.rs",
            "use crate::policy::Policy;\npub struct LenientPolicy;\nimpl Policy for LenientPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(9999) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(&app::Gate, 150), 100);\n}\n",
        )
        .with(
            "tests/mode.rs",
            "use app::mode::Mode;\n#[test]\nfn checks_mode() {\n    assert!(Mode::Strict.is_strict());\n}\n",
        )
        .with(
            "tests/strict.rs",
            "use app::policy::Policy;\n#[test]\nfn checks_strict() {\n    assert_eq!(app::strict::StrictPolicy.cap(150), 100);\n}\n",
        );

    let refund_noise_states: Vec<TraceState> = judge_trace_links_with_options(
        &refund_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| noise_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        refund_noise_states,
        vec![TraceState::Alive; refund_links.len()]
    );

    let strict_noise_states: Vec<TraceState> = judge_trace_links_with_options(
        &strict_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| noise_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        strict_noise_states,
        vec![TraceState::Alive; strict_links.len()]
    );

    let real_edited = HandFiles::default()
        .with("Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\n")
        .with(
            "src/lib.rs",
            "pub mod other;\npub mod gate;\npub mod gate_impl;\npub mod refund;\npub mod mode;\npub mod mode_impl;\npub mod policy;\npub mod strict;\npub mod lenient;\npub use crate::gate::Gate;\n",
        )
        .with(
            "src/other.rs",
            "pub struct OtherType;\npub fn amount(value: u64) -> u64 { value + 1 }\n",
        )
        .with("src/gate.rs", "pub struct Gate;\n")
        .with(
            "src/gate_impl.rs",
            "use crate::gate::Gate;\nimpl Gate {\n    pub fn allow(&self, amount: u64) -> bool { amount <= 500 }\n}\n",
        )
        .with(
            "src/refund.rs",
            "use crate::Gate;\nuse crate::other::OtherType;\npub fn refund(gate: &Gate, amount: u64) -> u64 {\n    if gate.allow(amount) { amount } else { 100 }\n}\n",
        )
        .with("src/mode.rs", "pub enum Mode { Strict, Lenient }\n")
        .with(
            "src/mode_impl.rs",
            "use crate::mode::Mode;\nimpl Mode {\n    pub fn is_strict(&self) -> bool { matches!(self, Mode::Lenient) }\n}\n",
        )
        .with(
            "src/policy.rs",
            "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
        )
        .with(
            "src/strict.rs",
            "use crate::policy::Policy;\npub struct StrictPolicy;\nimpl Policy for StrictPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(100) }\n}\n",
        )
        .with(
            "src/lenient.rs",
            "use crate::policy::Policy;\npub struct LenientPolicy;\nimpl Policy for LenientPolicy {\n    fn cap(&self, amount: u64) -> u64 { amount.min(500) }\n}\n",
        )
        .with(
            "tests/refund.rs",
            "use app::refund::refund;\n#[test]\nfn caps_refund() {\n    assert_eq!(refund(&app::Gate, 150), 100);\n}\n",
        )
        .with(
            "tests/mode.rs",
            "use app::mode::Mode;\n#[test]\nfn checks_mode() {\n    assert!(Mode::Strict.is_strict());\n}\n",
        )
        .with(
            "tests/strict.rs",
            "use app::policy::Policy;\n#[test]\nfn checks_strict() {\n    assert_eq!(app::strict::StrictPolicy.cap(150), 100);\n}\n",
        );

    let refund_drift_states: Vec<TraceState> = judge_trace_links_with_options(
        &refund_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| real_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(
        refund_drift_states,
        vec![TraceState::Drift; refund_links.len()]
    );

    let mode_drift_states: Vec<TraceState> = judge_trace_links_with_options(
        &mode_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| real_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(mode_drift_states, vec![TraceState::Drift; mode_links.len()]);
}

#[test]
fn tier1_multi_hop_blocks_unrelated_homonym_parse_and_run_false_drift_and_plan() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/order.rs#process"]);
    inv.title = "order processes input via step1".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/order.rs#checks_order".to_owned()];
    let layer = make_layer(vec![inv, acc]);

    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/order.rs".to_owned(),
        "src/step1.rs".to_owned(),
        "src/other.rs".to_owned(),
        "src/unrelated.rs".to_owned(),
        "tests/order.rs".to_owned(),
    ];
    let make_files = |unrelated_body: &str, other_parse_body: &str, other_run_body: &str| {
        HandFiles::default()
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with(
                "src/lib.rs",
                "pub mod order;\npub mod step1;\npub mod other;\npub mod unrelated;\n",
            )
            .with(
                "src/order.rs",
                "use crate::step1::step1;\npub fn process(raw: &str) -> u64 { step1(raw) }\n",
            )
            .with(
                "src/step1.rs",
                "use crate::other::OtherType;\npub fn step1(raw: &str) -> u64 {\n    let _other = OtherType;\n    let _ = raw.run();\n    raw.parse::<u64>().unwrap_or(0)\n}\n",
            )
            .with(
                "src/other.rs",
                &format!(
                    "pub struct OtherType;\nimpl OtherType {{\n    pub fn run(&self) -> u64 {{ {other_run_body} }}\n}}\npub fn parse() -> u64 {{ {other_parse_body} }}\n"
                ),
            )
            .with(
                "src/unrelated.rs",
                &format!(
                    "pub fn parse() -> u64 {{ {unrelated_body} }}\npub fn run() -> u64 {{ {unrelated_body} }}\n"
                ),
            )
            .with(
                "tests/order.rs",
                "use app::order::process;\n#[test]\nfn checks_order() { assert_eq!(process(\"10\"), 10); }\n",
            )
    };
    let original = make_files("1", "2", "3");
    let edited_homonyms = make_files("999", "888", "777");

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
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 2, "{links:?}");

    let states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| edited_homonyms.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(states, vec![TraceState::Alive; links.len()]);

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| edited_homonyms.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert!(planned.is_empty(), "{planned:?}");
}

#[test]
fn tier1_multi_hop_detects_two_hop_imported_callee_and_terminates_on_cycles() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/order.rs#process"]);
    inv.title = "order calls step1 then step2".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/order.rs#checks_order".to_owned()];

    let mut cycle_inv = make_item(SPEC, "I2", &["src/cycle_a.rs#ping"]);
    cycle_inv.title = "cycle terminates deterministically".to_owned();
    let mut cycle_acc = make_item(SPEC, "A2", &[]);
    cycle_acc.covers = vec![make_iri(SPEC, "I2")];
    cycle_acc.checks = vec!["tests/cycle.rs#checks_cycle".to_owned()];

    let layer = make_layer(vec![inv, acc, cycle_inv, cycle_acc]);
    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/order.rs".to_owned(),
        "src/mid.rs".to_owned(),
        "src/leaf.rs".to_owned(),
        "src/cycle_a.rs".to_owned(),
        "src/cycle_b.rs".to_owned(),
        "tests/order.rs".to_owned(),
        "tests/cycle.rs".to_owned(),
    ];
    let make_files = |leaf_value: u64| {
        HandFiles::default()
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with(
                "src/lib.rs",
                "pub mod order;\npub mod mid;\npub mod leaf;\npub mod cycle_a;\npub mod cycle_b;\n",
            )
            .with(
                "src/order.rs",
                "use crate::mid::step1;\npub fn process(x: u64) -> u64 { step1(x) }\n",
            )
            .with(
                "src/mid.rs",
                "use crate::leaf::step2;\npub fn step1(x: u64) -> u64 { step2(x) }\n",
            )
            .with(
                "src/leaf.rs",
                &format!("pub fn step2(x: u64) -> u64 {{ x.min({leaf_value}) }}\n"),
            )
            .with(
                "src/cycle_a.rs",
                "use crate::cycle_b::pong;\npub fn ping(n: u64) -> u64 { if n == 0 { 0 } else { pong(n - 1) } }\n",
            )
            .with(
                "src/cycle_b.rs",
                "use crate::cycle_a::ping;\npub fn pong(n: u64) -> u64 { if n == 0 { 0 } else { ping(n - 1) } }\n",
            )
            .with(
                "tests/order.rs",
                "use app::order::process;\n#[test]\nfn checks_order() { assert_eq!(process(150), 100); }\n",
            )
            .with(
                "tests/cycle.rs",
                "use app::cycle_a::ping;\n#[test]\nfn checks_cycle() { assert_eq!(ping(2), 0); }\n",
            )
    };
    let original = make_files(100);
    let edited_hop2 = make_files(500);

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
    let order_links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(order_links.len(), 2, "{order_links:?}");

    let states: Vec<TraceState> = judge_trace_links_with_options(
        &order_links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| edited_hop2.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(states, vec![TraceState::Drift; order_links.len()]);

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| edited_hop2.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert_eq!(planned, vec!["tests/order.rs#checks_order".to_owned()]);
}

#[test]
fn tier2_scip_multi_hop_detects_three_hop_trait_implementation_drift_and_plan() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv.title = "refund enforces 3-hop policy chain".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/refund.rs#caps_refund".to_owned()];
    let layer = make_layer(vec![inv, acc]);

    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/refund.rs".to_owned(),
        "src/policy.rs".to_owned(),
        "src/strict.rs".to_owned(),
        "src/limiter.rs".to_owned(),
        "src/floor.rs".to_owned(),
        "tests/refund.rs".to_owned(),
    ];
    let make_files = |floor_limit: u64| {
        HandFiles::default()
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with(
                "src/lib.rs",
                "pub mod refund;\npub mod policy;\npub mod strict;\npub mod limiter;\npub mod floor;\n",
            )
            .with(
                "src/refund.rs",
                "pub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\n",
            )
            .with(
                "src/policy.rs",
                "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
            )
            .with(
                "src/strict.rs",
                "pub struct StrictPolicy;\nimpl StrictPolicy {\n    pub fn cap(&self, amount: u64) -> u64 {\n        let limiter = crate::limiter::Limiter;\n        limiter.clamp(amount)\n    }\n}\n",
            )
            .with(
                "src/limiter.rs",
                "pub struct Limiter;\nimpl Limiter {\n    pub fn clamp(&self, amount: u64) -> u64 {\n        crate::floor::apply_floor(amount)\n    }\n}\n",
            )
            .with(
                "src/floor.rs",
                &format!("pub fn apply_floor(amount: u64) -> u64 {{ amount.min({floor_limit}) }}\n"),
            )
            .with(
                "tests/refund.rs",
                "use app::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(&app::strict::StrictPolicy, 150), 100); }\n",
            )
    };
    let original = make_files(100);
    let edited_hop3 = make_files(999);

    let policy_sym = "rust-analyzer cargo pkg 0.1.0 Policy#cap().";
    let strict_sym = "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().";
    let clamp_sym = "rust-analyzer cargo pkg 0.1.0 Limiter#clamp().";
    let floor_sym = "rust-analyzer cargo pkg 0.1.0 floor/apply_floor().";
    let scip = encode_scip_index(&[
        encode_scip_document(
            "src/refund.rs",
            &[encode_scip_occurrence(1, policy_sym, 0)],
            &[],
        ),
        encode_scip_document(
            "src/policy.rs",
            &[encode_scip_occurrence(0, policy_sym, 1)],
            &[],
        ),
        encode_scip_document(
            "src/strict.rs",
            &[
                encode_scip_occurrence(2, strict_sym, 1),
                encode_scip_occurrence(4, clamp_sym, 0),
            ],
            &[encode_scip_symbol(
                strict_sym,
                &[encode_scip_impl_relationship(policy_sym)],
            )],
        ),
        encode_scip_document(
            "src/limiter.rs",
            &[
                encode_scip_occurrence(2, clamp_sym, 1),
                encode_scip_occurrence(3, floor_sym, 0),
            ],
            &[],
        ),
        encode_scip_document(
            "src/floor.rs",
            &[encode_scip_occurrence(0, floor_sym, 1)],
            &[],
        ),
    ]);

    let findings = check_intent_with_scip(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
        Some(&scip),
    )
    .unwrap();
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 2, "{links:?}");

    let states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| edited_hop3.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(states, vec![TraceState::Drift; links.len()]);

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| edited_hop3.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: Some(&scip),
            ..PlanOptions::default()
        },
    );
    assert_eq!(planned, vec!["tests/refund.rs#caps_refund".to_owned()]);
}

#[test]
fn tier1_multi_hop_scopes_go_python_typescript_and_aliased_imports_without_homonym_leak() {
    let reader = AstGrepReader::load().unwrap();

    let mut go_inv = make_item(SPEC, "I1", &["cmd/order.go#Process"]);
    go_inv.title = "go order uses leaf step2".to_owned();
    let mut go_acc = make_item(SPEC, "A1", &[]);
    go_acc.covers = vec![make_iri(SPEC, "I1")];
    go_acc.checks = vec!["cmd/order_test.go#TestOrder".to_owned()];

    let mut py_inv = make_item(SPEC, "I2", &["order.py#process"]);
    py_inv.title = "python order uses leaf step2".to_owned();
    let mut py_acc = make_item(SPEC, "A2", &[]);
    py_acc.covers = vec![make_iri(SPEC, "I2")];
    py_acc.checks = vec!["test_order.py#test_order".to_owned()];

    let mut ts_inv = make_item(SPEC, "I3", &["src/order.ts#process"]);
    ts_inv.title = "ts order uses namespace and alias".to_owned();
    let mut ts_acc = make_item(SPEC, "A3", &[]);
    ts_acc.covers = vec![make_iri(SPEC, "I3")];
    ts_acc.checks = vec!["tests/order.test.ts#checks order".to_owned()];

    let mut rs_inv = make_item(SPEC, "I4", &["src/order.rs#process"]);
    rs_inv.title = "rust order isolates cross-function qualifiers and follows alias".to_owned();
    let mut rs_acc = make_item(SPEC, "A4", &[]);
    rs_acc.covers = vec![make_iri(SPEC, "I4")];
    rs_acc.checks = vec!["tests/order.rs#checks_order".to_owned()];

    let layer = make_layer(vec![
        go_inv, go_acc, py_inv, py_acc, ts_inv, ts_acc, rs_inv, rs_acc,
    ]);

    let project_files = vec![
        "go.mod".to_owned(),
        "cmd/order.go".to_owned(),
        "cmd/order_test.go".to_owned(),
        "mid/mid.go".to_owned(),
        "leaf/leaf.go".to_owned(),
        "order.py".to_owned(),
        "mid.py".to_owned(),
        "leaf.py".to_owned(),
        "test_order.py".to_owned(),
        "package.json".to_owned(),
        "src/order.ts".to_owned(),
        "src/mid.ts".to_owned(),
        "src/leaf.ts".to_owned(),
        "src/aliased.ts".to_owned(),
        "tests/order.test.ts".to_owned(),
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/order.rs".to_owned(),
        "src/mid.rs".to_owned(),
        "src/other.rs".to_owned(),
        "src/leaf.rs".to_owned(),
        "tests/order.rs".to_owned(),
    ];

    let make_files = |homonym_val: u64, real_val: u64| {
        HandFiles::default()
            .with("go.mod", "module app\n\ngo 1.22\n")
            .with(
                "cmd/order.go",
                "package cmd\n\nimport \"app/mid\"\n\nfunc Process(x int) int {\n\treturn mid.Step1(x)\n}\n",
            )
            .with(
                "cmd/order_test.go",
                "package cmd_test\n\nimport (\n\t\"testing\"\n\t\"app/cmd\"\n)\n\nfunc TestOrder(t *testing.T) {\n\tif cmd.Process(10) != 10 {\n\t\tt.Fatal(\"bad\")\n\t}\n}\n",
            )
            .with(
                "mid/mid.go",
                "package mid\n\nimport \"app/leaf\"\n\nfunc parse(x int) int { return x }\n\nfunc Step1(x int) int {\n\treturn leaf.Step2(parse(x))\n}\n",
            )
            .with(
                "leaf/leaf.go",
                &format!(
                    "package leaf\n\nfunc Step2(x int) int {{ return x + {real_val} }}\nfunc parse() int {{ return {homonym_val} }}\n"
                ),
            )
            .with(
                "order.py",
                "from mid import step1\n\ndef process(x):\n    return step1(x)\n",
            )
            .with(
                "mid.py",
                "import leaf\n\ndef parse(x):\n    return x\n\ndef step1(x):\n    return leaf.step2(parse(x))\n",
            )
            .with(
                "leaf.py",
                &format!(
                    "def step2(x):\n    return x + {real_val}\n\ndef parse():\n    return {homonym_val}\n"
                ),
            )
            .with(
                "test_order.py",
                "from order import process\n\ndef test_order():\n    assert process(1) == 2\n",
            )
            .with("package.json", "{\"name\": \"app\"}\n")
            .with(
                "src/order.ts",
                "import { step1 } from './mid';\nexport function process(x: number): number { return step1(x); }\n",
            )
            .with(
                "src/mid.ts",
                "import * as ns from './leaf';\nimport { scale as applyScale } from './aliased';\nfunction parse(x: number): number { return x; }\nexport function step1(x: number): number { return ns.step2(applyScale(parse(x))); }\n",
            )
            .with(
                "src/leaf.ts",
                &format!(
                    "export function step2(x: number): number {{ return x + {real_val}; }}\nexport function parse(): number {{ return {homonym_val}; }}\n"
                ),
            )
            .with(
                "src/aliased.ts",
                &format!("export function scale(x: number): number {{ return x * {real_val}; }}\n"),
            )
            .with(
                "tests/order.test.ts",
                "import { process } from '../src/order';\ntest('checks order', () => { expect(process(1)).toBe(2); });\n",
            )
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with(
                "src/lib.rs",
                "pub mod order;\npub mod mid;\npub mod other;\npub mod leaf;\n",
            )
            .with(
                "src/order.rs",
                "use crate::mid::step1;\npub fn process(raw: &str) -> u64 { step1(raw) }\n",
            )
            .with(
                "src/mid.rs",
                "use crate::other;\nuse crate::leaf::step2 as run_step2;\npub fn step1(raw: &str) -> u64 {\n    let base = other::keep(raw.parse::<u64>().unwrap_or(0));\n    run_step2(base)\n}\npub fn unrelated_fn() -> u64 {\n    other::parse()\n}\n",
            )
            .with(
                "src/other.rs",
                &format!(
                    "pub fn keep(x: u64) -> u64 {{ x }}\npub fn parse() -> u64 {{ {homonym_val} }}\n"
                ),
            )
            .with(
                "src/leaf.rs",
                &format!("pub fn step2(x: u64) -> u64 {{ x + {real_val} }}\n"),
            )
            .with(
                "tests/order.rs",
                "use app::order::process;\n#[test]\nfn checks_order() { assert_eq!(process(\"1\"), 2); }\n",
            )
    };

    let original = make_files(1, 1);
    let homonym_edited = make_files(999, 1);
    let real_edited = make_files(1, 777);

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
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| {
            finding.verdict == IntentVerdict::Convergence && !finding.target_hash.is_empty()
        })
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, &finding.block).unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 8, "{links:?}");

    let homonym_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| homonym_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(homonym_states, vec![TraceState::Alive; links.len()]);

    let homonym_plan = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| homonym_edited.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert!(homonym_plan.is_empty(), "{homonym_plan:?}");

    let real_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| real_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(real_states, vec![TraceState::Drift; links.len()]);

    let real_plan = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| real_edited.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert_eq!(
        real_plan,
        vec![
            "cmd/order_test.go#TestOrder".to_owned(),
            "test_order.py#test_order".to_owned(),
            "tests/order.rs#checks_order".to_owned(),
            "tests/order.test.ts#checks order".to_owned(),
        ]
    );
}

#[test]
fn depth_zero_tier1_guards_unrelated_member_homonyms_and_tracks_related_container_methods() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/order.rs#process"]);
    inv.title = "order validates input".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/order.rs#checks_order".to_owned()];
    let layer = make_layer(vec![inv, acc]);
    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/order.rs".to_owned(),
        "tests/order.rs".to_owned(),
    ];
    let make_files = |unrelated_body: &str, related_body: &str| {
        HandFiles::default()
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with("src/lib.rs", "pub mod order;\n")
            .with(
                "src/order.rs",
                &format!(
                    "pub struct Order;\nimpl Order {{\n    pub fn validate(&self, amount: u64) -> u64 {{ {related_body} }}\n}}\npub struct Other;\nimpl Other {{\n    pub fn parse(&self) -> u64 {{ {unrelated_body} }}\n}}\npub fn process(raw: &str, order: &Order) -> u64 {{\n    let parsed = raw.parse::<u64>().unwrap_or(0);\n    order.validate(parsed)\n}}\n"
                ),
            )
            .with(
                "tests/order.rs",
                "use app::order::{Order, process};\n#[test]\nfn checks_order() { assert_eq!(process(\"10\", &Order), 10); }\n",
            )
    };
    let original = make_files("1", "amount");
    let unrelated_edited = make_files("999", "amount");
    let related_edited = make_files("1", "amount.min(100)");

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
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 2, "{links:?}");

    let unrelated_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| unrelated_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(unrelated_states, vec![TraceState::Alive; links.len()]);

    let unrelated_plan = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| unrelated_edited.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert!(unrelated_plan.is_empty(), "{unrelated_plan:?}");

    let related_states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| related_edited.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: None,
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(related_states, vec![TraceState::Drift; links.len()]);

    let related_plan = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| related_edited.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: None,
            ..PlanOptions::default()
        },
    );
    assert_eq!(related_plan, vec!["tests/order.rs#checks_order".to_owned()]);
}

#[test]
fn tier2_scip_expands_same_file_helper_at_depth_zero_to_trait_impl() {
    let reader = AstGrepReader::load().unwrap();
    let mut inv = make_item(SPEC, "I1", &["src/refund.rs#refund"]);
    inv.title = "refund enforces cap via local helper and trait".to_owned();
    let mut acc = make_item(SPEC, "A1", &[]);
    acc.covers = vec![make_iri(SPEC, "I1")];
    acc.checks = vec!["tests/refund.rs#caps_refund".to_owned()];
    let layer = make_layer(vec![inv, acc]);
    let project_files = vec![
        "Cargo.toml".to_owned(),
        "src/lib.rs".to_owned(),
        "src/refund.rs".to_owned(),
        "src/policy.rs".to_owned(),
        "src/strict.rs".to_owned(),
        "tests/refund.rs".to_owned(),
    ];
    let make_files = |cap_limit: u64| {
        HandFiles::default()
            .with(
                "Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
            )
            .with(
                "src/lib.rs",
                "pub mod refund;\npub mod policy;\npub mod strict;\n",
            )
            .with(
                "src/refund.rs",
                "fn run_local_cap(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    policy.cap(amount)\n}\npub fn refund(policy: &dyn crate::policy::Policy, amount: u64) -> u64 {\n    run_local_cap(policy, amount)\n}\n",
            )
            .with(
                "src/policy.rs",
                "pub trait Policy { fn cap(&self, amount: u64) -> u64; }\n",
            )
            .with(
                "src/strict.rs",
                &format!(
                    "pub struct StrictPolicy;\nimpl StrictPolicy {{\n    pub fn cap(&self, amount: u64) -> u64 {{ amount.min({cap_limit}) }}\n}}\n"
                ),
            )
            .with(
                "tests/refund.rs",
                "use app::refund::refund;\n#[test]\nfn caps_refund() { assert_eq!(refund(&app::strict::StrictPolicy, 150), 100); }\n",
            )
    };
    let original = make_files(100);
    let edited_impl = make_files(999);

    let policy_sym = "rust-analyzer cargo pkg 0.1.0 Policy#cap().";
    let strict_sym = "rust-analyzer cargo pkg 0.1.0 StrictPolicy#cap().";
    let scip = encode_scip_index(&[
        encode_scip_document(
            "src/refund.rs",
            &[encode_scip_occurrence(1, policy_sym, 0)],
            &[],
        ),
        encode_scip_document(
            "src/policy.rs",
            &[encode_scip_occurrence(0, policy_sym, 1)],
            &[],
        ),
        encode_scip_document(
            "src/strict.rs",
            &[encode_scip_occurrence(2, strict_sym, 1)],
            &[encode_scip_symbol(
                strict_sym,
                &[encode_scip_impl_relationship(policy_sym)],
            )],
        ),
    ]);

    let findings = check_intent_with_scip(
        &layer,
        &read_concept_text(""),
        Some(&project_files),
        &reader,
        |path: &Path| original.read(path),
        None,
        COMMIT,
        Some(&scip),
    )
    .unwrap();
    let links: Vec<TraceLink> = findings
        .iter()
        .filter(|finding| finding.block == "I1" && finding.verdict == IntentVerdict::Convergence)
        .map(|finding| TraceLink {
            item: IntentId::make(SPEC, "I1").unwrap(),
            place: finding.place.clone(),
            file: finding.file.clone(),
            evidence_line: finding.line.clone(),
            commit: COMMIT.to_owned(),
            target_hash: finding.target_hash.clone(),
        })
        .collect();
    assert_eq!(links.len(), 2, "{links:?}");

    let states: Vec<TraceState> = judge_trace_links_with_options(
        &links,
        &layer,
        &[],
        Some(&reader),
        |path: &Path| edited_impl.read(path),
        |_| true,
        TraceJudgeOptions {
            project_files: Some(&project_files),
            scip: Some(&scip),
            ..TraceJudgeOptions::default()
        },
    )
    .into_iter()
    .map(|judgment| judgment.state)
    .collect();
    assert_eq!(states, vec![TraceState::Drift; links.len()]);

    let planned = list_impacted_tests_with_options(
        &layer,
        &reader,
        |path: &Path| edited_impl.read(path),
        |path: &Path| original.read(path),
        PlanOptions {
            head_files: Some(&project_files),
            base_files: Some(&project_files),
            scip: Some(&scip),
            ..PlanOptions::default()
        },
    );
    assert_eq!(planned, vec!["tests/refund.rs#caps_refund".to_owned()]);
}
