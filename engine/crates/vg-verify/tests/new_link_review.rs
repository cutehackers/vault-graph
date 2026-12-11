#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use vg_model::{KindId, RelationDefinition, TermId};
use vg_store::{ConceptLine, ConceptMap, IntentEntry, IntentLayer, Ontology, StoredTerm};
use vg_verify::{
    FrameFit, NewLink, NewLinkReview, ReviewGroup, ReviewLine, SettledLinks, SettledPair,
    list_new_link_review,
};

fn make_term(name: &str, kind: Option<&str>) -> StoredTerm {
    StoredTerm {
        id: TermId::make(name).unwrap(),
        label: name.to_owned(),
        aliases: Vec::new(),
        parent: None,
        kind: kind.map(|kind| KindId::make(kind).unwrap()),
        evidence: None,
    }
}

fn make_ontology() -> Ontology {
    let service = KindId::make("service").unwrap();
    let store = KindId::make("store").unwrap();
    Ontology {
        terms: vec![
            make_term("환불", Some("service")),
            make_term("결제", Some("service")),
            make_term("주문", Some("service")),
            make_term("배송", Some("service")),
            make_term("main store", Some("store")),
            make_term("로그", None),
        ],
        relation_definitions: vec![RelationDefinition::make("serves", &store, &service).unwrap()],
        ..Ontology::default()
    }
}

fn make_map(concepts: &[&str]) -> ConceptMap {
    ConceptMap {
        lines: concepts
            .iter()
            .map(|concept| ConceptLine {
                concept: (*concept).to_owned(),
                patterns: vec![format!("src/{concept}/**")],
            })
            .collect(),
        broken: Vec::new(),
    }
}

fn make_default_map() -> ConceptMap {
    make_map(&["환불", "결제", "주문", "알림", "Main_Store", "배송", "로그"])
}

fn make_link(from: &str, to: &str, file: &str) -> NewLink {
    NewLink {
        from: from.to_owned(),
        to: to.to_owned(),
        file: file.to_owned(),
        evidence: format!("use crate::{to};"),
    }
}

fn make_m_block(iri: &str, from: &str, to: &str) -> IntentEntry {
    IntentEntry {
        iri: iri.to_owned(),
        kind: "M".to_owned(),
        fields: vec![
            ("from".to_owned(), from.to_owned()),
            ("to".to_owned(), to.to_owned()),
        ],
        ..IntentEntry::default()
    }
}

fn make_pairs(pairs: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    pairs
        .iter()
        .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
        .collect()
}

fn make_pair(from: &str, to: &str) -> SettledPair {
    SettledPair {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

fn list_three_links() -> Vec<NewLink> {
    vec![
        make_link("주문", "Main_Store", "src/주문/db.rs"),
        make_link("주문", "알림", "src/주문/notify.rs"),
        make_link("환불", "결제", "src/환불/api.rs"),
    ]
}

#[test]
fn review_orders_groups_outside_unchecked_inside_with_running_numbers() {
    let review = list_new_link_review(
        &list_three_links(),
        &make_ontology(),
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_default_map(),
    );
    assert_eq!(
        review.groups,
        vec![
            ReviewGroup {
                frame: FrameFit::Outside,
                lines: vec![ReviewLine {
                    number: 1,
                    link: make_link("환불", "결제", "src/환불/api.rs"),
                    reasons: Vec::new(),
                }],
            },
            ReviewGroup {
                frame: FrameFit::Unchecked,
                lines: vec![ReviewLine {
                    number: 2,
                    link: make_link("주문", "알림", "src/주문/notify.rs"),
                    reasons: vec!["no term is named 알림".to_owned()],
                }],
            },
            ReviewGroup {
                frame: FrameFit::Inside,
                lines: vec![ReviewLine {
                    number: 3,
                    link: make_link("주문", "Main_Store", "src/주문/db.rs"),
                    reasons: Vec::new(),
                }],
            },
        ]
    );
    assert_eq!(review.hidden, 0);
    assert!(review.waiting.is_empty());
    assert!(review.unmapped.is_empty());
}

#[test]
fn review_explains_a_term_without_a_kind() {
    let review = list_new_link_review(
        &[make_link("로그", "결제", "src/로그/sink.rs")],
        &make_ontology(),
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_default_map(),
    );
    assert_eq!(review.groups.len(), 1);
    assert_eq!(review.groups[0].frame, FrameFit::Unchecked);
    assert_eq!(
        review.groups[0].lines[0].reasons,
        vec!["the term 로그 has no kind".to_owned()]
    );
}

#[test]
fn review_sorts_lines_by_concept_names_inside_a_group() {
    let review = list_new_link_review(
        &[
            make_link("환불", "결제", "src/환불/api.rs"),
            make_link("배송", "결제", "src/배송/pay.rs"),
            make_link("결제", "주문", "src/결제/order.rs"),
        ],
        &make_ontology(),
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_default_map(),
    );
    let shown: Vec<(usize, &str, &str)> = review
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .map(|line| (line.number, line.link.from.as_str(), line.link.to.as_str()))
        .collect();
    assert_eq!(
        shown,
        vec![
            (1, "결제", "주문"),
            (2, "배송", "결제"),
            (3, "환불", "결제")
        ]
    );
}

#[test]
fn review_hides_detail_pairs_in_any_direction_and_file() {
    let settled = SettledLinks {
        detail: make_pairs(&[("환불", "결제")]),
        waiting: BTreeSet::new(),
    };
    let review = list_new_link_review(
        &[
            make_link("환불", "결제", "src/환불/other.rs"),
            make_link("결제", "환불", "src/결제/refund.rs"),
            make_link("주문", "알림", "src/주문/notify.rs"),
        ],
        &make_ontology(),
        &settled,
        &IntentLayer::default(),
        &make_default_map(),
    );
    let shown: Vec<&NewLink> = review
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .map(|line| &line.link)
        .collect();
    assert_eq!(
        shown,
        vec![&make_link("주문", "알림", "src/주문/notify.rs")]
    );
    assert_eq!(shown.len(), 1);
    assert_eq!(review.hidden, 1);
}

#[test]
fn review_counts_one_hidden_pair_once() {
    let settled = SettledLinks {
        detail: make_pairs(&[("결제", "환불")]),
        waiting: BTreeSet::new(),
    };
    let review = list_new_link_review(
        &[
            make_link("환불", "결제", "src/환불/api.rs"),
            make_link("결제", "환불", "src/결제/refund.rs"),
        ],
        &make_ontology(),
        &settled,
        &IntentLayer::default(),
        &make_default_map(),
    );
    assert!(review.groups.is_empty());
    assert_eq!(review.hidden, 1);
}

#[test]
fn review_shows_waiting_pairs_without_numbers() {
    let settled = SettledLinks {
        detail: BTreeSet::new(),
        waiting: make_pairs(&[("배송", "결제")]),
    };
    let review = list_new_link_review(
        &[
            make_link("배송", "결제", "src/배송/pay.rs"),
            make_link("환불", "결제", "src/환불/api.rs"),
        ],
        &make_ontology(),
        &settled,
        &IntentLayer::default(),
        &make_default_map(),
    );
    assert_eq!(review.waiting, vec![make_pair("배송", "결제")]);
    assert_eq!(review.groups.len(), 1);
    assert_eq!(review.groups[0].lines[0].number, 1);
    assert_eq!(review.groups[0].lines[0].link.from, "환불");
    assert_eq!(review.hidden, 0);
}

#[test]
fn review_drops_waiting_pairs_an_approved_m_block_covers() {
    let settled = SettledLinks {
        detail: BTreeSet::new(),
        waiting: make_pairs(&[("배송", "결제"), ("환불", "결제")]),
    };
    let layer = IntentLayer {
        items: vec![make_m_block("spec#M1", "결제", "배송")],
        ..IntentLayer::default()
    };
    let review = list_new_link_review(
        &[make_link("배송", "결제", "src/배송/pay.rs")],
        &make_ontology(),
        &settled,
        &layer,
        &make_default_map(),
    );
    assert_eq!(review.waiting, vec![make_pair("환불", "결제")]);
    assert!(review.groups.is_empty());
}

#[test]
fn review_keeps_waiting_pairs_when_the_covering_block_is_superseded() {
    let settled = SettledLinks {
        detail: BTreeSet::new(),
        waiting: make_pairs(&[("배송", "결제")]),
    };
    let mut newer = make_m_block("spec#M2", "주문", "결제");
    newer.supersedes = vec!["spec#M1".to_owned()];
    let layer = IntentLayer {
        items: vec![make_m_block("spec#M1", "배송", "결제"), newer],
        ..IntentLayer::default()
    };
    let review = list_new_link_review(&[], &make_ontology(), &settled, &layer, &make_default_map());
    assert_eq!(review.waiting, vec![make_pair("배송", "결제")]);
}

#[test]
fn review_reports_settled_pairs_outside_the_concept_map() {
    let settled = SettledLinks {
        detail: make_pairs(&[("환불", "결제")]),
        waiting: make_pairs(&[("배송", "창고")]),
    };
    let review = list_new_link_review(
        &[make_link("반환", "결제", "src/반환/api.rs")],
        &make_ontology(),
        &settled,
        &IntentLayer::default(),
        &make_map(&["반환", "결제", "배송"]),
    );
    assert_eq!(
        review.unmapped,
        vec![make_pair("배송", "창고"), make_pair("환불", "결제")]
    );
    assert!(review.waiting.is_empty());
    assert_eq!(review.groups.len(), 1);
    assert_eq!(review.groups[0].lines[0].link.from, "반환");
    assert_eq!(
        review.groups[0].lines[0].reasons,
        vec!["no term is named 반환".to_owned()]
    );
}

#[test]
fn review_is_the_same_for_the_same_and_shuffled_inputs() {
    let settled = SettledLinks {
        detail: make_pairs(&[("배송", "결제")]),
        waiting: make_pairs(&[("결제", "주문")]),
    };
    let mut links = list_three_links();
    links.push(make_link("배송", "결제", "src/배송/pay.rs"));
    links.push(make_link("결제", "주문", "src/결제/order.rs"));
    links.push(make_link("결제", "환불", "src/결제/refund.rs"));
    let ontology = make_ontology();
    let layer = IntentLayer::default();
    let map = make_default_map();
    let first = list_new_link_review(&links, &ontology, &settled, &layer, &map);
    let again = list_new_link_review(&links, &ontology, &settled, &layer, &map);
    assert_eq!(first, again);
    let mut shuffled = links.clone();
    shuffled.reverse();
    shuffled.rotate_left(2);
    let mut reordered = make_ontology();
    reordered.terms.reverse();
    let other = list_new_link_review(&shuffled, &reordered, &settled, &layer, &map);
    assert_eq!(first, other);
    let numbers: Vec<usize> = first
        .groups
        .iter()
        .flat_map(|group| &group.lines)
        .map(|line| line.number)
        .collect();
    assert_eq!(numbers, vec![1, 2, 3]);
    assert_eq!(first.hidden, 1);
}

#[test]
fn review_matches_the_term_check_of_m_blocks() {
    let review: NewLinkReview = list_new_link_review(
        &[make_link("주문", "MAIN-store", "src/주문/db.rs")],
        &make_ontology(),
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_map(&["주문", "MAIN-store"]),
    );
    assert_eq!(review.groups[0].frame, FrameFit::Inside);
}

#[test]
fn verify_crate_has_no_build_or_model_dependency() {
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let parsed: toml::Table = toml::from_str(&manifest).unwrap();
    let names: Vec<&String> = ["dependencies", "dev-dependencies", "build-dependencies"]
        .iter()
        .filter_map(|section| parsed.get(*section).and_then(toml::Value::as_table))
        .flat_map(toml::Table::keys)
        .collect();
    assert!(!names.is_empty());
    for name in names {
        assert_ne!(name, "vg-build");
        assert_ne!(name, "vg-cli");
        for model in ["anthropic", "openai", "reqwest", "ureq", "hyper"] {
            assert!(!name.contains(model), "{name}");
        }
    }
}
