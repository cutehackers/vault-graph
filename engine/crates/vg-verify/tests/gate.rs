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

fn main_rule(store: &Store) {
    let push = action("git force push", FORCE_PUSH);
    publish(
        store,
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
}

#[test]
fn quotes_around_a_value_do_not_get_it_past_a_rule() {
    let (_dir, store) = store();
    main_rule(&store);
    let gate = Gate::new(ShaclChecker);
    for command in [
        "git push --force origin \"main\"",
        "git push --force origin 'main'",
        "(git push --force origin \"main\")",
    ] {
        assert!(
            !gate
                .check_project(&store, &bash(command))
                .unwrap()
                .is_allow(),
            "{command}"
        );
    }
}

#[test]
fn reading_only_what_the_call_needs_gives_the_same_verdict_as_reading_everything() {
    let (dir, store) = store();
    main_rule(&store);
    let deploy = action("deploy", r"deploy\s+--env\s+(?P<env>\S+)");
    publish(
        &store,
        rule(
            "Deploy only to staging",
            &deploy,
            Constraint::ParamIn {
                param: "env".into(),
                values: vec!["staging".into()],
            },
        ),
        deploy,
    );
    let gate = Gate::new(ShaclChecker);
    let calls = [
        "ls",
        "git push --force origin main",
        "git push --force origin dev",
        "deploy --env production",
        "deploy --env staging",
        "git push --force origin main && deploy --env production",
    ];
    // The message of a hand-written shape holds a blank node name that is
    // new on every run, so the rules are compared, not the texts.
    let rules = |verdict: Verdict| match verdict {
        Verdict::Allow => None,
        Verdict::Deny { violations } => Some(
            violations
                .into_iter()
                .map(|violation| violation.rule)
                .collect::<Vec<_>>(),
        ),
    };
    let same = |store: &Store| {
        let whole = store.load().unwrap();
        for command in calls {
            assert_eq!(
                rules(gate.check_project(store, &bash(command)).unwrap()),
                rules(gate.check(&whole, &bash(command)).unwrap()),
                "{command}"
            );
        }
    };
    same(&store);
    let both = gate
        .check_project(&store, &bash(calls[5]))
        .unwrap()
        .reason()
        .unwrap();
    assert!(both.contains("Never force push to main") && both.contains("Deploy only to staging"));

    // A shape written by hand may refer to anything, so everything is read.
    let rules = dir.path().join(".vg/ontology/rules.ttl");
    let mut text = std::fs::read_to_string(&rules).unwrap();
    text.push_str(
        "\n<urn:example:no-deploy> a sh:NodeShape ;\n    sh:targetClass <urn:vg:action:deploy> ;\n    sh:message \"by hand\" ;\n    sh:not [ sh:class <urn:vg:action:deploy> ] .\n",
    );
    std::fs::write(&rules, text).unwrap();
    same(&store);
    assert!(
        !gate
            .check_project(&store, &bash("deploy --env staging"))
            .unwrap()
            .is_allow()
    );
}

#[test]
fn a_call_is_checked_without_reading_terms_or_facts() {
    let (dir, store) = store();
    main_rule(&store);
    for file in ["terms.ttl", "facts.ttl"] {
        std::fs::write(dir.path().join(".vg/ontology").join(file), "not turtle").unwrap();
    }
    assert!(store.load().is_err());
    let gate = Gate::new(ShaclChecker);
    assert!(
        !gate
            .check_project(&store, &bash("git push --force origin main"))
            .unwrap()
            .is_allow()
    );
    assert!(gate.check_project(&store, &bash("ls")).unwrap().is_allow());
}

#[test]
fn one_invalid_pattern_does_not_switch_off_the_other_rules() {
    let (_dir, store) = store();
    main_rule(&store);
    let broken = action("broken", r"brokentool\s+(unclosed");
    publish(
        &store,
        rule("Never run brokentool", &broken, Constraint::Never),
        broken,
    );
    let gate = Gate::new(ShaclChecker);
    // The rule that works still blocks, also in a command that mentions the broken one.
    assert!(
        !gate
            .check_project(&store, &bash("git push --force origin main; brokentool x"))
            .unwrap()
            .is_allow()
    );
    // Unrelated work is not disturbed.
    assert!(gate.check_project(&store, &bash("ls")).unwrap().is_allow());
    // A call of the broken action is reported, not passed in silence.
    let err = gate
        .check_project(&store, &bash("brokentool x"))
        .unwrap_err();
    assert!(err.to_string().contains("invalid pattern"), "{err}");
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
        let verdict = gate.check_project(&store, &call).unwrap();
        worst = worst.max(start.elapsed());
        assert!(!verdict.is_allow());
    }
    println!("worst of 5 checks with 200 rules: {worst:?}");
    assert!(worst.as_millis() < 300, "check took {worst:?}");
}
