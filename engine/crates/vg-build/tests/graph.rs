#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use serde_json::json;
use vg_build::{
    BatchAnswer, BatchChoice, BatchEntry, BuildError, BuildReport, Builder, ChatModel,
    ChunkOptions, Embedder, EmbeddingMerger, FrameOptions, RuleTester, answer_batch, cluster,
    cluster_a_small_set, list_batch_entries, propose_frame, propose_kinds, remove_the_shared_part,
    show_batch_entries, vault,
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
                let mut vector: Vec<f32> = WORDS
                    .iter()
                    .map(|word| if text.contains(word) { 1.0 } else { 0.0 })
                    .collect();
                let has_no_word = vector.iter().all(|value| *value == 0.0);
                vector.push(if has_no_word { 1.0 } else { 0.0 });
                vector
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

fn find_word_of(text: &str) -> Option<&'static str> {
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
            let name = find_word_of(terms).unwrap_or("");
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
                    .or_else(|| find_word_of(line))
                    .unwrap_or("none");
                json!({ "term": term, "kind": kind })
            })
            .collect();
        Ok(json!({ "choices": choices }).to_string())
    }
}

struct NoRules;
impl RuleTester for NoRules {
    fn is_blocking(
        &self,
        _: &vg_model::ActionDefinition,
        _: &vg_model::Rule,
        _: &str,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

fn make_term(name: &str, quote: &str) -> ExtractedTerm {
    ExtractedTerm {
        name: name.into(),
        aliases: vec![],
        parent: String::new(),
        quote: quote.into(),
    }
}

fn make_relation(subject: &str, predicate: &str, object: &str, quote: &str) -> ExtractedRelation {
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

fn make_first_extraction() -> Extraction {
    Extraction {
        terms: vec![
            make_term(
                "billing-api",
                "billing-api is a service that charges cards.",
            ),
            make_term("auth-api", "auth-api is a service that signs users in."),
            make_term("gateway", "gateway is a service in front of all others."),
            make_term("payments team", "payments team is a team of five people."),
            make_term(
                "platform team",
                "platform team is a team that runs the cluster.",
            ),
            make_term("identity team", "identity team is a team for sign-in."),
        ],
        relations: vec![
            make_relation(
                "payments team",
                "owns",
                "billing-api",
                "payments team owns billing-api.",
            ),
            make_relation(
                "identity team",
                "owns",
                "auth-api",
                "identity team owns auth-api.",
            ),
            make_relation(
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

fn make_second_extraction() -> Extraction {
    Extraction {
        terms: vec![
            make_term(
                "search-api",
                "search-api is a service that answers queries.",
            ),
            make_term("redis", "redis is a cache that every service reads."),
        ],
        relations: vec![
            make_relation(
                "billing-api",
                "owns",
                "payments team",
                "billing-api owns payments team.",
            ),
            make_relation(
                "platform team",
                "owns",
                "search-api",
                "platform team owns search-api.",
            ),
        ],
        rules: vec![],
    }
}

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    (dir, store)
}

fn build(store: &Store, chat: &ScriptedChat, path: &str, text: &str) -> BuildReport {
    let merger = EmbeddingMerger::make(&OneHot);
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

fn approve_from_terminal() -> Approval {
    Approval {
        by: Approver::Terminal,
        at: 1,
    }
}

fn read_frame_file(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join(".vg/ontology/frame.ttl")).unwrap()
}

fn approve_everything(store: &Store) -> usize {
    let shown = show_batch_entries(store).unwrap();
    let outcome = answer_batch(store, approve_from_terminal(), &BatchAnswer::default()).unwrap();
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    assert_eq!(outcome.approved.len(), shown.len());
    shown.len()
}

fn run_first_build(store: &Store) -> ScriptedChat {
    let chat = ScriptedChat {
        extraction: make_first_extraction(),
        answers: BTreeMap::new(),
    };
    build(store, &chat, "docs/services.md", FIRST);
    chat
}

fn build_frame_from_the_first_document(store: &Store) {
    let chat = run_first_build(store);
    propose_frame(store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(approve_everything(store), 2);
    assert_eq!(approve_everything(store), 1);
}

#[test]
fn a_build_turns_relations_into_facts_with_three_parts_a_sentence_and_evidence() {
    let (_dir, store) = make_store();
    let chat = ScriptedChat {
        extraction: make_first_extraction(),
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
    assert_eq!(triple.subject.read_text(), "identity-team");
    assert_eq!(triple.predicate, "owns");
    assert_eq!(triple.object.read_text(), "auth-api");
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
    let (dir, store) = make_store();
    let untouched = read_frame_file(&dir);
    let chat = run_first_build(&store);
    assert!(store.load().unwrap().kinds.is_empty());

    let report = propose_frame(&store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(report.kinds.len(), 2);
    assert_eq!(read_frame_file(&dir), untouched);
    let lines: Vec<String> = list_batch_entries(&store)
        .unwrap()
        .iter()
        .map(BatchEntry::summarize)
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
    let kinds: Vec<&str> = ontology
        .kinds
        .iter()
        .map(|kind| kind.id.read_text())
        .collect();
    assert_eq!(kinds, vec!["service", "team"]);
    assert!(ontology.terms.iter().all(|term| term.kind.is_some()));

    let definitions = list_batch_entries(&store).unwrap();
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
    let (_dir, store) = make_store();
    build_frame_from_the_first_document(&store);
    let chat = ScriptedChat {
        extraction: make_second_extraction(),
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
        .find(|term| term.id.read_text() == "search-api")
        .unwrap();
    assert_eq!(search.kind.as_ref().map(KindId::read_text), Some("service"));
}

#[test]
fn a_term_the_two_models_judge_differently_stays_without_a_kind_and_waits_apart() {
    let (_dir, store) = make_store();
    build_frame_from_the_first_document(&store);
    let chat = ScriptedChat {
        extraction: make_second_extraction(),
        answers: BTreeMap::from([("redis", "none")]),
    };
    let report = build(&store, &chat, "docs/more.md", SECOND);
    assert_eq!(report.kind_choices, vec!["redis"]);
    let ontology = store.load().unwrap();
    let redis = ontology
        .terms
        .iter()
        .find(|term| term.id.read_text() == "redis")
        .unwrap();
    assert_eq!(redis.kind, None);

    let waiting = show_batch_entries(&store).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(
        waiting[0].summarize(),
        "kind of redis: the large model says none, the embedding model says service"
    );
    let decision = BatchAnswer {
        choose: vec![(1, BatchChoice::Kind(Some(KindId::make("service").unwrap())))],
        ..BatchAnswer::default()
    };
    answer_batch(&store, approve_from_terminal(), &decision).unwrap();
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology
            .find_kind_of(&vg_model::TermId::make("redis").unwrap())
            .map(KindId::read_text),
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

fn propose_ten_kinds(store: &Store) {
    for number in 1..=10 {
        let name = format!("kind{number:02}");
        store
            .save_proposal(&Proposal {
                id: ProposalId::make(&format!("kind {name}")).unwrap(),
                created_at: number,
                announced: false,
                item: ProposalItem::Kind {
                    proposed: Kind {
                        id: KindId::make(&name).unwrap(),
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
    let (_dir, store) = make_store();
    propose_ten_kinds(&store);
    let shown = show_batch_entries(&store).unwrap();
    assert_eq!(shown.len(), 10);
    assert_eq!(
        shown[2].summarize(),
        "kind kind03: Things of kind03. e.g. a, b, c (+1 more)"
    );
    let decision = BatchAnswer {
        except: vec![3],
        ..BatchAnswer::default()
    };
    let outcome = answer_batch(&store, approve_from_terminal(), &decision).unwrap();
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
    assert!(answer_batch(&store, approve_from_terminal(), &BatchAnswer::default()).is_err());
}

#[test]
fn proposals_nobody_answered_do_not_stop_a_build() {
    let (_dir, store) = make_store();
    let chat = run_first_build(&store);
    propose_frame(&store, &WordEmbedder, &chat, FrameOptions::default()).unwrap();
    assert_eq!(list_batch_entries(&store).unwrap().len(), 2);

    let more = ScriptedChat {
        extraction: make_second_extraction(),
        answers: BTreeMap::new(),
    };
    let report = build(&store, &more, "docs/more.md", SECOND);
    assert_eq!(report.published_terms, vec!["search-api", "redis"]);
    assert_eq!(report.published_facts.len(), 2);
    assert!(report.held_facts.is_empty());
    assert_eq!(list_batch_entries(&store).unwrap().len(), 2);
}

#[test]
fn facts_alone_never_block_a_tool_call() {
    let (_dir, store) = make_store();
    build_frame_from_the_first_document(&store);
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
            Gate::make(ShaclChecker)
                .check(&ontology, &call)
                .unwrap()
                .is_allow()
        );
        assert!(
            Gate::make(ShaclChecker)
                .check_project(&store, &call)
                .unwrap()
                .is_allow()
        );
    }
}

#[test]
fn a_fact_a_person_retired_does_not_come_back_with_the_next_build() {
    let (_dir, store) = make_store();
    let chat = run_first_build(&store);
    let id = store.load().unwrap().facts[0].id.clone();
    store.remove_fact(&id).unwrap();
    vg_build::write_judgment(
        &store,
        Approver::Terminal,
        "reject_fact",
        id.read_text(),
        &[],
    )
    .unwrap();
    let report = build(&store, &chat, "docs/services.md", FIRST);
    assert!(report.published_facts.is_empty());
    assert!(!store.load().unwrap().facts.iter().any(|fact| fact.id == id));
}

#[test]
fn a_fact_whose_sentence_was_rewritten_is_replaced_and_no_longer_looked_up() {
    let (_dir, store) = make_store();
    run_first_build(&store);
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
            terms: make_first_extraction().terms,
            relations: vec![make_relation(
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

    let found = vg_verify::look_up(&ontology, &[], "who owns billing-api?");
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
    let (_dir, store) = make_store();
    let text = "ledger-api uses cockroachdb.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("ledger-api", ""),
                make_term("cockroachdb", "not in the text"),
            ],
            relations: vec![make_relation(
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

#[test]
fn a_section_heading_is_not_the_sentence_of_a_term_or_a_fact() {
    let (_dir, store) = make_store();
    let text =
        "# Billing\n\n## Status\n\nConfirmed.\n\n## Decision\n\nledger-api uses cockroachdb.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("Status", "## Status"),
                make_term("Decision", "Decision"),
                make_term("ledger-api", "## Decision"),
                make_term("cockroachdb", "ledger-api uses cockroachdb."),
            ],
            relations: vec![
                make_relation("Decision", "is part of", "Status", "## Decision"),
                make_relation(
                    "ledger-api",
                    "uses",
                    "cockroachdb",
                    "ledger-api uses cockroachdb.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/decision.md", text);

    let refused: Vec<&str> = report
        .rejected
        .iter()
        .map(|rejected| rejected.what.as_str())
        .collect();
    assert_eq!(
        refused,
        [
            "term Status",
            "term Decision",
            "relation Decision is part of Status"
        ]
    );
    assert!(
        report.rejected.iter().all(|rejected| rejected
            .reason
            .starts_with("the quote is a section heading, not a sentence")),
        "{:?}",
        report.rejected
    );
    assert_eq!(report.published_facts, ["ledger-api uses cockroachdb"]);
    let ontology = store.load().unwrap();
    let labels: Vec<&str> = ontology
        .terms
        .iter()
        .map(|term| term.label.as_str())
        .collect();
    assert!(
        labels.contains(&"ledger-api") && labels.contains(&"cockroachdb"),
        "{labels:?}"
    );
    assert!(
        !labels.contains(&"Status") && !labels.contains(&"Decision"),
        "{labels:?}"
    );
}

#[test]
fn a_fact_is_stored_with_the_sentence_of_the_document_when_the_model_copied_it_wrong() {
    let (_dir, store) = make_store();
    let text = "- **ledger-api** uses `cockroachdb` since version 2 of the service.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term(
                    "ledger-api",
                    "ledger-api uses cockroachdb since version 3 of the service.",
                ),
                make_term(
                    "cockroachdb",
                    "ledger-api uses cockroachdb since version 3 of the service.",
                ),
            ],
            relations: vec![make_relation(
                "ledger-api",
                "uses",
                "cockroachdb",
                "ledger-api uses cockroachdb since version 3 of the service.",
            )],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/data.md", text);

    assert_eq!(report.rejected, vec![]);
    assert_eq!(report.published_facts, ["ledger-api uses cockroachdb"]);
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology.facts[0].evidence.quote,
        "- **ledger-api** uses `cockroachdb` since version 2 of the service."
    );
}

#[test]
fn a_term_that_only_a_relation_names_is_kept_when_its_sentence_names_it() {
    let (_dir, store) = make_store();
    let text = "vg setup writes .mcp.json at the top folder.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![make_term(
                "vg setup",
                "vg setup writes .mcp.json at the top folder.",
            )],
            relations: vec![
                make_relation(
                    "vg setup",
                    "writes",
                    ".mcp.json",
                    "vg setup writes .mcp.json at the top folder.",
                ),
                make_relation(
                    "vg setup",
                    "writes",
                    "settings.json",
                    "vg setup writes .mcp.json at the top folder.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/setup.md", text);

    assert_eq!(report.published_facts, ["vg setup writes .mcp.json"]);
    let refused: Vec<&str> = report
        .rejected
        .iter()
        .map(|rejected| rejected.what.as_str())
        .collect();
    assert_eq!(refused, ["relation vg setup writes settings.json"]);
    let ontology = store.load().unwrap();
    let term = ontology
        .terms
        .iter()
        .find(|term| term.label == ".mcp.json")
        .unwrap();
    assert_eq!(
        term.evidence.as_ref().unwrap().quote,
        "vg setup writes .mcp.json at the top folder."
    );
}

#[test]
fn a_fact_whose_sentence_names_only_one_of_its_terms_is_held_and_not_published() {
    let (_dir, store) = make_store();
    let text = "billing-api charges cards.\nIt needs an interactive session of Claude Code.\nplatform team owns gateway.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("billing-api", "billing-api charges cards."),
                make_term(
                    "Claude Code",
                    "It needs an interactive session of Claude Code.",
                ),
                make_term("platform team", "platform team owns gateway."),
                make_term("gateway", "platform team owns gateway."),
            ],
            relations: vec![
                make_relation(
                    "billing-api",
                    "opens",
                    "Claude Code",
                    "It needs an interactive session of Claude Code.",
                ),
                make_relation(
                    "platform team",
                    "owns",
                    "gateway",
                    "platform team owns gateway.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/notes.md", text);

    assert_eq!(report.published_facts, ["platform team owns gateway"]);
    let held: Vec<(&str, &str)> = report
        .held_facts
        .iter()
        .map(|held| (held.what.as_str(), held.reason.as_str()))
        .collect();
    assert_eq!(
        held,
        [(
            "billing-api opens Claude Code",
            "the sentence of the document does not name billing-api"
        )]
    );

    let settled = vg_build::settle_facts(&store).unwrap();
    assert!(settled.published.is_empty(), "{settled:?}");
    assert_eq!(store.list_held_facts().unwrap().len(), 1);
}

#[test]
fn a_held_fact_is_published_when_a_later_sentence_names_both_terms() {
    let (_dir, store) = make_store();
    let text =
        "It needs an interactive session of Claude Code.\nvg opens Claude Code in the project.\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("vg", "vg opens Claude Code in the project."),
                make_term("Claude Code", "vg opens Claude Code in the project."),
            ],
            relations: vec![
                make_relation(
                    "vg",
                    "opens",
                    "Claude Code",
                    "It needs an interactive session of Claude Code.",
                ),
                make_relation(
                    "vg",
                    "opens",
                    "Claude Code",
                    "vg opens Claude Code in the project.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/notes.md", text);

    assert_eq!(report.published_facts, ["vg opens Claude Code"]);
    assert!(report.held_facts.is_empty(), "{:?}", report.held_facts);
    assert!(store.list_held_facts().unwrap().is_empty());
    let ontology = store.load().unwrap();
    assert_eq!(
        ontology.facts[0].evidence.quote,
        "vg opens Claude Code in the project."
    );
}

#[test]
fn a_fact_whose_subject_is_only_part_of_a_longer_name_in_the_sentence_is_held() {
    let (_dir, store) = make_store();
    let text = "The `vg` MCP server gives Claude Code the tools.\nEach hook runs `vg` from PATH.\nIt needs Claude Code 2.1 or later for the tools.\n";
    let sentence = "The `vg` MCP server gives Claude Code the tools.";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("vg", "Each hook runs `vg` from PATH."),
                make_term("vg MCP server", sentence),
                make_term("Claude Code", sentence),
                make_term("PATH", "Each hook runs `vg` from PATH."),
                make_term(
                    "Claude Code 2.1",
                    "It needs Claude Code 2.1 or later for the tools.",
                ),
                make_term("tools", "It needs Claude Code 2.1 or later for the tools."),
            ],
            relations: vec![
                make_relation("vg", "gives", "Claude Code", sentence),
                make_relation("vg MCP server", "gives", "Claude Code", sentence),
                make_relation("vg", "runs from", "PATH", "Each hook runs `vg` from PATH."),
                make_relation(
                    "Claude Code",
                    "has",
                    "tools",
                    "It needs Claude Code 2.1 or later for the tools.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/notes.md", text);

    assert_eq!(
        report.published_facts,
        [
            "vg MCP server gives Claude Code",
            "vg runs from PATH",
            "Claude Code has tools"
        ]
    );
    let held: Vec<(&str, &str)> = report
        .held_facts
        .iter()
        .map(|held| (held.what.as_str(), held.reason.as_str()))
        .collect();
    assert_eq!(
        held,
        [(
            "vg gives Claude Code",
            "the sentence names vg only inside the name of another term"
        )]
    );
}

#[test]
fn a_line_of_a_code_block_is_not_the_sentence_of_a_fact() {
    let (_dir, store) = make_store();
    let text = "vg rules retire removes a rule for good.\n\n```sh\nvg rules retire <id>\n```\n";
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term(
                    "vg rules retire",
                    "vg rules retire removes a rule for good.",
                ),
                make_term("rule", "vg rules retire removes a rule for good."),
                make_term("id", "vg rules retire removes a rule for good."),
            ],
            relations: vec![
                make_relation("vg rules retire", "takes", "id", "vg rules retire <id>"),
                make_relation(
                    "vg rules retire",
                    "removes",
                    "rule",
                    "vg rules retire removes a rule for good.",
                ),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/rules.md", text);

    assert_eq!(report.published_facts, ["vg rules retire removes rule"]);
    let refused: Vec<(&str, &str)> = report
        .rejected
        .iter()
        .map(|rejected| (rejected.what.as_str(), rejected.reason.as_str()))
        .collect();
    assert_eq!(
        refused,
        [(
            "relation vg rules retire takes id",
            "the quote is a line of a code block, not a sentence: \"vg rules retire <id>\""
        )]
    );
}

#[test]
fn a_fact_the_model_gave_to_vg_goes_to_the_command_the_sentence_names() {
    let (_dir, store) = make_store();
    let verify = "`vg verify` is the check for CI.";
    let both = "`vg doctor` and `vg diff` name the rule.";
    let plain = "Each hook runs `vg` and `vg setup` writes the hooks.";
    let text = format!("{verify}\n{both}\n{plain}\n");
    let chat = ScriptedChat {
        extraction: Extraction {
            terms: vec![
                make_term("vg", plain),
                make_term("CI", verify),
                make_term("rule", both),
                make_term("hooks", plain),
            ],
            relations: vec![
                make_relation("vg", "checks for", "CI", verify),
                make_relation("vg", "names", "rule", both),
                make_relation("vg", "writes", "hooks", plain),
            ],
            rules: vec![],
        },
        answers: BTreeMap::new(),
    };
    let report = build(&store, &chat, "docs/ci.md", &text);

    assert_eq!(
        report.published_facts,
        [
            "vg verify checks for CI",
            "vg names rule",
            "vg writes hooks"
        ]
    );
    assert!(report.published_terms.contains(&"vg verify".to_owned()));
}

const SMALL_SET: [(&str, &str); 10] = [
    ("billing-api", "service"),
    ("auth-api", "service"),
    ("ledger-api", "service"),
    ("report-api", "service"),
    ("search-api", "service"),
    ("mail-api", "service"),
    ("payments crew", "team"),
    ("data crew", "team"),
    ("orders-store", "database"),
    ("users-store", "database"),
];

struct SmallSetEmbedder;
impl Embedder for SmallSetEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        Ok(texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let mut vector = vec![0.0_f32; 4 + texts.len()];
                vector[0] = 3.0;
                let group = if text.contains("-api") {
                    1
                } else if text.contains("crew") {
                    2
                } else {
                    3
                };
                vector[group] = 1.0;
                vector[4 + index] = 1.0;
                vector
            })
            .collect())
    }
}

#[test]
fn ten_terms_get_their_largest_group_proposed_as_a_kind() {
    let labels: Vec<String> = SMALL_SET
        .iter()
        .map(|(label, _)| (*label).to_owned())
        .collect();
    let vectors = SmallSetEmbedder.embed(&labels).unwrap();
    let largest = |groups: Vec<Vec<usize>>| groups.iter().map(Vec::len).max().unwrap();
    assert!(largest(cluster(&remove_the_shared_part(&vectors), 0.2)) < 6);
    let groups = cluster_a_small_set(&vectors, 0.2);
    assert_eq!(groups, vec![vec![0, 1, 2, 3, 4, 5], vec![6, 7], vec![8, 9]]);

    let (_dir, store) = make_store();
    for (label, word) in SMALL_SET {
        store
            .publish_term(&vg_model::Published::wrap_original(vg_model::Term {
                id: vg_model::TermId::make(label).unwrap(),
                label: label.into(),
                aliases: vec![],
                parent: None,
                kind: None,
                evidence: vg_model::Evidence {
                    source: vg_model::Source::Document {
                        path: "docs/services.md".into(),
                    },
                    quote: format!("{label} is a {word}."),
                },
            }))
            .unwrap();
    }
    let chat = ScriptedChat {
        extraction: make_first_extraction(),
        answers: BTreeMap::new(),
    };
    let proposed =
        propose_kinds(&store, &SmallSetEmbedder, &chat, FrameOptions::default()).unwrap();
    let sizes: Vec<(String, usize)> = proposed
        .iter()
        .filter_map(|proposal| match &proposal.item {
            ProposalItem::Kind {
                proposed, members, ..
            } => Some((proposed.id.to_string(), members.len())),
            _ => None,
        })
        .collect();
    assert!(sizes.contains(&("service".to_owned(), 6)), "{sizes:?}");
    assert_eq!(sizes.len(), 3, "{sizes:?}");
}

const TOPICS: [&str; 3] = ["invoice", "deploy", "lunch"];

struct TopicEmbedder;
impl Embedder for TopicEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        Ok(texts
            .iter()
            .map(|text| {
                let text = text.to_lowercase();
                TOPICS
                    .iter()
                    .map(|topic| if text.contains(topic) { 1.0 } else { 0.0 })
                    .collect()
            })
            .collect())
    }
}

fn write_page(vault: &std::path::Path, name: &str, title: &str, body: &str) {
    let folder = vault.join("wiki/decisions");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(name),
        format!("---\ntitle: \"{title}\"\ntype: decision\n---\n\n# {title}\n\n{body}\n"),
    )
    .unwrap();
}

fn read_tree(folder: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(read_tree(&path));
        } else {
            out.push((
                path.display().to_string(),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    out.sort();
    out
}

#[test]
fn a_vault_page_that_describes_a_term_without_naming_it_is_linked_and_an_unrelated_one_is_not() {
    let (_dir, store) = make_store();
    for (label, quote) in [
        (
            "billing-api",
            "billing-api sends every invoice to the customer.",
        ),
        ("gateway", "gateway routes each deploy request."),
    ] {
        store
            .publish_term(&vg_model::Published::wrap_original(vg_model::Term {
                id: vg_model::TermId::make(label).unwrap(),
                label: label.into(),
                aliases: vec![],
                parent: None,
                kind: None,
                evidence: vg_model::Evidence {
                    source: vg_model::Source::Document {
                        path: "docs/services.md".into(),
                    },
                    quote: quote.into(),
                },
            }))
            .unwrap();
    }
    let folder = tempfile::tempdir().unwrap();
    write_page(
        folder.path(),
        "charging.md",
        "Charge on the first day",
        "Every invoice goes out on the first day of the month.",
    );
    write_page(
        folder.path(),
        "noon.md",
        "Lunch is at noon",
        "Lunch starts at noon.",
    );
    write_page(
        folder.path(),
        "timeouts.md",
        "gateway timeouts",
        "gateway waits thirty seconds.",
    );
    store
        .write_local_config(&vg_store::LocalConfig {
            vault: vec![vg_store::VaultRef {
                path: folder.path().display().to_string(),
            }],
        })
        .unwrap();
    let before = read_tree(folder.path());
    let describing = vault::Describing {
        embedder: &TopicEmbedder,
        threshold: 0.6,
    };

    let report = vault::sync(&store, Some(describing)).unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert_eq!((report.pages, report.linked, report.described), (3, 2, 1));
    let find = |pages: &[vg_model::VaultPage], name: &str| {
        pages
            .iter()
            .find(|page| page.path.ends_with(name))
            .unwrap()
            .clone()
    };
    let pages = store.read_vault_pages().unwrap();
    let charging = find(&pages, "charging.md");
    assert!(charging.mentions.is_empty());
    assert_eq!(
        charging.described,
        vec![vg_model::TermId::make("billing-api").unwrap()]
    );
    assert!(!find(&pages, "noon.md").is_linked());
    let timeouts = find(&pages, "timeouts.md");
    assert_eq!(timeouts.mentions.len(), 1);
    assert!(timeouts.described.is_empty());

    let ontology = store.load().unwrap();
    let found =
        vg_verify::look_up_for_a_prompt(&ontology, &pages, "billing-api 요금 코드를 고치자");
    let titles: Vec<&str> = found.pages.iter().map(|page| page.title.as_str()).collect();
    assert_eq!(titles, vec!["Charge on the first day"]);

    let again = vault::sync(&store, None).unwrap();
    assert_eq!((again.read_again, again.described), (0, 1));
    assert_eq!(read_tree(folder.path()), before);

    write_page(
        folder.path(),
        "charging.md",
        "Charge on the first day",
        "This page is now about lunch and nothing else.",
    );
    let changed = vault::sync(&store, None).unwrap();
    assert_eq!((changed.read_again, changed.described), (1, 0));
    let later = vault::sync(&store, Some(describing)).unwrap();
    assert_eq!(later.described, 0);
}
