#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::fs;

use serde_json::{Value, json};
use vg_model::{
    Entity, EntityId, Evidence, Kind, KindId, Published, RelationSchema, Source, SpecExport,
    read_spec_export,
};
use vg_store::{Ontology, Store};
use vg_verify::{RelationVerdict, Unresolved, check_relations, split_relation_name};

fn make_evidence() -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/deploy.md".into(),
        },
        quote: "the payment service runs on the main host".into(),
    }
}

fn publish_entity(store: &Store, name: &str, aliases: &[&str], kind: Option<&KindId>) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            kinds: kind.cloned().into_iter().collect(),
            anchors: Vec::new(),
            evidence: make_evidence(),
            merged_into: None,
        }))
        .unwrap();
}

fn publish_kind(store: &Store, name: &str) -> KindId {
    let id = KindId::make(name).unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: id.clone(),
            label: name.into(),
            description: format!("Things of {name}."),
            parent: None,
        }))
        .unwrap();
    id
}

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    let service = publish_kind(&store, "service");
    let host = publish_kind(&store, "host");
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("runs on", &service, &host).unwrap(),
        ))
        .unwrap();
    publish_entity(&store, "payment service", &["pay-svc"], Some(&service));
    publish_entity(&store, "main host", &[], Some(&host));
    publish_entity(&store, "order service", &[], Some(&service));
    publish_entity(&store, "cache", &[], None);
    (dir, store)
}

fn make_relation(id: &str, from: &str, rel: &str, to: &str) -> Value {
    json!({
        "id": id,
        "kind": "M",
        "title": format!("{from} {rel} {to}"),
        "text": "",
        "file": "docs/specs/2026-12-09-deploy/spec.html",
        "line": 10,
        "hash": "0a1b2c3d",
        "fields": [
            { "name": "from", "value": from, "line": 11 },
            { "name": "rel", "value": rel, "line": 12 },
            { "name": "to", "value": to, "line": 13 },
            { "name": "at", "value": "src/pay.rs", "line": 14 },
        ],
    })
}

fn make_export(blocks: Vec<Value>) -> SpecExport {
    let value = json!({
        "format": 1,
        "spec": "2026-12-09-deploy",
        "file": "docs/specs/2026-12-09-deploy/spec.html",
        "blocks": blocks,
    });
    read_spec_export(&value.to_string()).unwrap()
}

fn make_six_relations() -> SpecExport {
    make_export(vec![
        json!({
            "id": "D1",
            "kind": "D",
            "title": "a decision",
            "text": "",
            "file": "docs/specs/2026-12-09-deploy/spec.html",
            "line": 3,
            "hash": "00000000",
            "fields": [],
        }),
        make_relation("M1", "Pay_Svc", "runsOn", "Main-Host"),
        make_relation("M2", "main host", "runsOn", "payment service"),
        make_relation("M3", "payment service", "runsOn", "order service"),
        make_relation("M4", "payment service", "dependsOn", "order service"),
        make_relation("M5", "refund queue", "runsOn", "main host"),
        make_relation("M6", "payment service", "runsOn", "cache"),
    ])
}

fn read_entities(store: &Store) -> String {
    fs::read_to_string(store.locate_root().join("ontology").join("entities.jsonl")).unwrap()
}

fn load(store: &Store) -> Ontology {
    store.load().unwrap()
}

#[test]
fn every_relation_that_does_not_fit_gets_one_named_line_and_fits_are_counted() {
    let (_dir, store) = make_store();
    let entities_before = read_entities(&store);
    let report = check_relations(&load(&store), &make_six_relations());

    assert_eq!(report.fitting, 1);
    let blocks: Vec<&str> = report
        .findings
        .iter()
        .map(|finding| finding.block.as_str())
        .collect();
    assert_eq!(blocks, ["M2", "M3", "M4", "M5", "M6"]);

    let lines = report.format_lines();
    assert_eq!(
        lines,
        [
            "reversed: M2 main host runsOn payment service: the frame has runs on from service to host",
            "undefined between kinds: M3 payment service runsOn order service: the frame has runs on, but not from service to service",
            "no relation schema: M4 payment service dependsOn order service: the frame has no relation named depends on",
            "unchecked: M5 refund queue runsOn main host: no entity is named refund queue",
            "unchecked: M6 payment service runsOn cache: the entity cache has no kind",
            "fits: 1",
        ]
    );
    assert_eq!(read_entities(&store), entities_before);
    assert_eq!(load(&store).entities.len(), 4);
}

#[test]
fn verdicts_name_what_the_frame_says() {
    let (_dir, store) = make_store();
    let report = check_relations(&load(&store), &make_six_relations());
    let verdicts: Vec<&RelationVerdict> = report
        .findings
        .iter()
        .map(|finding| &finding.verdict)
        .collect();
    let service = KindId::make("service").unwrap();
    let host = KindId::make("host").unwrap();
    assert_eq!(
        verdicts,
        [
            &RelationVerdict::Reversed {
                from: service.clone(),
                to: host,
            },
            &RelationVerdict::Undefined {
                from: service.clone(),
                to: service,
            },
            &RelationVerdict::NoDefinition,
            &RelationVerdict::Unchecked(vec![Unresolved::NoEntity("refund queue".into())]),
            &RelationVerdict::Unchecked(vec![Unresolved::NoKind("cache".into())]),
        ]
    );
}

#[test]
fn a_relation_without_a_field_or_with_two_unknown_names_is_unchecked() {
    let (_dir, store) = make_store();
    let mut missing_rel = make_relation("M1", "payment service", "runsOn", "main host");
    missing_rel["fields"] = json!([
        { "name": "from", "value": "payment service", "line": 11 },
        { "name": "to", "value": "main host", "line": 13 },
    ]);
    let export = make_export(vec![
        missing_rel,
        make_relation("M2", "queue", "runsOn", "cache"),
    ]);
    let report = check_relations(&load(&store), &export);
    assert_eq!(report.fitting, 0);
    assert_eq!(
        report.format_lines(),
        [
            "unchecked: M1 payment service ? main host: the block has no rel field",
            "unchecked: M2 queue runsOn cache: no entity is named queue; the entity cache has no kind",
            "fits: 0",
        ]
    );
}

#[test]
fn an_export_without_design_relations_reports_only_the_count() {
    let (_dir, store) = make_store();
    let report = check_relations(&load(&store), &make_export(Vec::new()));
    assert!(report.findings.is_empty());
    assert_eq!(report.format_lines(), ["fits: 0"]);
}

#[test]
fn relation_names_are_split_before_capital_letters() {
    assert_eq!(split_relation_name("runsOn"), "runs on");
    assert_eq!(split_relation_name("hasRefund"), "has refund");
    assert_eq!(split_relation_name("uses"), "uses");
    assert_eq!(split_relation_name("callsHTTPClient"), "calls http client");
    assert_eq!(split_relation_name("runs on"), "runs on");
}

#[test]
fn forbidden_schemas_report_forbidden_including_via_kind_hierarchy_and_leave_non_matching_unchecked()
 {
    let (_dir, store) = make_store();
    let ui = publish_kind(&store, "ui");
    let db = publish_kind(&store, "db");
    let web_ui = KindId::make("web-ui").unwrap();
    let sql_db = KindId::make("sql-db").unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: web_ui.clone(),
            label: "web-ui".into(),
            description: "Browser UI".into(),
            parent: Some(ui.clone()),
        }))
        .unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: sql_db.clone(),
            label: "sql-db".into(),
            description: "Relational DB".into(),
            parent: Some(db.clone()),
        }))
        .unwrap();

    let mut forbidden = RelationSchema::make("calls", &ui, &db).unwrap();
    forbidden.forbidden = true;
    store
        .publish_relation_schema(&Published::wrap_original(forbidden))
        .unwrap();

    publish_entity(&store, "checkout page", &[], Some(&web_ui));
    publish_entity(&store, "billing db", &[], Some(&sql_db));
    publish_entity(
        &store,
        "auth service",
        &[],
        Some(&KindId::make("service").unwrap()),
    );

    let export = make_export(vec![
        make_relation("M1", "checkout page", "calls", "billing db"),
        make_relation("M2", "auth service", "calls", "billing db"),
    ]);
    let report = check_relations(&load(&store), &export);
    assert_eq!(report.fitting, 0);
    assert_eq!(
        report.findings[0].verdict,
        RelationVerdict::Forbidden { from: ui, to: db }
    );
    assert_eq!(report.findings[1].verdict, RelationVerdict::NoDefinition);
    assert_eq!(
        report.format_lines(),
        [
            "forbidden: M1 checkout page calls billing db: the frame forbids calls from ui to db",
            "no relation schema: M2 auth service calls billing db: the frame has no relation named calls",
            "fits: 0",
        ]
    );
}
