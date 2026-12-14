#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use vg_model::{
    Entity, EntityId, Evidence, KindId, RelationSchema, Source, SpecExport, read_spec_export,
};
use vg_store::{ConceptLine, ConceptMap, IntentEntry, IntentLayer, Ontology};
use vg_verify::{
    FrameFit, NewLink, NewLinkReview, RelationVerdict, ReviewGroup, ReviewLine, SettledLinks,
    SettledPair, Unresolved, check_relations, list_new_link_review,
    list_new_link_review_with_files,
};

fn make_entity(name: &str, kind: Option<&str>) -> Entity {
    Entity {
        id: EntityId::make(name).unwrap(),
        label: name.to_owned(),
        aliases: Vec::new(),
        kinds: kind
            .map(|kind| KindId::make(kind).unwrap())
            .into_iter()
            .collect(),
        anchors: Vec::new(),
        evidence: Evidence {
            source: Source::Document {
                path: String::new(),
            },
            quote: String::new(),
        },
        merged_into: None,
    }
}

fn make_ontology() -> Ontology {
    let service = KindId::make("service").unwrap();
    let store = KindId::make("store").unwrap();
    Ontology {
        entities: vec![
            make_entity("환불", Some("service")),
            make_entity("결제", Some("service")),
            make_entity("주문", Some("service")),
            make_entity("배송", Some("service")),
            make_entity("main store", Some("store")),
            make_entity("로그", None),
        ],
        relation_schemas: vec![RelationSchema::make("serves", &store, &service).unwrap()],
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
                    reasons: vec!["no entity is named 알림".to_owned()],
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
        vec!["the entity 로그 has no kind".to_owned()]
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
fn review_groups_lines_under_from_concepts_with_running_numbers() {
    let review = list_new_link_review(
        &[
            make_link("환불", "배송", "src/환불/ship.rs"),
            make_link("주문", "결제", "src/주문/pay.rs"),
            make_link("환불", "결제", "src/환불/api.rs"),
        ],
        &make_ontology(),
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_default_map(),
    );
    assert_eq!(review.groups.len(), 1);
    let concepts: Vec<(&str, Vec<usize>)> = review.groups[0]
        .list_concepts()
        .into_iter()
        .map(|(from, lines)| (from, lines.iter().map(|line| line.number).collect()))
        .collect();
    assert_eq!(concepts, vec![("주문", vec![1]), ("환불", vec![2, 3])]);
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
        vec!["no entity is named 반환".to_owned()]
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
    reordered.entities.reverse();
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

fn make_serves_export(from: &str, to: &str) -> SpecExport {
    let value = serde_json::json!({
        "format": 1,
        "spec": "2026-12-11-binding",
        "file": "docs/specs/2026-12-11-binding/spec.html",
        "blocks": [{
            "id": "M1",
            "kind": "M",
            "title": format!("{from} serves {to}"),
            "text": "",
            "file": "docs/specs/2026-12-11-binding/spec.html",
            "line": 3,
            "hash": "0a1b2c3d",
            "fields": [
                { "name": "from", "value": from, "line": 4 },
                { "name": "rel", "value": "serves", "line": 5 },
                { "name": "to", "value": to, "line": 6 },
            ],
        }],
    });
    read_spec_export(&value.to_string()).unwrap()
}

fn judge_pair(ontology: &Ontology, from: &str, to: &str) -> (FrameFit, Option<RelationVerdict>) {
    let review = list_new_link_review(
        &[make_link(from, to, &format!("src/{from}/use.rs"))],
        ontology,
        &SettledLinks::default(),
        &IntentLayer::default(),
        &make_map(&[from, to]),
    );
    let report = check_relations(ontology, &make_serves_export(from, to));
    (
        review.groups[0].frame,
        report
            .findings
            .first()
            .map(|finding| finding.verdict.clone()),
    )
}

fn find_label<'a>(ontology: &'a Ontology, name: &str) -> Option<&'a str> {
    ontology
        .find_named_entity(name)
        .map(|entity| entity.label.as_str())
}

#[test]
fn store_matching_frame_grouping_and_m_block_check_pick_the_same_term() {
    let mut ontology = make_ontology();
    ontology.entities[4].aliases.push("Primary-DB".to_owned());

    assert_eq!(find_label(&ontology, "primary_db"), Some("main store"));
    assert_eq!(find_label(&ontology, "결제"), Some("결제"));
    assert_eq!(
        judge_pair(&ontology, "primary_db", "결제"),
        (FrameFit::Inside, None)
    );

    assert_eq!(find_label(&ontology, "알림"), None);
    assert_eq!(
        judge_pair(&ontology, "알림", "결제"),
        (
            FrameFit::Unchecked,
            Some(RelationVerdict::Unchecked(vec![Unresolved::NoEntity(
                "알림".to_owned()
            )]))
        )
    );

    assert_eq!(find_label(&ontology, "로그"), Some("로그"));
    assert_eq!(
        judge_pair(&ontology, "로그", "결제"),
        (
            FrameFit::Unchecked,
            Some(RelationVerdict::Unchecked(vec![Unresolved::NoKind(
                "로그".to_owned()
            )]))
        )
    );

    ontology.entities[4].aliases.push("알림".to_owned());
    assert_eq!(find_label(&ontology, "알림"), Some("main store"));
    assert_eq!(
        judge_pair(&ontology, "알림", "결제"),
        (FrameFit::Inside, None)
    );
    assert_eq!(
        judge_pair(&ontology, "결제", "알림"),
        (
            FrameFit::Inside,
            Some(RelationVerdict::Reversed {
                from: KindId::make("store").unwrap(),
                to: KindId::make("service").unwrap(),
            })
        )
    );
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

#[test]
fn review_counts_a_concept_with_spec_places_as_mapped() {
    let settled = SettledLinks {
        detail: make_pairs(&[("환불", "결제")]),
        waiting: make_pairs(&[("배송", "창고"), ("배송", "주문")]),
    };
    let placed = |iri: &str, from: &str, place: &str| {
        let mut block = make_m_block(iri, from, "");
        block.places = vec![place.to_owned()];
        block
    };
    let layer = IntentLayer {
        items: vec![
            placed("spec#M1", "환불", "src/refund.rs#refund"),
            placed("spec#M2", "결제", "src/pay.rs"),
            placed("spec#M3", "배송", "src/ship.rs"),
            placed("spec#M4", "창고", "../outside/stock.rs"),
            make_m_block("spec#M5", "주문", ""),
        ],
        ..IntentLayer::default()
    };
    let review = list_new_link_review(
        &[],
        &make_ontology(),
        &settled,
        &layer,
        &ConceptMap::default(),
    );
    assert_eq!(
        review.unmapped,
        vec![make_pair("배송", "주문"), make_pair("배송", "창고")]
    );
    let layer = IntentLayer {
        items: vec![
            placed("spec#M3", "배송", "src/ship.rs"),
            placed("spec#M4", "창고", "src/stock.rs"),
        ],
        ..IntentLayer::default()
    };
    let review = list_new_link_review(
        &[],
        &make_ontology(),
        &settled,
        &layer,
        &make_map(&["주문"]),
    );
    assert_eq!(
        review.waiting,
        vec![make_pair("배송", "주문"), make_pair("배송", "창고")]
    );
    assert_eq!(review.unmapped, vec![make_pair("환불", "결제")]);
}

#[test]
fn a22_review_keeps_a_pair_named_by_a_file_out_of_the_unmapped_lines() {
    let settled = SettledLinks {
        detail: make_pairs(&[("환불", "src/log.rs")]),
        waiting: make_pairs(&[("환불", "src/my ledger.ts"), ("환불", "Node.js")]),
    };
    let mut block = make_m_block("spec#M1", "환불", "");
    block.places = vec!["src/refund.ts".to_owned()];
    let layer = IntentLayer {
        items: vec![block],
        ..IntentLayer::default()
    };
    let review = list_new_link_review_with_files(
        &[],
        &make_ontology(),
        &settled,
        &layer,
        &ConceptMap::default(),
        &|name| ["src/log.rs", "src/my ledger.ts", "src/ledger.ts"].contains(&name),
    );
    assert_eq!(review.unmapped, vec![make_pair("환불", "Node.js")]);
    assert_eq!(review.waiting, vec![make_pair("환불", "src/my ledger.ts")]);
}

#[test]
fn a22_review_drops_a_waiting_pair_once_a_spec_places_a_concept_on_its_file() {
    let settled = SettledLinks {
        detail: BTreeSet::new(),
        waiting: make_pairs(&[("환불", "src/ledger.ts")]),
    };
    let placed = |iri: &str, from: &str, place: &str| {
        let mut block = make_m_block(iri, from, "");
        block.places = vec![place.to_owned()];
        block
    };
    let layer = IntentLayer {
        items: vec![
            placed("spec#M1", "환불", "src/refund.ts"),
            placed("spec#M2", "원장", "src/ledger.ts#appendLedger"),
        ],
        ..IntentLayer::default()
    };
    let review = list_new_link_review_with_files(
        &[],
        &make_ontology(),
        &settled,
        &layer,
        &ConceptMap::default(),
        &|name| ["src/log.rs", "src/my ledger.ts", "src/ledger.ts"].contains(&name),
    );
    assert!(review.waiting.is_empty(), "{:?}", review.waiting);
    assert!(review.unmapped.is_empty(), "{:?}", review.unmapped);
}
