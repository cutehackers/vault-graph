#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;

use vg_store::{ConceptLine, ConceptMap, Sharing, Store, is_pattern_match, read_concept_text};

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    (dir, store)
}

#[test]
fn each_line_gives_a_concept_and_its_patterns() {
    let map = read_concept_text("주문: src/order.rs\n\n환불 요청:  src/refund.rs   src/refund/\n");
    assert!(map.broken.is_empty(), "{:?}", map.broken);
    assert_eq!(
        map.lines,
        [
            ConceptLine {
                concept: "주문".into(),
                patterns: vec!["src/order.rs".into()],
            },
            ConceptLine {
                concept: "환불 요청".into(),
                patterns: vec!["src/refund.rs".into(), "src/refund/".into()],
            },
        ]
    );
    assert_eq!(
        map.find_patterns("환불 요청"),
        ["src/refund.rs", "src/refund/"]
    );
    assert!(map.find_patterns("배송").is_empty());
}

#[test]
fn the_map_is_read_from_the_ontology_folder() {
    let (_dir, store) = make_store();
    let path = store.locate_concept_file();
    assert_eq!(path, store.locate_root().join("ontology").join("concepts"));
    fs::write(&path, "주문: src/order.rs\n").unwrap();
    let map = store.read_concept_map().unwrap();
    assert_eq!(map.find_patterns("주문"), ["src/order.rs"]);
}

#[test]
fn no_map_file_is_an_empty_map() {
    let (_dir, store) = make_store();
    assert_eq!(store.read_concept_map().unwrap(), ConceptMap::default());
}

#[test]
fn a_broken_line_is_named_and_the_other_lines_are_kept() {
    let map = read_concept_text(
        "주문: src/order.rs\n주문 없음\n: src/x.rs\n빈 패턴:\n제외: !src/a.rs\n묶음: src/[abc].rs\n물음: src/?.rs\n별셋: src/a**.rs\n환불: src/refund.rs\n",
    );
    assert_eq!(
        map.lines
            .iter()
            .map(|line| line.concept.as_str())
            .collect::<Vec<_>>(),
        ["주문", "환불"]
    );
    assert_eq!(map.broken.len(), 7, "{:?}", map.broken);
    assert!(map.broken.iter().any(|line| line.contains("!src/a.rs")));
    assert!(map.broken.iter().any(|line| line.contains("src/[abc].rs")));
}

#[test]
fn a_file_path_matches_only_itself() {
    assert!(is_pattern_match("src/refund.rs", "src/refund.rs"));
    assert!(is_pattern_match("/src/refund.rs", "src/refund.rs"));
    assert!(!is_pattern_match("src/refund.rs", "src/refund.rs.bak"));
    assert!(!is_pattern_match("src/refund.rs", "lib/src/refund.rs"));
}

#[test]
fn a_folder_pattern_matches_every_file_under_it() {
    assert!(is_pattern_match("src/refund/", "src/refund/mod.rs"));
    assert!(is_pattern_match("src/refund/", "src/refund/deep/a.rs"));
    assert!(!is_pattern_match("src/refund/", "src/refund"));
    assert!(!is_pattern_match("src/refund/", "src/refunds/a.rs"));
}

#[test]
fn a_pattern_without_a_slash_matches_at_any_depth() {
    assert!(is_pattern_match("refund.rs", "src/refund.rs"));
    assert!(is_pattern_match("refund.rs", "refund.rs"));
    assert!(is_pattern_match("*.rs", "a/b/c.rs"));
}

#[test]
fn a_star_stays_inside_one_folder() {
    assert!(is_pattern_match("src/*.rs", "src/refund.rs"));
    assert!(is_pattern_match("src/re*nd.rs", "src/refund.rs"));
    assert!(!is_pattern_match("src/*.rs", "src/refund/mod.rs"));
}

#[test]
fn two_stars_cross_folders() {
    assert!(is_pattern_match("src/**/refund.rs", "src/refund.rs"));
    assert!(is_pattern_match("src/**/refund.rs", "src/a/b/refund.rs"));
    assert!(is_pattern_match("**/refund.rs", "x/refund.rs"));
    assert!(is_pattern_match("src/**", "src/a/b.rs"));
    assert!(!is_pattern_match("src/**", "lib/a.rs"));
}

#[test]
fn the_first_matching_line_owns_a_file() {
    let map = read_concept_text("환불 요청: src/refund/request.rs\n환불: src/refund/\n");
    assert_eq!(map.find_concept("src/refund/request.rs"), Some("환불 요청"));
    assert_eq!(map.find_concept("src/refund/mod.rs"), Some("환불"));
    assert_eq!(map.find_concept("src/order.rs"), None);
}

fn make_named_entity(id: &str, label: &str, aliases: &[&str]) -> vg_model::Entity {
    vg_model::Entity {
        id: vg_model::EntityId::make(id).unwrap(),
        label: label.into(),
        aliases: aliases.iter().map(|alias| (*alias).into()).collect(),
        kinds: Vec::new(),
        anchors: Vec::new(),
        evidence: vg_model::Evidence {
            source: vg_model::Source::Document {
                path: String::new(),
            },
            quote: String::new(),
        },
        merged_into: None,
    }
}

#[test]
fn a_concept_name_finds_the_entity_whose_folded_name_is_the_same() {
    let ontology = vg_store::Ontology {
        entities: vec![
            make_named_entity("payment", "결제", &["Billing_API"]),
            make_named_entity("order", "Order Service", &[]),
        ],
        ..vg_store::Ontology::default()
    };
    let found = |name: &str| {
        ontology
            .find_named_entity(name)
            .map(|entity| entity.label.as_str())
    };
    assert_eq!(found("결제"), Some("결제"));
    assert_eq!(found("  billing-api "), Some("결제"));
    assert_eq!(found("order_service"), Some("Order Service"));
    assert_eq!(found("ORDER-SERVICE"), Some("Order Service"));
    assert_eq!(found("billing"), None);
    assert_eq!(found("주문"), None);
    assert_eq!(
        vg_store::Ontology::fold_name("Billing_API-v2"),
        "billing api v2"
    );
}
