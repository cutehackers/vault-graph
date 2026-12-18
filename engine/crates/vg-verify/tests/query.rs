#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use vg_model::{
    ActionDefinition, ActionId, Basis, CompiledGraph, Constraint, Contradiction, Entity,
    EntityBundle, EntityId, EntitySpan, Evidence, Fact, FileIntentBundle, FileIntentSpan,
    GateSection, IndexedAcceptanceCriterion, IndexedCoveredInvariant, IndexedIntentItem,
    IndexedIntentShown, InferredTriple, KindId, MemorySection, RouteSection, Rule, RuleId, Source,
    Triple, VaultPage,
};
use vg_store::{BinaryGraphIndex, GRAPH_INDEX_FILE, GraphIndex as _};
use vg_verify::{QueryContext, query_file_bundles, query_graph};

fn make_evidence(path: &str, quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: path.to_owned(),
        },
        quote: quote.to_owned(),
    }
}

fn make_compiled_fixture() -> CompiledGraph {
    let billing_api = EntityId::make("billing-api").unwrap();
    let legacy_api = EntityId::make("legacy-pay").unwrap();
    let billing_db = EntityId::make("billing-db").unwrap();
    let service_kind = KindId::make("service").unwrap();
    let db_kind = KindId::make("production-database").unwrap();

    let api_entity = Entity {
        id: billing_api.clone(),
        label: "billing-api".into(),
        aliases: vec!["결제 API".into()],
        kinds: vec![service_kind.clone()],
        anchors: vec!["src/billing.rs#BillingApi".into()],
        evidence: make_evidence("docs/arch.md", "billing-api is a service"),
        merged_into: None,
    };
    let legacy_entity = Entity {
        id: legacy_api.clone(),
        label: "LegacyPay".into(),
        aliases: Vec::new(),
        kinds: Vec::new(),
        anchors: Vec::new(),
        evidence: make_evidence("docs/arch.md", "LegacyPay was renamed"),
        merged_into: Some(billing_api.clone()),
    };
    let db_entity = Entity {
        id: billing_db.clone(),
        label: "billing-db".into(),
        aliases: Vec::new(),
        kinds: vec![db_kind.clone()],
        anchors: Vec::new(),
        evidence: make_evidence("docs/arch.md", "billing-db is production"),
        merged_into: None,
    };

    let fact = Fact::make_from_triple(
        Triple {
            subject: legacy_api.clone(),
            predicate: "uses".into(),
            object: billing_db.clone(),
        },
        "billing-api uses billing-db".into(),
        make_evidence("docs/arch.md", "billing-api uses billing-db."),
    )
    .unwrap();

    let action_id = ActionId::make("dropdb").unwrap();
    let action = ActionDefinition {
        id: action_id.clone(),
        label: "dropdb".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"dropdb\s+(?P<db>\S+)".into(),
        anywhere: false,
        exceptions: Vec::new(),
    };
    let rule = Rule {
        id: RuleId::make("no-drop-billing-db").unwrap(),
        statement: "Never drop billing-db".into(),
        action: action_id,
        constraint: Constraint::ParamIsKind {
            param: "db".into(),
            kinds: vec![db_kind.clone()],
        },
        evidence: make_evidence("docs/ops.md", "Never drop billing-db"),
        basis: Basis::AgentProposed,
        blocked_example: "dropdb billing-db".into(),
        allowed_example: "dropdb staging-db".into(),
        also_allowed: Vec::new(),
        alternative: "Use migrations".into(),
    };

    let inferred = InferredTriple {
        subject: billing_db.clone(),
        predicate: "used_by".into(),
        object: billing_api.clone(),
        derived_from: fact.id.clone(),
        via_inverse: true,
    };

    let contradiction = Contradiction {
        kind: "conflicting_facts".into(),
        subjects: vec!["billing-api | uses | production-database".into()],
        message: "\"billing-api uses billing-db\" (docs/arch.md) and \"billing-api uses mysql\" (docs/old.md)".into(),
    };

    let shown_intent = IndexedIntentShown {
        iri: "urn:vg:intent:2026-12-10-billing-i1".into(),
        spec: "2026-12-10-billing".into(),
        block: "I1".into(),
        kind: "I".into(),
        title: "Invoices are idempotent".into(),
        by: "person".into(),
        source: "docs/specs/billing.html".into(),
        place: String::new(),
        evidence_line: "pub fn charge() {}".into(),
        commit: "a".repeat(40),
        other_files: Vec::new(),
    };
    let intent_item = IndexedIntentItem {
        iri: shown_intent.iri.clone(),
        spec: shown_intent.spec.clone(),
        block: shown_intent.block.clone(),
        kind: shown_intent.kind.clone(),
        title: shown_intent.title.clone(),
        source: shown_intent.source.clone(),
        places: vec!["src/billing.rs#charge".into()],
        supersedes: Vec::new(),
        covers: Vec::new(),
        checks: Vec::new(),
        fields: vec![("by".into(), "person".into())],
    };

    let page = VaultPage {
        vault: "notes".into(),
        path: "billing-adr.md".into(),
        title: "Billing ADR".into(),
        kind: "decision".into(),
        date: Some("2026-12-01".into()),
        status: Some("accepted".into()),
        summary: "Use billing-db".into(),
        mentions: vec![billing_api.clone()],
        modified: 100,
        size: 50,
    };

    let mut gate = GateSection::default();
    gate.actions.push(action);
    gate.rules.push(rule.clone());
    gate.name_to_entity
        .insert("billing api".into(), billing_api.clone());
    gate.name_to_entity
        .insert("legacypay".into(), billing_api.clone());
    gate.name_to_entity
        .insert("결제 api".into(), billing_api.clone());
    gate.name_to_entity
        .insert("billing db".into(), billing_db.clone());
    gate.anchor_to_entity
        .insert("src/billing.rs#BillingApi".into(), billing_api.clone());
    gate.redirects.insert(legacy_api, billing_api.clone());
    gate.entity_kinds
        .insert(billing_api.clone(), vec![service_kind]);
    gate.entity_kinds.insert(billing_db.clone(), vec![db_kind]);

    let api_bundle = EntityBundle {
        entity: api_entity.clone(),
        names: vec!["billing api".into(), "결제 api".into(), "legacypay".into()],
        neighbours: vec![1],
        facts: vec![fact.clone()],
        rules: Vec::new(),
        pages: vec![page.clone()],
        inferred_triples: vec![inferred.clone()],
        violations: Vec::new(),
        contradictions: vec![contradiction.clone()],
    };
    let db_bundle = EntityBundle {
        entity: db_entity.clone(),
        names: vec!["billing db".into()],
        neighbours: vec![0],
        facts: vec![fact.clone()],
        rules: vec![rule],
        pages: Vec::new(),
        inferred_triples: vec![inferred.clone()],
        violations: Vec::new(),
        contradictions: Vec::new(),
    };
    let intent_bundle = FileIntentBundle {
        items: vec![shown_intent.clone()],
        acceptance: Vec::new(),
    };

    let mut blob = Vec::new();
    let api_bytes = postcard::to_allocvec(&api_bundle).unwrap();
    let api_offset = 0u64;
    let api_len = u32::try_from(api_bytes.len()).unwrap();
    blob.extend_from_slice(&api_bytes);

    let db_bytes = postcard::to_allocvec(&db_bundle).unwrap();
    let db_offset = u64::try_from(blob.len()).unwrap();
    let db_len = u32::try_from(db_bytes.len()).unwrap();
    blob.extend_from_slice(&db_bytes);

    let intent_bytes = postcard::to_allocvec(&intent_bundle).unwrap();
    let intent_offset = u64::try_from(blob.len()).unwrap();
    let intent_len = u32::try_from(intent_bytes.len()).unwrap();
    blob.extend_from_slice(&intent_bytes);

    let route = RouteSection {
        entity_names: vec![
            ("billing api".into(), 0, false),
            ("billing db".into(), 1, false),
            ("legacypay".into(), 0, false),
            ("결제 api".into(), 0, false),
        ],
        entity_spans: vec![
            EntitySpan {
                id: billing_api.clone(),
                offset: api_offset,
                len: api_len,
                has_memory: true,
            },
            EntitySpan {
                id: billing_db,
                offset: db_offset,
                len: db_len,
                has_memory: true,
            },
        ],
        file_entities: vec![("src/billing.rs".into(), vec![0])],
        file_intents: vec![FileIntentSpan {
            path: "src/billing.rs".into(),
            offset: intent_offset,
            len: intent_len,
        }],
    };

    let mut file_entities = BTreeMap::new();
    file_entities.insert("src/billing.rs".into(), vec![billing_api]);
    let mut file_intent_shown = BTreeMap::new();
    file_intent_shown.insert("src/billing.rs".into(), vec![shown_intent]);

    let memory = MemorySection {
        entities: vec![api_entity, legacy_entity, db_entity],
        facts: vec![fact],
        inferred_triples: vec![inferred],
        contradictions: vec![contradiction],
        intents: vec![intent_item],
        vault_pages: vec![page],
        file_entities,
        file_intent_shown,
        ..MemorySection::default()
    };

    CompiledGraph {
        fingerprint: 99,
        gate,
        route,
        bundles: blob,
        memory,
        report: vg_model::InferenceReport::default(),
    }
}

#[test]
fn unified_query_serves_prompt_entity_file_and_line_contexts_consistently() {
    let compiled = make_compiled_fixture();

    let by_prompt = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "Update LegacyPay invoice flow".into(),
        },
    );
    assert_eq!(by_prompt.entities.len(), 1);
    assert_eq!(by_prompt.entities[0].label, "billing-api");
    assert_eq!(by_prompt.facts.len(), 1);
    assert_eq!(by_prompt.intents.len(), 1);
    assert_eq!(by_prompt.inferred_triples.len(), 1);
    assert_eq!(by_prompt.contradictions.len(), 1);
    assert_eq!(by_prompt.pages.len(), 1);

    let by_entity = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::EntityName {
            name: "결제 API".into(),
        },
    );
    assert_eq!(by_entity.entities.len(), 1);
    assert_eq!(by_entity.entities[0].label, "billing-api");
    assert_eq!(by_entity.facts.len(), 1);
    assert_eq!(by_entity.intents.len(), 1);

    let by_file = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::FilePath {
            path: "src/billing.rs".into(),
            is_write: false,
        },
    );
    assert_eq!(by_file.entities.len(), 1);
    assert_eq!(by_file.intents.len(), 1);
    assert_eq!(by_file.facts.len(), 1);
    assert_eq!(by_file.pages.len(), 1);

    let dir = tempfile::tempdir().unwrap();
    let index = BinaryGraphIndex::make(dir.path().join(GRAPH_INDEX_FILE));
    index.write_compiled(&compiled).unwrap();
    let mut reader = index.open_bundle_reader_if_current(99).unwrap().unwrap();
    let fast_file =
        query_file_bundles(&mut reader, "src/billing.rs", "src/billing.rs", |_| true).unwrap();
    assert_eq!(fast_file.entities, by_file.entities);
    assert_eq!(fast_file.facts, by_file.facts);
    assert_eq!(fast_file.pages, by_file.pages);
    assert_eq!(fast_file.intents.len(), 1);
    assert_eq!(fast_file.intents[0].block, "I1");
    assert!(fast_file.acceptance.is_empty());
}

#[test]
fn query_file_bundles_and_query_graph_return_acceptance_for_test_files_only() {
    let criterion = IndexedAcceptanceCriterion {
        iri: "urn:vg:intent:2026-12-10-billing-a4".into(),
        spec: "2026-12-10-billing".into(),
        block: "A4".into(),
        title: "Verify invoice idempotency".into(),
        prefix: "a4_".into(),
        invariants: vec![IndexedCoveredInvariant {
            block: "I1".into(),
            title: "Invoices are idempotent".into(),
            prefix: "i1_".into(),
        }],
    };
    let test_bundle = FileIntentBundle {
        items: Vec::new(),
        acceptance: vec![criterion.clone()],
    };
    let bytes = postcard::to_allocvec(&test_bundle).unwrap();
    let len = u32::try_from(bytes.len()).unwrap();

    let route = RouteSection {
        entity_names: Vec::new(),
        entity_spans: Vec::new(),
        file_entities: Vec::new(),
        file_intents: vec![FileIntentSpan {
            path: "tests/billing_test.rs".into(),
            offset: 0,
            len,
        }],
    };
    let mut file_acceptance = BTreeMap::new();
    file_acceptance.insert("tests/billing_test.rs".into(), vec![criterion.clone()]);
    let memory = MemorySection {
        file_acceptance,
        ..MemorySection::default()
    };
    let compiled = CompiledGraph {
        fingerprint: 101,
        gate: GateSection::default(),
        route,
        bundles: bytes,
        memory,
        report: vg_model::InferenceReport::default(),
    };

    let by_file = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::FilePath {
            path: "tests/billing_test.rs".into(),
            is_write: true,
        },
    );
    assert!(!by_file.is_empty());
    assert!(by_file.has_memory_items());
    assert_eq!(by_file.acceptance, vec![criterion.clone()]);

    let by_line = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::FileLine {
            path: "tests/billing_test.rs".into(),
            line: 1,
            definitions: Vec::new(),
            commit: None,
        },
    );
    assert_eq!(by_line.acceptance, vec![criterion.clone()]);

    let other_file = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::FilePath {
            path: "src/billing.rs".into(),
            is_write: false,
        },
    );
    assert!(other_file.acceptance.is_empty());

    let dir = tempfile::tempdir().unwrap();
    let index = BinaryGraphIndex::make(dir.path().join(GRAPH_INDEX_FILE));
    index.write_compiled(&compiled).unwrap();
    let mut reader = index.open_bundle_reader_if_current(101).unwrap().unwrap();
    let fast_test = query_file_bundles(
        &mut reader,
        "tests/billing_test.rs",
        "tests/billing_test.rs",
        |_| true,
    )
    .unwrap();
    assert_eq!(fast_test.acceptance, vec![criterion]);
    let fast_other =
        query_file_bundles(&mut reader, "src/other.rs", "src/other.rs", |_| true).unwrap();
    assert!(fast_other.acceptance.is_empty());
}

#[test]
fn prompt_text_matches_live_intents_and_preserves_single_word_noise_guard() {
    let mut compiled = make_compiled_fixture();
    compiled.memory.intents.push(IndexedIntentItem {
        iri: "urn:vg:intent:2026-12-17-refund-m1".into(),
        spec: "2026-12-17-refund".into(),
        block: "M1".into(),
        kind: "M".into(),
        title: "RefundGateway uses LedgerStore".into(),
        source: "docs/specs/refund.md".into(),
        places: vec!["src/refund.rs".into()],
        supersedes: Vec::new(),
        covers: Vec::new(),
        checks: Vec::new(),
        fields: vec![
            ("from".into(), "RefundGateway".into()),
            ("rel".into(), "uses".into()),
            ("to".into(), "LedgerStore".into()),
        ],
    });
    compiled.memory.intents.push(IndexedIntentItem {
        iri: "urn:vg:intent:2026-12-10-billing-i9".into(),
        spec: "2026-12-10-billing".into(),
        block: "I9".into(),
        kind: "I".into(),
        title: "Old superseded rule".into(),
        source: "docs/specs/billing.html".into(),
        places: Vec::new(),
        supersedes: Vec::new(),
        covers: Vec::new(),
        checks: Vec::new(),
        fields: Vec::new(),
    });
    compiled.memory.intents.push(IndexedIntentItem {
        iri: "urn:vg:intent:2026-12-10-billing-i10".into(),
        spec: "2026-12-10-billing".into(),
        block: "I10".into(),
        kind: "I".into(),
        title: "Payments verify idempotency key".into(),
        source: "docs/specs/billing.html".into(),
        places: Vec::new(),
        supersedes: vec!["urn:vg:intent:2026-12-10-billing-i9".into()],
        covers: Vec::new(),
        checks: Vec::new(),
        fields: Vec::new(),
    });

    let by_title = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "How should we verify idempotency key?".into(),
        },
    );
    assert!(by_title.is_clearly_named);
    assert!(
        by_title.intents.iter().any(|item| item.block == "I10"),
        "{:?}",
        by_title.intents
    );
    assert!(
        !by_title.intents.iter().any(|item| item.block == "I9"),
        "{:?}",
        by_title.intents
    );

    let by_m_concept = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "Check RefundGateway behavior".into(),
        },
    );
    assert!(by_m_concept.is_clearly_named);
    assert!(
        by_m_concept.intents.iter().any(|item| item.block == "M1"),
        "{:?}",
        by_m_concept.intents
    );

    let single_plain_word = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "idempotent".into(),
        },
    );
    assert!(!single_plain_word.intents.is_empty());
    assert!(!single_plain_word.is_clearly_named);

    let generic_stop_words = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "use check file code test must return".into(),
        },
    );
    assert!(generic_stop_words.intents.is_empty());

    let plain_entity = EntityId::make("order").unwrap();
    compiled
        .gate
        .name_to_entity
        .insert("order".into(), plain_entity.clone());
    compiled.memory.entities.push(Entity {
        id: plain_entity,
        label: "order".into(),
        aliases: Vec::new(),
        kinds: Vec::new(),
        anchors: Vec::new(),
        evidence: Evidence {
            source: Source::Document {
                path: "docs/spec.md".into(),
            },
            quote: "order".into(),
        },
        merged_into: None,
    });
    let entity_plus_intent = query_graph(
        &compiled.gate,
        &compiled.memory,
        &QueryContext::PromptText {
            text: "verify idempotency order".into(),
        },
    );
    assert!(!entity_plus_intent.entities.is_empty());
    assert!(
        entity_plus_intent
            .intents
            .iter()
            .any(|item| item.block == "I10")
    );
    assert!(!entity_plus_intent.is_clearly_named);
}
