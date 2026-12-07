#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use serde_json::json;
use vg_build::{
    BatchDecision, BuildError, BuildReport, Builder, ChatModel, ChunkOptions, Embedder,
    EmbeddingMerger, FrameOptions, RuleTester, approve_batch, list_batch, propose_frame,
    show_batch,
};
use vg_model::{
    Approval, Approver, ExtractedRelation, ExtractedTerm, Extraction, Kind, KindId, Proposal,
    ProposalId, ProposalItem, ToolCall,
};
use vg_reason::OwlRlReasoner;
use vg_store::Store;
use vg_verify::{Gate, ShaclChecker};

const WORDS: [&str; 3] = ["service", "team", "database"];

struct WordEmbedder;
impl Embedder for WordEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        Ok(texts
            .iter()
            .map(|text| {
                WORDS
                    .iter()
                    .map(|word| if text.contains(word) { 1.0 } else { 0.0 })
                    .collect()
            })
            .collect())
    }
}

struct OneHot;
impl Embedder for OneHot {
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

struct ScriptedChat {
    extraction: Extraction,
    answers: BTreeMap<&'static str, &'static str>,
}

fn word_of(text: &str) -> Option<&'static str> {
    WORDS.iter().copied().find(|word| text.contains(word))
}

impl ChatModel for ScriptedChat {
    fn complete_json(
        &self,
        system: &str,
        user: &str,
        _: &serde_json::Value,
    ) -> Result<String, BuildError> {
        if system.starts_with("You extract") {
            return Ok(serde_json::to_string(&self.extraction).unwrap());
        }
        if system.starts_with("You name") {
            let terms = user.split("Terms of the group:").nth(1).unwrap();
            let name = word_of(terms).unwrap_or("");
            return Ok(json!({
                "name": name,
                "description": format!("A {name} of the project."),
            })
            .to_string());
        }
        let terms = user.split("Terms:").nth(1).unwrap();
        let choices: Vec<serde_json::Value> = terms
            .lines()
            .filter(|line| line.contains('|'))
            .map(|line| {
                let term = line
                    .split_once(". ")
                    .unwrap()
                    .1
                    .split(" | ")
                    .next()
                    .unwrap()
                    .to_owned();
                let kind = self
                    .answers
                    .get(term.as_str())
                    .copied()
                    .or_else(|| word_of(line))
                    .unwrap_or("none");
                json!({ "term": term, "kind": kind })
            })
            .collect();
        Ok(json!({ "choices": choices }).to_string())
    }
}

struct NoRules;
impl RuleTester for NoRules {
    fn blocks(
        &self,
        _: &vg_model::ActionDefinition,
        _: &vg_model::Rule,
        _: &str,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

fn term(name: &str, quote: &str) -> ExtractedTerm {
    ExtractedTerm {
        name: name.into(),
        aliases: vec![],
        parent: String::new(),
        quote: quote.into(),
    }
}

fn relation(subject: &str, predicate: &str, object: &str, quote: &str) -> ExtractedRelation {
    ExtractedRelation {
        subject: subject.into(),
        predicate: predicate.into(),
        object: object.into(),
        quote: quote.into(),
    }
}

const FIRST: &str = "billing-api is a service that charges cards.\n\
auth-api is a service that signs users in.\n\
gateway is a service in front of all others.\n\
payments team is a team of five people.\n\
platform team is a team that runs the cluster.\n\
identity team is a team for sign-in.\n\
payments team owns billing-api.\n\
identity team owns auth-api.\n\
platform team owns gateway.\n";

fn first_extraction() -> Extraction {
    Extraction {
        terms: vec![
            term(
                "billing-api",
                "billing-api is a service that charges cards.",
            ),
            term("auth-api", "auth-api is a service that signs users in."),
            term("gateway", "gateway is a service in front of all others."),
            term("payments team", "payments team is a team of five people."),
            term(
                "platform team",
                "platform team is a team that runs the cluster.",
            ),
            term("identity team", "identity team is a team for sign-in."),
        ],
        relations: vec![
            relation(
                "payments team",
                "owns",
                "billing-api",
                "payments team owns billing-api.",
            ),
            relation(
                "identity team",
                "owns",
                "auth-api",
                "identity team owns auth-api.",
            ),
            relation(
                "platform team",
                "owns",
                "gateway",
                "platform team owns gateway.",
            ),
        ],
        rules: vec![],
    }
}

const SECOND: &str = "search-api is a service that answers queries.\n\
redis is a cache that every service reads.\n\
billing-api owns payments team.\n\
platform team owns search-api.\n";

fn second_extraction() -> Extraction {
    Extraction {
        terms: vec![
            term(
                "search-api",
                "search-api is a service that answers queries.",
            ),
            term("redis", "redis is a cache that every service reads."),
        ],
        relations: vec![
            relation(
                "billing-api",
                "owns",
                "payments team",
                "billing-api owns payments team.",
            ),
            relation(
                "platform team",
                "owns",
                "search-api",
                "platform team owns search-api.",
            ),
        ],
        rules: vec![],
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init().unwrap();
    (dir, store)
}

fn build(store: &Store, chat: &ScriptedChat, path: &str, text: &str) -> BuildReport {
    let merger = EmbeddingMerger::new(&OneHot);
    Builder {
        store,
        embedder: &WordEmbedder,
        chat,
        merger: &merger,
        tester: &NoRules,
        reasoner: &OwlRlReasoner,
        progress: &|_, _| {},
        options: ChunkOptions::default(),
        frame: FrameOptions::default(),
    }
    .build_document(path, text)
    .unwrap()
}

fn terminal() -> Approval {
    Approval {
        by: Approver::Terminal,
        at: 1,
    }
}

fn frame_file(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join(".vg/ontology/frame.ttl")).unwrap()
}

fn approve_everything(store: &Store) -> usize {
    let shown = show_batch(store).unwrap();
    let outcome = approve_batch(store, terminal(), &BatchDecision::default()).unwrap();
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    assert_eq!(outcome.approved.len(), shown.len());
    shown.len()
}

fn first_build(store: &Store) -> ScriptedChat {
    let chat = ScriptedChat {
        extraction: first_extraction(),
        answers: BTreeMap::new(),
    };
    build(store, &chat, "docs/services.md", FIRST);
    chat
}

fn frame_from_the_first_document(store: &Store) {
    let chat = first_build(store);
    propose_frame(store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(approve_everything(store), 2);
    assert_eq!(approve_everything(store), 1);
}

#[test]
fn a_build_turns_relations_into_facts_with_three_parts_a_sentence_and_evidence() {
    let (_dir, store) = store();
    let chat = ScriptedChat {
        extraction: first_extraction(),
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/services.md", FIRST);
    assert_eq!(report.published_terms.len(), 6);
    assert_eq!(
        report.published_facts,
        vec![
            "payments team owns billing-api",
            "identity team owns auth-api",
            "platform team owns gateway"
        ]
    );
    let ontology = store.load().unwrap();
    let fact = &ontology.facts[0];
    let triple = fact.triple.as_ref().unwrap();
    assert_eq!(triple.subject.as_str(), "identity-team");
    assert_eq!(triple.predicate, "owns");
    assert_eq!(triple.object.as_str(), "auth-api");
    assert_eq!(fact.statement, "identity team owns auth-api");
    assert_eq!(fact.evidence.quote, "identity team owns auth-api.");
    assert_eq!(fact.evidence.source.label(), "docs/services.md");
    assert!(
        fact.valid_from
            .as_ref()
            .is_some_and(|date| date.len() == 10)
    );
}

#[test]
fn the_first_kinds_are_proposed_and_approved_without_anyone_writing_the_frame_file() {
    let (dir, store) = store();
    let untouched = frame_file(&dir);
    let chat = first_build(&store);
    assert!(store.load().unwrap().kinds.is_empty());

    let report = propose_frame(&store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(report.kinds.len(), 2);
    assert_eq!(frame_file(&dir), untouched);
    let lines: Vec<String> = list_batch(&store)
        .unwrap()
        .iter()
        .map(Proposal::summarize)
        .collect();
    assert_eq!(
        lines,
        vec![
            "kind service: A service of the project. e.g. auth-api, billing-api, gateway",
            "kind team: A team of the project. e.g. identity team, payments team, platform team",
        ]
    );

    assert_eq!(approve_everything(&store), 2);
    let ontology = store.load().unwrap();
    let kinds: Vec<&str> = ontology.kinds.iter().map(|kind| kind.id.as_str()).collect();
    assert_eq!(kinds, vec!["service", "team"]);
    assert!(ontology.terms.iter().all(|term| term.kind.is_some()));

    let definitions = list_batch(&store).unwrap();
    assert_eq!(definitions.len(), 1);
    assert!(
        definitions[0]
            .summarize()
            .starts_with("relation owns: team -> service (seen 3)"),
        "{}",
        definitions[0].summarize()
    );
    assert_eq!(approve_everything(&store), 1);
    assert_eq!(store.load().unwrap().relation_definitions.len(), 1);
    assert!(store.read_judgments().unwrap().len() >= 3);
}

#[test]
fn a_fact_that_runs_against_its_definition_is_kept_with_the_reason_and_not_published() {
    let (_dir, store) = store();
    frame_from_the_first_document(&store);
    let chat = ScriptedChat {
        extraction: second_extraction(),
        answers: BTreeMap::from([("redis", "none")]),
    };
    let report = build(&store, &chat, "docs/more.md", SECOND);

    assert_eq!(
        report.published_facts,
        vec!["platform team owns search-api"]
    );
    assert_eq!(report.held_facts.len(), 1);
    assert_eq!(report.held_facts[0].what, "billing-api owns payments team");
    assert!(
        report.held_facts[0]
            .reason
            .contains("the direction is reversed")
    );

    let ontology = store.load().unwrap();
    assert!(
        !ontology
            .facts
            .iter()
            .any(|fact| fact.statement == "billing-api owns payments team")
    );
    let held = store.list_held_facts().unwrap();
    assert_eq!(held.len(), 1);
    assert!(held[0].reversed);
    assert_eq!(
        held[0].fact.evidence.quote,
        "billing-api owns payments team."
    );
    assert!(held[0].reason.contains("`owns` goes from team to service"));

    let search = ontology
        .terms
        .iter()
        .find(|term| term.id.as_str() == "search-api")
        .unwrap();
    assert_eq!(search.kind.as_ref().map(KindId::as_str), Some("service"));
}

#[test]
fn a_term_the_two_models_judge_differently_stays_without_a_kind_and_waits_apart() {
    let (_dir, store) = store();
    frame_from_the_first_document(&store);
    let chat = ScriptedChat {
        extraction: second_extraction(),
        answers: BTreeMap::from([("redis", "none")]),
    };
    let report = build(&store, &chat, "docs/more.md", SECOND);
    assert_eq!(report.kind_choices, vec!["redis"]);
    let ontology = store.load().unwrap();
    let redis = ontology
        .terms
        .iter()
        .find(|term| term.id.as_str() == "redis")
        .unwrap();
    assert_eq!(redis.kind, None);

    let waiting = show_batch(&store).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(
        waiting[0].summarize(),
        "kind of redis: the large model says none, bge-m3 says service"
    );
    let decision = BatchDecision {
        except: vec![],
        choose: vec![(1, Some(KindId::new("service").unwrap()))],
    };
    approve_batch(&store, terminal(), &decision).unwrap();
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology
            .kind_of(&vg_model::TermId::new("redis").unwrap())
            .map(KindId::as_str),
        Some("service")
    );
    let corrected = store
        .read_judgments()
        .unwrap()
        .into_iter()
        .next_back()
        .unwrap();
    assert_eq!(corrected.action, "kind_chosen");
    assert_eq!(corrected.details["by_model"], "none");
    assert_eq!(corrected.details["by_embedding"], "service");
    assert_eq!(corrected.details["chosen"], "service");
}

fn ten_kind_proposals(store: &Store) {
    for number in 1..=10 {
        let name = format!("kind{number:02}");
        store
            .save_proposal(&Proposal {
                id: ProposalId::new(&format!("kind {name}")).unwrap(),
                created_at: number,
                announced: false,
                item: ProposalItem::Kind {
                    proposed: Kind {
                        id: KindId::new(&name).unwrap(),
                        label: name.clone(),
                        description: format!("Things of {name}."),
                    },
                    members: vec![],
                    examples: vec!["a".into(), "b".into(), "c".into(), "d".into()],
                },
            })
            .unwrap();
    }
}

#[test]
fn ten_proposals_are_decided_at_once_and_the_one_named_is_rejected() {
    let (_dir, store) = store();
    ten_kind_proposals(&store);
    let shown = show_batch(&store).unwrap();
    assert_eq!(shown.len(), 10);
    assert_eq!(
        shown[2].summarize(),
        "kind kind03: Things of kind03. e.g. a, b, c (+1 more)"
    );
    let decision = BatchDecision {
        except: vec![3],
        choose: vec![],
    };
    let outcome = approve_batch(&store, terminal(), &decision).unwrap();
    assert_eq!(outcome.approved.len(), 9);
    assert_eq!(outcome.rejected.len(), 1);
    assert!(store.list_proposals().unwrap().is_empty());
    let kinds: Vec<String> = store
        .load()
        .unwrap()
        .kinds
        .iter()
        .map(|kind| kind.id.to_string())
        .collect();
    assert_eq!(kinds.len(), 9);
    assert!(!kinds.contains(&"kind03".to_owned()));
    assert_eq!(store.read_judgments().unwrap().len(), 10);
    assert!(approve_batch(&store, terminal(), &BatchDecision::default()).is_err());
}

#[test]
fn proposals_nobody_answered_do_not_stop_a_build() {
    let (_dir, store) = store();
    let chat = first_build(&store);
    propose_frame(&store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(list_batch(&store).unwrap().len(), 2);

    let more = ScriptedChat {
        extraction: second_extraction(),
        answers: BTreeMap::new(),
    };
    let report = build(&store, &more, "docs/more.md", SECOND);
    assert_eq!(report.published_terms, vec!["search-api", "redis"]);
    assert_eq!(report.published_facts.len(), 2);
    assert!(report.held_facts.is_empty());
    assert_eq!(list_batch(&store).unwrap().len(), 2);
}

#[test]
fn facts_alone_never_block_a_tool_call() {
    let (_dir, store) = store();
    frame_from_the_first_document(&store);
    let ontology = store.load().unwrap();
    assert!(ontology.facts.len() >= 3);
    assert!(ontology.rules.is_empty());
    for command in [
        "git push --force origin main",
        "rm -rf billing-api",
        "kubectl delete deployment gateway",
    ] {
        let call = ToolCall {
            tool: "Bash".into(),
            input: json!({ "command": command }),
        };
        assert!(
            Gate::new(ShaclChecker)
                .check(&ontology, &call)
                .unwrap()
                .is_allow()
        );
        assert!(
            Gate::new(ShaclChecker)
                .check_project(&store, &call)
                .unwrap()
                .is_allow()
        );
    }
}

#[test]
fn a_fact_a_person_retired_does_not_come_back_with_the_next_build() {
    let (_dir, store) = store();
    let chat = first_build(&store);
    let id = store.load().unwrap().facts[0].id.clone();
    store.remove_fact(&id).unwrap();
    vg_build::write_judgment(&store, Approver::Terminal, "reject_fact", id.as_str(), &[]).unwrap();
    let report = build(&store, &chat, "docs/services.md", FIRST);
    assert!(report.published_facts.is_empty());
    assert!(!store.load().unwrap().facts.iter().any(|fact| fact.id == id));
}

#[test]
fn a_fact_whose_sentence_was_rewritten_is_replaced_and_no_longer_looked_up() {
    let (_dir, store) = store();
    first_build(&store);
    let old = store
        .load()
        .unwrap()
        .facts
        .iter()
        .find(|fact| fact.statement == "payments team owns billing-api")
        .unwrap()
        .clone();
    assert_eq!(old.valid_from.as_ref().map(String::len), Some(10));
    assert_eq!(old.supersedes, None);

    let rewritten = FIRST.replace(
        "payments team owns billing-api.",
        "platform team owns billing-api.",
    );
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: first_extraction().terms,
            relations: vec![relation(
                "platform team",
                "owns",
                "billing-api",
                "platform team owns billing-api.",
            )],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    build(&store, &chat, "docs/services.md", &rewritten);

    let ontology = store.load().unwrap();
    let new = ontology
        .facts
        .iter()
        .find(|fact| fact.statement == "platform team owns billing-api")
        .unwrap();
    assert_eq!(new.supersedes.as_ref(), Some(&old.id));
    assert_eq!(ontology.list_superseded(), vec![old.id.clone()]);
    let untouched = ontology
        .facts
        .iter()
        .find(|fact| fact.statement == "identity team owns auth-api")
        .unwrap();
    assert_eq!(untouched.supersedes, None);

    let found = vg_verify::lookup(&ontology, &[], "who owns billing-api?");
    let statements: Vec<&str> = found
        .facts
        .iter()
        .map(|fact| fact.statement.as_str())
        .collect();
    assert!(
        statements.contains(&"platform team owns billing-api"),
        "{statements:?}"
    );
    assert!(
        !statements.contains(&"payments team owns billing-api"),
        "{statements:?}"
    );
}

#[test]
fn a_term_the_model_gave_no_sentence_takes_the_sentence_of_its_relation() {
    let (_dir, store) = store();
    let text = "ledger-api uses cockroachdb.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                term("ledger-api", ""),
                term("cockroachdb", "not in the text"),
            ],
            relations: vec![relation(
                "ledger-api",
                "uses",
                "cockroachdb",
                "ledger-api uses cockroachdb.",
            )],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/data.md", text);

    assert_eq!(report.rejected, vec![]);
    assert_eq!(report.published_facts, ["ledger-api uses cockroachdb"]);
    let ontology = store.load().unwrap();
    for name in ["ledger-api", "cockroachdb"] {
        let term = ontology
            .terms
            .iter()
            .find(|term| term.label == name)
            .unwrap();
        assert_eq!(
            term.evidence.as_ref().unwrap().quote,
            "ledger-api uses cockroachdb."
        );
    }
}
