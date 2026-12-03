from __future__ import annotations

import json
from typing import Any

from ontology_extraction import SourceDocument, TypedConfig, run_typed, to_html, to_turtle
from ontology_extraction.cli import main
from ontology_extraction.llm import LlmError
from ontology_extraction.typed import (
    NOT_IN_LIST,
    RELATIONS,
    FoundEntity,
    PassageCache,
    candidates,
    find_entities,
    find_relations,
    kinds_fit,
)

TEXT = "국세청은 AI 기반 자동검사시스템을 도입했다. 이 시스템은 세무서에 설치되지 않는다."
ENTITIES = {
    "entities": [
        {"surfaces": ["국세청"], "kind": "조직"},
        {"surfaces": ["AI 기반 자동검사시스템", "시스템"], "kind": "사물"},
        {"surfaces": ["세무서"], "kind": "장소"},
        {"surfaces": ["기획재정부"], "kind": "조직"},
    ]
}
PAIRS = {"pairs": [{"a": "E1", "b": "E2", "sentence": 1}, {"a": "E3", "b": "E2", "sentence": 2}]}
NAMED = [
    {"a": "E1", "relation": "uses", "b": "E2", "factuality": "asserted"},
    {"a": "E2", "relation": "locatedIn", "b": "E3", "factuality": "negated"},
]


class FakeClient:
    model = "fake"

    def __init__(self, responses: list[Any]) -> None:
        self.responses = [r if isinstance(r, str) else json.dumps(r) for r in responses]
        self.calls: list[tuple[list[dict[str, str]], dict[str, Any]]] = []

    def complete_json(
        self, messages: list[dict[str, str]], schema: dict[str, Any], *, temperature: float,
        max_tokens: int,
    ) -> str:
        self.calls.append((messages, schema))
        if not self.responses:
            raise LlmError("no more responses")
        return self.responses.pop(0)


def test_entity_surface_missing_from_passage_is_dropped() -> None:
    found = find_entities(FakeClient([ENTITIES]), TEXT)
    assert [e.surfaces[0] for e in found] == ["국세청", "AI 기반 자동검사시스템", "세무서"]


def test_two_passes_name_each_pair_with_candidates_narrowed_by_kind() -> None:
    client = FakeClient([PAIRS, *NAMED])
    entities = {f"E{i}": FoundEntity(**e) for i, e in enumerate(ENTITIES["entities"][:3], 1)}
    relations, warnings = find_relations(client, "S1. ...\nS2. ...", entities)
    assert [(r.a, r.relation, r.b, r.sentence) for r in relations] == [
        ("E1", "uses", "E2", 1),
        ("E2", "locatedIn", "E3", 2),
    ]
    assert warnings == []
    offered = client.calls[1][1]["properties"]["relation"]["enum"]
    assert "familyOf" not in offered and "uses" in offered and NOT_IN_LIST in offered
    assert client.calls[1][1]["properties"]["a"]["enum"] == ["E1", "E2"]


def test_pair_answered_none_is_left_out() -> None:
    none = {"a": "E1", "relation": "none", "b": "E2", "factuality": "asserted"}
    entities = {f"E{i}": FoundEntity(**e) for i, e in enumerate(ENTITIES["entities"][:2], 1)}
    one_pair = {"pairs": PAIRS["pairs"][:1]}
    assert find_relations(FakeClient([one_pair, none]), "S1. ...", entities) == ([], [])


def test_one_pass_asks_once() -> None:
    client = FakeClient([{"relations": [{**NAMED[0], "sentence": 1}]}])
    entities = {f"E{i}": FoundEntity(**e) for i, e in enumerate(ENTITIES["entities"][:2], 1)}
    relations, _ = find_relations(client, "S1. ...", entities, TypedConfig(relation_passes=1))
    assert len(relations) == 1 and len(client.calls) == 1


def test_kind_limits() -> None:
    assert kinds_fit("memberOf", "사람", "조직")
    assert not kinds_fit("memberOf", "사물", "조직")
    assert kinds_fit("memberOf", "모름", "조직")
    assert set(candidates("개념", "개념")) < set(RELATIONS)


def test_run_merges_passages_into_ontology(tmp_path: Any) -> None:
    doc = SourceDocument("a.md", TEXT)
    config = TypedConfig()
    cache = PassageCache(tmp_path, "fake", config)
    report = run_typed([doc], FakeClient([ENTITIES, PAIRS, *NAMED]), config, cache, lambda _: None)
    onto = report.ontology
    assert [(e.name, e.kind, e.aliases) for e in onto.entities] == [
        ("국세청", "조직", []),
        ("AI 기반 자동검사시스템", "사물", ["시스템"]),
        ("세무서", "장소", []),
    ]
    uses, located = onto.relationships
    assert (uses.source, uses.predicate, uses.target) == ("국세청", "uses", "AI 기반 자동검사시스템")
    assert uses.decision == "accepted"
    assert uses.evidence[0].quote == "국세청은 AI 기반 자동검사시스템을 도입했다."
    assert located.factuality == "negated" and located.decision == "review"
    assert located.checks["sentence_names_both_ends"]
    assert report.failures == [] and report.relationships_accepted == 1
    turtle = to_turtle(onto, "https://example.org/onto#")
    assert "onto:국세청 a owl:NamedIndividual" in turtle and "onto:Kind_조직" in turtle
    assert "onto:uses onto:AI_기반_자동검사시스템" in turtle  # asserted: a plain triple
    assert "onto:locatedIn onto:세무서" not in turtle  # negated: only as a statement
    assert 'onto:factuality "negated"' in turtle

    again = run_typed([doc], FakeClient([]), config, cache, lambda _: None)
    assert again.chunks_cached == 1 and again.ontology == onto


def test_failed_relation_stage_keeps_entities() -> None:
    report = run_typed([SourceDocument("a.md", TEXT)], FakeClient([ENTITIES]), progress=lambda _: None)
    assert len(report.ontology.entities) == 3
    assert report.failures[0].stage == "relations" and report.failures[0].partial


def test_cli_typed_pipeline(tmp_path: Any, monkeypatch: Any) -> None:
    (tmp_path / "a.md").write_text(TEXT, encoding="utf-8")
    fake = FakeClient([ENTITIES, PAIRS, *NAMED])
    fake.list_models = lambda: ["fake"]  # type: ignore[attr-defined]
    fake.context_size = lambda: None  # type: ignore[attr-defined]
    monkeypatch.setattr("ontology_extraction.cli._client", lambda args, *_: fake)
    out = tmp_path / "out"
    code = main(["extract", str(tmp_path / "a.md"), "--out", str(out), "--pipeline", "typed",
                 "--format", "json"])
    assert code == 0
    saved = json.loads((out / "ontology.json").read_text(encoding="utf-8"))
    assert [r["predicate"] for r in saved["relationships"]] == ["uses", "locatedIn"]


def test_viewer_page_carries_the_ontology_and_loads_nothing(tmp_path: Any) -> None:
    doc = SourceDocument("a.md", TEXT + " </script><b>x</b> <!--<script>")
    onto = run_typed([doc], FakeClient([ENTITIES, PAIRS, *NAMED]), progress=lambda _: None).ontology
    page = to_html(onto, "데모 <1>")
    assert "<title>데모 &lt;1&gt;</title>" in page
    start = page.index('id="data">') + len('id="data">')
    payload = page[start : page.index("</script>", start)]
    assert "<" not in payload  # nothing in the data can end or reopen the script element
    data = json.loads(payload)
    assert data["title"] == "데모 <1>"
    assert "edit" not in data  # a page written as a file cannot be corrected
    assert 'id="space"' in page and "function setSpace(" in page  # the 2D and 3D switch
    assert [e["name"] for e in data["entities"]][:1] == ["국세청"]
    assert data["relationships"][1]["factuality"] == "negated"
    assert "http://" not in page and "https://" not in page.replace("https://example.org", "")

    source = tmp_path / "ontology.json"
    source.write_text(onto.model_dump_json(), encoding="utf-8")
    assert main(["view", str(source)]) == 0
    assert (tmp_path / "ontology.html").read_text(encoding="utf-8").startswith("<!doctype html>")
