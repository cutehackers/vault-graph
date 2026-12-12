#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::collections::BTreeMap;

use vg_model::{IntentId, TraceLink};
use vg_store::{IntentEntry, IntentLayer, WorkEntry};
use vg_verify::code_facts::DefinitionScope;
use vg_verify::why::{
    NearLine, WhyItem, explain_file, list_enclosing_definitions, list_replaced_items,
    read_source_paths,
};
use vg_verify::{Definition, IntentPlaces};

const SPEC: &str = "2026-12-10-refund";
const OLD_SPEC: &str = "2026-11-01-refund";
const OLDEST_SPEC: &str = "2026-10-01-refund";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const FILE: &str = "src/refund.rs";

fn make_iri(spec: &str, block: &str) -> String {
    IntentId::make(spec, block).unwrap().format_iri()
}

fn make_item(spec: &str, block: &str, places: &[&str]) -> IntentEntry {
    IntentEntry {
        iri: make_iri(spec, block),
        spec: spec.to_owned(),
        block: block.to_owned(),
        kind: block.get(..1).unwrap_or_default().to_owned(),
        title: format!("title of {block} in {spec}"),
        places: places.iter().map(|place| (*place).to_owned()).collect(),
        ..IntentEntry::default()
    }
}

fn make_decided(spec: &str, block: &str, by: &str, places: &[&str]) -> IntentEntry {
    let mut item = make_item(spec, block, places);
    item.fields = vec![
        ("by".to_owned(), by.to_owned()),
        ("status".to_owned(), "decided".to_owned()),
    ];
    item
}

fn make_layer() -> IntentLayer {
    let mut newest = make_decided(SPEC, "D2", "person (2026-12-10)", &[]);
    newest.supersedes = vec![make_iri(OLD_SPEC, "D4")];
    let mut older = make_decided(OLD_SPEC, "D4", "assumption", &[]);
    older.supersedes = vec![make_iri(OLDEST_SPEC, "D9"), make_iri(OLDEST_SPEC, "D8")];
    let oldest = make_decided(OLDEST_SPEC, "D9", "person", &[]);
    IntentLayer {
        items: vec![
            make_item(SPEC, "M1", &["src/refund.rs#validate"]),
            make_item(SPEC, "M2", &["src/refund.rs#Refund::settle"]),
            make_item(OLD_SPEC, "M5", &["src/refund.rs"]),
            newest,
            older,
            oldest,
            make_decided(SPEC, "I3", "person (2026-12-09)", &["./src/refund.rs"]),
            make_decided(OLD_SPEC, "I1", "assumption", &[]),
        ],
        work: vec![
            WorkEntry {
                iri: make_iri(SPEC, "work1"),
                spec: SPEC.to_owned(),
                items: vec![make_iri(SPEC, "D2")],
                files: vec![FILE.to_owned()],
            },
            WorkEntry {
                iri: make_iri(OLD_SPEC, "work1"),
                spec: OLD_SPEC.to_owned(),
                items: vec![make_iri(OLD_SPEC, "I1"), make_iri(OLD_SPEC, "D4")],
                files: vec![FILE.to_owned()],
            },
        ],
        broken: Vec::new(),
    }
}

fn make_sources() -> BTreeMap<String, String> {
    [
        (SPEC, "I3"),
        (SPEC, "D2"),
        (SPEC, "M1"),
        (SPEC, "M2"),
        (OLD_SPEC, "I1"),
        (OLD_SPEC, "M5"),
    ]
    .into_iter()
    .map(|(spec, block)| {
        (
            make_iri(spec, block),
            format!("docs/specs/{spec}/spec.html"),
        )
    })
    .collect()
}

fn list_names(items: &[WhyItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| format!("{}:{}", item.spec, item.block))
        .collect()
}

fn make_definition(line: usize, name: &str) -> Definition {
    Definition {
        line,
        name: name.to_owned(),
        kind: "function".to_owned(),
        scope: DefinitionScope::TopLevel,
    }
}

#[test]
fn a13_a_file_gets_its_items_in_table_order_with_by_source_and_the_replaced_chain() {
    let layer = make_layer();
    let places = IntentPlaces::build(&layer, &[], &[]);
    let found = explain_file(
        &layer,
        &places,
        &make_sources(),
        &[],
        FILE,
        &NearLine::default(),
    );
    assert!(found.near.is_empty());
    assert_eq!(
        list_names(&found.rest),
        [
            "2026-12-10-refund:I3",
            "2026-11-01-refund:I1",
            "2026-12-10-refund:D2",
            "2026-12-10-refund:M1",
            "2026-12-10-refund:M2",
            "2026-11-01-refund:M5",
        ]
    );
    let i3 = &found.rest[0];
    assert_eq!(i3.kind, "I");
    assert_eq!(i3.title, "title of I3 in 2026-12-10-refund");
    assert_eq!(i3.by, "person (2026-12-09)");
    assert_eq!(i3.source, "docs/specs/2026-12-10-refund/spec.html");
    assert!(i3.replaced.is_empty());
    let d2 = &found.rest[2];
    assert_eq!(d2.by, "person (2026-12-10)");
    let replaced: Vec<(&str, &str, &str)> = d2
        .replaced
        .iter()
        .map(|old| (old.spec.as_str(), old.block.as_str(), old.title.as_str()))
        .collect();
    assert_eq!(
        replaced,
        [
            (OLD_SPEC, "D4", "title of D4 in 2026-11-01-refund"),
            (OLDEST_SPEC, "D9", "title of D9 in 2026-10-01-refund"),
            (OLDEST_SPEC, "D8", ""),
        ]
    );
    let m1 = &found.rest[3];
    assert_eq!(m1.by, "");
}

#[test]
fn a13_more_than_five_items_all_come_and_a_file_with_nothing_gets_nothing() {
    let mut layer = IntentLayer::default();
    for number in 1..=9 {
        layer
            .items
            .push(make_item(SPEC, &format!("I{number}"), &[FILE]));
    }
    let places = IntentPlaces::build(&layer, &[], &[]);
    let near = NearLine::default();
    let found = explain_file(&layer, &places, &BTreeMap::new(), &[], FILE, &near);
    assert_eq!(found.rest.len(), 9);
    assert_eq!(found.rest[0].source, "");
    let nothing = explain_file(&layer, &places, &BTreeMap::new(), &[], "src/no.rs", &near);
    assert!(nothing.near.is_empty() && nothing.rest.is_empty());
}

#[test]
fn a13_the_replaced_chain_ends_on_a_loop() {
    let mut first = make_item(SPEC, "D1", &[]);
    first.supersedes = vec![make_iri(SPEC, "D2")];
    let mut second = make_item(SPEC, "D2", &[]);
    second.supersedes = vec![make_iri(SPEC, "D1")];
    let layer = IntentLayer {
        items: vec![first, second],
        ..IntentLayer::default()
    };
    assert_eq!(
        list_replaced_items(&layer, &make_iri(SPEC, "D1")),
        [make_iri(SPEC, "D2")]
    );
}

#[test]
fn a13_the_source_path_of_each_item_is_read_from_the_intent_file_text() {
    let text = "@prefix vg: <urn:vg:ns:> .\n\n# vg:begin <urn:vg:intent:2026-12-10-refund-d2>\n<urn:vg:intent:2026-12-10-refund-d2> a vg:IntentItem ;\n    vg:spec \"2026-12-10-refund\" ;\n    vg:sourceFile \"docs/specs/a \\\"b\\\"/spec.html\" ;\n    vg:line 7 ;\n    vg:text \"vg:sourceFile \\\"no\\\"\" .\n# vg:end <urn:vg:intent:2026-12-10-refund-d2>\n\n# vg:begin <urn:vg:intent:2026-12-10-refund-i1>\n<urn:vg:intent:2026-12-10-refund-i1> a vg:IntentItem ;\n    vg:sourceFile \"docs/specs/research/today.md\" ;\n    vg:line 9 .\n# vg:end <urn:vg:intent:2026-12-10-refund-i1>\n";
    assert_eq!(
        read_source_paths(text),
        [
            (
                "urn:vg:intent:2026-12-10-refund-d2".to_owned(),
                "docs/specs/a \"b\"/spec.html".to_owned()
            ),
            (
                "urn:vg:intent:2026-12-10-refund-i1".to_owned(),
                "docs/specs/research/today.md".to_owned()
            ),
        ]
    );
}

#[test]
fn a14_relations_at_the_definition_and_items_of_the_spec_traced_on_the_commit_come_first() {
    let layer = make_layer();
    let places = IntentPlaces::build(&layer, &[], &[]);
    let at_validate = NearLine {
        definitions: vec!["validate".to_owned()],
        commit: None,
    };
    let found = explain_file(&layer, &places, &make_sources(), &[], FILE, &at_validate);
    assert_eq!(list_names(&found.near), ["2026-12-10-refund:M1"]);
    assert_eq!(found.rest.len(), 5);
    let at_settle = NearLine {
        definitions: vec!["Refund".to_owned(), "settle".to_owned()],
        commit: None,
    };
    let found = explain_file(&layer, &places, &make_sources(), &[], FILE, &at_settle);
    assert_eq!(list_names(&found.near), ["2026-12-10-refund:M2"]);
    assert_eq!(found.rest.len(), 5);
    let traced = [
        TraceLink {
            item: IntentId::make(OLD_SPEC, "M5").unwrap(),
            place: FILE.to_owned(),
            file: FILE.to_owned(),
            evidence_line: "fn settle() {}".to_owned(),
            commit: COMMIT.to_owned(),
        },
        TraceLink {
            item: IntentId::make(SPEC, "M1").unwrap(),
            place: "src/other.rs#validate".to_owned(),
            file: "src/other.rs".to_owned(),
            evidence_line: "fn validate() {}".to_owned(),
            commit: COMMIT.to_owned(),
        },
    ];
    let on_commit = NearLine {
        definitions: Vec::new(),
        commit: Some(COMMIT.to_owned()),
    };
    let found = explain_file(&layer, &places, &make_sources(), &traced, FILE, &on_commit);
    assert_eq!(
        list_names(&found.near),
        ["2026-11-01-refund:I1", "2026-11-01-refund:M5"]
    );
    assert_eq!(found.rest.len(), 4);
    let other_commit = NearLine {
        definitions: Vec::new(),
        commit: Some("f".repeat(40)),
    };
    let found = explain_file(
        &layer,
        &places,
        &make_sources(),
        &traced,
        FILE,
        &other_commit,
    );
    assert!(found.near.is_empty());
    assert_eq!(found.rest.len(), 6);
}

#[test]
fn a14_the_definitions_around_a_line_are_listed_outermost_first_and_a_line_between_them_has_none() {
    let rust = "use std::fmt;\n\nstruct Refund {\n    amount: u8,\n}\n\nimpl Refund {\n    fn settle(\n        &self,\n    ) -> u8 {\n        let text = \"}\";\n        self.amount\n    }\n}\n\nconst LIMIT: u8 = 3;\n\nfn validate() -> bool {\n    true\n}\n";
    let definitions = [
        make_definition(2, "Refund"),
        make_definition(6, "Refund"),
        make_definition(7, "settle"),
        make_definition(15, "LIMIT"),
        make_definition(17, "validate"),
    ];
    let find = |line: usize| {
        list_enclosing_definitions(FILE, rust, &definitions, line)
            .into_iter()
            .map(|definition| (definition.name.as_str(), definition.line))
            .collect::<Vec<_>>()
    };
    assert_eq!(find(1), []);
    assert_eq!(find(2), []);
    assert_eq!(find(4), [("Refund", 2)]);
    assert_eq!(find(6), []);
    assert_eq!(find(7), [("Refund", 6)]);
    assert_eq!(find(9), [("Refund", 6), ("settle", 7)]);
    assert_eq!(find(12), [("Refund", 6), ("settle", 7)]);
    assert_eq!(find(14), [("Refund", 6)]);
    assert_eq!(find(16), [("LIMIT", 15)]);
    assert_eq!(find(17), []);
    assert_eq!(find(19), [("validate", 17)]);
    assert_eq!(find(21), []);
    assert_eq!(find(0), []);
    let python = "import os\n\ndef validate(\n    amount,\n):\n    limit = {}\n\n    return amount\n\nLIMIT = 3\n";
    let definitions = [make_definition(2, "validate")];
    let find = |line: usize| {
        list_enclosing_definitions("src/refund.py", python, &definitions, line)
            .into_iter()
            .map(|definition| definition.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(find(1), Vec::<&str>::new());
    assert_eq!(find(4), ["validate"]);
    assert_eq!(find(8), ["validate"]);
    assert_eq!(find(10), Vec::<&str>::new());
}
