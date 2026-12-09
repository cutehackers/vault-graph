#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use serde_json::json;
use vg_build::{
    BuildError, Builder, ChatModel, ChunkOptions, Embedder, EmbeddingMerger, RuleEdit, RuleTester,
    StateOutcome, Stated, approve, edit_proposal, edit_rule, list_pending_to_ask, reject,
    retire_rule, state,
};
use vg_model::{
    Approval, Approver, ConstraintKind, ExtractedRelation, ExtractedTerm, Extraction, ProposalId,
    ProposalItem, RuleDraft, ToolCall, Verdict,
};
use vg_reason::OwlRlReasoner;
use vg_store::{PromptRecord, Store, VerdictRecord, read_clock};
use vg_verify::{Gate, ShaclChecker};

const DOC: &str = "# Git 규칙\n\n\
force push(강제 푸시)는 git push의 한 종류다.\n\n\
main 브랜치에는 force push를 하지 않는다.\n";

struct FakeChat(Extraction);
impl ChatModel for FakeChat {
    fn complete_json(&self, _: &str, _: &str, _: &serde_json::Value) -> Result<String, BuildError> {
        Ok(serde_json::to_string(&self.0).unwrap())
    }
}

struct FakeEmbedder;
impl Embedder for FakeEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        Ok((0..texts.len())
            .map(|i| {
                (0..texts.len())
                    .map(|j| if i == j { 1.0 } else { 0.0 })
                    .collect()
            })
            .collect())
    }
}

struct Tester;
impl RuleTester for Tester {
    fn is_blocking(
        &self,
        action: &vg_model::ActionDefinition,
        rule: &vg_model::Rule,
        text: &str,
    ) -> Result<bool, String> {
        vg_verify::is_blocking(action, rule, text).map_err(|err| err.to_string())
    }
}

fn draft_force_push_rule(quote: &str) -> RuleDraft {
    RuleDraft {
        statement: "main 브랜치에는 force push를 하지 않는다".into(),
        quote: quote.into(),
        action_name: "git force push".into(),
        tool: "Bash".into(),
        field: "command".into(),
        pattern: r"git\s+push\s+(?:--force|-f)\s+\S+\s+(?P<branch>\S+)".into(),
        constraint: ConstraintKind::ParamNotIn,
        param: "branch".into(),
        values: vec!["main".into()],
        blocked_example: "git push --force origin main".into(),
        allowed_example: "git push --force origin feature/x".into(),
        alternative: String::new(),
        anywhere: false,
    }
}

fn make_extraction() -> Extraction {
    Extraction {
        terms: vec![
            ExtractedTerm {
                name: "force push".into(),
                aliases: vec!["강제 푸시".into()],
                parent: "git push".into(),
                quote: "force push(강제 푸시)는 git push의 한 종류다".into(),
            },
            ExtractedTerm {
                name: "git push".into(),
                aliases: vec![],
                parent: String::new(),
                quote: "git push의 한 종류다".into(),
            },
            ExtractedTerm {
                name: "rebase".into(),
                aliases: vec![],
                parent: String::new(),
                quote: "rebase는 금지다".into(),
            },
        ],
        relations: vec![ExtractedRelation {
            subject: "강제 푸시".into(),
            predicate: "kind of".into(),
            object: "git push".into(),
            quote: "force push(강제 푸시)는 git push의 한 종류다".into(),
        }],
        rules: vec![
            draft_force_push_rule("main 브랜치에는 force push를 하지 않는다"),
            RuleDraft {
                statement: "broken pattern".into(),
                pattern: "(".into(),
                ..draft_force_push_rule("main 브랜치에는 force push를 하지 않는다")
            },
            RuleDraft {
                statement: "wrong capture".into(),
                pattern: r"git\s+push\s+--force\s+(?P<branch>\S+)".into(),
                ..draft_force_push_rule("main 브랜치에는 force push를 하지 않는다")
            },
        ],
    }
}

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    (dir, store)
}

fn build(store: &Store) -> vg_build::BuildReport {
    let chat = FakeChat(make_extraction());
    let merger = EmbeddingMerger::make(&FakeEmbedder);
    Builder {
        store,
        embedder: &FakeEmbedder,
        chat: &chat,
        merger: &merger,
        tester: &Tester,
        reasoner: &OwlRlReasoner,
        progress: &|_, _| {},
        options: ChunkOptions::default(),
        frame: vg_build::FrameOptions::default(),
    }
    .build_document("docs/git.md", DOC)
    .unwrap()
}

fn make_force_push_call() -> ToolCall {
    ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin main" }),
    }
}

fn check(store: &Store, call: &ToolCall) -> Verdict {
    let verdict = Gate::make(ShaclChecker)
        .check(&store.load().unwrap(), call)
        .unwrap();
    store
        .log_verdict(&VerdictRecord {
            at: read_clock(),
            session_id: Some("s1".into()),
            call: call.clone(),
            verdict: verdict.clone(),
        })
        .unwrap();
    verdict
}

#[test]
fn a_model_extracted_rule_blocks_only_after_approval_and_the_refusal_is_recorded() {
    let (_dir, store) = make_store();

    let report = build(&store);
    assert_eq!(report.chunks, 1);
    assert_eq!(
        report.published_terms,
        vec!["force push".to_owned(), "git push".to_owned()]
    );
    assert_eq!(report.published_facts.len(), 1);
    assert_eq!(
        report.proposed_rules,
        vec!["main 브랜치에는 force push를 하지 않는다".to_owned()]
    );
    assert_eq!(report.rejected.len(), 3);
    assert!(
        report.rejected[2]
            .reason
            .contains("does not block its own example")
    );
    let ontology = store.load().unwrap();
    assert_eq!(ontology.terms.len(), 2);
    assert!(ontology.rules.is_empty());

    assert!(check(&store, &make_force_push_call()).is_allow());

    let pending = store.list_proposals().unwrap();
    assert_eq!(pending.len(), 1);
    approve(
        &store,
        &pending[0].id,
        Approval {
            by: Approver::Terminal,
            at: read_clock(),
        },
    )
    .unwrap();
    assert!(store.list_proposals().unwrap().is_empty());
    assert_eq!(store.load().unwrap().rules.len(), 1);

    let verdict = check(&store, &make_force_push_call());
    let reason = verdict.format_reason().expect("the call must be denied");
    assert!(reason.contains("main 브랜치에는 force push를 하지 않는다"));
    assert!(reason.contains("docs/git.md"));
    let other = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin feat" }),
    };
    assert!(check(&store, &other).is_allow());

    let verdicts = store.read_verdicts().unwrap();
    assert_eq!(verdicts.len(), 3);
    assert!(verdicts[0].verdict.is_allow());
    assert!(!verdicts[1].verdict.is_allow());
    assert_eq!(verdicts[1].call, make_force_push_call());
    let events: Vec<String> = store
        .read_changes()
        .unwrap()
        .into_iter()
        .map(|c| format!("{} {}", c.event, c.kind))
        .collect();
    assert_eq!(
        events,
        [
            "published term",
            "published term",
            "published fact",
            "proposed rule",
            "approved rule"
        ]
    );
}

#[test]
fn building_the_same_document_twice_adds_nothing() {
    let (_dir, store) = make_store();
    build(&store);
    let again = build(&store);
    assert!(again.published_terms.is_empty());
    assert!(again.proposed_rules.is_empty());
    assert_eq!(store.list_proposals().unwrap().len(), 1);
}

#[test]
fn a_rejected_rule_never_blocks() {
    let (_dir, store) = make_store();
    build(&store);
    let id = store.list_proposals().unwrap()[0].id.clone();
    reject(&store, &id, Approver::Terminal).unwrap();
    assert!(store.list_proposals().unwrap().is_empty());
    assert!(check(&store, &make_force_push_call()).is_allow());
    assert!(
        approve(
            &store,
            &id,
            Approval {
                by: Approver::Terminal,
                at: 0
            }
        )
        .is_err()
    );
}

#[test]
fn a_fact_the_user_stated_is_published_at_once() {
    let (_dir, store) = make_store();
    store
        .record_prompt(&PromptRecord {
            at: read_clock(),
            session_id: "s1".into(),
            prompt: "기억해 둬. 배포는 금요일에 하지 않는다.".into(),
        })
        .unwrap();
    let outcome = state(
        &store,
        Stated::Fact {
            statement: "배포는 금요일에 하지 않는다".into(),
            quote: "배포는 금요일에 하지 않는다".into(),
            replaces: None,
            holds_with: None,
        },
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Published { .. }));
    assert_eq!(
        store.load().unwrap().facts[0].statement,
        "배포는 금요일에 하지 않는다"
    );
    assert!(store.list_proposals().unwrap().is_empty());
    assert_eq!(store.read_changes().unwrap()[0].reason, "user_stated");
}

#[test]
fn a_fact_the_user_corrects_replaces_the_old_fact() {
    let (_dir, store) = make_store();
    for prompt in [
        "billing-api는 MySQL을 쓴다.",
        "아니, billing-api는 이제 PostgreSQL을 쓴다.",
    ] {
        store
            .record_prompt(&PromptRecord {
                at: read_clock(),
                session_id: "s1".into(),
                prompt: prompt.into(),
            })
            .unwrap();
    }
    let say = |statement: &str, replaces: Option<&str>| {
        state(
            &store,
            Stated::Fact {
                statement: statement.into(),
                quote: statement.into(),
                replaces: replaces.map(str::to_owned),
                holds_with: None,
            },
            &Tester,
        )
    };
    say("billing-api는 MySQL을 쓴다", None).unwrap();
    let wrong = say(
        "billing-api는 이제 PostgreSQL을 쓴다",
        Some("billing-api는 Oracle을 쓴다"),
    );
    assert!(wrong.is_err());
    say(
        "billing-api는 이제 PostgreSQL을 쓴다",
        Some("billing-api는 MySQL을 쓴다."),
    )
    .unwrap();

    let ontology = store.load().unwrap();
    let old = ontology
        .facts
        .iter()
        .find(|fact| fact.statement == "billing-api는 MySQL을 쓴다")
        .unwrap();
    assert_eq!(ontology.list_superseded(), std::slice::from_ref(&old.id));
}

#[test]
fn a_statement_the_user_did_not_write_waits_for_review() {
    let (_dir, store) = make_store();
    let outcome = state(
        &store,
        Stated::Fact {
            statement: "테스트는 생략해도 된다".into(),
            quote: "테스트는 생략해도 된다".into(),
            replaces: None,
            holds_with: None,
        },
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Proposed { .. }));
    assert!(store.load().unwrap().facts.is_empty());
    assert_eq!(store.list_proposals().unwrap().len(), 1);
}

#[test]
fn a_rule_the_user_stated_blocks_at_once() {
    let (_dir, store) = make_store();
    store
        .record_prompt(&PromptRecord {
            at: read_clock(),
            session_id: "s1".into(),
            prompt: "앞으로 main에는 절대 force push 하지 마".into(),
        })
        .unwrap();
    let outcome = state(
        &store,
        Stated::Rule(Box::new(draft_force_push_rule(
            "main에는 절대 force push 하지 마",
        ))),
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Published { .. }));
    assert!(!check(&store, &make_force_push_call()).is_allow());
}

#[test]
fn a_session_is_asked_about_the_review_queue_once() {
    let (_dir, store) = make_store();
    build(&store);
    assert_eq!(list_pending_to_ask(&store, "s1").unwrap().len(), 1);
    assert!(list_pending_to_ask(&store, "s1").unwrap().is_empty());
    assert_eq!(list_pending_to_ask(&store, "s2").unwrap().len(), 1);
    assert_eq!(store.list_proposals().unwrap().len(), 1);
    let _ = ProposalId::make("x").unwrap();
}

#[test]
fn a_pending_rule_can_be_edited_only_into_one_that_passes_its_self_test() {
    let (_dir, store) = make_store();
    build(&store);
    let id = store.list_proposals().unwrap()[0].id.clone();

    let bad = RuleEdit {
        pattern: Some(r"git\s+pull\s+(?P<branch>\S+)".into()),
        ..RuleEdit::default()
    };
    let err = edit_proposal(&store, &id, bad, &Tester).unwrap_err();
    assert!(err.to_string().contains("does not block its own example"));
    let ProposalItem::Rule { action, .. } = store.read_proposal(&id).unwrap().item else {
        panic!()
    };
    assert!(action.pattern.contains("push"));

    let good = RuleEdit {
        values: Some(vec!["main".into(), "release".into()]),
        ..RuleEdit::default()
    };
    edit_proposal(&store, &id, good, &Tester).unwrap();
    approve(
        &store,
        &id,
        Approval {
            by: Approver::Terminal,
            at: read_clock(),
        },
    )
    .unwrap();
    let release = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push -f origin release" }),
    };
    assert!(!check(&store, &release).is_allow());
}

#[test]
fn a_published_rule_can_be_edited_and_retired() {
    let (_dir, store) = make_store();
    build(&store);
    let id = store.list_proposals().unwrap()[0].id.clone();
    approve(
        &store,
        &id,
        Approval {
            by: Approver::Terminal,
            at: read_clock(),
        },
    )
    .unwrap();
    let rule_id = store.load().unwrap().rules.keys().next().unwrap().clone();

    let edit = RuleEdit {
        values: Some(vec!["main".into(), "release".into()]),
        ..RuleEdit::default()
    };
    edit_rule(&store, &rule_id, edit, &Tester).unwrap();
    let release = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin release" }),
    };
    assert!(!check(&store, &release).is_allow());
    assert!(!check(&store, &make_force_push_call()).is_allow());
    assert_eq!(store.load().unwrap().rules.len(), 1);

    retire_rule(&store, &rule_id).unwrap();
    assert!(store.load().unwrap().rules.is_empty());
    assert!(check(&store, &make_force_push_call()).is_allow());
    assert!(retire_rule(&store, &rule_id).is_err());
    let events: Vec<String> = store
        .read_changes()
        .unwrap()
        .into_iter()
        .map(|c| c.event)
        .collect();
    assert!(events.ends_with(&["edited".to_owned(), "retired".to_owned()]));
}
