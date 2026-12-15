#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;
use vg_build::{
    RuleEdit, RuleTester, StateOutcome, Stated, approve, edit_rule, propose, retire_rule, state,
};
use vg_model::{
    ActionDefinition, Approval, Approver, ConstraintKind, EntityId, GateSection, Kind, KindId,
    ProposalSubmission, ProposedEntity, ProposedFact, ProposedKind, ProposedMerge,
    ProposedRelation, Published, RelationSchema, Rule, RuleDraft, ToolCall, export_turtle,
};
use vg_store::{GraphIndex as _, PromptRecord, Sharing, Store};
use vg_verify::Gate;

struct VerifyTester;

impl RuleTester for VerifyTester {
    fn is_blocking(
        &self,
        gate: &GateSection,
        action: &ActionDefinition,
        rule: &Rule,
        text: &str,
    ) -> Result<bool, String> {
        vg_verify::is_blocking_with_gate(gate, action, rule, text).map_err(|err| err.to_string())
    }
}

fn approve_all_pending(store: &Store) {
    let approval = Approval {
        by: Approver::Terminal,
        at: 100,
    };
    for proposal in store.list_proposals().unwrap() {
        approve(store, &proposal.id, approval).unwrap();
    }
}

#[test]
fn full_phase_one_flow_without_any_model_server() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/architecture.md"),
        "# Architecture\n\n\
         billing-api uses billing-db for all invoices.\n\
         legacy-billing-db is the former name of billing-db.\n\
         Never force push to main.\n",
    )
    .unwrap();

    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();

    let submission = ProposalSubmission {
        kinds: vec![
            ProposedKind {
                label: "datastore".into(),
                description: "Persistent data storage.".into(),
                parent: None,
                members: Vec::new(),
            },
            ProposedKind {
                label: "database".into(),
                description: "Relational database.".into(),
                parent: Some("datastore".into()),
                members: Vec::new(),
            },
            ProposedKind {
                label: "production-database".into(),
                description: "Production live database.".into(),
                parent: Some("database".into()),
                members: Vec::new(),
            },
            ProposedKind {
                label: "service".into(),
                description: "Backend service.".into(),
                parent: None,
                members: Vec::new(),
            },
        ],
        relations: vec![ProposedRelation {
            predicate: "uses".into(),
            from: "service".into(),
            to: "database".into(),
            inverse: Some("used_by".into()),
            forbidden: false,
            description: "Service reads or writes database.".into(),
        }],
        entities: vec![
            ProposedEntity {
                label: "billing-api".into(),
                aliases: vec!["결제 API".into()],
                kinds: vec!["service".into()],
                anchors: vec!["src/billing.rs#BillingApi".into()],
                source_path: "docs/architecture.md".into(),
                quote: "billing-api uses billing-db for all invoices.".into(),
            },
            ProposedEntity {
                label: "billing-db".into(),
                aliases: vec!["결제 DB".into()],
                kinds: vec!["production-database".into()],
                anchors: vec!["src/db.rs#BillingDb".into()],
                source_path: "docs/architecture.md".into(),
                quote: "billing-api uses billing-db for all invoices.".into(),
            },
            ProposedEntity {
                label: "legacy-billing-db".into(),
                aliases: Vec::new(),
                kinds: vec!["database".into()],
                anchors: Vec::new(),
                source_path: "docs/architecture.md".into(),
                quote: "legacy-billing-db is the former name of billing-db.".into(),
            },
            ProposedEntity {
                label: "hallucinated".into(),
                aliases: Vec::new(),
                kinds: Vec::new(),
                anchors: Vec::new(),
                source_path: "docs/architecture.md".into(),
                quote: "this sentence does not exist anywhere".into(),
            },
        ],
        facts: vec![ProposedFact {
            statement: "billing-api uses legacy-billing-db".into(),
            subject: Some("billing-api".into()),
            predicate: Some("uses".into()),
            object: Some("legacy-billing-db".into()),
            source_path: "docs/architecture.md".into(),
            quote: "billing-api uses billing-db for all invoices.".into(),
        }],
        rules: vec![
            RuleDraft {
                statement: "Never force push to main".into(),
                quote: "Never force push to main.".into(),
                source_path: "docs/architecture.md".into(),
                action_name: "git force push".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
                constraint: ConstraintKind::ParamNotIn,
                param: "branch".into(),
                values: vec!["main".into()],
                predicate: String::new(),
                target: String::new(),
                blocked_example: "git push --force origin main".into(),
                allowed_example: "git push --force origin dev".into(),
                alternative: "Push to a feature branch instead.".into(),
                anywhere: false,
            },
            RuleDraft {
                statement: "Broken self-test rule".into(),
                quote: "Never force push to main.".into(),
                source_path: "docs/architecture.md".into(),
                action_name: "broken action".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"never_matches".into(),
                constraint: ConstraintKind::Never,
                param: String::new(),
                values: Vec::new(),
                predicate: String::new(),
                target: String::new(),
                blocked_example: "git push --force origin main".into(),
                allowed_example: String::new(),
                alternative: String::new(),
                anywhere: false,
            },
        ],
        merges: Vec::new(),
    };

    let report = propose(&store, dir.path(), submission, &VerifyTester).unwrap();
    assert_eq!(report.rejected.len(), 2, "{:?}", report.rejected);
    assert!(report.queued.len() >= 10, "{:?}", report.queued);

    let call_main = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin main" }),
    };
    assert!(
        Gate::make()
            .check_project(&store, &call_main)
            .unwrap()
            .is_allow()
    );

    approve_all_pending(&store);

    let verdict = Gate::make().check_project(&store, &call_main).unwrap();
    assert!(!verdict.is_allow());

    let merge_submission = ProposalSubmission {
        merges: vec![ProposedMerge {
            source: "legacy-billing-db".into(),
            target: "billing-db".into(),
            reason: "renamed database".into(),
        }],
        ..ProposalSubmission::default()
    };
    let merge_report = propose(&store, dir.path(), merge_submission, &VerifyTester).unwrap();
    assert!(merge_report.rejected.is_empty());
    assert_eq!(merge_report.queued.len(), 1);
    approve_all_pending(&store);

    let index = store.open_graph_index();
    let gate_section = index.read_gate().unwrap().unwrap();
    let memory_section = index.read_memory().unwrap().unwrap();

    let billing_db = EntityId::make("billing-db").unwrap();
    let legacy_db = EntityId::make("legacy-billing-db").unwrap();
    let billing_api = EntityId::make("billing-api").unwrap();
    let datastore = KindId::make("datastore").unwrap();
    let database = KindId::make("database").unwrap();

    assert_eq!(gate_section.resolve_entity_id(&legacy_db), billing_db);
    assert_eq!(
        gate_section.resolve_name("legacy-billing-db"),
        Some(&billing_db)
    );
    assert_eq!(
        gate_section.resolve_anchor("./src/db.rs#BillingDb"),
        Some(&billing_db)
    );
    assert!(gate_section.has_kind(&billing_db, &datastore));
    assert!(gate_section.has_kind(&legacy_db, &database));
    assert!(gate_section.has_relation(&billing_db, "used_by", &billing_api));
    assert_eq!(memory_section.inferred_triples.len(), 1);

    let ontology = store.load().unwrap();
    let raw_legacy = ontology.find_raw_entity(&legacy_db).unwrap();
    assert_eq!(raw_legacy.merged_into.as_ref(), Some(&billing_db));
    assert!(
        store
            .read_judgments()
            .unwrap()
            .iter()
            .any(|judgment| judgment.action == "merge_entities")
    );

    let turtle = export_turtle(
        &ontology.make_frame(),
        &ontology.entities,
        &ontology.facts,
        &ontology.list_rule_records(),
        &memory_section.inferred_triples,
        &gate_section.kind_ancestors,
    );
    assert!(turtle.contains("rdfs:subClassOf <urn:vg:kind:datastore>"));
    assert!(turtle.contains("vg:mergedInto <urn:vg:entity:billing-db>"));
    assert!(
        turtle.contains(
            "<urn:vg:entity:billing-db> <urn:vg:rel:used-by> <urn:vg:entity:billing-api> ."
        )
    );

    std::fs::remove_file(index.locate_path()).unwrap();
    assert!(index.read_header().unwrap().is_none());
    assert!(vg_reason::ensure_compiled_index(&store).unwrap());
    assert_eq!(index.read_gate().unwrap(), Some(gate_section));

    let rule_id = ontology.rules.keys().next().unwrap().clone();
    edit_rule(
        &store,
        &rule_id,
        RuleEdit {
            values: Some(vec!["main".into(), "release".into()]),
            ..RuleEdit::default()
        },
        &VerifyTester,
    )
    .unwrap();
    let call_release = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin release" }),
    };
    assert!(
        !Gate::make()
            .check_project(&store, &call_release)
            .unwrap()
            .is_allow()
    );
    retire_rule(&store, &rule_id).unwrap();
    assert!(
        Gate::make()
            .check_project(&store, &call_release)
            .unwrap()
            .is_allow()
    );
}

#[test]
fn user_stated_entity_and_fact_publish_immediately_when_quote_is_verified() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    store
        .record_prompt(&PromptRecord {
            at: 10,
            session_id: "s1".into(),
            prompt: "Our billing-db is a production database located in src/db.rs".into(),
        })
        .unwrap();

    let outcome = state(
        &store,
        Stated::Entity {
            label: "billing-db".into(),
            aliases: vec!["결제 DB".into()],
            kinds: vec!["production-database".into()],
            anchors: vec!["src/db.rs".into()],
            quote: "Our billing-db is a production database".into(),
        },
        &VerifyTester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Published { .. }));
    assert!(store.load().unwrap().find_named_entity("결제 DB").is_some());
    assert!(store.open_graph_index().read_gate().unwrap().is_some());

    let unverified = state(
        &store,
        Stated::Fact {
            statement: "Unquoted statement".into(),
            quote: "never said this".into(),
            replaces: None,
            holds_with: None,
        },
        &VerifyTester,
    )
    .unwrap();
    assert!(matches!(unverified, StateOutcome::Proposed { .. }));

    store
        .record_prompt(&PromptRecord {
            at: 11,
            session_id: "s1".into(),
            prompt: "결제 DB also has anchor src/db.rs#BillingDb".into(),
        })
        .unwrap();
    let linked = state(
        &store,
        Stated::Entity {
            label: "결제 DB".into(),
            aliases: Vec::new(),
            kinds: Vec::new(),
            anchors: vec!["src/db.rs#BillingDb".into()],
            quote: "결제 DB also has anchor src/db.rs#BillingDb".into(),
        },
        &VerifyTester,
    )
    .unwrap();
    assert_eq!(
        linked,
        StateOutcome::Published {
            id: "billing-db".into()
        }
    );
}

#[test]
fn propose_blocks_traversal_code_blocks_and_rejected_refs_while_keeping_distinct_symbols() {
    let outer = tempfile::tempdir().unwrap();
    std::fs::write(outer.path().join("secret.md"), "top secret phrase\n").unwrap();
    let project = outer.path().join("project");
    std::fs::create_dir_all(project.join("docs")).unwrap();
    let store = Store::open(&project);
    store.init(Sharing::Team).unwrap();

    std::fs::write(
        project.join("docs/guide.md"),
        "BillingService handles invoices.\n\
RefundService handles refunds.\n\
```sh\n\
dropdb secret-db\n\
```\n",
    )
    .unwrap();

    let report = propose(
        &store,
        &project,
        ProposalSubmission {
            kinds: vec![
                ProposedKind {
                    label: "cycle-a".into(),
                    description: String::new(),
                    parent: Some("cycle-b".into()),
                    members: Vec::new(),
                },
                ProposedKind {
                    label: "cycle-b".into(),
                    description: String::new(),
                    parent: Some("cycle-a".into()),
                    members: Vec::new(),
                },
                ProposedKind {
                    label: "service".into(),
                    description: "A service".into(),
                    parent: None,
                    members: Vec::new(),
                },
            ],
            relations: vec![ProposedRelation {
                predicate: "calls".into(),
                from: "cycle-a".into(),
                to: "service".into(),
                inverse: None,
                forbidden: false,
                description: String::new(),
            }],
            entities: vec![
                ProposedEntity {
                    label: "escape-entity".into(),
                    aliases: Vec::new(),
                    kinds: Vec::new(),
                    anchors: Vec::new(),
                    source_path: "../secret.md".into(),
                    quote: "top secret phrase".into(),
                },
                ProposedEntity {
                    label: "ghost-entity".into(),
                    aliases: Vec::new(),
                    kinds: vec!["cycle-a".into()],
                    anchors: Vec::new(),
                    source_path: "docs/guide.md".into(),
                    quote: "BillingService handles invoices.".into(),
                },
                ProposedEntity {
                    label: "BillingService".into(),
                    aliases: vec!["청구 서비스".into()],
                    kinds: vec!["service".into()],
                    anchors: vec!["src/billing.rs#BillingService".into()],
                    source_path: "docs/guide.md".into(),
                    quote: "BillingService handles invoices.".into(),
                },
                ProposedEntity {
                    label: "RefundService".into(),
                    aliases: Vec::new(),
                    kinds: vec!["service".into()],
                    anchors: vec!["src/billing.rs#RefundService".into()],
                    source_path: "docs/guide.md".into(),
                    quote: "RefundService handles refunds.".into(),
                },
            ],
            facts: vec![
                ProposedFact {
                    statement: "dropdb secret-db".into(),
                    subject: None,
                    predicate: None,
                    object: None,
                    source_path: "docs/guide.md".into(),
                    quote: "dropdb secret-db".into(),
                },
                ProposedFact {
                    statement: "ghost-entity calls BillingService".into(),
                    subject: Some("ghost-entity".into()),
                    predicate: Some("calls".into()),
                    object: Some("BillingService".into()),
                    source_path: "docs/guide.md".into(),
                    quote: "BillingService handles invoices.".into(),
                },
                ProposedFact {
                    statement: "BillingService notifies RefundService".into(),
                    subject: Some("청구 서비스".into()),
                    predicate: Some("notifies".into()),
                    object: Some("src/billing.rs#RefundService".into()),
                    source_path: "docs/guide.md".into(),
                    quote: "BillingService handles invoices.".into(),
                },
            ],
            rules: vec![RuleDraft {
                statement: "Never dropdb secret-db".into(),
                source_path: "docs/guide.md".into(),
                quote: "dropdb secret-db".into(),
                action_name: "dropdb".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"dropdb\s+(?P<db>\S+)".into(),
                constraint: ConstraintKind::ParamNotIn,
                param: "db".into(),
                values: vec!["secret-db".into()],
                predicate: String::new(),
                target: String::new(),
                blocked_example: "dropdb secret-db".into(),
                allowed_example: "dropdb dev-db".into(),
                alternative: String::new(),
                anywhere: false,
            }],
            merges: Vec::new(),
        },
        &VerifyTester,
    )
    .unwrap();

    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("escape-entity") && item.reason.contains("project"))
    );
    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("cycle-a") && item.reason.contains("cycle"))
    );
    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("relation calls"))
    );
    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("ghost-entity"))
    );
    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("fact dropdb secret-db")
                && item.reason.contains("fenced code block"))
    );
    assert!(
        report
            .rejected
            .iter()
            .any(|item| item.what.contains("rule Never dropdb")
                && item.reason.contains("fenced code block"))
    );
    assert!(
        report
            .queued
            .iter()
            .any(|(_, summary)| summary.contains("BillingService notifies RefundService"))
    );

    let approval = Approval {
        by: Approver::Terminal,
        at: 100,
    };
    for proposal in store.list_proposals().unwrap() {
        approve(&store, &proposal.id, approval).unwrap();
    }
    let ontology = store.load().unwrap();
    assert_eq!(ontology.list_active_entities().count(), 2);
    assert_eq!(
        ontology
            .find_anchored_entity("src/billing.rs#BillingService")
            .unwrap()
            .label,
        "BillingService"
    );
    assert_eq!(
        ontology
            .find_anchored_entity("src/billing.rs#RefundService")
            .unwrap()
            .label,
        "RefundService"
    );
}

#[test]
fn propose_self_tests_param_is_kind_and_param_has_relation_against_inferred_graph() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/ops.md"),
        "billing-db is a critical-db.\n\
         staging-db is a staging-database.\n\
         checkout-service uses billing-db.\n\
         Never drop any production-database.\n\
         Never truncate a database used by checkout-service.\n",
    )
    .unwrap();

    let submission = ProposalSubmission {
        kinds: vec![
            ProposedKind {
                label: "production-database".into(),
                description: "Live database".into(),
                parent: None,
                members: Vec::new(),
            },
            ProposedKind {
                label: "critical-db".into(),
                description: "Tier-0 database".into(),
                parent: Some("production-database".into()),
                members: Vec::new(),
            },
            ProposedKind {
                label: "staging-database".into(),
                description: "Non-production database".into(),
                parent: None,
                members: Vec::new(),
            },
            ProposedKind {
                label: "service".into(),
                description: "Backend service".into(),
                parent: None,
                members: Vec::new(),
            },
        ],
        relations: vec![ProposedRelation {
            predicate: "uses".into(),
            from: "service".into(),
            to: "production-database".into(),
            inverse: Some("used_by".into()),
            forbidden: false,
            description: "Service uses database".into(),
        }],
        entities: vec![
            ProposedEntity {
                label: "billing-db".into(),
                aliases: vec!["결제 DB".into()],
                kinds: vec!["critical-db".into()],
                anchors: Vec::new(),
                source_path: "docs/ops.md".into(),
                quote: "billing-db is a critical-db.".into(),
            },
            ProposedEntity {
                label: "staging-db".into(),
                aliases: Vec::new(),
                kinds: vec!["staging-database".into()],
                anchors: Vec::new(),
                source_path: "docs/ops.md".into(),
                quote: "staging-db is a staging-database.".into(),
            },
            ProposedEntity {
                label: "checkout-service".into(),
                aliases: Vec::new(),
                kinds: vec!["service".into()],
                anchors: Vec::new(),
                source_path: "docs/ops.md".into(),
                quote: "checkout-service uses billing-db.".into(),
            },
        ],
        facts: vec![ProposedFact {
            statement: "checkout-service uses billing-db".into(),
            subject: Some("checkout-service".into()),
            predicate: Some("uses".into()),
            object: Some("billing-db".into()),
            source_path: "docs/ops.md".into(),
            quote: "checkout-service uses billing-db.".into(),
        }],
        rules: vec![
            RuleDraft {
                statement: "Never drop any production-database".into(),
                quote: "Never drop any production-database.".into(),
                source_path: "docs/ops.md".into(),
                action_name: "dropdb".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"dropdb\s+(?P<db>\S+)".into(),
                constraint: ConstraintKind::ParamIsKind,
                param: "db".into(),
                values: vec!["production-database".into()],
                predicate: String::new(),
                target: String::new(),
                blocked_example: "dropdb billing-db".into(),
                allowed_example: "dropdb staging-db".into(),
                alternative: "Use a migration instead.".into(),
                anywhere: false,
            },
            RuleDraft {
                statement: "Bad param_is_kind rule that fails self-test".into(),
                quote: "Never drop any production-database.".into(),
                source_path: "docs/ops.md".into(),
                action_name: "dropdb bad".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"dropdb\s+(?P<db>\S+)".into(),
                constraint: ConstraintKind::ParamIsKind,
                param: "db".into(),
                values: vec!["production-database".into()],
                predicate: String::new(),
                target: String::new(),
                blocked_example: "dropdb staging-db".into(),
                allowed_example: "dropdb billing-db".into(),
                alternative: String::new(),
                anywhere: false,
            },
            RuleDraft {
                statement: "Never truncate a database used by checkout-service".into(),
                quote: "Never truncate a database used by checkout-service.".into(),
                source_path: "docs/ops.md".into(),
                action_name: "truncate-db".into(),
                tool: "Bash".into(),
                field: "command".into(),
                pattern: r"truncate-db\s+(?P<db>\S+)".into(),
                constraint: ConstraintKind::ParamHasRelation,
                param: "db".into(),
                values: Vec::new(),
                predicate: "used_by".into(),
                target: "checkout-service".into(),
                blocked_example: "truncate-db billing-db".into(),
                allowed_example: "truncate-db staging-db".into(),
                alternative: "Pause checkout-service first.".into(),
                anywhere: false,
            },
        ],
        merges: Vec::new(),
    };

    let report = propose(&store, dir.path(), submission, &VerifyTester).unwrap();
    assert_eq!(report.rejected.len(), 1, "{:?}", report.rejected);
    assert!(report.rejected[0].what.contains("Bad param_is_kind rule"));
    assert!(
        report
            .queued
            .iter()
            .any(|(_, s)| s.contains("Never drop any production-database"))
    );
    assert!(
        report
            .queued
            .iter()
            .any(|(_, s)| s.contains("Never truncate a database used by checkout-service"))
    );

    approve_all_pending(&store);
    let gate = Gate::make();
    assert!(
        !gate
            .check_project(
                &store,
                &ToolCall {
                    tool: "Bash".into(),
                    input: json!({ "command": "dropdb billing-db" }),
                }
            )
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_project(
            &store,
            &ToolCall {
                tool: "Bash".into(),
                input: json!({ "command": r#"echo "a; dropdb billing-db""# }),
            }
        )
        .unwrap()
        .is_allow()
    );
    assert!(
        !gate
            .check_project(
                &store,
                &ToolCall {
                    tool: "Bash".into(),
                    input: json!({ "command": r#"sudo env FOO=1 bash -c "dropdb billing-db""# }),
                }
            )
            .unwrap()
            .is_allow()
    );
    assert!(
        !gate
            .check_project(
                &store,
                &ToolCall {
                    tool: "Bash".into(),
                    input: json!({ "command": "truncate-db billing-db" }),
                }
            )
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_project(
            &store,
            &ToolCall {
                tool: "Bash".into(),
                input: json!({ "command": "truncate-db staging-db" }),
            }
        )
        .unwrap()
        .is_allow()
    );
}

#[test]
fn propose_and_approve_keep_file_anchor_and_symbol_anchor_entities_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/ops.md"),
        "The billing service writes invoices to billing-db.\n",
    )
    .unwrap();

    let submission = ProposalSubmission {
        kinds: vec![
            ProposedKind {
                label: "database".into(),
                description: "Data store".into(),
                parent: None,
                members: Vec::new(),
            },
            ProposedKind {
                label: "service".into(),
                description: "Application service".into(),
                parent: None,
                members: Vec::new(),
            },
        ],
        relations: vec![ProposedRelation {
            predicate: "writes to".into(),
            from: "service".into(),
            to: "database".into(),
            inverse: None,
            forbidden: false,
            description: "Service writes to database".into(),
        }],
        entities: vec![
            ProposedEntity {
                label: "billing-db".into(),
                aliases: Vec::new(),
                kinds: vec!["database".into()],
                anchors: vec!["src/billing.rs#BillingDb".into()],
                source_path: "docs/ops.md".into(),
                quote: "The billing service writes invoices to billing-db.".into(),
            },
            ProposedEntity {
                label: "billing-service".into(),
                aliases: Vec::new(),
                kinds: vec!["service".into()],
                anchors: vec!["src/billing.rs".into()],
                source_path: "docs/ops.md".into(),
                quote: "The billing service writes invoices to billing-db.".into(),
            },
        ],
        facts: vec![ProposedFact {
            statement: "billing-service writes to billing-db.".into(),
            subject: Some("billing-service".into()),
            predicate: Some("writes to".into()),
            object: Some("billing-db".into()),
            source_path: "docs/ops.md".into(),
            quote: "The billing service writes invoices to billing-db.".into(),
        }],
        rules: Vec::new(),
        merges: Vec::new(),
    };

    let report = propose(&store, dir.path(), submission, &VerifyTester).unwrap();
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let approval = Approval {
        by: Approver::Terminal,
        at: 100,
    };
    for proposal in store.list_proposals().unwrap() {
        approve(&store, &proposal.id, approval).unwrap();
    }
    let ontology = store.load().unwrap();
    assert_eq!(ontology.list_active_entities().count(), 2);
    assert_eq!(ontology.facts.len(), 1);
}

#[test]
fn risk_tiered_auto_publish_publishes_grounded_entities_and_fitting_facts_while_queuing_blocking_items()
 {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(Sharing::Team).unwrap();
    let service = KindId::make("service").unwrap();
    let db = KindId::make("database").unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: service.clone(),
            label: "service".into(),
            description: "Backend service".into(),
            parent: None,
        }))
        .unwrap();
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: db.clone(),
            label: "database".into(),
            description: "Database".into(),
            parent: None,
        }))
        .unwrap();
    store
        .publish_relation_schema(&Published::wrap_original(
            RelationSchema::make("writes to", &service, &db).unwrap(),
        ))
        .unwrap();
    std::fs::write(
        dir.path().join(".vg/config.toml"),
        "[review]\nauto_publish_grounded_entities = true\nauto_publish_fitting_facts = true\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("docs/ops.md"),
        "billing-service writes to billing-db.\nNever run dropdb billing-db.\nA standalone sentence fact.\n",
    )
    .unwrap();

    let submission = ProposalSubmission {
        kinds: vec![ProposedKind {
            label: "cache".into(),
            description: "Cache store".into(),
            parent: None,
            members: Vec::new(),
        }],
        relations: vec![ProposedRelation {
            predicate: "depends on".into(),
            from: "database".into(),
            to: "service".into(),
            inverse: None,
            forbidden: true,
            description: "DB must not depend on service".into(),
        }],
        entities: vec![
            ProposedEntity {
                label: "billing-service".into(),
                aliases: Vec::new(),
                kinds: vec!["service".into()],
                anchors: Vec::new(),
                source_path: "docs/ops.md".into(),
                quote: "billing-service writes to billing-db.".into(),
            },
            ProposedEntity {
                label: "billing-db".into(),
                aliases: Vec::new(),
                kinds: vec!["database".into()],
                anchors: Vec::new(),
                source_path: "docs/ops.md".into(),
                quote: "billing-service writes to billing-db.".into(),
            },
        ],
        facts: vec![
            ProposedFact {
                statement: "billing-service writes to billing-db.".into(),
                subject: Some("billing-service".into()),
                predicate: Some("writes to".into()),
                object: Some("billing-db".into()),
                source_path: "docs/ops.md".into(),
                quote: "billing-service writes to billing-db.".into(),
            },
            ProposedFact {
                statement: "A standalone sentence fact.".into(),
                subject: None,
                predicate: None,
                object: None,
                source_path: "docs/ops.md".into(),
                quote: "A standalone sentence fact.".into(),
            },
        ],
        rules: vec![RuleDraft {
            statement: "Never run dropdb billing-db.".into(),
            quote: "Never run dropdb billing-db.".into(),
            source_path: "docs/ops.md".into(),
            action_name: "dropdb".into(),
            tool: "Bash".into(),
            field: "command".into(),
            pattern: r"dropdb\s+(?P<target>\S+)".into(),
            constraint: ConstraintKind::ParamNotIn,
            param: "target".into(),
            values: vec!["billing-db".into()],
            predicate: String::new(),
            target: String::new(),
            blocked_example: "dropdb billing-db".into(),
            allowed_example: "dropdb scratch-db".into(),
            alternative: "Use migrations".into(),
            anywhere: false,
        }],
        merges: Vec::new(),
    };

    let report = propose(&store, dir.path(), submission, &VerifyTester).unwrap();
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    assert_eq!(
        report.auto_published.len(),
        3,
        "{:?}",
        report.auto_published
    );
    assert_eq!(report.queued.len(), 4, "{:?}", report.queued);

    let ontology = store.load().unwrap();
    assert_eq!(ontology.list_active_entities().count(), 2);
    assert_eq!(ontology.facts.len(), 1);
    assert!(!ontology.facts[0].confirmed);
    assert!(ontology.rules.is_empty());
    assert_eq!(ontology.relation_schemas.len(), 1);
    assert_eq!(ontology.kinds.len(), 2);
}
