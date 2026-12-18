#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;

use serde_json::json;
use vg_build::{
    LocalModelExtractor, approve, convert_onto_json, extract_document, extract_from_submission,
};
use vg_model::{
    Approval, Approver, CodeVerified, Entity, EntityId, Evidence, Kind, KindId, ProposalItem,
    ProposalSubmission, ProposedEntity, ProposedFact, Published, Source, read_spec_export,
};
use vg_store::{Sharing, Store};

fn write_file(dir: &Path, path: &str, text: &str) {
    let full = dir.join(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn setup_store(dir: &Path) -> Store {
    let store = Store::open(dir);
    store.init(Sharing::Team).unwrap();
    store
}

#[test]
fn extract_filters_unverifiable_merges_conservatively_and_never_auto_publishes() {
    let dir = tempfile::tempdir().unwrap();
    let store = setup_store(dir.path());
    write_file(
        dir.path(),
        ".vg/config.toml",
        "[review]\nauto_publish_grounded_entities = true\nauto_publish_fitting_facts = true\n",
    );

    let concept_kind = Kind {
        id: KindId::make("concept").unwrap(),
        label: "Concept".into(),
        description: "Domain concept".into(),
        parent: None,
    };
    let service_kind = Kind {
        id: KindId::make("service").unwrap(),
        label: "Service".into(),
        description: "Service".into(),
        parent: None,
    };
    store
        .publish_kind(&Published::wrap_original(concept_kind.clone()))
        .unwrap();
    store
        .publish_kind(&Published::wrap_original(service_kind.clone()))
        .unwrap();

    let existing = Entity {
        id: EntityId::make("RefundService").unwrap(),
        label: "RefundService".into(),
        aliases: Vec::new(),
        kinds: vec![concept_kind.id.clone()],
        anchors: vec!["src/refund.rs".into()],
        evidence: Evidence {
            source: Source::Document {
                path: "docs/old.md".into(),
            },
            quote: "RefundService exists.".into(),
        },
        merged_into: None,
    };
    store
        .publish_entity(&Published::wrap_verified(
            existing,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();

    write_file(dir.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(dir.path(), "src/ledger.rs", "pub fn post() {}\n");
    write_file(
        dir.path(),
        "docs/spec.md",
        "# Refund Spec\n\nRefundService uses LedgerStore in `src/ledger.rs`.\nRefundService also has a separate service role.\nPureFluff is only prose without any anchor or rule.\n",
    );

    let export = read_spec_export(
        &json!({
            "format": 1,
            "spec": "2026-12-17-refund",
            "file": "docs/spec.md",
            "blocks": [{
                "id": "M1",
                "kind": "M",
                "title": "RefundService uses LedgerStore",
                "text": "RefundService uses LedgerStore",
                "file": "docs/spec.md",
                "line": 3,
                "hash": "0a1b2c3d",
                "fields": [
                    { "name": "from", "value": "RefundService", "line": 3 },
                    { "name": "rel", "value": "uses", "line": 3 },
                    { "name": "to", "value": "LedgerStore", "line": 3 }
                ]
            }]
        })
        .to_string(),
    )
    .unwrap();
    store.import_intent(&export).unwrap();

    let submission = ProposalSubmission {
        entities: vec![
            ProposedEntity {
                label: "RefundService".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "RefundService uses LedgerStore in `src/ledger.rs`.".into(),
            },
            ProposedEntity {
                label: "RefundService".into(),
                aliases: Vec::new(),
                kinds: vec!["service".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "RefundService also has a separate service role.".into(),
            },
            ProposedEntity {
                label: "LedgerStore".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/ledger.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "RefundService uses LedgerStore in `src/ledger.rs`.".into(),
            },
            ProposedEntity {
                label: "PureFluff".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: Vec::new(),
                source_path: "docs/spec.md".into(),
                quote: "PureFluff is only prose without any anchor or rule.".into(),
            },
        ],
        facts: vec![
            ProposedFact {
                statement: "RefundService uses LedgerStore".into(),
                subject: Some("RefundService".into()),
                predicate: Some("uses".into()),
                object: Some("LedgerStore".into()),
                source_path: "docs/spec.md".into(),
                quote: "RefundService uses LedgerStore in `src/ledger.rs`.".into(),
            },
            ProposedFact {
                statement: "RefundService mentions PureFluff".into(),
                subject: Some("RefundService".into()),
                predicate: Some("uses".into()),
                object: Some("PureFluff".into()),
                source_path: "docs/spec.md".into(),
                quote: "PureFluff is only prose without any anchor or rule.".into(),
            },
        ],
        ..ProposalSubmission::default()
    };

    let before_entities = store.load().unwrap().entities;
    let before_facts = store.load().unwrap().facts;

    let report = extract_from_submission(&store, dir.path(), submission, None).unwrap();

    assert_eq!(report.filtered_out_entities, 1, "{report:?}");
    assert_eq!(report.filtered_out_relations, 1, "{report:?}");
    assert_eq!(report.merged_with_existing.len(), 1, "{report:?}");
    assert_eq!(
        report.merged_with_existing[0].1.read_text(),
        "refundservice"
    );
    assert!(
        report
            .merge_candidates
            .iter()
            .any(|candidate| candidate.target.read_text() == "refundservice"
                && candidate.reason.contains("different kind")),
        "{report:?}"
    );
    assert_eq!(store.load().unwrap().entities, before_entities);
    assert_eq!(store.load().unwrap().facts, before_facts);

    let pending = store.list_proposals().unwrap();
    let merge_proposal = pending
        .iter()
        .find(|proposal| matches!(proposal.item, ProposalItem::Merge { .. }))
        .expect("merge proposal queued");
    assert!(
        !pending.iter().any(|proposal| {
            matches!(&proposal.item, ProposalItem::Entity { entity } if entity.label == "PureFluff")
        }),
        "filtered entity must not be queued"
    );

    approve(
        &store,
        &merge_proposal.id,
        Approval {
            by: Approver::Terminal,
            at: 1,
        },
    )
    .unwrap();
    let after_entities = store.load().unwrap().entities;
    let merged_target = after_entities
        .iter()
        .find(|entity| entity.id.read_text() == "refundservice")
        .unwrap();
    assert!(merged_target.kinds.contains(&service_kind.id));
}

#[test]
fn convert_onto_json_and_local_model_extractor_work_offline() {
    let dir = tempfile::tempdir().unwrap();
    let store = setup_store(dir.path());
    write_file(dir.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(
        dir.path(),
        "docs/spec.md",
        "RefundEngine writes LedgerFile in `src/refund.rs`.\n",
    );

    let onto_json = json!({
        "ontology": {
            "entities": [
                {
                    "name": "RefundEngine",
                    "aliases": ["Refund Engine"],
                    "kind": "concept",
                    "evidence": [{
                        "document": "spec.md",
                        "chunk": 0,
                        "quote": "RefundEngine writes LedgerFile in `src/refund.rs`.",
                        "verified": true
                    }]
                },
                {
                    "name": "LedgerFile",
                    "kind": "data-structure",
                    "evidence": [{
                        "document": "docs/spec.md",
                        "chunk": 0,
                        "quote": "RefundEngine writes LedgerFile in `src/refund.rs`.",
                        "verified": true
                    }]
                }
            ],
            "relationships": [
                {
                    "source": "RefundEngine",
                    "predicate": "uses",
                    "target": "LedgerFile",
                    "factuality": "asserted",
                    "evidence": [{
                        "document": "docs/spec.md",
                        "chunk": 0,
                        "quote": "RefundEngine writes LedgerFile in `src/refund.rs`.",
                        "verified": true
                    }]
                },
                {
                    "source": "RefundEngine",
                    "predicate": "uses",
                    "target": "LedgerFile",
                    "factuality": "negated",
                    "evidence": [{
                        "document": "docs/spec.md",
                        "chunk": 0,
                        "quote": "RefundEngine writes LedgerFile in `src/refund.rs`.",
                        "verified": true
                    }]
                }
            ]
        }
    });

    let (submission, skipped) =
        convert_onto_json(&onto_json.to_string(), dir.path(), None).unwrap();
    assert_eq!(skipped.len(), 1);
    let onto_report = extract_from_submission(&store, dir.path(), submission, None).unwrap();
    assert!(onto_report.rejected.is_empty(), "{onto_report:?}");
    assert!(!onto_report.queued.is_empty(), "{onto_report:?}");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap();
            if n == 0 || line.trim().is_empty() {
                break;
            }
            if let Some((name, val)) = line.split_once(':')
                && name.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = val.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body).unwrap();
        let content = json!({
            "entities": [
                {
                    "label": "RefundEngine",
                    "kinds": ["concept"],
                    "anchors": ["src/refund.rs"],
                    "quote": "RefundEngine writes LedgerFile in `src/refund.rs`."
                }
            ],
            "facts": []
        })
        .to_string();
        let payload = json!({
            "choices": [{
                "message": {
                    "content": content
                }
            }]
        })
        .to_string();
        let hex_len = format!("{:x}", payload.len());
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{hex_len}\r\n{payload}\r\n0\r\n\r\n"
        );
        stream.write_all(response.as_bytes()).unwrap();
    });

    let dir_two = tempfile::tempdir().unwrap();
    let store_two = setup_store(dir_two.path());
    write_file(dir_two.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(
        dir_two.path(),
        "docs/spec.md",
        "RefundEngine writes LedgerFile in `src/refund.rs`.\n",
    );
    let extractor = LocalModelExtractor::make(
        Some(format!("http://{addr}/v1")),
        Some("test-model".into()),
        None,
    );
    let model_report =
        extract_document(&store_two, dir_two.path(), "docs/spec.md", &extractor).unwrap();
    handle.join().unwrap();
    assert!(!model_report.queued.is_empty(), "{model_report:?}");
    assert!(store_two.load().unwrap().entities.is_empty());
}

#[test]
fn pending_merge_writes_tombstone_for_queued_facts_and_prevents_name_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let store = setup_store(dir.path());
    let concept_kind = Kind {
        id: KindId::make("concept").unwrap(),
        label: "Concept".into(),
        description: "Domain concept".into(),
        parent: None,
    };
    store
        .publish_kind(&Published::wrap_original(concept_kind.clone()))
        .unwrap();

    for (label, anchor) in [
        ("RefundService", "src/refund.rs"),
        ("Ledger", "src/ledger.rs"),
    ] {
        let entity = Entity {
            id: EntityId::make(label).unwrap(),
            label: label.into(),
            aliases: Vec::new(),
            kinds: vec![concept_kind.id.clone()],
            anchors: vec![anchor.into()],
            evidence: Evidence {
                source: Source::Document {
                    path: "docs/old.md".into(),
                },
                quote: format!("{label} exists."),
            },
            merged_into: None,
        };
        store
            .publish_entity(&Published::wrap_verified(
                entity,
                CodeVerified::make_by_filter(),
            ))
            .unwrap();
    }

    write_file(dir.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(dir.path(), "src/ledger.rs", "pub fn post() {}\n");
    write_file(
        dir.path(),
        "docs/spec.md",
        "RefundService uses Ledgers in `src/ledger.rs`.\n",
    );

    let submission = ProposalSubmission {
        entities: vec![
            ProposedEntity {
                label: "RefundService".into(),
                aliases: vec!["SharedAlias".into()],
                kinds: vec!["concept".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "RefundService uses Ledgers in `src/ledger.rs`.".into(),
            },
            ProposedEntity {
                label: "Ledgers".into(),
                aliases: vec!["SharedAlias".into()],
                kinds: vec!["concept".into()],
                anchors: vec!["src/ledger.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "RefundService uses Ledgers in `src/ledger.rs`.".into(),
            },
        ],
        facts: vec![ProposedFact {
            statement: "SharedAlias uses Ledgers".into(),
            subject: Some("SharedAlias".into()),
            predicate: Some("uses".into()),
            object: Some("Ledgers".into()),
            source_path: "docs/spec.md".into(),
            quote: "RefundService uses Ledgers in `src/ledger.rs`.".into(),
        }],
        ..ProposalSubmission::default()
    };

    extract_from_submission(&store, dir.path(), submission, None).unwrap();
    let pending = store.list_proposals().unwrap();

    let merge_proposal = pending
        .iter()
        .find(|proposal| {
            matches!(
                &proposal.item,
                ProposalItem::Merge { source, target, .. }
                    if source.read_text() == "ledgers" && target.read_text() == "ledger"
            )
        })
        .expect("merge ledgers into ledger queued");
    let schema_proposal = pending
        .iter()
        .find(|proposal| matches!(proposal.item, ProposalItem::RelationSchema { .. }))
        .expect("relation schema uses queued");
    let fact_proposal = pending
        .iter()
        .find(|proposal| matches!(proposal.item, ProposalItem::Fact { .. }))
        .expect("fact queued");
    if let ProposalItem::Fact { fact } = &fact_proposal.item {
        let triple = fact.triple.as_ref().unwrap();
        assert_eq!(triple.subject.read_text(), "refundservice");
        assert_eq!(triple.object.read_text(), "ledgers");
    }

    let approver = Approval {
        by: Approver::Terminal,
        at: 1,
    };
    approve(&store, &merge_proposal.id, approver).unwrap();
    approve(&store, &schema_proposal.id, approver).unwrap();
    approve(&store, &fact_proposal.id, approver).unwrap();

    let ontology = store.load().unwrap();
    let tombstone = ontology
        .find_raw_entity(&EntityId::make("ledgers").unwrap())
        .expect("tombstone entity written");
    assert_eq!(
        tombstone.merged_into.as_ref().map(|id| id.read_text()),
        Some("ledger")
    );
    let compiled = vg_reason::compile_store(&store).unwrap();
    assert_eq!(
        compiled
            .gate
            .resolve_entity_id(&EntityId::make("ledgers").unwrap())
            .read_text(),
        "ledger"
    );
}

#[test]
fn extract_defers_relation_schema_until_fact_survives_and_catches_within_batch_close_pairs() {
    let dir_filtered = tempfile::tempdir().unwrap();
    let store_filtered = setup_store(dir_filtered.path());
    write_file(dir_filtered.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(dir_filtered.path(), "src/ledger.rs", "pub fn post() {}\n");
    write_file(
        dir_filtered.path(),
        "docs/spec.md",
        "Refund uses Ledger in `src/ledger.rs`.\n",
    );

    let ungrounded_only = ProposalSubmission {
        entities: vec![
            ProposedEntity {
                label: "Refund".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "Refund uses Ledger in `src/ledger.rs`.".into(),
            },
            ProposedEntity {
                label: "Ledger".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/ledger.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "Refund uses Ledger in `src/ledger.rs`.".into(),
            },
        ],
        facts: vec![ProposedFact {
            statement: "Refund uses Ledger".into(),
            subject: Some("Refund".into()),
            predicate: Some("uses".into()),
            object: Some("Ledger".into()),
            source_path: "docs/spec.md".into(),
            quote: "Not actually in the spec document.".into(),
        }],
        ..ProposalSubmission::default()
    };
    let filtered_report =
        extract_from_submission(&store_filtered, dir_filtered.path(), ungrounded_only, None)
            .unwrap();
    assert_eq!(filtered_report.rejected.len(), 1);
    assert!(
        !store_filtered
            .list_proposals()
            .unwrap()
            .iter()
            .any(|proposal| matches!(proposal.item, ProposalItem::RelationSchema { .. })),
        "rejected fact must not queue unused relation schema"
    );

    let dir_batch = tempfile::tempdir().unwrap();
    let store_batch = setup_store(dir_batch.path());
    write_file(dir_batch.path(), "src/refund.rs", "pub fn refund() {}\n");
    write_file(
        dir_batch.path(),
        "docs/spec.md",
        "Refund and Refunds are both handled in `src/refund.rs`.\n",
    );
    let duplicate_and_close = ProposalSubmission {
        entities: vec![
            ProposedEntity {
                label: "Refund".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "Refund and Refunds are both handled in `src/refund.rs`.".into(),
            },
            ProposedEntity {
                label: "Refunds".into(),
                aliases: Vec::new(),
                kinds: vec!["concept".into()],
                anchors: vec!["src/refund.rs".into()],
                source_path: "docs/spec.md".into(),
                quote: "Refund and Refunds are both handled in `src/refund.rs`.".into(),
            },
        ],
        facts: vec![
            ProposedFact {
                statement: "Refund uses Refunds".into(),
                subject: Some("Refund".into()),
                predicate: Some("uses".into()),
                object: Some("Refunds".into()),
                source_path: "docs/spec.md".into(),
                quote: "Refund and Refunds are both handled in `src/refund.rs`.".into(),
            },
            ProposedFact {
                statement: "Refund uses Refunds".into(),
                subject: Some("Refund".into()),
                predicate: Some("uses".into()),
                object: Some("Refunds".into()),
                source_path: "docs/spec.md".into(),
                quote: "Refund and Refunds are both handled in `src/refund.rs`.".into(),
            },
        ],
        ..ProposalSubmission::default()
    };
    let batch_report =
        extract_from_submission(&store_batch, dir_batch.path(), duplicate_and_close, None).unwrap();
    assert!(
        batch_report
            .merge_candidates
            .iter()
            .any(|candidate| candidate.source.read_text() == "refunds"
                && candidate.target.read_text() == "refund"),
        "{batch_report:?}"
    );
    let unique_queued: std::collections::BTreeSet<_> =
        batch_report.queued.iter().map(|(id, _)| id).collect();
    assert_eq!(unique_queued.len(), batch_report.queued.len());
}
