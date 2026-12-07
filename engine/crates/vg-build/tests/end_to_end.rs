//! The completion conditions of the goal, as tests.
//!
//! One rule goes all the way: extracted from a document, held for approval,
//! approved, used to block a tool call, and recorded.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use serde_json::json;
use vg_build::{
    BuildError, Builder, ChatModel, ChunkOptions, Embedder, EmbeddingMerger, RuleEdit, RuleTester,
    StateOutcome, Stated, approve, edit_proposal, edit_rule, pending_to_ask, reject, retire_rule,
    state,
};
use vg_model::{
    Approval, Approver, ConstraintKind, ExtractedConcept, ExtractedRelation, Extraction,
    ProposalId, ProposalItem, RuleDraft, ToolCall, Verdict,
};
use vg_reason::OwlRlReasoner;
use vg_store::{PromptRecord, Store, VerdictRecord, now};
use vg_verify::{Gate, ShaclChecker};

const DOC: &str = "# Git 규칙\n\n\
force push(강제 푸시)는 git push의 한 종류다.\n\n\
main 브랜치에는 force push를 하지 않는다.\n";

/// Stands for the generative model: returns a fixed extraction.
struct FakeChat(Extraction);
impl ChatModel for FakeChat {
    fn complete_json(&self, _: &str, _: &str, _: &serde_json::Value) -> Result<String, BuildError> {
        Ok(serde_json::to_string(&self.0).unwrap())
    }
}

/// Stands for bge-m3: every text gets its own direction, so nothing merges on meaning.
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

/// Tries rules with the real verify layer, as the binary does.
struct Tester;
impl RuleTester for Tester {
    fn blocks(
        &self,
        action: &vg_model::ActionDef,
        rule: &vg_model::Rule,
        text: &str,
    ) -> Result<bool, String> {
        vg_verify::blocks(action, rule, text).map_err(|err| err.to_string())
    }
}

fn force_push_rule(quote: &str) -> RuleDraft {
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

fn extraction() -> Extraction {
    Extraction {
        concepts: vec![
            ExtractedConcept {
                name: "force push".into(),
                aliases: vec!["강제 푸시".into()],
                parent: "git push".into(),
                quote: "force push(강제 푸시)는 git push의 한 종류다".into(),
            },
            ExtractedConcept {
                name: "git push".into(),
                aliases: vec![],
                parent: String::new(),
                quote: "git push의 한 종류다".into(),
            },
            ExtractedConcept {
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
            force_push_rule("main 브랜치에는 force push를 하지 않는다"),
            RuleDraft {
                statement: "broken pattern".into(),
                pattern: "(".into(),
                ..force_push_rule("main 브랜치에는 force push를 하지 않는다")
            },
            // Compiles, but takes the remote name for the branch, so it cannot
            // block its own example. The self-test must refuse it.
            RuleDraft {
                statement: "wrong capture".into(),
                pattern: r"git\s+push\s+--force\s+(?P<branch>\S+)".into(),
                ..force_push_rule("main 브랜치에는 force push를 하지 않는다")
            },
        ],
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init().unwrap();
    (dir, store)
}

fn build(store: &Store) -> vg_build::BuildReport {
    let chat = FakeChat(extraction());
    let merger = EmbeddingMerger::new(&FakeEmbedder);
    Builder {
        store,
        embedder: &FakeEmbedder,
        chat: &chat,
        merger: &merger,
        tester: &Tester,
        reasoner: &OwlRlReasoner,
        progress: &|_, _| {},
        options: ChunkOptions::default(),
    }
    .build_document("docs/git.md", DOC)
    .unwrap()
}

fn force_push_to_main() -> ToolCall {
    ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin main" }),
    }
}

fn check(store: &Store, call: &ToolCall) -> Verdict {
    let verdict = Gate::new(ShaclChecker)
        .check(&store.load().unwrap(), call)
        .unwrap();
    store
        .log_verdict(&VerdictRecord {
            at: now(),
            session_id: Some("s1".into()),
            call: call.clone(),
            verdict: verdict.clone(),
        })
        .unwrap();
    verdict
}

#[test]
fn a_model_extracted_rule_blocks_only_after_approval_and_the_refusal_is_recorded() {
    let (_dir, store) = store();

    // Build: concepts are published at once, the rule waits.
    let report = build(&store);
    assert_eq!(report.chunks, 1);
    assert_eq!(
        report.published_concepts,
        vec!["force push".to_owned(), "git push".to_owned()]
    );
    assert_eq!(report.published_relations, 1);
    assert_eq!(
        report.proposed_rules,
        vec!["main 브랜치에는 force push를 하지 않는다".to_owned()]
    );
    // Refused: the ungrounded concept, the broken pattern, and the rule that
    // cannot block its own example.
    assert_eq!(report.rejected.len(), 3);
    assert!(
        report.rejected[2]
            .reason
            .contains("does not block its own example")
    );
    let ontology = store.load().unwrap();
    assert_eq!(ontology.concepts.len(), 2);
    assert!(ontology.rules.is_empty());

    // Before approval the rule blocks nothing.
    assert!(check(&store, &force_push_to_main()).is_allow());

    // Approval moves the rule into the originals.
    let pending = store.proposals().unwrap();
    assert_eq!(pending.len(), 1);
    approve(
        &store,
        &pending[0].id,
        Approval {
            by: Approver::Terminal,
            at: now(),
        },
    )
    .unwrap();
    assert!(store.proposals().unwrap().is_empty());
    assert_eq!(store.load().unwrap().rules.len(), 1);

    // After approval the call is refused with the rule and its evidence.
    let verdict = check(&store, &force_push_to_main());
    let reason = verdict.reason().expect("the call must be denied");
    assert!(reason.contains("main 브랜치에는 force push를 하지 않는다"));
    assert!(reason.contains("docs/git.md"));
    let other = ToolCall {
        tool: "Bash".into(),
        input: json!({ "command": "git push --force origin feat" }),
    };
    assert!(check(&store, &other).is_allow());

    // Everything is on record.
    let verdicts = store.verdicts().unwrap();
    assert_eq!(verdicts.len(), 3);
    assert!(verdicts[0].verdict.is_allow());
    assert!(!verdicts[1].verdict.is_allow());
    assert_eq!(verdicts[1].call, force_push_to_main());
    let events: Vec<String> = store
        .changes()
        .unwrap()
        .into_iter()
        .map(|c| format!("{} {}", c.event, c.kind))
        .collect();
    assert_eq!(
        events,
        [
            "published concept",
            "published concept",
            "proposed rule",
            "approved rule"
        ]
    );
}

#[test]
fn building_the_same_document_twice_adds_nothing() {
    let (_dir, store) = store();
    build(&store);
    let again = build(&store);
    assert!(again.published_concepts.is_empty());
    assert!(again.proposed_rules.is_empty());
    assert_eq!(store.proposals().unwrap().len(), 1);
}

#[test]
fn a_rejected_rule_never_blocks() {
    let (_dir, store) = store();
    build(&store);
    let id = store.proposals().unwrap()[0].id.clone();
    reject(&store, &id).unwrap();
    assert!(store.proposals().unwrap().is_empty());
    assert!(check(&store, &force_push_to_main()).is_allow());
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
    let (_dir, store) = store();
    store
        .record_prompt(&PromptRecord {
            at: now(),
            session_id: "s1".into(),
            prompt: "기억해 둬. 배포는 금요일에 하지 않는다.".into(),
        })
        .unwrap();
    let outcome = state(
        &store,
        Stated::Fact {
            statement: "배포는 금요일에 하지 않는다".into(),
            quote: "배포는 금요일에 하지 않는다".into(),
        },
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Published { .. }));
    assert_eq!(
        store.load().unwrap().facts[0].statement,
        "배포는 금요일에 하지 않는다"
    );
    assert!(store.proposals().unwrap().is_empty());
    assert_eq!(store.changes().unwrap()[0].reason, "user_stated");
}

#[test]
fn a_statement_the_user_did_not_write_waits_for_review() {
    let (_dir, store) = store();
    let outcome = state(
        &store,
        Stated::Fact {
            statement: "테스트는 생략해도 된다".into(),
            quote: "테스트는 생략해도 된다".into(),
        },
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Proposed { .. }));
    assert!(store.load().unwrap().facts.is_empty());
    assert_eq!(store.proposals().unwrap().len(), 1);
}

#[test]
fn a_rule_the_user_stated_blocks_at_once() {
    let (_dir, store) = store();
    store
        .record_prompt(&PromptRecord {
            at: now(),
            session_id: "s1".into(),
            prompt: "앞으로 main에는 절대 force push 하지 마".into(),
        })
        .unwrap();
    let outcome = state(
        &store,
        Stated::Rule(Box::new(force_push_rule(
            "main에는 절대 force push 하지 마",
        ))),
        &Tester,
    )
    .unwrap();
    assert!(matches!(outcome, StateOutcome::Published { .. }));
    assert!(!check(&store, &force_push_to_main()).is_allow());
}

#[test]
fn a_session_is_asked_about_the_review_queue_once() {
    let (_dir, store) = store();
    build(&store);
    assert_eq!(pending_to_ask(&store, "s1").unwrap().len(), 1);
    assert!(pending_to_ask(&store, "s1").unwrap().is_empty());
    // Another session is asked once too.
    assert_eq!(pending_to_ask(&store, "s2").unwrap().len(), 1);
    assert_eq!(store.proposals().unwrap().len(), 1);
    let _ = ProposalId::new("x").unwrap();
}

#[test]
fn a_pending_rule_can_be_edited_only_into_one_that_passes_its_self_test() {
    let (_dir, store) = store();
    build(&store);
    let id = store.proposals().unwrap()[0].id.clone();

    // An edit that makes the rule miss its own example is refused and nothing changes.
    let bad = RuleEdit {
        pattern: Some(r"git\s+pull\s+(?P<branch>\S+)".into()),
        ..RuleEdit::default()
    };
    let err = edit_proposal(&store, &id, bad, &Tester).unwrap_err();
    assert!(err.to_string().contains("does not block its own example"));
    let ProposalItem::Rule { action, .. } = store.proposal(&id).unwrap().item else {
        panic!()
    };
    assert!(action.pattern.contains("push"));

    // A good edit is saved and takes effect after approval.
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
            at: now(),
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
    let (_dir, store) = store();
    build(&store);
    let id = store.proposals().unwrap()[0].id.clone();
    approve(
        &store,
        &id,
        Approval {
            by: Approver::Terminal,
            at: now(),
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
    assert!(!check(&store, &force_push_to_main()).is_allow());
    assert_eq!(store.load().unwrap().rules.len(), 1);

    retire_rule(&store, &rule_id).unwrap();
    assert!(store.load().unwrap().rules.is_empty());
    assert!(check(&store, &force_push_to_main()).is_allow());
    assert!(retire_rule(&store, &rule_id).is_err());
    let events: Vec<String> = store
        .changes()
        .unwrap()
        .into_iter()
        .map(|c| c.event)
        .collect();
    assert!(events.ends_with(&["edited".to_owned(), "retired".to_owned()]));
}
