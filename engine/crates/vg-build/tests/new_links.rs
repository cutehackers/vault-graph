#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use vg_build::{NewLinkAnswer, read_settled_links, settle_new_link, undo};
use vg_model::SettledLinks;
use vg_model::{Approver, Judgment};
use vg_store::Store;

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    (dir, store)
}

fn record(store: &Store, at: u64, action: &str, target: &str, details: &[(&str, &str)]) {
    store
        .record_judgment(&Judgment {
            at,
            by: Approver::Terminal,
            action: action.to_owned(),
            target: target.to_owned(),
            details: details
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        })
        .unwrap();
}

fn pair(left: &str, right: &str) -> (String, String) {
    (left.to_owned(), right.to_owned())
}

fn set_of(pairs: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    pairs
        .iter()
        .map(|(left, right)| pair(left, right))
        .collect()
}

#[test]
fn writes_a_detail_line_with_target_and_details() {
    let (_dir, store) = make_store();
    let recorded = settle_new_link(
        &store,
        Approver::Conversation,
        NewLinkAnswer::Detail,
        "환불",
        "결제",
        "src/refund.rs",
        "use crate::payment;",
        "",
    )
    .unwrap();
    let judgments = store.read_judgments().unwrap();
    assert_eq!(judgments.len(), 1);
    let line = &judgments[0];
    assert_eq!(line.action, "new_link_detail");
    assert_eq!(line.target, "환불 -> 결제");
    assert_eq!(line.by, Approver::Conversation);
    assert_eq!(
        line.details,
        BTreeMap::from([
            ("file".to_owned(), "src/refund.rs".to_owned()),
            ("evidence".to_owned(), "use crate::payment;".to_owned()),
        ])
    );
    assert_eq!(recorded.at, line.at);
    assert_eq!(recorded.action, "new_link_detail");
    assert_eq!(recorded.target, "환불 -> 결제");
}

#[test]
fn writes_a_to_spec_line() {
    let (_dir, store) = make_store();
    settle_new_link(
        &store,
        Approver::Viewer,
        NewLinkAnswer::ToSpec,
        "주문",
        "재고",
        "src/order.rs",
        "stock::reserve",
        "vg review open",
    )
    .unwrap();
    let judgments = store.read_judgments().unwrap();
    assert_eq!(judgments[0].action, "new_link_to_spec");
    assert_eq!(judgments[0].target, "주문 -> 재고");
    assert_eq!(judgments[0].by, Approver::Viewer);
    assert_eq!(
        judgments[0].details.get("words").map(String::as_str),
        Some("vg review open")
    );
}

#[test]
fn keeps_the_words_of_the_person_with_the_file_and_evidence() {
    let (_dir, store) = make_store();
    settle_new_link(
        &store,
        Approver::Conversation,
        NewLinkAnswer::ToSpec,
        "환불",
        "결제",
        "src/refund.rs",
        "use crate::payment;",
        "1번은 스펙에 추가",
    )
    .unwrap();
    assert_eq!(
        store.read_judgments().unwrap()[0].details,
        BTreeMap::from([
            ("file".to_owned(), "src/refund.rs".to_owned()),
            ("evidence".to_owned(), "use crate::payment;".to_owned()),
            ("words".to_owned(), "1번은 스펙에 추가".to_owned()),
        ])
    );
}

#[test]
fn keeps_each_writer_kind() {
    let (_dir, store) = make_store();
    for by in [Approver::Terminal, Approver::Conversation, Approver::Viewer] {
        settle_new_link(&store, by, NewLinkAnswer::Detail, "a", "b", "f", "e", "").unwrap();
    }
    let writers: Vec<&str> = store
        .read_judgments()
        .unwrap()
        .iter()
        .map(|judgment| judgment.by.read_text())
        .collect();
    assert_eq!(writers, ["terminal", "conversation", "viewer"]);
}

#[test]
fn reads_each_pair_once_in_its_recorded_direction() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_detail", "환불 -> 결제", &[]);
    record(&store, 11, "new_link_to_spec", "주문 -> 재고", &[]);
    record(&store, 12, "reject_term", "환불", &[]);
    assert_eq!(
        read_settled_links(&store).unwrap(),
        SettledLinks {
            detail: set_of(&[("환불", "결제")]),
            waiting: set_of(&[("주문", "재고")]),
        }
    );
}

#[test]
fn reads_nothing_from_an_empty_record() {
    let (_dir, store) = make_store();
    assert_eq!(read_settled_links(&store).unwrap(), SettledLinks::default());
}

#[test]
fn to_spec_after_detail_is_waiting() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_detail", "환불 -> 결제", &[]);
    record(&store, 20, "new_link_to_spec", "결제 -> 환불", &[]);
    let settled = read_settled_links(&store).unwrap();
    assert!(settled.detail.is_empty());
    assert_eq!(settled.waiting, set_of(&[("결제", "환불")]));
}

#[test]
fn detail_after_to_spec_is_detail() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_to_spec", "환불 -> 결제", &[]);
    record(&store, 20, "new_link_detail", "환불 -> 결제", &[]);
    let settled = read_settled_links(&store).unwrap();
    assert_eq!(settled.detail, set_of(&[("환불", "결제")]));
    assert!(settled.waiting.is_empty());
}

#[test]
fn later_time_wins_over_line_order() {
    let (_dir, store) = make_store();
    record(&store, 30, "new_link_detail", "환불 -> 결제", &[]);
    record(&store, 20, "new_link_to_spec", "환불 -> 결제", &[]);
    let settled = read_settled_links(&store).unwrap();
    assert_eq!(settled.detail, set_of(&[("환불", "결제")]));
    assert!(settled.waiting.is_empty());
}

#[test]
fn undone_judgment_is_absent() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_detail", "환불 -> 결제", &[]);
    record(
        &store,
        20,
        "undo",
        "환불 -> 결제",
        &[("undoes", "new_link_detail"), ("undoes_at", "10")],
    );
    assert_eq!(read_settled_links(&store).unwrap(), SettledLinks::default());
}

#[test]
fn undoing_the_later_judgment_brings_back_the_earlier() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_detail", "환불 -> 결제", &[]);
    record(&store, 20, "new_link_to_spec", "환불 -> 결제", &[]);
    record(
        &store,
        30,
        "undo",
        "환불 -> 결제",
        &[("undoes", "new_link_to_spec"), ("undoes_at", "20")],
    );
    let settled = read_settled_links(&store).unwrap();
    assert_eq!(settled.detail, set_of(&[("환불", "결제")]));
    assert!(settled.waiting.is_empty());
}

#[test]
fn undo_of_a_written_line_removes_it() {
    let (_dir, store) = make_store();
    let recorded = settle_new_link(
        &store,
        Approver::Terminal,
        NewLinkAnswer::ToSpec,
        "환불",
        "결제",
        "src/refund.rs",
        "payment::charge",
        "vg new-links settle",
    )
    .unwrap();
    undo(&store, &[recorded], Approver::Terminal).unwrap();
    assert_eq!(read_settled_links(&store).unwrap(), SettledLinks::default());
}

#[test]
fn skips_a_target_without_an_arrow() {
    let (_dir, store) = make_store();
    record(&store, 10, "new_link_detail", "환불", &[]);
    assert_eq!(read_settled_links(&store).unwrap(), SettledLinks::default());
}
