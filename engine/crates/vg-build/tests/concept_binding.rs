#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use vg_build::{
    BatchAnswer, BatchChoice, BatchEntry, ConceptTarget, Correction, UnboundConcept, answer_batch,
    correct, list_batch_entries, show_batch_entries, unbind,
};
use vg_model::{
    Approval, Approver, Entity, EntityId, Evidence, Kind, KindId, Proposal, ProposalId,
    ProposalItem, Published, Source,
};
use vg_store::Store;

const WORDS: &str = "3번은 결제의 다른 표기야";

fn make_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path());
    store.init(vg_store::Sharing::Team).unwrap();
    (dir, store)
}

fn publish_kind(store: &Store, name: &str) {
    store
        .publish_kind(&Published::wrap_original(Kind {
            id: KindId::make(name).unwrap(),
            label: name.into(),
            description: format!("Things of {name}."),
            parent: None,
        }))
        .unwrap();
}

fn publish_entity(store: &Store, name: &str, aliases: &[&str], kind: Option<&str>) {
    store
        .publish_entity(&Published::wrap_original(Entity {
            id: EntityId::make(name).unwrap(),
            label: name.into(),
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            kinds: kind
                .map(|kind| KindId::make(kind).unwrap())
                .into_iter()
                .collect(),
            anchors: Vec::new(),
            evidence: Evidence {
                source: Source::Document {
                    path: "docs/entities.md".into(),
                },
                quote: format!("{name} is an entity"),
            },
            merged_into: None,
        }))
        .unwrap();
}

fn write_concepts(store: &Store, text: &str) {
    let path = store.locate_concept_file();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn propose_kind(store: &Store, name: &str) {
    store
        .save_proposal(&Proposal {
            id: ProposalId::make(&format!("kind {name}")).unwrap(),
            created_at: 1,
            announced: false,
            item: ProposalItem::Kind {
                proposed: Kind {
                    id: KindId::make(name).unwrap(),
                    label: name.into(),
                    description: format!("Things of {name}."),
                    parent: None,
                },
                members: vec![],
                examples: vec!["a".into()],
            },
        })
        .unwrap();
}

fn approve_from_conversation() -> Approval {
    Approval {
        by: Approver::Conversation,
        at: 1,
    }
}

fn list_concepts(store: &Store) -> Vec<String> {
    list_batch_entries(store)
        .unwrap()
        .into_iter()
        .filter_map(|entry| match entry {
            BatchEntry::Concept(line) => Some(line.concept),
            BatchEntry::Proposal(_) => None,
        })
        .collect()
}

fn list_actions(store: &Store) -> Vec<String> {
    store
        .read_judgments()
        .unwrap()
        .into_iter()
        .map(|judgment| judgment.action)
        .collect()
}

fn answer(store: &Store, except: Vec<usize>, choose: &[(usize, &str)]) -> vg_build::BatchOutcome {
    let answer = BatchAnswer {
        except,
        choose: choose
            .iter()
            .map(|(number, text)| (*number, BatchChoice::parse(text).unwrap()))
            .collect(),
        words: WORDS.to_owned(),
    };
    answer_batch(store, approve_from_conversation(), &answer).unwrap()
}

fn find_entity(store: &Store, name: &str) -> Option<Entity> {
    store.load().unwrap().find_named_entity(name).cloned()
}

fn make_three_concepts() -> (tempfile::TempDir, Store) {
    let (dir, store) = make_store();
    publish_kind(&store, "service");
    publish_entity(&store, "결제", &[], Some("service"));
    publish_entity(&store, "invoice", &["Billing"], None);
    write_concepts(
        &store,
        "결제: src/pay/\nBILLING: src/billing/\n알림: src/notify/ src/push/\n",
    );
    propose_kind(&store, "queue");
    (dir, store)
}

#[test]
fn only_a_concept_without_an_entity_is_a_line_after_the_kind_proposals() {
    let (_dir, store) = make_three_concepts();
    let entries = list_batch_entries(&store).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(
        matches!(&entries[0], BatchEntry::Proposal(proposal) if proposal.id.read_text() == "kind-queue")
    );
    assert_eq!(
        entries[1],
        BatchEntry::Concept(UnboundConcept {
            concept: "알림".into(),
            patterns: vec!["src/notify/".into(), "src/push/".into()],
        })
    );
    assert_eq!(
        entries[1].summarize(),
        "concept 알림: no entity matches, files src/notify/ src/push/"
    );
    assert!(store.list_proposals().unwrap().len() == 1);
    assert_eq!(show_batch_entries(&store).unwrap(), entries);
}

#[test]
fn a_concept_line_with_no_choice_stays_after_approve_and_writes_no_judgment() {
    let (_dir, store) = make_three_concepts();
    show_batch_entries(&store).unwrap();
    let outcome =
        answer_batch(&store, approve_from_conversation(), &BatchAnswer::default()).unwrap();
    assert_eq!(outcome.approved.len(), 1);
    assert!(outcome.rejected.is_empty());
    assert!(outcome.failed.is_empty());
    assert_eq!(list_actions(&store), vec!["kind_approved"]);
    assert_eq!(list_concepts(&store), vec!["알림"]);
}

#[test]
fn a_rejected_concept_and_a_concept_removed_from_the_map_never_come_back() {
    let (_dir, store) = make_store();
    write_concepts(
        &store,
        "알림: src/notify/\n주문: src/order/\n배송: src/ship/\n",
    );
    show_batch_entries(&store).unwrap();
    let outcome = answer(&store, vec![1], &[]);
    assert_eq!(
        outcome.rejected,
        vec!["concept 알림: no entity matches, files src/notify/"]
    );
    assert_eq!(list_actions(&store), vec!["concept_rejected"]);
    let rejected = &store.read_judgments().unwrap()[0];
    assert_eq!(rejected.target, "알림");
    assert_eq!(rejected.details["words"], WORDS);
    assert_eq!(list_concepts(&store), vec!["주문", "배송"]);
    write_concepts(&store, "알림: src/notify/\n배송: src/ship/\n");
    assert_eq!(list_concepts(&store), vec!["배송"]);
}

#[test]
fn another_spelling_becomes_an_alias_with_a_judgment_and_unbind_takes_it_back() {
    let (_dir, store) = make_store();
    publish_entity(&store, "결제", &[], None);
    write_concepts(&store, "Payment: src/pay/\n");
    show_batch_entries(&store).unwrap();
    let outcome = answer(&store, vec![], &[(1, "entity:결제")]);
    assert_eq!(outcome.approved.len(), 1, "{outcome:?}");
    let entity = find_entity(&store, "Payment").unwrap();
    assert_eq!(entity.label, "결제");
    assert_eq!(entity.aliases, vec!["Payment"]);
    let judgments = store.read_judgments().unwrap();
    let bound = judgments.last().unwrap();
    assert_eq!(bound.action, "bind_concept");
    assert_eq!(bound.target, "Payment");
    assert_eq!(bound.details["concept"], "Payment");
    assert_eq!(bound.details["entity"], "결제");
    assert_eq!(bound.details["words"], WORDS);
    assert!(list_concepts(&store).is_empty());

    unbind(&store, "Payment", Approver::Terminal).unwrap();
    assert!(find_entity(&store, "Payment").is_none());
    assert!(find_entity(&store, "결제").unwrap().aliases.is_empty());
    let undo = store.read_judgments().unwrap().pop().unwrap();
    assert_eq!(undo.action, "undo");
    assert_eq!(undo.details["undoes"], "bind_concept");
    assert_eq!(list_concepts(&store), vec!["Payment"]);
    assert!(unbind(&store, "Payment", Approver::Terminal).is_err());
}

#[test]
fn a_new_entity_takes_a_known_kind_and_an_unknown_kind_becomes_a_proposal() {
    let (_dir, store) = make_store();
    publish_kind(&store, "서비스");
    write_concepts(&store, "알림: src/notify/\n큐잉: src/queue/\n");
    show_batch_entries(&store).unwrap();
    let outcome = answer(&store, vec![], &[(1, "new:서비스"), (2, "new:큐")]);
    assert_eq!(outcome.approved.len(), 2, "{outcome:?}");
    assert!(outcome.failed.is_empty());

    let notify = find_entity(&store, "알림").unwrap();
    assert_eq!(notify.kinds.first().map(KindId::read_text), Some("서비스"));
    assert_eq!(notify.evidence.quote, WORDS);
    let queueing = find_entity(&store, "큐잉").unwrap();
    assert!(queueing.kinds.is_empty());
    let proposals = store.list_proposals().unwrap();
    assert_eq!(proposals.len(), 1);
    match &proposals[0].item {
        ProposalItem::Kind {
            proposed, members, ..
        } => {
            assert_eq!(proposed.id.read_text(), "큐");
            assert_eq!(members, &vec![queueing.id.clone()]);
        }
        other => panic!("{other:?}"),
    }
    let bound: Vec<_> = store
        .read_judgments()
        .unwrap()
        .into_iter()
        .filter(|judgment| judgment.action == "bind_concept")
        .collect();
    assert_eq!(bound.len(), 2);
    assert_eq!(bound[1].details["kind"], "큐");
    assert_eq!(bound[1].details["created"], "true");
    assert!(list_concepts(&store).is_empty());

    unbind(&store, "큐잉", Approver::Terminal).unwrap();
    assert!(find_entity(&store, "큐잉").is_none());
    assert!(store.list_proposals().unwrap().is_empty());
    assert_eq!(list_concepts(&store), vec!["큐잉"]);
}

#[test]
fn only_the_wrong_numbers_fail_and_the_rest_of_the_answer_is_done() {
    let (_dir, store) = make_store();
    publish_kind(&store, "서비스");
    publish_entity(&store, "주문", &[], Some("서비스"));
    propose_kind(&store, "queue");
    write_concepts(
        &store,
        "알림: src/notify/\n주문!: src/order/\n환불: src/refund/\n배송: src/ship/\n",
    );
    let shown = show_batch_entries(&store).unwrap();
    assert_eq!(shown.len(), 5);
    let outcome = answer(
        &store,
        vec![],
        &[
            (1, "entity:주문"),
            (2, "entity:없는개체"),
            (3, "new:서비스"),
            (4, "new:서비스"),
            (5, "서비스"),
        ],
    );
    assert_eq!(outcome.failed.len(), 4, "{outcome:?}");
    assert!(outcome.failed[0].starts_with("kind queue"), "{outcome:?}");
    assert!(outcome.failed[1].contains("없는개체"), "{outcome:?}");
    assert!(outcome.failed[2].contains("주문"), "{outcome:?}");
    assert!(outcome.failed[3].contains("배송"), "{outcome:?}");
    assert_eq!(
        outcome.approved,
        vec!["concept 환불: no entity matches, files src/refund/"]
    );
    assert!(find_entity(&store, "환불").is_some());
    assert!(find_entity(&store, "알림").is_none());
    assert_eq!(store.list_proposals().unwrap().len(), 1);
    assert_eq!(list_concepts(&store), vec!["알림", "주문!", "배송"]);
}

#[test]
fn choices_parse_kinds_entities_and_new_entities() {
    assert_eq!(
        BatchChoice::parse("entity: 결제").unwrap(),
        BatchChoice::Concept(ConceptTarget::Entity("결제".into()))
    );
    assert_eq!(
        BatchChoice::parse("term: 결제").unwrap(),
        BatchChoice::Concept(ConceptTarget::Entity("결제".into()))
    );
    assert_eq!(
        BatchChoice::parse("new:서비스").unwrap(),
        BatchChoice::Concept(ConceptTarget::NewEntity("서비스".into()))
    );
    assert_eq!(BatchChoice::parse("none").unwrap(), BatchChoice::Kind(None));
    assert_eq!(
        BatchChoice::parse("service").unwrap(),
        BatchChoice::Kind(Some(KindId::make("service").unwrap()))
    );
    assert!(BatchChoice::parse("entity:").is_err());
    assert!(BatchChoice::parse("new: ").is_err());
}

#[test]
fn bind_concept_is_a_correction_that_refuses_a_concept_with_an_entity() {
    let (_dir, store) = make_store();
    publish_entity(&store, "결제", &[], None);
    write_concepts(&store, "결제: src/pay/\nPayment: src/payment/\n");
    let bind = |concept: &str, to: ConceptTarget| Correction::BindConcept {
        concept: concept.into(),
        to,
        words: WORDS.into(),
    };
    assert!(
        correct(
            &store,
            &bind("결제", ConceptTarget::Entity("결제".into())),
            Approver::Viewer
        )
        .is_err()
    );
    assert!(
        correct(
            &store,
            &bind("없음", ConceptTarget::Entity("결제".into())),
            Approver::Viewer
        )
        .is_err()
    );
    let recorded = correct(
        &store,
        &bind("Payment", ConceptTarget::Entity("결제".into())),
        Approver::Viewer,
    )
    .unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].action, "bind_concept");
    assert_eq!(recorded[0].target, "Payment");
}
