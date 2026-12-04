"""The concept graph joins the dictionary with what `onto` extracted and answers without a model."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from typer.testing import CliRunner

from vault_graph.interface.cli import concept_commands
from vault_graph.interface.cli.main import app
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.interface.composition.adapters.onto_cli import ConceptGraphStore, OntoRun
from vault_graph.operation.concepts.concept_dictionary import ConceptEntry
from vault_graph.operation.concepts.concept_graph import (
    build_graph,
    empty_extraction,
    explain_lines,
    merge_extraction,
    path_lines,
    query_lines,
    report_lines,
    unknown_concepts,
)

runner = CliRunner()

DICTIONARY = (
    ConceptEntry(name="Source of Truth", aliases=("SoT",), path="wiki/concepts/source-of-truth.md", certified=True),
    ConceptEntry(name="배포 요일", aliases=(), path="wiki/decisions/deploy.md", certified=False),
    ConceptEntry(name="금요일 배포", aliases=(), path="wiki/decisions/deploy.md", certified=False),
)


def entity(name: str, document: str = "spec.md", *, decision: str = "accepted", **extra: Any) -> dict[str, Any]:
    return {
        "name": name,
        "aliases": [],
        "description": f"{name} 설명",
        "decision": decision,
        "evidence": [{"document": document, "chunk": 0, "quote": f"{name} 인용", "verified": True}],
        **extra,
    }


def relation(source: str, predicate: str, target: str, document: str = "spec.md", **extra: Any) -> dict[str, Any]:
    return {
        "source": source,
        "predicate": predicate,
        "target": target,
        "decision": "accepted",
        "evidence": [{"document": document, "chunk": 0, "quote": f"{source}는 {target}를 쓴다", "verified": True}],
        **extra,
    }


ONTOLOGY = {
    "entities": [
        entity("Vault"),
        entity("sot", aliases=["Source of Truth"]),
        entity("Graph Home"),
        entity("확인 필요", decision="review"),
        entity("PR-123"),
    ],
    "relationships": [
        relation("Vault", "isA", "sot"),
        relation("Graph Home", "basedOn", "Vault", factuality="planned"),
        relation("Vault", "uses", "확인 필요"),
        {**relation("Graph Home", "uses", "sot"), "decision": "review"},
    ],
}


def stored(ontology: dict[str, Any] = ONTOLOGY, base: dict[str, Any] | None = None) -> dict[str, Any]:
    return merge_extraction(base or empty_extraction(), ontology, extracted_at="2026-12-04T00:00:00+00:00", model="m")


def test_only_accepted_items_are_stored_and_a_review_end_never_appears() -> None:
    extraction = stored()

    assert [node["name"] for node in extraction["nodes"]] == ["Graph Home", "PR-123", "sot", "Vault"]
    assert [(edge["source"], edge["predicate"], edge["target"]) for edge in extraction["edges"]] == [
        ("Vault", "isA", "sot"),
        ("Graph Home", "basedOn", "Vault"),
        ("Vault", "uses", "확인 필요"),
    ]
    assert extraction["documents"] == {"spec.md": {"extracted_at": "2026-12-04T00:00:00+00:00", "model": "m"}}


def test_extracting_a_document_again_replaces_what_it_gave_before() -> None:
    first = stored()
    again = stored({"entities": [entity("Vault")], "relationships": []}, first)
    other = stored({"entities": [entity("Index", "other.md")], "relationships": []}, again)

    assert [node["name"] for node in again["nodes"]] == ["Vault"]
    assert again["edges"] == []
    assert [node["name"] for node in other["nodes"]] == ["Index", "Vault"]
    assert sorted(other["documents"]) == ["other.md", "spec.md"]


def test_extracted_concept_named_by_a_dictionary_term_becomes_the_dictionary_concept() -> None:
    graph = build_graph(DICTIONARY, stored())

    assert "sot" not in graph.nodes
    node = graph.find("SOT")
    assert node is not None and node.name == "Source of Truth" and node.page == "wiki/concepts/source-of-truth.md"
    assert ("Vault", "isA", "Source of Truth") in {(e.source, e.predicate, e.target) for e in graph.edges}
    assert graph.find("vault") is not None and graph.find("vault").page is None  # type: ignore[union-attr]


def test_aliases_of_one_page_are_joined_without_any_extraction() -> None:
    graph = build_graph(DICTIONARY, empty_extraction())

    assert [(edge.source, edge.predicate, edge.target) for edge in graph.edges] == [
        ("배포 요일", "samePage", "금요일 배포")
    ]
    assert path_lines(graph, "금요일 배포", "배포 요일")[0] == "금요일 배포 -> 배포 요일: 1 step(s)"


def test_unknown_concepts_skip_dictionary_terms_ids_and_review_items() -> None:
    assert unknown_concepts(DICTIONARY, ONTOLOGY) == [
        ("Vault", "spec.md", "Vault 설명"),
        ("Graph Home", "spec.md", "Graph Home 설명"),
    ]


def test_report_counts_and_names_gaps_and_candidates() -> None:
    extraction = stored()
    lines = report_lines(build_graph(DICTIONARY, extraction), extraction)

    assert lines[0] == "concepts: 7 (dictionary 3, only in documents 4)"
    assert "relations: 4" in lines
    assert "documents extracted: 1" in lines
    assert "  Vault (3)" in lines
    assert "concepts only in documents (candidates for the dictionary): 4" in lines
    assert "concepts that join otherwise separate groups:" not in lines


def test_query_path_and_explain_read_the_graph() -> None:
    graph = build_graph(DICTIONARY, stored())

    assert query_lines(graph, "truth")[0] == "Source of Truth (also: SoT) [wiki/concepts/source-of-truth.md]"
    assert query_lines(graph, "없는말") == ["no concept matches '없는말'"]
    assert path_lines(graph, "Graph Home", "SoT") == [
        "Graph Home -> Source of Truth: 2 step(s)",
        "  Graph Home -basedOn-> Vault [planned] (spec.md)",
        "  Vault -isA-> Source of Truth (spec.md)",
    ]
    assert path_lines(graph, "Graph Home", "배포 요일") == ["no chain of relations joins Graph Home and 배포 요일"]
    assert path_lines(graph, "nope", "Vault")[0].startswith("no concept is named 'nope'")
    explained = explain_lines(graph, "vault")
    assert explained[0] == "name: Vault"
    assert "dictionary page: none (found only in documents)" in explained
    assert "  Vault -isA-> Source of Truth (spec.md)" in explained
    assert '    "Vault는 sot를 쓴다"' in explained


class FakeOnto:
    def __init__(self, run: OntoRun) -> None:
        self.run = run
        self.calls: list[dict[str, Any]] = []

    def __call__(self) -> FakeOnto:
        return self

    def extract(self, paths: list[Path], out: Path, *, model: str | None, base_url: str | None) -> OntoRun:
        self.calls.append({"paths": paths, "out": out, "model": model, "base_url": base_url})
        return self.run


@pytest.fixture
def home(tmp_path: Path) -> tuple[Path, Path, Path]:
    vault = tmp_path / "vault"
    (vault / "wiki" / "concepts").mkdir(parents=True)
    (vault / "wiki" / "concepts" / "sot.md").write_text(
        "---\ntitle: Source of Truth\ntype: concept\nstatus: active\naliases: [SoT]\n---\n# Source of Truth\n",
        encoding="utf-8",
    )
    graph_home = tmp_path / "home"
    init = runner.invoke(app, ["init", "--vault", str(vault), "--graph-home", str(graph_home), "--vault-id", "main"])
    assert init.exit_code == 0, init.output
    document = tmp_path / "spec.md"
    document.write_text("# Spec\n\nVault는 Source of Truth다.\n", encoding="utf-8")
    return vault, graph_home, document


def test_extract_stores_the_graph_records_new_phrases_and_writes_nothing_to_the_vault(
    home: tuple[Path, Path, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    vault, graph_home, document = home
    fake = FakeOnto(OntoRun(ONTOLOGY, "gemma", ""))
    monkeypatch.setattr(concept_commands, "OntoCli", fake)
    before = sorted(str(path) for path in vault.rglob("*"))

    result = runner.invoke(
        app, ["concepts", "extract", str(document), "--vault", "main", "--graph-home", str(graph_home)]
    )

    assert result.exit_code == 0, result.output
    assert "concepts: extracted documents=1 concepts=5 relations=3 new_phrases=2" in result.output
    assert "vg concepts propose --vault main --min-parts 1" in result.output
    assert fake.calls[0]["paths"] == [document] and fake.calls[0]["model"] is None
    saved = json.loads(ConceptGraphStore(graph_home).path(vault).read_text(encoding="utf-8"))
    assert saved["documents"]["spec.md"]["model"] == "gemma"
    listed, warning = ConceptPhrases(concept_phrases_path(graph_home)).read(vault)
    assert warning is None
    assert sorted((item.phrase, item.parts) for item in listed) == [
        ("Graph Home", ("document:spec.md",)),
        ("Vault", ("document:spec.md",)),
    ]
    assert sorted(str(path) for path in vault.rglob("*")) == before

    explained = runner.invoke(app, ["concepts", "explain", "sot", "--vault", "main", "--graph-home", str(graph_home)])
    assert "name: Source of Truth" in explained.output and "Vault -isA-> Source of Truth (spec.md)" in explained.output
    for command in (["report"], ["query", "vault"], ["path", "Graph Home", "SoT"]):
        ran = runner.invoke(app, ["concepts", *command, "--vault", "main", "--graph-home", str(graph_home)])
        assert ran.exit_code == 0 and ran.output.strip(), ran.output


def test_failed_extraction_exits_1_and_keeps_the_stored_graph(
    home: tuple[Path, Path, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    vault, graph_home, document = home
    monkeypatch.setattr(concept_commands, "OntoCli", FakeOnto(OntoRun(None, "", "boom", "`onto extract` failed.")))

    result = runner.invoke(
        app, ["concepts", "extract", str(document), "--vault", "main", "--graph-home", str(graph_home)]
    )

    assert result.exit_code == 1
    assert "extraction failed. `onto extract` failed." in result.output and "boom" in result.output
    assert not ConceptGraphStore(graph_home).path(vault).exists()
