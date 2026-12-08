from __future__ import annotations

import json
from typing import Any

import pytest

from ontology_extraction import MergedOntology
from ontology_extraction.cli import main
from ontology_extraction.models import Evidence, MergedEntity, MergedRelationship
from ontology_extraction.turtle import read_rdf, to_turtle

NAMESPACE = "https://example.org/onto#"


def _quote(text: str) -> list[Evidence]:
    return [Evidence(document="a.md", chunk=2, quote=text, verified=True)]


def _typed() -> MergedOntology:
    return MergedOntology(
        entities=[
            MergedEntity(name="국세청", kind="조직", aliases=["NTS"], decision="accepted"),
            MergedEntity(name="AI 기반 자동검사시스템", kind="제품", decision="accepted"),
            MergedEntity(name="세무서", kind="조직", decision="accepted"),
        ],
        relationships=[
            MergedRelationship(
                source="국세청", predicate="uses", target="AI 기반 자동검사시스템",
                factuality="asserted", decision="accepted", evidence=_quote("국세청은 시스템을 쓴다."),
            ),
            MergedRelationship(
                source="국세청", predicate="locatedIn", target="세무서",
                factuality="negated", decision="review", evidence=_quote("국세청은 세무서에 있지 않다."),
            ),
        ],
    )


def _read(tmp_path: Any, text: str, name: str = "file.ttl") -> MergedOntology:
    path = tmp_path / name
    path.write_text(text, encoding="utf-8")
    return read_rdf(path)


def test_typed_turtle_reads_back_as_it_was_written(tmp_path: Any) -> None:
    onto = _read(tmp_path, to_turtle(_typed(), NAMESPACE))
    by_name = {e.name: e for e in onto.entities}
    assert set(by_name) == {"국세청", "AI 기반 자동검사시스템", "세무서"}  # kinds are not entities
    assert by_name["국세청"].kind == "조직" and by_name["국세청"].aliases == ["NTS"]
    rels = {(r.source, r.predicate, r.target): r for r in onto.relationships}
    assert len(rels) == 2  # the asserted triple and its statement are one relationship
    used = rels[("국세청", "uses", "AI 기반 자동검사시스템")]
    assert (used.factuality, used.decision) == ("asserted", "accepted")
    assert [(ev.document, ev.chunk, ev.quote) for ev in used.evidence] == [("a.md", 2, "국세청은 시스템을 쓴다.")]
    denied = rels[("국세청", "locatedIn", "세무서")]
    assert (denied.factuality, denied.decision) == ("negated", "review")


def test_concepts_turtle_reads_back_as_classes_and_their_relationships(tmp_path: Any) -> None:
    written = MergedOntology(
        entities=[
            MergedEntity(name="Order", description="A purchase.", decision="accepted"),
            MergedEntity(name="Customer", decision="accepted"),
        ],
        relationships=[MergedRelationship(source="Customer", predicate="places", target="Order")],
    )
    onto = _read(tmp_path, to_turtle(written, NAMESPACE))
    assert {e.name: e.description for e in onto.entities} == {"Order": "A purchase.", "Customer": ""}
    assert [(r.source, r.predicate, r.target, r.decision) for r in onto.relationships] == [
        ("Customer", "places", "Order", "accepted")
    ]


OTHER = """
@prefix ex: <http://example.com/zoo#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .

ex:Animal a owl:Class ; rdfs:label "동물" .
ex:Cat a owl:Class ; rdfs:subClassOf ex:Animal ; skos:altLabel "고양이" .
ex:Keeper a owl:Class .
ex:Lonely a owl:Class ; rdfs:comment "No relationship." .
ex:feeds a owl:ObjectProperty ; rdfs:label "먹이를 준다" ; rdfs:domain ex:Keeper ; rdfs:range ex:Animal .
ex:tom a ex:Cat ; rdfs:label "Tom" ; ex:age 3 ; ex:friendOf ex:jerry .
ex:jerry a ex:Mouse .
ex:sees a owl:ObjectProperty ; rdfs:domain ex:Cat, ex:Keeper ; rdfs:range ex:Animal .
"""


def test_any_rdf_file_becomes_entities_and_relationships(tmp_path: Any) -> None:
    onto = _read(tmp_path, OTHER)
    by_name = {e.name: e for e in onto.entities}
    # Mouse is only ever a type, so it is a kind. Cat is a type too, but it has a relationship.
    assert set(by_name) == {"동물", "Cat", "Keeper", "Lonely", "Tom", "jerry"}
    assert by_name["Tom"].kind == "Cat" and by_name["jerry"].kind == "Mouse"
    assert by_name["Cat"].aliases == ["고양이"] and by_name["Lonely"].description == "No relationship."
    rels = {(r.source, r.predicate, r.target): r.decision for r in onto.relationships}
    assert rels == {
        ("Cat", "subClassOf", "동물"): "accepted",
        ("Keeper", "먹이를 준다", "동물"): "accepted",
        ("Tom", "friendOf", "jerry"): "accepted",
        ("Tom", "type", "Cat"): "accepted",  # Cat is an entity, so its instance is linked to it
        ("Cat", "sees", "동물"): "review",  # two domains: the file does not say which pair is meant
        ("Keeper", "sees", "동물"): "review",
    }
    assert all(r.factuality is None and not r.evidence for r in onto.relationships)
    assert len(onto.warnings) == 1


def test_view_opens_a_turtle_file(tmp_path: Any, capsys: Any) -> None:
    source = tmp_path / "zoo.ttl"
    source.write_text(OTHER, encoding="utf-8")
    assert main(["view", str(source)]) == 0
    page = (tmp_path / "zoo.html").read_text(encoding="utf-8")
    start = page.index('id="data">') + len('id="data">')
    data = json.loads(page[start : page.index("</script>", start)])
    assert len(data["entities"]) == 6 and len(data["relationships"]) == 6

    broken = tmp_path / "broken.ttl"
    broken.write_text("this is not turtle", encoding="utf-8")
    assert main(["view", str(broken)]) != 0


def test_other_rdf_formats_are_read_by_extension(tmp_path: Any) -> None:
    pytest.importorskip("rdflib")
    text = "<http://e.org/a> <http://e.org/knows> <http://e.org/b> .\n"
    onto = _read(tmp_path, text, "file.nt")
    assert [(r.source, r.predicate, r.target) for r in onto.relationships] == [("a", "knows", "b")]


def test_round_trip_keeps_each_quote_with_its_source_and_both_sides_of_a_conflict(tmp_path: Any) -> None:
    written = _typed()
    written.entities[2].decision = "review"
    used = written.relationships[0]
    used.evidence = [
        Evidence(document="z.md", chunk=3, quote="alpha", verified=True),
        Evidence(document="a.md", chunk=1, quote="zeta", verified=False),
    ]
    written.relationships.append(used.model_copy(update={"factuality": "negated", "evidence": []}))
    onto = _read(tmp_path, to_turtle(written, NAMESPACE))
    same_three = [r for r in onto.relationships if r.predicate == "uses"]
    assert sorted(r.factuality or "" for r in same_three) == ["asserted", "negated"]
    asserted = next(r for r in same_three if r.factuality == "asserted")
    assert [(ev.document, ev.chunk, ev.quote, ev.verified) for ev in asserted.evidence] == [
        ("a.md", 1, "zeta", False), ("z.md", 3, "alpha", True)
    ]
    assert {e.name: e.decision for e in onto.entities}["세무서"] == "review"


def test_typed_entities_without_relationships_keep_their_kinds(tmp_path: Any) -> None:
    written = _typed()
    written.relationships = []
    text = to_turtle(written, NAMESPACE)
    assert "onto:Kind_조직" in text
    assert {e.name: e.kind for e in _read(tmp_path, text).entities}["국세청"] == "조직"


ODD = """
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<http://a.org/Foo> <http://x.org/near> <http://b.org/Foo> .
<http://b.org/Foo> <http://x.org/near> <http://c.org/Foo> .
[] a rdf:Statement ; rdf:subject <http://a.org/Foo> ; rdf:object <http://c.org/Foo> .
[] a rdf:Statement ; rdf:subject <http://a.org/Foo> ; rdf:predicate <http://x.org/far> ;
   rdf:object <http://c.org/Foo> ; <http://x.org/decision> "maybe" ;
   <http://x.org/quote> "one", "two" ; <http://x.org/source> "a.md#1", "b.md#2" .
"""


def test_odd_rdf_is_read_without_made_up_names_or_sources(tmp_path: Any) -> None:
    onto = _read(tmp_path, ODD)
    assert sorted(e.name for e in onto.entities) == ["Foo", "Foo (Foo)", "http://c.org/Foo"]
    assert sorted(r.predicate for r in onto.relationships) == ["far", "near", "near"]  # no "None"
    far = next(r for r in onto.relationships if r.predicate == "far")
    assert far.decision == "review"  # a decision this package does not use
    # Two quotes and two sources on the statement itself: the file does not pair them.
    assert [(ev.document, ev.quote) for ev in far.evidence] == [("", "one"), ("", "two")]
