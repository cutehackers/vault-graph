from __future__ import annotations

import re
from pathlib import Path

import pytest

from ontology_extraction.evaluation import load_gold, score, summarize
from ontology_extraction.models import (
    Evidence,
    MergedEntity,
    MergedOntology,
    MergedRelationship,
)

GOLD_DIR = Path(__file__).resolve().parents[1] / "eval" / "gold"
GOLD_FILES = sorted(GOLD_DIR.glob("*.json"))


def _loose(text: str) -> str:
    return re.sub(r"[\W_]+", "", text).casefold()


@pytest.mark.parametrize("path", GOLD_FILES, ids=lambda p: p.stem)
def test_gold_files_are_consistent(path: Path) -> None:
    loaded = load_gold(path)  # checks alias clashes, endpoints, and that the document exists
    assert any(e.required for e in loaded.gold.entities)
    assert any(r.required for r in loaded.gold.relationships)
    text = _loose(loaded.text)
    for rel in loaded.gold.relationships:
        for part in rel.evidence.split("..."):
            assert _loose(part) in text, f"{rel.source}-{rel.target}: {part!r} not in document"


def _ev(quote: str) -> list[Evidence]:
    return [Evidence(document="d", chunk=0, quote=quote, verified=True)]


def test_score_counts_matches_duplicates_and_extras() -> None:
    loaded = load_gold(GOLD_DIR / "refund-prd.json")
    onto = MergedOntology(
        entities=[
            MergedEntity(name="고객", evidence=_ev("고객은 앱에서 주문을 생성하고")),
            MergedEntity(name="Customer"),  # duplicate of 고객
            MergedEntity(name="Order", aliases=["주문"]),
            MergedEntity(name="상담원"),
            MergedEntity(name="UI Button", evidence=_ev("not in the document")),
        ],
        relationships=[
            MergedRelationship(source="고객", predicate="creates", target="Order"),
            MergedRelationship(source="Order", predicate="ownedBy", target="Customer"),  # same pair
            MergedRelationship(source="Order", predicate="has", target="상담원"),  # not gold
        ],
    )
    s = score(onto, loaded)
    assert (s.entities_extracted, s.entities_matched, s.entities_duplicate) == (5, 3, 1)
    assert s.required_entities == 7 and s.required_entities_found == 3
    assert "UI Button" in s.extra_entities
    assert s.relationships_extracted == 2 and s.relationships_matched == 1
    assert s.relationships_duplicate == 1
    assert s.predicate_agreement == 1
    assert s.required_relationships == 6 and s.required_relationships_found == 1
    assert s.evidence_total == 2 and s.evidence_in_text == 1
    assert summarize([s, s])["entity_recall"]["mean"] == pytest.approx(3 / 7)


def test_alias_clash_is_rejected(tmp_path: Path) -> None:
    (tmp_path / "d.md").write_text("x", encoding="utf-8")
    (tmp_path / "g.json").write_text(
        '{"document": "d.md", "entities": [{"id": "A", "aliases": ["x"]}, {"id": "B", "aliases": ["X"]}],'
        ' "relationships": []}',
        encoding="utf-8",
    )
    with pytest.raises(ValueError, match="used by A and B"):
        load_gold(tmp_path / "g.json")


def test_relationship_ends_match_through_entity_aliases() -> None:
    loaded = load_gold(GOLD_DIR / "refund-prd.json")
    onto = MergedOntology(
        entities=[
            MergedEntity(name="Buyer", aliases=["고객"]),
            MergedEntity(name="Purchase", aliases=["주문"]),
        ],
        relationships=[MergedRelationship(source="Buyer", predicate="places", target="Purchase")],
    )
    s = score(onto, loaded)
    assert s.entities_matched == 2 and s.relationships_matched == 1


def test_corpus_gold_reads_every_document(tmp_path: Path) -> None:
    (tmp_path / "a.md").write_text("고객", encoding="utf-8")
    (tmp_path / "b.md").write_text("주문", encoding="utf-8")
    (tmp_path / "g.json").write_text(
        '{"documents": ["a.md", "b.md"], "entities": [{"id": "Customer", "aliases": ["고객"]}],'
        ' "relationships": []}',
        encoding="utf-8",
    )
    loaded = load_gold(tmp_path / "g.json")
    assert [p.name for p in loaded.document_paths] == ["a.md", "b.md"]
    assert loaded.texts == ["고객", "주문"]
