#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::time::Instant;

use serde_json::json;
use vg_model::{
    ActionDefinition, ActionId, Basis, CodeVerified, Constraint, Entity, EntityId, Evidence,
    Published, Rule, RuleId, Source, ToolCall, Verdict,
};
use vg_store::Store;
use vg_verify::{Gate, QueryContext, query_graph};

fn make_evidence(quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/git.md".into(),
        },
        quote: quote.into(),
    }
}

fn make_action(name: &str, pattern: &str) -> ActionDefinition {
    ActionDefinition {
        id: ActionId::make(name).unwrap(),
        label: name.into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: pattern.into(),
        anywhere: false,
        exceptions: Vec::new(),
    }
}

fn make_rule(name: &str, action: &ActionDefinition, constraint: Constraint) -> Rule {
    Rule {
        id: RuleId::make(name).unwrap(),
        statement: name.into(),
        action: action.id.clone(),
        constraint,
        evidence: make_evidence("main 브랜치에는 force push를 하지 않는다"),
        basis: Basis::AgentProposed,
        blocked_example: String::new(),
        allowed_example: String::new(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    }
}

fn publish(store: &Store, rule: Rule, action: ActionDefinition) {
    store
        .publish_rule(
            &Published::wrap_original(rule),
            &Published::wrap_original(action),
        )
        .unwrap();
}

fn make_bash_call(command: &str) -> ToolCall {
    ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": command }),
    }
}

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    (dir, store)
}

const FORCE_PUSH: &str = r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)";

#[test]
fn param_not_in_blocks_the_listed_value_and_names_the_rule() {
    let (_dir, store) = make_store();
    let push = make_action("git force push", FORCE_PUSH);
    publish(
        &store,
        make_rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let ontology = store.load().unwrap();
    let gate = Gate::make();

    let verdict = gate
        .check(&ontology, &make_bash_call("git push --force origin main"))
        .unwrap();
    let Verdict::Deny { violations } = &verdict else {
        panic!("expected deny, got {verdict:?}")
    };
    assert_eq!(violations.len(), 1);
    assert_eq!(
        violations[0].rule.as_ref().unwrap().read_text(),
        "never-force-push-to-main"
    );
    assert_eq!(
        violations[0].evidence.as_ref().unwrap().quote,
        "main 브랜치에는 force push를 하지 않는다"
    );
    let reason = verdict.format_reason().unwrap();
    assert!(reason.contains("Never force push to main"));
    assert!(reason.contains("docs/git.md"));

    assert!(
        gate.check(
            &ontology,
            &make_bash_call("git push --force origin feature/x")
        )
        .unwrap()
        .is_allow()
    );
}

#[test]
fn blocks_tries_one_rule_on_one_text() {
    let push = make_action("git force push", FORCE_PUSH);
    let r = make_rule(
        "Never force push to main",
        &push,
        Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec!["main".into()],
        },
    );
    assert!(vg_verify::is_blocking(&push, &r, "git push --force origin main").unwrap());
    assert!(!vg_verify::is_blocking(&push, &r, "git push --force origin dev").unwrap());
    assert!(!vg_verify::is_blocking(&push, &r, "ls").unwrap());
}

#[test]
fn every_command_of_a_line_is_judged_on_its_own() {
    let push = make_action("git force push", FORCE_PUSH);
    let rule = make_rule(
        "Never force push to main",
        &push,
        Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec!["main".into()],
        },
    );
    let blocks = |text: &str| vg_verify::is_blocking(&push, &rule, text).unwrap();
    assert!(!blocks(
        "git push --force origin dev && git push --force origin feature"
    ));
    assert!(blocks(
        "git push --force origin dev && git push --force origin main"
    ));
    assert!(blocks(
        "git push --force origin main; git push --force origin dev"
    ));
    assert!(blocks(
        "git push --force origin dev\ngit push --force origin main"
    ));

    let only = make_rule(
        "Force push only to dev",
        &push,
        Constraint::ParamIn {
            param: "branch".into(),
            values: vec!["dev".into()],
        },
    );
    let blocks = |text: &str| vg_verify::is_blocking(&push, &only, text).unwrap();
    assert!(!blocks(
        "git push --force origin dev && git push --force origin dev"
    ));
    assert!(blocks(
        "git push --force origin dev && git push --force origin main"
    ));
}

#[test]
fn extra_blanks_and_a_continued_line_do_not_get_a_command_past_a_rule() {
    let (publish, rule) = make_publish_rule(&[]);
    let mut strict = publish.clone();
    strict.pattern = r"npm\spublish".into();
    for action in [&publish, &strict] {
        let blocks = |text: &str| vg_verify::is_blocking(action, &rule, text).unwrap();
        assert!(blocks("npm publish"));
        assert!(blocks("npm  publish"));
        assert!(blocks("npm\tpublish"));
        assert!(blocks("npm \\\n  publish --tag beta"));
        assert!(!blocks("echo npm publish"));
    }
}

fn make_publish_rule(exceptions: &[&str]) -> (ActionDefinition, Rule) {
    let mut publish = make_action("npm publish", r"npm\s+publish");
    publish.exceptions = exceptions.iter().map(ToString::to_string).collect();
    let rule = make_rule("Never run npm publish", &publish, Constraint::Never);
    (publish, rule)
}

#[test]
fn an_exception_lets_only_the_command_it_matches_pass() {
    let (publish, rule) = make_publish_rule(&[r"npm\s+publish\s+--dry-run"]);
    let blocks = |text: &str| vg_verify::is_blocking(&publish, &rule, text).unwrap();
    assert!(blocks("npm publish"));
    assert!(blocks("npm publish --tag beta"));
    assert!(!blocks("npm publish --dry-run"));
    assert!(!blocks("npm  publish   --dry-run --tag beta"));
    assert!(!blocks("sudo npm publish --dry-run"));
    assert!(!blocks("cd pkg && npm publish --dry-run; echo done"));
    assert!(!blocks("(npm publish --dry-run)"));
    assert!(blocks("npm publish --dry-run && npm publish"));
    assert!(blocks("npm publish && npm publish --dry-run"));
    assert!(blocks("npm publish --dry-running"));
    assert!(blocks("npm publish --dry-run=false"));
}

#[test]
fn an_exception_does_not_reach_into_the_next_command() {
    let (publish, rule) = make_publish_rule(&[r"npm\s+publish.*--dry-run"]);
    let blocks = |text: &str| vg_verify::is_blocking(&publish, &rule, text).unwrap();
    assert!(!blocks("npm publish --tag beta --dry-run"));
    assert!(blocks("npm publish; echo --dry-run"));
    assert!(blocks("npm publish | grep -- --dry-run"));
    assert!(blocks("npm publish\necho --dry-run"));
    assert!(blocks("npm publish $(echo --dry-run)"));
}

#[test]
fn an_exception_is_stored_with_the_action_and_read_back_by_a_check() {
    let (_dir, store) = make_store();
    let (publish_action, rule) =
        make_publish_rule(&[r"npm\s+publish\s+--dry-run", r"npm\s+publish\s+--help"]);
    publish(&store, rule, publish_action.clone());
    let stored = store.load_actions().unwrap();
    assert_eq!(stored[0].get().exceptions, publish_action.exceptions);
    let gate = Gate::make();
    let check = |command: &str| {
        gate.check_project(&store, &make_bash_call(command))
            .unwrap()
    };
    assert!(check("npm publish --dry-run").is_allow());
    assert!(check("npm publish --help").is_allow());
    assert!(!check("npm publish").is_allow());
    assert_eq!(
        check("npm publish --dry-run"),
        gate.check(
            &store.load().unwrap(),
            &make_bash_call("npm publish --dry-run")
        )
        .unwrap()
    );
}

#[test]
fn an_exception_that_does_not_compile_leaves_the_rule_blocking() {
    let (publish, rule) = make_publish_rule(&[r"npm\s+publish\s+(--dry-run"]);
    assert!(vg_verify::is_blocking(&publish, &rule, "npm publish --dry-run").unwrap());
    assert!(vg_verify::is_blocking(&publish, &rule, "npm publish").unwrap());
}

#[test]
fn an_exception_of_a_file_rule_starts_where_the_pattern_starts() {
    let env = ActionDefinition {
        id: ActionId::make("write env").unwrap(),
        label: "write env".into(),
        tool: "Write".into(),
        field: "file_path".into(),
        pattern: r"\.env".into(),
        anywhere: false,
        exceptions: vec![r"\.env\.example$".into()],
    };
    let rule = make_rule("Never write .env", &env, Constraint::Never);
    assert!(vg_verify::is_blocking(&env, &rule, "/app/.env").unwrap());
    assert!(vg_verify::is_blocking(&env, &rule, "/app/.env.production").unwrap());
    assert!(!vg_verify::is_blocking(&env, &rule, "/app/.env.example").unwrap());
}

#[test]
fn a_call_without_a_matching_action_or_rule_passes() {
    let (_dir, store) = make_store();
    let gate = Gate::make();
    assert!(
        gate.check(&store.load().unwrap(), &make_bash_call("rm -rf /"))
            .unwrap()
            .is_allow()
    );

    let push = make_action("git force push", FORCE_PUSH);
    publish(
        &store,
        make_rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let ontology = store.load().unwrap();
    assert!(
        gate.check(&ontology, &make_bash_call("git push origin main"))
            .unwrap()
            .is_allow()
    );
    let edit = ToolCall {
        tool: "Edit".into(),
        input: json!({ "file_path": "git push --force origin main" }),
    };
    assert!(gate.check(&ontology, &edit).unwrap().is_allow());
}

#[test]
fn never_blocks_every_call_of_the_action() {
    let (_dir, store) = make_store();
    let mut drop = make_action("drop database", r"(?i)drop\s+database");
    drop.anywhere = true;
    publish(
        &store,
        make_rule("Never drop a database", &drop, Constraint::Never),
        drop,
    );
    let ontology = store.load().unwrap();
    let gate = Gate::make();
    let verdict = gate
        .check(&ontology, &make_bash_call("psql -c 'DROP DATABASE prod'"))
        .unwrap();
    let Verdict::Deny { violations } = verdict else {
        panic!("expected deny")
    };
    assert_eq!(violations[0].statement, "Never drop a database");
}

#[test]
fn param_in_allows_only_the_listed_values() {
    let (_dir, store) = make_store();
    let deploy = make_action("deploy", r"deploy\s+--env\s+(?P<env>\S+)");
    publish(
        &store,
        make_rule(
            "Deploy only to staging or dev",
            &deploy,
            Constraint::ParamIn {
                param: "env".into(),
                values: vec!["staging".into(), "dev".into()],
            },
        ),
        deploy,
    );
    let ontology = store.load().unwrap();
    let gate = Gate::make();
    assert!(
        gate.check(&ontology, &make_bash_call("deploy --env staging"))
            .unwrap()
            .is_allow()
    );
    assert!(
        !gate
            .check(&ontology, &make_bash_call("deploy --env production"))
            .unwrap()
            .is_allow()
    );
}

#[test]
fn the_same_input_always_gets_the_same_verdict_and_originals_do_not_change() {
    let (dir, store) = make_store();
    let push = make_action("git force push", FORCE_PUSH);
    publish(
        &store,
        make_rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let before = std::fs::read_to_string(dir.path().join(".vg/ontology/rules.jsonl")).unwrap();
    let ontology = store.load().unwrap();
    let gate = Gate::make();
    let call = make_bash_call("git push -f origin main");
    let first = gate.check(&ontology, &call).unwrap();
    for _ in 0..5 {
        assert_eq!(gate.check(&ontology, &call).unwrap(), first);
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".vg/ontology/rules.jsonl")).unwrap(),
        before
    );
}

#[test]
fn lookup_finds_entities_by_alias_and_the_rules_that_mention_them() {
    let (_dir, store) = make_store();
    let entity = Entity {
        id: EntityId::make("force push").unwrap(),
        label: "force push".into(),
        aliases: vec!["강제 푸시".into()],
        kinds: Vec::new(),
        anchors: Vec::new(),
        evidence: make_evidence("force push"),
        merged_into: None,
    };
    store
        .publish_entity(&Published::wrap_verified(
            entity,
            CodeVerified::make_by_filter(),
        ))
        .unwrap();
    let push = make_action("git force push", FORCE_PUSH);
    publish(
        &store,
        make_rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let ontology = store.load().unwrap();
    let gate_section = vg_model::GateSection {
        rules: ontology
            .rules
            .values()
            .map(|stored| stored.rule.clone())
            .collect(),
        ..vg_model::GateSection::default()
    };
    let memory = vg_model::MemorySection {
        entities: ontology.entities,
        ..vg_model::MemorySection::default()
    };
    let found = query_graph(
        &gate_section,
        &memory,
        &QueryContext::PromptText {
            text: "main에 강제 푸시 해도 돼?".into(),
        },
    );
    assert_eq!(found.entities.len(), 1);
    assert_eq!(found.rules.len(), 1);
    assert!(
        query_graph(
            &gate_section,
            &memory,
            &QueryContext::PromptText {
                text: "오늘 날씨".into()
            }
        )
        .is_empty()
    );
}

fn publish_main_rule(store: &Store) {
    let push = make_action("git force push", FORCE_PUSH);
    publish(
        store,
        make_rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
}

#[test]
fn quotes_around_a_value_do_not_get_it_past_a_rule() {
    let (_dir, store) = make_store();
    publish_main_rule(&store);
    let gate = Gate::make();
    for command in [
        "git push --force origin \"main\"",
        "git push --force origin 'main'",
        "(git push --force origin \"main\")",
    ] {
        assert!(
            !gate
                .check_project(&store, &make_bash_call(command))
                .unwrap()
                .is_allow(),
            "{command}"
        );
    }
}

#[test]
fn reading_only_what_the_call_needs_gives_the_same_verdict_as_reading_everything() {
    let (_dir, store) = make_store();
    publish_main_rule(&store);
    let deploy = make_action("deploy", r"deploy\s+--env\s+(?P<env>\S+)");
    publish(
        &store,
        make_rule(
            "Deploy only to staging",
            &deploy,
            Constraint::ParamIn {
                param: "env".into(),
                values: vec!["staging".into()],
            },
        ),
        deploy,
    );
    let gate = Gate::make();
    let calls = [
        "ls",
        "git push --force origin main",
        "git push --force origin dev",
        "deploy --env production",
        "deploy --env staging",
        "git push --force origin main && deploy --env production",
    ];
    let rules = |verdict: Verdict| match verdict {
        Verdict::Allow => None,
        Verdict::Deny { violations } => Some(
            violations
                .into_iter()
                .map(|violation| violation.rule)
                .collect::<Vec<_>>(),
        ),
    };
    let whole = store.load().unwrap();
    for command in calls {
        assert_eq!(
            rules(
                gate.check_project(&store, &make_bash_call(command))
                    .unwrap()
            ),
            rules(gate.check(&whole, &make_bash_call(command)).unwrap()),
            "{command}"
        );
    }
    let both = gate
        .check_project(&store, &make_bash_call(calls[5]))
        .unwrap()
        .format_reason()
        .unwrap();
    assert!(both.contains("Never force push to main") && both.contains("Deploy only to staging"));
}

#[test]
fn a_call_is_checked_without_reading_entities_or_facts() {
    let (dir, store) = make_store();
    publish_main_rule(&store);
    for file in ["entities.jsonl", "facts.jsonl"] {
        std::fs::write(dir.path().join(".vg/ontology").join(file), "{not json\n").unwrap();
    }
    assert!(store.load().is_err());
    let gate = Gate::make();
    assert!(
        !gate
            .check_project(&store, &make_bash_call("git push --force origin main"))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_project(&store, &make_bash_call("ls"))
            .unwrap()
            .is_allow()
    );
}

#[test]
fn one_invalid_pattern_does_not_switch_off_the_other_rules() {
    let (_dir, store) = make_store();
    publish_main_rule(&store);
    let broken = make_action("broken", r"brokentool\s+(unclosed");
    publish(
        &store,
        make_rule("Never run brokentool", &broken, Constraint::Never),
        broken,
    );
    let gate = Gate::make();
    assert!(
        !gate
            .check_project(
                &store,
                &make_bash_call("git push --force origin main; brokentool x")
            )
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_project(&store, &make_bash_call("ls"))
            .unwrap()
            .is_allow()
    );
    let err = gate
        .check_project(&store, &make_bash_call("brokentool x"))
        .unwrap_err();
    assert!(err.to_string().contains("invalid pattern"), "{err}");
}

#[test]
fn one_check_with_200_rules_takes_less_than_300_ms() {
    let (_dir, store) = make_store();
    for i in 0..200 {
        let act = make_action(
            &format!("action {i}"),
            &format!(r"tool{i}\s+(?P<target>\S+)"),
        );
        publish(
            &store,
            make_rule(
                &format!("rule {i}"),
                &act,
                Constraint::ParamNotIn {
                    param: "target".into(),
                    values: vec!["main".into()],
                },
            ),
            act,
        );
    }
    let gate = Gate::make();
    let call = make_bash_call("tool137 main");
    let mut worst = std::time::Duration::ZERO;
    for _ in 0..5 {
        let start = Instant::now();
        let verdict = gate.check_project(&store, &call).unwrap();
        worst = worst.max(start.elapsed());
        assert!(!verdict.is_allow());
    }
    println!("worst of 5 checks with 200 rules: {worst:?}");
    assert!(worst.as_millis() < 300, "check took {worst:?}");
}

#[test]
fn param_is_kind_blocks_two_hop_descendant_and_merged_alias_while_ignoring_quoted_strings() {
    use vg_model::{EntityId, GateSection, KindId};

    let prod_db = KindId::make("production-database").unwrap();
    let critical_db = KindId::make("critical-db").unwrap();
    let staging_kind = KindId::make("staging-database").unwrap();
    let billing_db = EntityId::make("billing-db").unwrap();
    let legacy_db = EntityId::make("legacy-billing-db").unwrap();
    let staging_db = EntityId::make("staging-db").unwrap();

    let action = make_action("drop database", r"dropdb\s+(?P<db>\S+)");
    let rule = make_rule(
        "Never drop a production database",
        &action,
        Constraint::ParamIsKind {
            param: "db".into(),
            kinds: vec![prod_db.clone()],
        },
    );

    let mut section = GateSection::default();
    section.actions.push(action);
    section.rules.push(rule);
    section
        .name_to_entity
        .insert("billing db".into(), billing_db.clone());
    section
        .name_to_entity
        .insert("legacy billing db".into(), billing_db.clone());
    section
        .name_to_entity
        .insert("staging db".into(), staging_db.clone());
    section.redirects.insert(legacy_db, billing_db.clone());
    section
        .entity_kinds
        .insert(billing_db, vec![critical_db, prod_db]);
    section.entity_kinds.insert(staging_db, vec![staging_kind]);

    let gate = Gate::make();
    assert!(
        !gate
            .check_gate_section(&section, &make_bash_call("dropdb billing-db"))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_gate_section(&section, &make_bash_call("dropdb staging-db"))
            .unwrap()
            .is_allow()
    );
    assert!(
        !gate
            .check_gate_section(&section, &make_bash_call("dropdb legacy-billing-db"))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_gate_section(&section, &make_bash_call(r#"echo "a; dropdb billing-db""#))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_gate_section(&section, &make_bash_call(r#"grep "dropdb billing-db""#))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_gate_section(
            &section,
            &make_bash_call(r#"git commit -m "dropdb billing-db""#)
        )
        .unwrap()
        .is_allow()
    );
    assert!(
        !gate
            .check_gate_section(
                &section,
                &make_bash_call(r#"sudo env FOO=1 bash -c "dropdb billing-db""#)
            )
            .unwrap()
            .is_allow()
    );
}

#[test]
fn param_has_relation_blocks_matching_entity_and_allows_unrelated_entity() {
    use vg_model::{EntityId, GateSection};

    let billing_db = EntityId::make("billing-db").unwrap();
    let sandbox_db = EntityId::make("sandbox-db").unwrap();
    let checkout = EntityId::make("checkout-service").unwrap();

    let action = make_action("truncate database", r"truncate-db\s+(?P<db>\S+)");
    let rule = make_rule(
        "Never truncate a database used by checkout-service",
        &action,
        Constraint::ParamHasRelation {
            param: "db".into(),
            predicate: "used_by".into(),
            target: checkout.clone(),
        },
    );

    let mut section = GateSection::default();
    section.actions.push(action);
    section.rules.push(rule);
    section
        .name_to_entity
        .insert("billing db".into(), billing_db.clone());
    section
        .name_to_entity
        .insert("sandbox db".into(), sandbox_db);
    section
        .entity_relations
        .insert(billing_db, vec![("used-by".into(), checkout)]);

    let gate = Gate::make();
    assert!(
        !gate
            .check_gate_section(&section, &make_bash_call("truncate-db billing-db"))
            .unwrap()
            .is_allow()
    );
    assert!(
        gate.check_gate_section(&section, &make_bash_call("truncate-db sandbox-db"))
            .unwrap()
            .is_allow()
    );
}
