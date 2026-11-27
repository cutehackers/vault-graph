from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from ontology_extraction import (
    Chunk,
    ChunkCache,
    DomainOntology,
    ExtractionConfig,
    LlmError,
    SourceDocument,
    merge,
    run_pipeline,
    split_document,
    to_turtle,
)
from ontology_extraction.cli import main
from ontology_extraction.merge import name_key, normalize_predicate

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


def _ent(name: str, label: str, evidence: str, props: list[dict[str, str]] | None = None) -> dict[str, Any]:
    return {"evidence": evidence, "name": name, "label": label, "properties": props or []}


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
    report = run_pipeline([SourceDocument("prd.md", PRD)], client, progress=print)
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
    order = next(e for e in report.ontology.entities if e.name == "Order")
    assert order.aliases == ["주문"]


def test_sections_carry_whole_document_and_merge() -> None:
    client = FakeClient(ORDER_CHUNK + REFUND_CHUNK)
    report = run_pipeline(
        [SourceDocument("prd.md", PRD)], client, ExtractionConfig(max_chars=200), progress=print
    )
    assert report.chunks_total == 2
    assert "Focus excerpt (section: Refund)" in client.prompt(3)
    assert PRD.strip() in client.prompt(3)
    # The second chunk's first stage carries names found in the first chunk.
    assert "Order, Customer" in client.prompt(3)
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
    warned = _merge_one(text, onto)
    # Markdown symbols and spacing do not fail the quote check.
    assert all(ev.verified for e in warned.entities for ev in e.evidence)
    assert any("dropped self-relationship" in w for w in warned.warnings)
    assert {(r.source, r.target) for r in warned.relationships} == {
        ("RefundRequest", "Order"), ("Order", "RefundRequest")
    }
    assert any("kept relationship 'Order' -has->" in w for w in warned.warnings)
    dropped = _merge_one(text, onto, endpoint_check="drop")
    assert [r.predicate for r in dropped.relationships] == ["belongsTo"]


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
        [SourceDocument("a.md", "# 주문\n\n고객은 주문을 생성한다.")], client, progress=print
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
    cache = ChunkCache(tmp_path, "fake")
    run_pipeline([doc], FakeClient(ORDER_CHUNK), cache=cache, progress=print)
    second = FakeClient([])
    report = run_pipeline([doc], second, cache=cache, progress=print)
    assert report.chunks_cached == 1 and not second.calls
    assert len(report.ontology.entities) == 2
    # A different gleaning setting is a different cache entry.
    other = ChunkCache(tmp_path, "fake", ExtractionConfig(glean_passes=0))
    assert other.get(split_document(doc)[0]) is None


def test_turtle_export() -> None:
    pytest.importorskip("rdflib")
    report = run_pipeline(
        [SourceDocument("prd.md", PRD)], FakeClient(ORDER_CHUNK + REFUND_CHUNK),
        ExtractionConfig(max_chars=200), progress=print,
    )
    ttl = to_turtle(report.ontology, "https://example.org/onto#")
    assert "onto:Order a owl:Class" in ttl
    assert "onto:Order_totalAmount a owl:DatatypeProperty" in ttl
    assert "schema:domainIncludes onto:Order" in ttl


def test_cli_extract_reports_unreachable_server(tmp_path: Path) -> None:
    (tmp_path / "a.md").write_text("x", encoding="utf-8")
    code = main(["extract", str(tmp_path / "a.md"), "--base-url", "http://127.0.0.1:9/v1",
                 "--out", str(tmp_path / "out"), "--timeout", "2"])
    assert code == 2
