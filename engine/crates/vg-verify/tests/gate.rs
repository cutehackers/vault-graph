//! The gate blocks only tool calls that violate a published rule.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::time::Instant;

use serde_json::json;
use vg_model::{
    ActionDef, ActionId, Basis, CodeVerified, Concept, ConceptId, Constraint, Evidence, Published,
    Rule, RuleId, Source, ToolCall, Verdict,
};
use vg_store::Store;
use vg_verify::{Gate, ShaclChecker, lookup};

fn evidence(quote: &str) -> Evidence {
    Evidence {
        source: Source::Document {
            path: "docs/git.md".into(),
        },
        quote: quote.into(),
    }
}

fn action(name: &str, pattern: &str) -> ActionDef {
    ActionDef {
        id: ActionId::new(name).unwrap(),
        label: name.into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: pattern.into(),
        anywhere: false,
    }
}

fn rule(name: &str, action: &ActionDef, constraint: Constraint) -> Rule {
    Rule {
        id: RuleId::new(name).unwrap(),
        statement: name.into(),
        action: action.id.clone(),
        constraint,
        evidence: evidence("main 브랜치에는 force push를 하지 않는다"),
        basis: Basis::ModelExtracted,
        blocked_example: String::new(),
        allowed_example: String::new(),
        also_allowed: Vec::new(),
        alternative: String::new(),
    }
}

fn publish(store: &Store, rule: Rule, action: ActionDef) {
    store
        .publish_rule(
            &Published::from_original(rule),
            &Published::from_original(action),
        )
        .unwrap();
}

fn bash(command: &str) -> ToolCall {
    ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": command }),
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init().unwrap();
    (dir, store)
}

const FORCE_PUSH: &str = r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)";

#[test]
fn param_not_in_blocks_the_listed_value_and_names_the_rule() {
    let (_dir, store) = store();
    let push = action("git force push", FORCE_PUSH);
    publish(
        &store,
        rule(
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
    let gate = Gate::new(ShaclChecker);

    let verdict = gate
        .check(&ontology, &bash("git push --force origin main"))
        .unwrap();
    let Verdict::Deny { violations } = &verdict else {
        panic!("expected deny, got {verdict:?}")
    };
    assert_eq!(violations.len(), 1);
    assert_eq!(
        violations[0].rule.as_ref().unwrap().as_str(),
        "never-force-push-to-main"
    );
    assert_eq!(
        violations[0].evidence.as_ref().unwrap().quote,
        "main 브랜치에는 force push를 하지 않는다"
    );
    let reason = verdict.reason().unwrap();
    assert!(reason.contains("Never force push to main"));
    assert!(reason.contains("docs/git.md"));

    assert!(
        gate.check(&ontology, &bash("git push --force origin feature/x"))
            .unwrap()
            .is_allow()
    );
}

#[test]
fn blocks_tries_one_rule_on_one_text() {
    let push = action("git force push", FORCE_PUSH);
    let r = rule(
        "Never force push to main",
        &push,
        Constraint::ParamNotIn {
            param: "branch".into(),
            values: vec!["main".into()],
        },
    );
    assert!(vg_verify::blocks(&push, &r, "git push --force origin main").unwrap());
    assert!(!vg_verify::blocks(&push, &r, "git push --force origin dev").unwrap());
    assert!(!vg_verify::blocks(&push, &r, "ls").unwrap());
}

#[test]
fn a_call_without_a_matching_action_or_rule_passes() {
    let (_dir, store) = store();
    let gate = Gate::new(ShaclChecker);
    assert!(
        gate.check(&store.load().unwrap(), &bash("rm -rf /"))
            .unwrap()
            .is_allow()
    );

    let push = action("git force push", FORCE_PUSH);
    publish(
        &store,
        rule(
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
        gate.check(&ontology, &bash("git push origin main"))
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
    let (_dir, store) = store();
    // The forbidden text is inside the argument of another command, so this
    // action matches anywhere in the command, not only where a command starts.
    let mut drop = action("drop database", r"(?i)drop\s+database");
    drop.anywhere = true;
    publish(
        &store,
        rule("Never drop a database", &drop, Constraint::Never),
        drop,
    );
    let ontology = store.load().unwrap();
    let gate = Gate::new(ShaclChecker);
    let verdict = gate
        .check(&ontology, &bash("psql -c 'DROP DATABASE prod'"))
        .unwrap();
    let Verdict::Deny { violations } = verdict else {
        panic!("expected deny")
    };
    assert_eq!(violations[0].statement, "Never drop a database");
}

#[test]
fn param_in_allows_only_the_listed_values() {
    let (_dir, store) = store();
    let deploy = action("deploy", r"deploy\s+--env\s+(?P<env>\S+)");
    publish(
        &store,
        rule(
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
    let gate = Gate::new(ShaclChecker);
    assert!(
        gate.check(&ontology, &bash("deploy --env staging"))
            .unwrap()
            .is_allow()
    );
    assert!(
        !gate
            .check(&ontology, &bash("deploy --env production"))
            .unwrap()
            .is_allow()
    );
}

#[test]
fn the_same_input_always_gets_the_same_verdict_and_originals_do_not_change() {
    let (dir, store) = store();
    let push = action("git force push", FORCE_PUSH);
    publish(
        &store,
        rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let before = std::fs::read_to_string(dir.path().join(".vg/ontology/rules.ttl")).unwrap();
    let ontology = store.load().unwrap();
    let gate = Gate::new(ShaclChecker);
    let call = bash("git push -f origin main");
    let first = gate.check(&ontology, &call).unwrap();
    for _ in 0..5 {
        assert_eq!(gate.check(&ontology, &call).unwrap(), first);
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".vg/ontology/rules.ttl")).unwrap(),
        before
    );
}

#[test]
fn lookup_finds_terms_by_alias_and_the_rules_that_mention_them() {
    let (_dir, store) = store();
    let concept = Concept {
        id: ConceptId::new("force push").unwrap(),
        label: "force push".into(),
        aliases: vec!["강제 푸시".into()],
        parent: None,
        evidence: evidence("force push"),
    };
    store
        .publish_concept(&Published::verified(concept, CodeVerified::by_filter()))
        .unwrap();
    let push = action("git force push", FORCE_PUSH);
    publish(
        &store,
        rule(
            "Never force push to main",
            &push,
            Constraint::ParamNotIn {
                param: "branch".into(),
                values: vec!["main".into()],
            },
        ),
        push,
    );
    let found = lookup(&store.load().unwrap(), "main에 강제 푸시 해도 돼?");
    assert_eq!(found.concepts.len(), 1);
    assert_eq!(found.rules.len(), 1);
    assert!(lookup(&store.load().unwrap(), "오늘 날씨").is_empty());
}

/// Completion condition of the goal: one check takes less than 0.3 seconds.
/// The measured part is what a hook does per call: read the originals, build
/// the query copy, validate. 200 published rules stand for a large project.
#[test]
fn one_check_with_200_rules_takes_less_than_300_ms() {
    let (_dir, store) = store();
    for i in 0..200 {
        let act = action(
            &format!("action {i}"),
            &format!(r"tool{i}\s+(?P<target>\S+)"),
        );
        publish(
            &store,
            rule(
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
    let gate = Gate::new(ShaclChecker);
    let call = bash("tool137 main");
    let mut worst = std::time::Duration::ZERO;
    for _ in 0..5 {
        let start = Instant::now();
        let ontology = store.load().unwrap();
        let verdict = gate.check(&ontology, &call).unwrap();
        worst = worst.max(start.elapsed());
        assert!(!verdict.is_allow());
    }
    println!("worst of 5 checks with 200 rules: {worst:?}");
    assert!(worst.as_millis() < 300, "check took {worst:?}");
}
