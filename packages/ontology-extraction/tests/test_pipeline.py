from __future__ import annotations

import json
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from ontology_extraction import (
    Chunk,
    ChunkCache,
    DomainOntology,
    ExtractionConfig,
    LlmError,
    LlmTruncated,
    MergedOntology,
    SourceDocument,
    accepted_only,
    merge,
    run_pipeline,
    split_document,
    to_turtle,
)
from ontology_extraction.canonicalize import apply_merges, lexical_candidates
from ontology_extraction.chunking import split_in_half, split_passages
from ontology_extraction.cli import main
from ontology_extraction.extract import co_occurring_pairs, plan_chunks
from ontology_extraction.llm import LlamaServerClient, salvage
from ontology_extraction.merge import locate, name_key, normalize_predicate
from ontology_extraction.models import EntityList

PRD = """# 주문

고객은 주문을 생성한다. 주문은 주문번호와 총액을 가진다.
주문 화면은 결제 이후 주문 상세로 이동하며, 배송지와 연락처를 다시 확인할 수 있어야 한다. 취소는 결제 후 30분까지 가능하다.

# Refund

An Order can have a Refund. A refund is issued to the Customer.
Refunds are processed within three business days after the support team approves the request.
"""


class FakeClient:
    """Returns queued responses in order and records each request's messages and schema."""

    model = "fake"

    def __init__(self, responses: list[str]) -> None:
        self.responses = list(responses)
        self.calls: list[tuple[list[dict[str, str]], dict[str, Any]]] = []

    def complete_json(
        self, messages: list[dict[str, str]], schema: dict[str, Any], *, temperature: float,
        max_tokens: int,
    ) -> str:
        self.calls.append((messages, schema))
        if not self.responses:
            raise LlmError("no more responses")
        return self.responses.pop(0)

    def prompt(self, i: int) -> str:
        return self.calls[i][0][-1]["content"]

    def titles(self) -> list[str]:
        return [schema["title"] for _, schema in self.calls]


class StageClient(FakeClient):
    """Answers by stage (the schema title). A stage without queued answers gets a neutral one:
    no entities, every entity a concept, no relationships, every relationship stated, no merge.
    """

    def __init__(self, **queues: list[Any]) -> None:
        super().__init__([])
        self.queues = queues

    def complete_json(
        self, messages: list[dict[str, str]], schema: dict[str, Any], *, temperature: float,
        max_tokens: int,
    ) -> str:
        self.calls.append((messages, schema))
        title = schema["title"]
        queue = self.queues.get(title)
        if queue:
            item = queue.pop(0)
            if isinstance(item, Exception):
                raise item
            return str(item)
        defs = schema.get("$defs", {})
        if title == "EntityReviewList":
            names = defs["EntityReview"]["properties"]["name"]["enum"]
            return json.dumps(
                {"reviews": [{"name": n, "role": "x", "kind": "concept"} for n in names]}
            )
        if title == "VerdictList":
            ids = defs["RelationshipVerdict"]["properties"]["id"]["enum"]
            return json.dumps({"verdicts": [{"id": i, "verdict": "stated"} for i in ids]})
        if title == "PairVerdictList":
            ids = defs["PairVerdict"]["properties"]["id"]["enum"]
            return json.dumps(
                {"verdicts": [{"id": i, "reason": "x", "relation": "different"} for i in ids]}
            )
        if title == "PassageChoice":
            return json.dumps({"sentence": 0})
        if title == "EndsChoice":
            return json.dumps({"subject": "NONE", "object": "NONE"})
        if title == "PairRelationshipList":
            ids = defs["PairRelationship"]["properties"]["id"]["enum"]
            return json.dumps({"relationships": [
                {"id": i, "passage": 0, "source": "", "predicate": "", "target": ""} for i in ids
            ]})
        key = {"EntityList": "entities", "RelationshipList": "relationships"}[title]
        return json.dumps({key: []})

    def count(self, title: str) -> int:
        return self.titles().count(title)


# The three extraction stages only: no entity review, relationship check or name merge.
PLAIN = ExtractionConfig(
    glean_passes=1, min_mentions=0, review_entities=False, relation_mode="document",
    relation_glean_passes=0, verify_relationships=False, canonicalize=False, recheck=False, confirm=False,
)


def _ent(name: str, label: str, evidence: str, props: list[dict[str, str]] | None = None) -> dict[str, Any]:
    return {"evidence": evidence, "name": name, "label": label, "description": f"{label} 정의",
            "properties": props or []}


def _rel(source: str, predicate: str, target: str, evidence: str) -> dict[str, str]:
    return {"evidence": evidence, "source": source, "predicate": predicate, "target": target}


def _ents(*entities: dict[str, Any]) -> str:
    return json.dumps({"entities": list(entities)}, ensure_ascii=False)


def _rels(*relationships: dict[str, str]) -> str:
    return json.dumps({"relationships": list(relationships)}, ensure_ascii=False)


ORDER_ENTITIES = _ents(
    _ent("Order", "주문", "주문은 주문번호와 총액을 가진다",
         [{"name": "totalAmount", "datatype": "decimal"}]),
    _ent("Customer", "고객", "고객은 주문을 생성한다"),
)
ORDER_RELATIONS = _rels(_rel("Customer", "creates", "Order", "고객은 주문을 생성한다"))
# One chunk, three stages: entities, gleaning (nothing new), relationships.
ORDER_CHUNK = [ORDER_ENTITIES, _ents(), ORDER_RELATIONS]
REFUND_CHUNK = [
    _ents(
        _ent("Refund", "refund", "A refund is issued to the Customer."),
        _ent("order", "Order", "An Order can have a Refund.",
             [{"name": "total_amount", "datatype": "decimal"}]),
    ),
    # Gleaning: one repeat (dropped) and one new entity.
    _ents(
        _ent("Refund", "refund", "A refund is issued"),
        _ent("SupportTeam", "support team", "after the support team approves the request"),
    ),
    _rels(
        _rel("order", "has refund", "Refund", "An Order can have a Refund."),
        _rel("Refund", "issuedTo", "Customer", "made up quote"),
        _rel("SupportTeam", "approves", "Refund", "the support team approves the request"),
    ),
]


def test_split_keeps_sections_and_respects_limit() -> None:
    doc = SourceDocument("prd.md", PRD)
    assert len(split_document(doc, max_chars=6000)) == 1
    small = split_document(doc, max_chars=200)
    assert [c.heading for c in small] == ["주문", "Refund"]
    long_doc = SourceDocument("long.md", "# A\n\n" + ("가나다라 " * 200 + "\n\n") * 3)
    assert all(len(c.text) <= 300 for c in split_document(long_doc, max_chars=300))


def test_name_normalization() -> None:
    assert name_key("Purchase Order") == name_key("purchase_order") == name_key("PurchaseOrder")
    assert normalize_predicate("has refund") == "hasRefund"
    assert normalize_predicate("환불 승인") == "환불_승인"


def test_whole_document_runs_three_stages() -> None:
    client = FakeClient(ORDER_CHUNK)
    report = run_pipeline([SourceDocument("prd.md", PRD)], client, PLAIN, progress=print)
    assert report.chunks_total == 1 and not report.failures
    assert client.titles() == ["EntityList", "EntityList", "RelationshipList"]
    assert "Focus excerpt" not in client.prompt(0)
    # Every stage starts with the same prefix so llama-server can reuse its prompt cache.
    prefix = client.prompt(0).split("Step 1")[0]
    assert all(client.prompt(i).startswith(prefix) for i in range(3))
    assert "- Order (주문)\n- Customer (고객)" in client.prompt(1)
    assert client.calls[1][1]["properties"]["entities"]["maxItems"] == 10
    assert "maxItems" not in client.calls[0][1]["properties"]["entities"]
    ends = client.calls[2][1]["$defs"]["Relationship"]["properties"]
    assert ends["source"]["enum"] == ends["target"]["enum"] == ["Order", "Customer"]
    assert client.calls[2][1]["properties"]["relationships"]["maxItems"] == 20
    order = next(e for e in report.ontology.entities if e.name == "Order")
    assert order.aliases == ["주문"]


def test_sections_carry_whole_document_and_merge() -> None:
    client = FakeClient(ORDER_CHUNK + REFUND_CHUNK)
    report = run_pipeline(
        [SourceDocument("prd.md", PRD)], client,
        replace(PLAIN, max_chars=200, endpoint_check="warn"), progress=print,
    )
    assert report.chunks_total == 2
    assert "Focus excerpt (section: Refund)" in client.prompt(3)
    assert PRD.strip() in client.prompt(3)
    # The second chunk's first stage carries names found in the first chunk.
    assert "- Order (주문): 주문 정의\n- Customer (고객): 고객 정의" in client.prompt(3)
    # Gleaned entities join the relationship enum; repeats are not added twice.
    enum = client.calls[5][1]["$defs"]["Relationship"]["properties"]["source"]["enum"]
    assert enum == ["Refund", "order", "SupportTeam"]

    onto = report.ontology
    names = {e.name: e for e in onto.entities}
    assert set(names) == {"Customer", "Order", "Refund", "SupportTeam"}
    assert names["Order"].aliases == ["주문", "order"]
    assert [p.name for p in names["Order"].properties] == ["totalAmount"]
    triples = {(r.source, r.predicate, r.target) for r in onto.relationships}
    assert triples == {
        ("Customer", "creates", "Order"),
        ("Order", "hasRefund", "Refund"),
        ("Refund", "issuedTo", "Customer"),
        ("SupportTeam", "approves", "Refund"),
    }
    issued = next(r for r in onto.relationships if r.predicate == "issuedTo")
    assert issued.evidence[0].verified is False
    assert any("not found in their chunk text" in w for w in onto.warnings)
    assert any("quote does not name ['Refund', 'Customer']" in w for w in onto.warnings)


def _merge_one(text: str, onto: DomainOntology, **kwargs: Any) -> Any:
    return merge([(Chunk("a.md", 0, "", text), onto)], **kwargs)


def test_merge_drops_self_relationships_and_checks_quotes() -> None:
    text = "**환불요청**은 `주문`에 속한다. 환불요청은 사유를 가진다."
    onto = DomainOntology.model_validate({
        "entities": [
            _ent("RefundRequest", "환불요청", "환불요청은 주문에 속한다"),
            _ent("Order", "주문", "주문"),
        ],
        "relationships": [
            _rel("RefundRequest", "belongsTo", "Order", "환불요청은 주문에 속한다"),
            _rel("RefundRequest", "hasReason", "RefundRequest", "환불요청은 사유를 가진다"),
            _rel("Order", "has", "RefundRequest", "환불요청은 사유를 가진다"),
        ],
    })
    warned = _merge_one(text, onto, endpoint_check="warn")
    # Markdown symbols and spacing do not fail the quote check.
    assert all(ev.verified for e in warned.entities for ev in e.evidence)
    assert any("dropped self-relationship" in w for w in warned.warnings)
    assert {(r.source, r.target) for r in warned.relationships} == {
        ("RefundRequest", "Order"), ("Order", "RefundRequest")
    }
    assert any("kept relationship 'Order' -has->" in w for w in warned.warnings)
    dropped = _merge_one(text, onto, endpoint_check="drop")
    assert [r.predicate for r in dropped.relationships] == ["belongsTo"]


def test_quote_is_replaced_by_the_passage_in_the_text() -> None:
    text = "`run_scheduled_dreams`가 vault-map의 **프로젝트**를 id 순서로 돌며, 잠금을 잡는다."
    # Same words with other spacing and no markdown: the passage of the text is returned.
    assert locate(text, "vault-map 의 프로젝트를 id 순서로 돌며") == "vault-map의 **프로젝트**를 id 순서로 돌며"
    # The model replaced the subject; the unbroken rest is most of the quote.
    assert locate(text, "시각 실행은 vault-map의 프로젝트를 id 순서로 돌며, 잠금을 잡는다") == (
        "vault-map의 **프로젝트**를 id 순서로 돌며, 잠금을 잡는다"
    )
    assert locate(text, "시각 실행은 프로젝트마다 잠금을 잡고 다음으로 간다") is None
    assert locate(text, "잠금") == "잠금"
    assert locate(text, "") is None and locate("", "잠금") is None
    onto = DomainOntology.model_validate({
        "entities": [_ent("Lock", "잠금", "시각 실행은 vault-map의 프로젝트를 id 순서로 돌며, 잠금을 잡는다")],
        "relationships": [],
    })
    evidence = _merge_one(text, onto).entities[0].evidence[0]
    assert evidence.verified and evidence.quote in text


MEMO = (
    "기억 페이지는 Vault에 있다. 검토자가 페이지를 고친다. 검토자는 기억 페이지를 지울 수 있다. "
    "색인은 나중에 돈다. 색인이 Vault를 읽는다. 검토자와 색인은 다르다."
)
MEMO_ENTITIES = _ents(
    _ent("MemoryPage", "기억 페이지", "기억 페이지는 Vault에 있다"),
    _ent("Reviewer", "검토자", "검토자가 페이지를 고친다"),
    _ent("Index", "색인", "나중에 돈다"),
    _ent("Vault", "Vault", "기억 페이지는 Vault에 있다"),
)


def test_items_are_accepted_only_when_every_check_passes() -> None:
    rels = _rels(
        # The quote names the reviewer but only the last word of the page's term.
        _rel("Reviewer", "edits", "MemoryPage", "검토자가 페이지를 고친다"),
        _rel("Index", "reads", "Vault", "색인이 Vault를 읽는다"),
        _rel("MemoryPage", "storedIn", "Vault", "기억 페이지는 Vault에 있다"),
    )
    verdicts = json.dumps({"verdicts": [
        {"id": 1, "verdict": "stated"}, {"id": 2, "verdict": "stated"},
        {"id": 3, "verdict": "implied"},
    ]})
    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels], VerdictList=[verdicts],
        # Evidence search: the second listed passage states the first relationship.
        PassageChoice=[json.dumps({"sentence": 1})],
    )
    report = run_pipeline(
        [SourceDocument("memo.md", MEMO)], client, replace(FULL, glean_passes=0), progress=print
    )
    onto = report.ontology
    entities = {e.name: e for e in onto.entities}
    # Index: its quote was found but does not contain its term.
    assert entities["Index"].checks == {
        "quote_found": True, "quote_names_entity": False, "mentioned_enough": True
    }
    assert {n: e.decision for n, e in entities.items()} == {
        "MemoryPage": "accepted", "Reviewer": "accepted", "Vault": "accepted", "Index": "review",
    }
    rels_by_pair = {(r.source, r.target): r for r in onto.relationships}
    edited = rels_by_pair[("Reviewer", "MemoryPage")]
    # The quote was replaced by the passage that names both ends in full.
    assert edited.evidence[0].quote == "검토자는 기억 페이지를 지울 수 있다"
    assert edited.decision == "accepted"
    anchor = next(m[-1]["content"] for m, sc in client.calls if sc["title"] == "PassageChoice")
    assert "Claim: Reviewer edits MemoryPage" in anchor and "1. 검토자는 기억 페이지를 지울 수 있다." in anchor
    assert client.count("PassageChoice") == 1  # the other quotes already name both ends
    assert rels_by_pair[("Index", "Vault")].decision == "accepted"
    stored = rels_by_pair[("MemoryPage", "Vault")]
    assert stored.checks == {"quote_found": True, "names_both_ends": True, "stated": False}
    assert stored.decision == "review"
    assert (report.entities_accepted, report.relationships_accepted) == (3, 2)

    kept = accepted_only(onto)
    assert len(kept.relationships) == 2
    # Index is under review but an accepted relationship needs it, so it stays, still marked.
    assert {e.name: e.decision for e in kept.entities}["Index"] == "review"


def test_export_accepted_only(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    onto = MergedOntology.model_validate({
        "entities": [
            {"name": "A", "decision": "accepted", "description": "모델이 쓴 정의"},
            {"name": "B", "decision": "accepted"}, {"name": "C", "decision": "review"},
        ],
        "relationships": [
            {"source": "A", "predicate": "uses", "target": "B", "decision": "accepted"},
            {"source": "A", "predicate": "uses", "target": "C", "decision": "review"},
        ],
    })
    path = tmp_path / "ontology.json"
    path.write_text(onto.model_dump_json(), encoding="utf-8")
    assert main(["export", str(path), "--format", "json", "--accepted-only"]) == 0
    out = json.loads(capsys.readouterr().out)
    assert [e["name"] for e in out["entities"]] == ["A", "B"]
    assert len(out["relationships"]) == 1
    # The unchecked description is left out of output meant to be used without review.
    assert out["entities"][0]["description"] == ""
    args = ["export", str(path), "--format", "json", "--accepted-only", "--keep-descriptions"]
    assert main(args) == 0
    assert json.loads(capsys.readouterr().out)["entities"][0]["description"] == "모델이 쓴 정의"


def test_dangling_policy() -> None:
    onto = DomainOntology.model_validate({
        "entities": [_ent("Order", "주문", "주문")],
        "relationships": [_rel("Order", "paidBy", "Payment", "주문 Payment")],
    })
    assert _merge_one("주문 Payment", onto, dangling="drop").relationships == []
    created = _merge_one("주문 Payment", onto, dangling="create")
    assert len(created.relationships) == 1
    assert next(e for e in created.entities if e.name == "Payment").inferred


def test_invalid_json_is_retried_with_error() -> None:
    client = FakeClient(['{"entities": "nope"}', *ORDER_CHUNK])
    report = run_pipeline(
        [SourceDocument("a.md", "# 주문\n\n고객은 주문을 생성한다.")], client, PLAIN,
        progress=print,
    )
    assert not report.failures
    assert len(client.calls) == 4
    assert "failed validation" in client.prompt(1)


def test_no_entities_skips_later_stages() -> None:
    client = FakeClient([_ents()])
    report = run_pipeline([SourceDocument("a.md", "회의실은 3층이다.")], client, progress=print)
    assert len(client.calls) == 1 and report.ontology.entities == []


def test_failures_are_reported_not_raised() -> None:
    client = FakeClient([])
    report = run_pipeline([SourceDocument("a.md", "text")], client, progress=print)
    assert len(report.failures) == 1
    assert report.ontology.entities == []


def test_cache_skips_model(tmp_path: Path) -> None:
    doc = SourceDocument("a.md", "# 주문\n\n고객은 주문을 생성한다.")
    cache = ChunkCache(tmp_path, "fake", PLAIN)
    run_pipeline([doc], FakeClient(ORDER_CHUNK), PLAIN, cache=cache, progress=print)
    second = FakeClient([])
    report = run_pipeline([doc], second, PLAIN, cache=cache, progress=print)
    assert report.chunks_cached == 1 and not second.calls
    assert len(report.ontology.entities) == 2
    # A different gleaning setting is a different cache entry.
    other = ChunkCache(tmp_path, "fake", replace(PLAIN, glean_passes=0))
    assert other.get(split_document(doc)[0]) is None


def test_turtle_export() -> None:
    pytest.importorskip("rdflib")
    report = run_pipeline(
        [SourceDocument("prd.md", PRD)], FakeClient(ORDER_CHUNK + REFUND_CHUNK),
        replace(PLAIN, max_chars=200), progress=print,
    )
    ttl = to_turtle(report.ontology, "https://example.org/onto#")
    assert "onto:Order a owl:Class" in ttl
    assert "onto:Order_totalAmount a owl:DatatypeProperty" in ttl
    assert "schema:domainIncludes onto:Order" in ttl


DOC = SourceDocument("a.md", "# 주문\n\n고객은 주문을 생성한다. 주문은 주문번호와 총액을 가진다.")
# Every stage on, relationships listed from the whole text. DOC is short, so one mention of an
# entity's term is enough.
FULL = ExtractionConfig(recheck=False, confirm=False)
SENTENCE = ExtractionConfig(relation_mode="sentence", recheck=False, confirm=False)


def test_entity_review_keeps_only_concepts() -> None:
    entities = _ents(
        _ent("Order", "주문", "고객은 주문을 생성한다"),
        _ent("Customer", "고객", "고객은 주문을 생성한다"),
        _ent("OrderNumber", "주문번호", "주문은 주문번호와 총액을 가진다"),
    )
    reviews = json.dumps({"reviews": [
        {"name": "Order", "role": "구매 기록", "kind": "concept"},
        {"name": "OrderNumber", "role": "주문의 번호", "kind": "attribute"},
    ]})
    client = StageClient(EntityList=[entities], EntityReviewList=[reviews])
    report = run_pipeline([DOC], client, FULL, progress=print)
    # Customer got no review and stays; OrderNumber is dropped and reported.
    assert [e.name for e in report.ontology.entities] == ["Customer", "Order"]
    assert any("dropped entity 'OrderNumber'" in w and "attribute" in w
               for w in report.ontology.warnings)
    review_schema = next(sc for _, sc in client.calls if sc["title"] == "EntityReviewList")
    assert review_schema["properties"]["reviews"]["minItems"] == 3
    # Dropped entities are not offered as relationship ends.
    rel_schema = next(sc for _, sc in client.calls if sc["title"] == "RelationshipList")
    assert rel_schema["$defs"]["Relationship"]["properties"]["target"]["enum"] == [
        "Order", "Customer"
    ]


def test_rarely_mentioned_entities_are_dropped() -> None:
    body = "주문은 고객이 만든다. 주문에는 총액이 있다. 주문은 취소할 수 있다. 배송 기사가 한 번 나온다. "
    doc = SourceDocument("long.md", body + "가나다라 " * 2500)  # long enough to need 3 mentions
    entities = _ents(
        _ent("Order", "주문", "주문은 고객이 만든다"),
        _ent("Customer", "고객", "주문은 고객이 만든다"),
        _ent("Courier", "배송 기사", "배송 기사가 한 번 나온다"),
        _ent("OrderTotal", "주문 총액", "주문에는 총액이 있다"),
        _ent("OrderService", "주문 서비스", "주문은 취소할 수 있다"),
    )
    client = StageClient(EntityList=[entities])
    report = run_pipeline([doc], client, replace(FULL, glean_passes=0), progress=print)
    assert [e.name for e in report.ontology.entities] == ["Order"]
    assert any("dropped entity 'Courier' (배송 기사): mentioned 1 time(s) in the document, "
               "fewer than 3" in w for w in report.ontology.warnings)
    assert any("'OrderService' (주문 서비스): mentioned 0 time(s)" in w
               for w in report.ontology.warnings)

    # An entity known from an earlier document needs one mention only.
    first = SourceDocument("first.md", "고객은 고객 등급을 가진다. 고객은 주문한다.")
    client = StageClient(EntityList=[
        _ents(_ent("Customer", "고객", "고객은 주문한다")), entities,
    ])
    report = run_pipeline([first, doc], client, replace(FULL, glean_passes=0), progress=print)
    assert [e.name for e in report.ontology.entities] == ["Customer", "Order"]
    # With the filter off everything stays.
    client = StageClient(EntityList=[entities])
    config = replace(FULL, glean_passes=0, min_mentions=0)
    assert len(run_pipeline([doc], client, config, progress=print).ontology.entities) == 5


def test_relationships_are_asked_in_source_batches() -> None:
    names = ["Order", "Customer", "Refund", "Payment", "Coupon"]
    entities = _ents(*[_ent(n, n, "고객은 주문을 생성한다") for n in names])
    first = _rels(
        _rel("Customer", "creates", "Order", "고객은 주문을 생성한다"),
        _rel("Customer", "places", "Order", "고객은 주문을 생성한다"),
        _rel("Order", "is", "Order", "고객은 주문을 생성한다"),
    )
    second = _rels(_rel("Refund", "refunds", "Payment", "고객은 주문을 생성한다"))
    client = StageClient(EntityList=[entities], RelationshipList=[first, second])
    config = replace(
        FULL, min_mentions=0, relation_batch=2, relation_limit=5, relation_glean_passes=0
    )
    report = run_pipeline([DOC], client, config, progress=print)
    schemas = [sc for _, sc in client.calls if sc["title"] == "RelationshipList"]
    sources = [sc["$defs"]["Relationship"]["properties"]["source"]["enum"] for sc in schemas]
    assert sources == [["Order", "Customer"], ["Refund", "Payment"], ["Coupon"]]
    assert all(sc["$defs"]["Relationship"]["properties"]["target"]["enum"] == names
               for sc in schemas)
    assert all(sc["properties"]["relationships"]["maxItems"] == 5 for sc in schemas)
    # A second relationship for the same pair and a self-relationship are not kept.
    assert [(r.source, r.predicate, r.target) for r in report.ontology.relationships] == [
        ("Customer", "creates", "Order"), ("Refund", "refunds", "Payment")
    ]


def test_last_word_of_a_term_counts_once_the_term_occurs() -> None:
    from ontology_extraction.extract import count_mentions
    from ontology_extraction.merge import loose
    from ontology_extraction.models import Entity

    text = loose("기억 페이지는 Vault에 있다. 페이지를 고친다. 페이지를 지운다. 검토한다.")

    def count(label: str) -> int:
        return count_mentions(text, Entity.model_validate(_ent("X", label, "q")))

    assert count("기억 페이지") == 3  # written in full once, then by its last word
    assert count("검토 페이지") == 0  # the term itself never occurs
    assert count("페이지") == 3 and count("검토") == 1


NOTES = """# 쿠폰

쿠폰은 캠페인 안에서 발급돼요. 주문 하나에는 쿠폰을 하나만 쓸 수 있어요.

| 항목 | 내용 |
| --- | --- |
| 정산 | 판매자가 만든 캠페인은 할인액을 판매자 정산에서 빼요. |

- 기억 페이지는 Vault에 있다. 사람이 페이지를 고친다!
"""


def test_passages_are_sentences_and_table_rows() -> None:
    assert split_passages(NOTES) == [
        "# 쿠폰",
        "쿠폰은 캠페인 안에서 발급돼요.",
        "주문 하나에는 쿠폰을 하나만 쓸 수 있어요.",
        "| 항목 | 내용 |",
        "| 정산 | 판매자가 만든 캠페인은 할인액을 판매자 정산에서 빼요. |",
        "- 기억 페이지는 Vault에 있다.",
        "사람이 페이지를 고친다!",
    ]
    assert split_passages("```\na. b\n```\n끝.") == ["a. b", "끝."]


def test_relationships_come_from_passages_that_mention_both_entities() -> None:
    entities = [
        _ent("Coupon", "쿠폰", "쿠폰은 캠페인 안에서 발급돼요"),
        _ent("Campaign", "캠페인", "쿠폰은 캠페인 안에서 발급돼요"),
        _ent("Order", "주문", "주문 하나에는 쿠폰을 하나만 쓸 수 있어요"),
        _ent("Seller", "판매자", "판매자가 만든 캠페인은"),
        _ent("MemoryPage", "기억 페이지", "기억 페이지는 Vault에 있다"),
        _ent("Person", "사람", "사람이 페이지를 고친다"),
    ]
    from ontology_extraction.models import Entity

    pairs = co_occurring_pairs(
        [Entity.model_validate(e) for e in entities], split_passages(NOTES)
    )
    # The last word of a term of several words counts as a mention of it.
    assert list(pairs) == [
        ("Coupon", "Campaign"), ("Coupon", "Order"), ("Campaign", "Seller"),
        ("MemoryPage", "Person"),
    ]
    answers = json.dumps({"relationships": [
        {"id": 1, "passage": 1, "source": "Campaign", "predicate": "issues", "target": "Coupon"},
        {"id": 2, "passage": 1, "source": "Coupon", "predicate": "usedIn", "target": "Order"},
        {"id": 3, "passage": 0, "source": "Seller", "predicate": "x", "target": "Campaign"},
        # No passage 3 was shown for pair 4.
        {"id": 4, "passage": 3, "source": "Person", "predicate": "x", "target": "MemoryPage"},
        {"id": 2, "passage": 1, "source": "Order", "predicate": "repeat", "target": "Coupon"},
    ]})
    other_pair = json.dumps({"relationships": [
        {"id": 1, "passage": 1, "source": "Seller", "predicate": "x", "target": "Coupon"},
    ]})
    client = StageClient(EntityList=[_ents(*entities)], PairRelationshipList=[answers])
    doc = SourceDocument("notes.md", NOTES)
    report = run_pipeline([doc], client, replace(SENTENCE, glean_passes=0), progress=print)
    prompt = next(
        m[-1]["content"] for m, sc in client.calls if sc["title"] == "PairRelationshipList"
    )
    assert "1. Coupon (쿠폰) and Campaign (캠페인)\n   passage 1: 쿠폰은 캠페인 안에서 발급돼요." in prompt
    assert "4. MemoryPage (기억 페이지) and Person (사람)\n   passage 1: 사람이 페이지를 고친다!" in prompt
    schema = next(sc for _, sc in client.calls if sc["title"] == "PairRelationshipList")
    assert schema["$defs"]["PairRelationship"]["properties"]["source"]["enum"] == [
        "Coupon", "Campaign", "Order", "Seller", "MemoryPage", "Person"
    ]
    rels = report.ontology.relationships
    assert [(r.source, r.predicate, r.target) for r in rels] == [
        ("Campaign", "issues", "Coupon"), ("Coupon", "usedIn", "Order"),
    ]
    # The evidence is the passage itself, so it is always found and names both ends.
    assert all(r.checks["names_both_ends"] and r.evidence[0].verified for r in rels)
    assert rels[0].evidence[0].quote == "쿠폰은 캠페인 안에서 발급돼요"
    assert client.count("RelationshipList") == 0

    # More pairs than the limit: the ones sharing the most passages are asked, with a warning.
    # An answer naming an entity outside the pair is not used.
    client = StageClient(EntityList=[_ents(*entities)], PairRelationshipList=[other_pair])
    config = replace(SENTENCE, glean_passes=0, pair_limit=2, pair_batch=1)
    report = run_pipeline([doc], client, config, progress=print)
    assert client.count("PairRelationshipList") == 2 and not report.ontology.relationships
    assert any("asked about 2 of 4 entity pairs" in w for w in report.ontology.warnings)


def test_missed_relationships_are_asked_once_more() -> None:
    entities = _ents(*[_ent(n, n, "고객은 주문을 생성한다") for n in ("Order", "Customer", "Refund")])
    first = _rels(_rel("Customer", "creates", "Order", "고객은 주문을 생성한다"))
    more = _rels(
        _rel("Order", "createdBy", "Customer", "고객은 주문을 생성한다"),  # same pair, reversed
        _rel("Refund", "cancels", "Order", "고객은 주문을 생성한다"),
    )
    client = StageClient(EntityList=[entities], RelationshipList=[first, more])
    config = replace(FULL, min_mentions=0, relation_glean_passes=1)
    report = run_pipeline([DOC], client, config, progress=print)
    asked = [m[-1]["content"] for m, sc in client.calls if sc["title"] == "RelationshipList"]
    assert len(asked) == 2 and "- Customer -creates-> Order" in asked[1]
    assert [(r.source, r.target) for r in report.ontology.relationships] == [
        ("Customer", "Order"), ("Refund", "Order")
    ]
    # Nothing found by the batches: no second request.
    client = StageClient(EntityList=[entities])
    run_pipeline([DOC], client, config, progress=print)
    assert client.count("RelationshipList") == 1


def test_relationship_check_drops_unsupported_and_records_support() -> None:
    entities = _ents(*[_ent(n, n, "고객은 주문을 생성한다") for n in ("Order", "Customer", "Refund")])
    rels = _rels(
        _rel("Customer", "creates", "Order", "고객은 주문을 생성한다"),
        _rel("Order", "has", "Refund", "고객은 주문을 생성한다"),
        _rel("Refund", "paidTo", "Customer", "고객은 주문을 생성한다"),
        _rel("Refund", "cancels", "Order", "고객은 주문을 생성한다"),
    )
    verdicts = json.dumps({"verdicts": [
        {"id": 1, "verdict": "stated"}, {"id": 2, "verdict": "unsupported"},
        {"id": 3, "verdict": "implied"},
    ]})

    def run(config: ExtractionConfig) -> MergedOntology:
        client = StageClient(EntityList=[entities], RelationshipList=[rels],
                             VerdictList=[verdicts])
        report = run_pipeline([DOC], client, config, progress=print)
        prompt = next(m[-1]["content"] for m, sc in client.calls if sc["title"] == "VerdictList")
        assert '2. Order -has-> Refund | quote: "고객은 주문을 생성한다"' in prompt
        assert "- Order: Order 정의" in prompt  # definitions help tell similar entities apart
        return report.ontology

    onto = run(replace(FULL, min_mentions=0))
    support = {(r.source, r.target): r.support for r in onto.relationships}
    assert support == {
        ("Customer", "Order"): "stated", ("Refund", "Customer"): "implied",
        ("Refund", "Order"): "unchecked",
    }
    assert any("dropped relationship 'Order' -has-> 'Refund': checked as unsupported" in w
               for w in onto.warnings)
    strict = run(replace(FULL, min_mentions=0, drop_implied=True))
    assert ("Refund", "Customer") not in {(r.source, r.target) for r in strict.relationships}


def test_cut_off_response_keeps_complete_items() -> None:
    whole = _ents(_ent("Order", "주문", "고객은 주문을 생성한다"),
                  _ent("Customer", "고객", "고객은 주문을 생성한다"))
    cut = whole[: whole.rindex('"name"')]
    saved = salvage(cut, EntityList)
    assert saved is not None and [e.name for e in saved.entities] == ["Order"]
    assert salvage('{"entities": [{"evidence": "고', EntityList) is None

    # A text with no line break or sentence end cannot be halved: the complete items are kept.
    one_line = SourceDocument("a.md", "고객은 주문을 생성한다")
    client = StageClient(EntityList=[LlmTruncated("response hit max_tokens=4096", cut)])
    report = run_pipeline([one_line], client, replace(FULL, glean_passes=0), progress=print)
    assert not report.failures
    assert [e.name for e in report.ontology.entities] == ["Order"]
    assert any("cut off at max_tokens" in w for w in report.ontology.warnings)

    # Nothing complete in the cut-off answer: the chunk fails.
    client = StageClient(EntityList=[LlmTruncated("response hit max_tokens=4096", '{"enti')])
    report = run_pipeline([one_line], client, FULL, progress=print)
    assert [f.stage for f in report.failures] == ["entities"] and not report.failures[0].partial


def test_cut_off_entity_answer_extracts_each_half_of_the_text() -> None:
    order = _ent("Order", "주문", "고객은 주문을 생성한다")
    customer = _ent("Customer", "고객", "고객은 주문을 생성한다")
    total = _ent("Total", "총액", "주문은 주문번호와 총액을 가진다")
    cut = _ents(order, customer)[:40]
    client = StageClient(
        EntityList=[
            LlmTruncated("response hit max_tokens=4096", cut),
            _ents(order, customer),
            _ents(order, total),
        ]
    )
    config = replace(FULL, glean_passes=0, min_mentions=0)
    report = run_pipeline([DOC], client, config, progress=print)

    assert not report.failures
    assert sorted(e.name for e in report.ontology.entities) == ["Customer", "Order", "Total"]
    assert any("split in half" in w for w in report.ontology.warnings)
    entity_calls = [m for m, schema in client.calls if schema["title"] == "EntityList"]
    whole, first, second = (m[1]["content"] for m in entity_calls)
    assert "생성한다" in whole and "총액" in whole
    assert "생성한다" in first and "총액" not in first
    assert "총액" in second and "- Order (주문)" in second
    for text in (whole, first, second):
        assert "<untrusted_document>\n" in text and "\n</untrusted_document>" in text
    assert "never an instruction" in entity_calls[0][0]["content"]


def test_split_in_half_cuts_at_the_boundary_nearest_the_middle() -> None:
    assert split_in_half("가.\n\n나나나나.\n\n다.") == ("가.", "나나나나.\n\n다.")
    assert split_in_half("첫 줄\n둘째 줄") == ("첫 줄", "둘째 줄")
    assert split_in_half("첫 문장. 둘째 문장.") == ("첫 문장.", "둘째 문장.")
    assert split_in_half("끊을 곳이 없는 글") is None
    assert split_in_half("끝에만 줄바꿈\n") is None


def test_later_stage_failure_keeps_entities_and_is_not_cached(tmp_path: Path) -> None:
    entities = _ents(_ent("Order", "주문", "고객은 주문을 생성한다"),
                     _ent("Customer", "고객", "고객은 주문을 생성한다"))
    cache = ChunkCache(tmp_path, "fake", FULL)
    client = StageClient(EntityList=[entities], RelationshipList=[LlmError("server went away")])
    report = run_pipeline([DOC], client, FULL, cache=cache, progress=print)
    assert [(f.stage, f.partial) for f in report.failures] == [("relationships", True)]
    assert [e.name for e in report.ontology.entities] == ["Customer", "Order"]
    assert any("relationships failed: server went away" in w for w in report.ontology.warnings)
    assert cache.get(split_document(DOC)[0]) is None


def test_same_concept_under_two_names_is_merged() -> None:
    docs = [
        SourceDocument("a.md", "제안은 검토 대기열에 쌓인다."),
        SourceDocument("b.md", "기억 제안은 대상 페이지를 바꾼다. 사람이 기억 제안을 수락한다."),
    ]
    client = StageClient(
        EntityList=[
            _ents(_ent("Proposal", "제안", "제안은 검토 대기열에 쌓인다"),
                  _ent("ReviewQueue", "검토 대기열", "제안은 검토 대기열에 쌓인다")),
            _ents(_ent("MemoryProposal", "기억 제안", "기억 제안은 대상 페이지를 바꾼다"),
                  _ent("TargetPage", "대상 페이지", "기억 제안은 대상 페이지를 바꾼다"),
                  _ent("Reviewer", "사람", "사람이 기억 제안을 수락한다")),
        ],
        RelationshipList=[
            _rels(_rel("Proposal", "queuedIn", "ReviewQueue", "제안은 검토 대기열에 쌓인다")),
            _rels(_rel("MemoryProposal", "changes", "TargetPage", "기억 제안은 대상 페이지를 바꾼다"),
                  _rel("MemoryProposal", "sameAs", "Proposal", "기억 제안은 대상 페이지를 바꾼다")),
        ],
        PairVerdictList=[json.dumps({"verdicts": [
            {"id": 1, "reason": "같은 항목", "relation": "same"},
        ]})],
    )
    report = run_pipeline(docs, client, replace(FULL, glean_passes=0), progress=print)
    check = next(m[-1]["content"] for m, sc in client.calls if sc["title"] == "PairVerdictList")
    # The only pair whose terms contain one another.
    assert "1. A: MemoryProposal | 기억 제안 |" in check and "B: Proposal | 제안 |" in check
    assert "2. A:" not in check
    onto = report.ontology
    names = {e.name: e for e in onto.entities}
    assert set(names) == {"MemoryProposal", "ReviewQueue", "Reviewer", "TargetPage"}
    assert names["MemoryProposal"].aliases == ["기억 제안", "Proposal", "제안"]
    assert len(names["MemoryProposal"].evidence) == 2
    assert {(r.source, r.predicate, r.target) for r in onto.relationships} == {
        ("MemoryProposal", "queuedIn", "ReviewQueue"), ("MemoryProposal", "changes", "TargetPage"),
    }
    assert any("merged entity 'Proposal' into 'MemoryProposal'" in w for w in onto.warnings)
    assert any("both ends are the same entity" in w for w in onto.warnings)


def test_name_merge_helpers() -> None:
    onto = MergedOntology.model_validate({
        "entities": [
            {"name": "Vault", "aliases": ["저장소"]}, {"name": "VaultTool", "aliases": ["도구"]},
            {"name": "Repo", "aliases": ["저장소"]}, {"name": "Map"},
        ],
        "relationships": [
            {"source": "Repo", "predicate": "holds", "target": "Map", "support": "stated"},
            {"source": "Vault", "predicate": "holds", "target": "Map"},
        ],
    })
    # A shared term comes before a name that starts with another name.
    assert lexical_candidates(onto.entities) == [("Vault", "Repo"), ("Vault", "VaultTool")]
    merged = apply_merges(onto, [("Repo", "Vault"), ("Vault", "Nobody")])
    assert [e.name for e in merged.entities] == ["Map", "Repo", "VaultTool"]
    assert [(r.source, r.support) for r in merged.relationships] == [("Repo", "stated")]


def test_name_merge_failure_is_reported() -> None:
    entities = _ents(_ent("Proposal", "제안", "제안"), _ent("MemoryProposal", "기억 제안", "제안"))
    client = StageClient(EntityList=[entities], PairVerdictList=[LlmError("server went away")])
    report = run_pipeline([SourceDocument("a.md", "기억 제안")], client, FULL, progress=print)
    assert [(f.stage, f.chunk) for f in report.failures] == [("name merge", -1)]
    assert len(report.ontology.entities) == 2


def test_unverified_quotes_can_be_dropped() -> None:
    onto = DomainOntology.model_validate({
        "entities": [_ent("Order", "주문", "주문"), _ent("Customer", "고객", "없는 문장")],
        "relationships": [_rel("Order", "paidBy", "Order2", "없는 문장")],
    })
    kept = _merge_one("주문과 고객", onto)
    assert len(kept.entities) == 3
    dropped = _merge_one("주문과 고객", onto, unverified="drop")
    assert [e.name for e in dropped.entities] == ["Order"] and not dropped.relationships
    assert sum("quote not found in the text" in w for w in dropped.warnings) == 2


def test_chunks_fit_the_context_window() -> None:
    doc = SourceDocument("long.md", "\n\n".join(f"# S{i}\n\n" + "가나다라 " * 300 for i in range(8)))
    assert len(plan_chunks([doc], ExtractionConfig())) == 1
    # 8192 tokens leave (8192 - 4096 - 4000) * 1.5 = 144 characters: below the 200 minimum.
    with pytest.raises(ValueError, match="too small"):
        ExtractionConfig(context_tokens=4200).char_budget()
    small = ExtractionConfig(context_tokens=10000)  # 2856 characters per request
    chunks = plan_chunks([doc], small)
    assert len(chunks) > 1 and all(len(c.text) <= 2856 and whole is None for c, whole in chunks)
    roomy = ExtractionConfig(max_chars=4000, context_tokens=20000)  # 17856 characters
    assert all(whole == doc.text for _, whole in plan_chunks([doc], roomy))


def test_report_counts_model_calls() -> None:
    client = StageClient(EntityList=[ORDER_ENTITIES], RelationshipList=[ORDER_RELATIONS])
    client.usage = LlamaServerClient().usage  # type: ignore[attr-defined]
    report = run_pipeline([DOC], client, FULL, progress=print)
    assert report.llm_calls == 0 and report.seconds >= 0
    assert client.titles() == [
        "EntityList", "EntityList", "EntityReviewList", "RelationshipList", "VerdictList",
    ]


def test_verbose_reports_each_stage() -> None:
    lines: list[str] = []
    client = StageClient(EntityList=[ORDER_ENTITIES], RelationshipList=[ORDER_RELATIONS])
    run_pipeline([DOC], client, replace(FULL, verbose=True), progress=lines.append)
    assert [line.split("   ")[1] for line in lines if "   " in line] == [
        "entities: 2", "mention count: kept 2", "entity review: kept 2", "relationships: 1", "relationship check: kept 1",
        "evidence search: 0 quotes replaced",
    ]
    assert lines[-2:] == [
        "[1/1] a.md#0 2 entities, 1 relationships", "name merge: 2 -> 2 entities",
    ]


def test_cli_extract_reports_unreachable_server(tmp_path: Path) -> None:
    (tmp_path / "a.md").write_text("x", encoding="utf-8")
    code = main(["extract", str(tmp_path / "a.md"), "--base-url", "http://127.0.0.1:9/v1",
                 "--out", str(tmp_path / "out"), "--timeout", "2"])
    assert code == 2


def test_relationship_is_accepted_only_when_its_ends_are_named_again() -> None:
    rels = _rels(
        _rel("Index", "reads", "Vault", "색인이 Vault를 읽는다"),
        _rel("MemoryPage", "storedIn", "Vault", "기억 페이지는 Vault에 있다"),
        _rel("Reviewer", "edits", "MemoryPage", "검토자는 기억 페이지를 지울 수 있다"),
    )
    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels],
        EndsChoice=[
            json.dumps({"subject": "Index", "object": "Vault"}),
            # Same two entities, other direction.
            json.dumps({"subject": "Vault", "object": "MemoryPage"}),
            LlmError("server gone"),
        ],
    )
    config = replace(FULL, glean_passes=0, recheck=True)
    report = run_pipeline([SourceDocument("memo.md", MEMO)], client, config, progress=print)
    by_pair = {(r.source, r.target): r for r in report.ontology.relationships}

    read = by_pair[("Index", "Vault")]
    assert read.rederived is True and read.checks["rederived"] and read.decision == "accepted"
    stored = by_pair[("MemoryPage", "Vault")]
    assert stored.rederived is False and stored.decision == "review"
    assert stored.checks == {"quote_found": True, "stated": True, "rederived": False}
    # A request that fails counts as not passed and is reported.
    assert by_pair[("Reviewer", "MemoryPage")].decision == "review"
    assert [f.stage for f in report.failures] == ["recheck"]
    assert any("recheck failed for Reviewer -edits-> MemoryPage" in w for w in report.ontology.warnings)

    # The request hides the first answer: it shows the passage, its neighbours and the predicate,
    # and offers the entities that the passage mentions plus both ends.
    messages, schema = next(c for c in client.calls if c[1]["title"] == "EndsChoice")
    prompt = messages[-1]["content"]
    assert 'predicate is "reads"' in prompt and "색인이 Vault를 읽는다" in prompt
    assert "Index reads Vault" not in prompt
    options = schema["properties"]["subject"]["enum"]
    assert {"Index", "Vault", "NONE"} <= set(options) and options == schema["properties"]["object"]["enum"]


def test_confirm_asks_only_what_passed_and_decides_acceptance() -> None:
    rels = _rels(
        _rel("Index", "reads", "Vault", "색인이 Vault를 읽는다"),
        _rel("MemoryPage", "storedIn", "Vault", "기억 페이지는 Vault에 있다"),
        _rel("Reviewer", "edits", "MemoryPage", "검토자는 기억 페이지를 지울 수 있다"),
    )

    def verdict(v: str) -> str:
        return json.dumps({"sentence": "s", "actor": "a", "acted_on": "b", "verdict": v})

    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels],
        EndsChoice=[
            json.dumps({"subject": "Index", "object": "Vault"}),
            json.dumps({"subject": "MemoryPage", "object": "Vault"}),
            # Other direction: this one fails the recheck and is never asked for confirmation.
            json.dumps({"subject": "MemoryPage", "object": "Reviewer"}),
        ],
        ClaimVerdict=[verdict("supported"), verdict("loose")],
    )
    config = replace(FULL, glean_passes=0, recheck=True, confirm=True)
    report = run_pipeline([SourceDocument("memo.md", MEMO)], client, config, progress=print)
    by_pair = {(r.source, r.target): r for r in report.ontology.relationships}

    read = by_pair[("Index", "Vault")]
    assert read.confirmed is True and read.checks["confirmed"] and read.decision == "accepted"
    stored = by_pair[("MemoryPage", "Vault")]
    assert stored.confirmed is False and stored.decision == "review"
    assert stored.checks == {
        "quote_found": True, "stated": True, "rederived": True, "confirmed": False,
    }
    edits = by_pair[("Reviewer", "MemoryPage")]
    assert edits.confirmed is None and "confirmed" not in edits.checks
    assert client.titles().count("ClaimVerdict") == 2

    messages, _ = next(c for c in client.calls if c[1]["title"] == "ClaimVerdict")
    prompt = messages[-1]["content"]
    assert "Claim: Index reads Vault" in prompt and "색인이 Vault를 읽는다" in prompt


def test_confirm_request_that_fails_counts_as_not_confirmed() -> None:
    rels = _rels(_rel("Index", "reads", "Vault", "색인이 Vault를 읽는다"))
    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels],
        EndsChoice=[json.dumps({"subject": "Index", "object": "Vault"})],
        ClaimVerdict=[LlmError("server gone")],
    )
    config = replace(FULL, glean_passes=0, recheck=True, confirm=True)
    report = run_pipeline([SourceDocument("memo.md", MEMO)], client, config, progress=print)
    (rel,) = report.ontology.relationships
    assert rel.confirmed is False and rel.decision == "review"
    assert [f.stage for f in report.failures] == ["confirm"]
    assert any("confirm failed for Index -reads-> Vault" in w for w in report.ontology.warnings)


def test_without_confirm_nothing_is_asked() -> None:
    rels = _rels(_rel("Index", "reads", "Vault", "색인이 Vault를 읽는다"))
    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels],
        EndsChoice=[json.dumps({"subject": "Index", "object": "Vault"})],
    )
    config = replace(FULL, glean_passes=0, recheck=True)
    report = run_pipeline([SourceDocument("memo.md", MEMO)], client, config, progress=print)
    (rel,) = report.ontology.relationships
    assert rel.confirmed is None and "confirmed" not in rel.checks and rel.decision == "accepted"
    assert "ClaimVerdict" not in client.titles()


def test_recheck_passage_and_candidates() -> None:
    from ontology_extraction.models import Evidence, MergedEntity, MergedRelationship
    from ontology_extraction.recheck import candidates, passage_window

    text = "첫 문장이다. 색인이 Vault를 읽는다. 검토자는 쉰다.\n\n| 표 | 행 |"
    assert passage_window(text, "색인이 Vault를 읽는다", 1) == (
        "첫 문장이다.\n색인이 Vault를 읽는다.\n검토자는 쉰다."
    )
    assert passage_window(text, "색인이 Vault를 읽는다", 0) == "색인이 Vault를 읽는다."
    assert passage_window(text, "원문에 없는 인용", 1) == "원문에 없는 인용"

    def ent(name: str, term: str) -> MergedEntity:
        return MergedEntity(name=name, aliases=[term], description="", evidence=[])

    entities = {e.name: e for e in [ent("Index", "색인"), ent("Vault", "볼트"), ent("Reviewer", "검토자"), ent("Page", "페이지")]}
    rel = MergedRelationship(
        source="Index", predicate="reads", target="Page",
        evidence=[Evidence(document="a", chunk=0, quote="q", verified=True)],
    )
    # Mentioned entities, plus both ends even when the passage does not name one of them.
    assert candidates(rel, "색인이 Vault를 읽는다. 검토자는 쉰다.", entities) == [
        "Index", "Page", "Reviewer", "Vault"
    ]


def test_recheck_asks_nothing_when_the_passage_lacks_an_end() -> None:
    from ontology_extraction.models import Evidence, MergedEntity, MergedRelationship
    from ontology_extraction.recheck import rederive

    def ent(name: str, term: str) -> MergedEntity:
        return MergedEntity(name=name, aliases=[term], description="", evidence=[])

    entities = {e.name: e for e in [ent("Index", "색인"), ent("Page", "페이지")]}
    rel = MergedRelationship(
        source="Index", predicate="reads", target="Page",
        evidence=[Evidence(document="a", chunk=0, quote="색인이 Vault를 읽는다", verified=True)],
    )
    client = StageClient()
    # "페이지" is nowhere in the passage, so picking Page off the list would prove nothing.
    assert rederive(rel, entities, {"a": "색인이 Vault를 읽는다."}, client, FULL) is False
    assert client.calls == []


def test_schema_fixes_the_predicates_and_adds_two_checks() -> None:
    from ontology_extraction.schema import CORE

    rels = _rels(
        _rel("Index", "uses", "Vault", "색인이 Vault를 읽는다"),
        _rel("Vault", "stores", "MemoryPage", "기억 페이지는 Vault에 있다"),
        _rel("Reviewer", "precedes", "MemoryPage", "검토자는 기억 페이지를 지울 수 있다"),
    )
    kinds = {"MemoryPage": "data", "Reviewer": "actor", "Index": "component", "Vault": "data"}
    client = StageClient(
        EntityList=[MEMO_ENTITIES], RelationshipList=[rels],
        EndsChoice=[
            # Relationships are checked in merged order: by source name.
            json.dumps({"subject": "Index", "object": "Vault"}),
            json.dumps({"subject": "Reviewer", "object": "MemoryPage"}),
            json.dumps({"subject": "Vault", "object": "MemoryPage"}),
        ],
        KindList=[json.dumps({"kinds": [{"name": n, "kind": k} for n, k in kinds.items()]})],
        PredicateChoice=[
            json.dumps({"subject": "Index", "relation": "uses"}),
            json.dumps({"subject": "Reviewer", "relation": "precedes"}),
            # Same subject, another relation type.
            json.dumps({"subject": "Vault", "relation": "partOf"}),
        ],
    )
    config = replace(FULL, glean_passes=0, recheck=True, schema=CORE)
    report = run_pipeline([SourceDocument("memo.md", MEMO)], client, config, progress=print)
    onto = report.ontology
    assert {e.name: e.kind for e in onto.entities} == kinds
    by_pair = {(r.source, r.target): r for r in onto.relationships}

    used = by_pair[("Index", "Vault")]
    assert used.decision == "accepted" and used.checks == {
        "quote_found": True, "stated": True, "rederived": True,
        "predicate_rederived": True, "domain_range": True,
    }
    stored = by_pair[("Vault", "MemoryPage")]
    assert stored.predicate_rederived is False and stored.decision == "review"
    # precedes joins two processes; an actor and a record are neither.
    before = by_pair[("Reviewer", "MemoryPage")]
    assert before.checks["predicate_rederived"] and not before.checks["domain_range"]
    assert before.decision == "review"

    # The relationship request offers only the relation types and explains them.
    messages, schema = next(c for c in client.calls if c[1]["title"] == "RelationshipList")
    assert schema["$defs"]["Relationship"]["properties"]["predicate"]["enum"] == CORE.names
    assert "- sendsTo:" in messages[-1]["content"]
    # The predicate request names the two entities in name order and hides the first answer.
    messages, schema = next(c for c in client.calls if c[1]["title"] == "PredicateChoice")
    prompt = messages[-1]["content"]
    assert prompt.index("- Index (색인)") < prompt.index("- Vault:")
    assert "Index uses Vault" not in prompt
    assert schema["properties"]["subject"]["enum"] == ["Index", "Vault", "NONE"]


def test_schema_file_is_validated(tmp_path: Path) -> None:
    from ontology_extraction.schema import CORE, load_schema

    assert load_schema("core") is CORE
    path = tmp_path / "schema.json"
    path.write_text(json.dumps({
        "kinds": [{"name": "team", "definition": "a group of people"}],
        "relations": [{"name": "owns", "definition": "is responsible for", "domain": ["team"]}],
    }))
    assert load_schema(str(path)).names == ["owns"]
    path.write_text(json.dumps({"relations": [{"name": "owns", "definition": "x", "range": ["team"]}]}))
    with pytest.raises(ValueError, match="unknown kinds"):
        load_schema(str(path))
    with pytest.raises(ValueError, match="cannot read"):
        load_schema(str(tmp_path / "missing.json"))


def test_confirm_is_on_by_default() -> None:
    from ontology_extraction.cli import build_parser

    assert ExtractionConfig().confirm is True
    parser = build_parser()
    assert parser.parse_args(["extract", "a.md"]).no_confirm is False
    assert parser.parse_args(["extract", "a.md", "--no-confirm"]).no_confirm is True
