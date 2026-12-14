#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use vg_build::{
    Correction, NamedDefinition, NamedTriple, Quote, correct, keep_both, list_conflicts,
    replace_fact, replay, undo, vault,
};
use vg_model::{
    Approver, Entity, EntityId, Evidence, Fact, Kind, KindId, Published, RelationSchema, Source,
    Triple,
};
use vg_store::{LocalConfig, Sharing, Store, VaultRef};

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    (dir, store)
}

fn make_evidence(path: &str, quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: path.to_owned(),
        },
        quote: quote.to_owned(),
    }
}

#[test]
fn merging_entities_keeps_tombstone_and_preserves_historical_references() {
    let (_dir, store) = make_store();
    let service = KindId::make("service").unwrap();
    let db = KindId::make("database").unwrap();
    for (id, label) in [(&service, "service"), (&db, "database")] {
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: id.clone(),
                label: label.into(),
                description: String::new(),
                parent: None,
            }))
            .unwrap();
    }
    let old_id = EntityId::make("old-pay").unwrap();
    let new_id = EntityId::make("billing-api").unwrap();
    let db_id = EntityId::make("billing-db").unwrap();
    for entity in [
        Entity {
            id: old_id.clone(),
            label: "old-pay".into(),
            aliases: vec!["구결제".into()],
            kinds: vec![service.clone()],
            anchors: vec!["src/old_pay.rs".into()],
            evidence: make_evidence("docs/a.md", "old-pay"),
            merged_into: None,
        },
        Entity {
            id: new_id.clone(),
            label: "billing-api".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: vec!["src/billing.rs".into()],
            evidence: make_evidence("docs/a.md", "billing-api"),
            merged_into: None,
        },
        Entity {
            id: db_id.clone(),
            label: "billing-db".into(),
            aliases: Vec::new(),
            kinds: vec![db.clone()],
            anchors: Vec::new(),
            evidence: make_evidence("docs/a.md", "billing-db"),
            merged_into: None,
        },
    ] {
        store
            .publish_entity(&Published::wrap_original(entity))
            .unwrap();
    }
    let fact = Fact::make_from_triple(
        Triple {
            subject: old_id.clone(),
            predicate: "uses".into(),
            object: db_id.clone(),
        },
        "old-pay uses billing-db".into(),
        make_evidence("docs/a.md", "old-pay uses billing-db"),
    )
    .unwrap();
    store.publish_fact(&Published::wrap_original(fact)).unwrap();

    correct(
        &store,
        &Correction::MergeEntities {
            entity: "old-pay".into(),
            into: "billing-api".into(),
        },
        Approver::Viewer,
    )
    .unwrap();

    let ontology = store.load().unwrap();
    assert_eq!(ontology.resolve_entity_id(&old_id), new_id);
    let tombstone = ontology.find_raw_entity(&old_id).unwrap();
    assert_eq!(tombstone.merged_into.as_ref(), Some(&new_id));
    let kept = ontology.find_entity(&new_id).unwrap();
    assert!(kept.aliases.contains(&"old-pay".to_owned()));
    assert!(kept.aliases.contains(&"구결제".to_owned()));
    assert!(kept.kinds.contains(&service));
    assert!(kept.anchors.contains(&"src/old_pay.rs".to_owned()));
    assert_eq!(ontology.find_named_entity("구결제").unwrap().id, new_id);
    assert_eq!(
        ontology.find_anchored_entity("src/old_pay.rs").unwrap().id,
        new_id
    );
}

#[test]
fn frame_and_fact_corrections_and_undo_replay_work_on_format_two() {
    let (_dir, store) = make_store();
    let svc = KindId::make("service").unwrap();
    let db = KindId::make("database").unwrap();
    for (id, label) in [(&svc, "service"), (&db, "database")] {
        store
            .publish_kind(&Published::wrap_original(Kind {
                id: id.clone(),
                label: label.into(),
                description: String::new(),
                parent: None,
            }))
            .unwrap();
    }
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("uses", &svc, &db).unwrap(),
        ))
        .unwrap();
    for (id, kind) in [("app", &svc), ("postgres", &db), ("mysql", &db)] {
        store
            .publish_entity(&Published::wrap_original(Entity {
                id: EntityId::make(id).unwrap(),
                label: id.into(),
                aliases: Vec::new(),
                kinds: vec![kind.clone()],
                anchors: Vec::new(),
                evidence: make_evidence("docs/a.md", id),
                merged_into: None,
            }))
            .unwrap();
    }

    let snapshot = store.take_snapshot().unwrap();
    let add_pg = Correction::AddFact {
        fact: NamedTriple {
            subject: "app".into(),
            predicate: "uses".into(),
            object: "postgres".into(),
        },
        quote: Some(Quote {
            document: "docs/a.md".into(),
            quote: "app uses postgres".into(),
        }),
    };
    let add_mysql = Correction::AddFact {
        fact: NamedTriple {
            subject: "app".into(),
            predicate: "uses".into(),
            object: "mysql".into(),
        },
        quote: Some(Quote {
            document: "docs/b.md".into(),
            quote: "app uses mysql".into(),
        }),
    };
    let rec1 = correct(&store, &add_pg, Approver::Viewer).unwrap();
    correct(&store, &add_mysql, Approver::Viewer).unwrap();

    let conflicts = list_conflicts(&store).unwrap();
    assert_eq!(conflicts.len(), 1);
    keep_both(
        &store,
        "app uses postgres",
        "app uses mysql",
        Approver::Terminal,
    )
    .unwrap();
    assert!(list_conflicts(&store).unwrap().is_empty());

    replace_fact(
        &store,
        "app uses postgres",
        "app uses mysql",
        Approver::Terminal,
    )
    .unwrap();
    assert_eq!(store.load().unwrap().list_superseded().len(), 1);

    correct(
        &store,
        &Correction::RenameRelation {
            relation: NamedDefinition {
                predicate: "uses".into(),
                from: "service".into(),
                to: "database".into(),
            },
            value: "depends on".into(),
        },
        Approver::Viewer,
    )
    .unwrap();
    assert!(
        store
            .load()
            .unwrap()
            .relation_schemas
            .iter()
            .any(|s| s.predicate == "depends on")
    );

    store.restore(&snapshot).unwrap();
    replay(&store, &add_pg, Approver::Viewer).unwrap();
    undo(&store, &rec1, Approver::Viewer).unwrap();
    assert_eq!(store.load().unwrap().facts.len(), 1);
}

#[test]
fn vault_sync_links_pages_deterministically_without_embeddings() {
    let (_dir, store) = make_store();
    let vault_dir = tempfile::tempdir().unwrap();
    std::fs::write(
        vault_dir.path().join("billing.md"),
        "---\ntitle: Billing Notes\ntype: decision\n---\n\nThe 결제 API writes invoices.\n",
    )
    .unwrap();
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make("billing-api").unwrap(),
            label: "billing-api".into(),
            aliases: vec!["결제 API".into()],
            kinds: Vec::new(),
            anchors: Vec::new(),
            evidence: make_evidence("docs/a.md", "billing-api"),
            merged_into: None,
        }))
        .unwrap();
    store
        .write_local_config(&LocalConfig {
            vault: vec![VaultRef {
                path: vault_dir.path().display().to_string(),
            }],
        })
        .unwrap();

    let report = vault::sync(&store).unwrap();
    assert_eq!(report.vaults, 1);
    assert_eq!(report.pages, 1);
    assert_eq!(report.linked, 1);
    let pages = store.read_vault_pages().unwrap();
    assert_eq!(
        pages[0].mentions,
        vec![EntityId::make("billing-api").unwrap()]
    );
}
