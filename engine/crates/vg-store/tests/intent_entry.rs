#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::path::Path;

use vg_model::{BlockKind, SpecBlock, SpecExport, SpecField};
use vg_store::{Sharing, Store, read_intent_text, write_intent_file};

fn make_block(id: &str, fields: &[(&str, &str)]) -> SpecBlock {
    SpecBlock {
        id: id.into(),
        kind: BlockKind::find(&id[..1]).unwrap(),
        title: format!("title of {id}"),
        text: format!("body of {id}"),
        file: "docs/specs/2026-12-10-refund/spec.html".into(),
        line: 3,
        hash: "0a1b2c3d".into(),
        fields: fields
            .iter()
            .map(|(name, value)| SpecField {
                name: (*name).into(),
                value: (*value).into(),
                line: 4,
            })
            .collect(),
    }
}

fn make_export() -> SpecExport {
    SpecExport {
        format: 1,
        spec: "2026-12-10-refund".into(),
        file: "docs/specs/2026-12-10-refund/spec.html".into(),
        blocks: vec![
            make_block("I1", &[("at", "src/refund.rs")]),
            make_block("D2", &[("by", "사람")]),
            make_block(
                "A1",
                &[
                    ("covers", "I1, D2, 2026-12-01-old:D3"),
                    ("check", "tests/refund.rs, tests/cli.rs"),
                    ("evidence", "none"),
                ],
            ),
        ],
        work: Vec::new(),
    }
}

#[test]
fn an_acceptance_item_reads_back_its_covers_targets_and_check_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    store.import_intent(&make_export()).unwrap();
    let layer = store.read_intent_layer().unwrap();
    assert!(layer.broken.is_empty(), "{:?}", layer.broken);
    let a1 = layer.items.iter().find(|item| item.block == "A1").unwrap();
    assert_eq!(
        a1.covers,
        [
            "urn:vg:intent:2026-12-10-refund-i1",
            "urn:vg:intent:2026-12-10-refund-d2",
            "urn:vg:intent:2026-12-01-old-d3"
        ]
    );
    assert_eq!(a1.checks, ["tests/refund.rs", "tests/cli.rs"]);
}

#[test]
fn an_item_without_covers_or_check_has_empty_lists() {
    let layer =
        read_intent_text(Path::new("refund.json"), &write_intent_file(&make_export())).unwrap();
    for block in ["I1", "D2"] {
        let item = layer.items.iter().find(|item| item.block == block).unwrap();
        assert!(item.covers.is_empty(), "{block}");
        assert!(item.checks.is_empty(), "{block}");
    }
}

#[test]
fn only_the_check_field_of_each_item_becomes_its_checks() {
    let text = write_intent_file(&SpecExport {
        blocks: vec![
            make_block(
                "A1",
                &[("evidence", "tests/a.rs"), ("check", "tests/a1.rs")],
            ),
            make_block("A2", &[("check", " tests/a2.rs ,, ")]),
        ],
        ..make_export()
    });
    let layer = read_intent_text(Path::new("refund.json"), &text).unwrap();
    let find = |block: &str| {
        layer
            .items
            .iter()
            .find(|item| item.block == block)
            .unwrap()
            .checks
            .clone()
    };
    assert_eq!(find("A1"), ["tests/a1.rs"]);
    assert_eq!(find("A2"), ["tests/a2.rs"]);
}

#[test]
fn a_design_relation_reads_back_its_from_rel_and_to_fields_in_order() {
    let text = write_intent_file(&SpecExport {
        blocks: vec![make_block(
            "M1",
            &[
                ("from", "주문"),
                ("rel", "has"),
                ("to", "환불 요청"),
                ("at", "src/order.rs"),
            ],
        )],
        ..make_export()
    });
    let layer = read_intent_text(Path::new("refund.json"), &text).unwrap();
    let m1 = layer.items.iter().find(|item| item.block == "M1").unwrap();
    let read = |name: &str| {
        m1.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(read("from"), Some("주문"));
    assert_eq!(read("rel"), Some("has"));
    assert_eq!(read("to"), Some("환불 요청"));
}
