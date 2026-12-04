"""`recall` and `trace` with ``concept`` return one concept: its pages, replaced pages and neighbours."""

from __future__ import annotations

from pathlib import Path
from typing import Any, cast

import pytest

from tests.test_concept_links import vault
from tests.test_mcp_tools import fake_factory, fake_services
from vault_graph.context.pack.recall import memory_item_id
from vault_graph.interface.composition.adapters.onto_cli import ConceptGraphStore
from vault_graph.interface.mcp.mcp_errors import McpProtocolError
from vault_graph.interface.mcp.mcp_tools import (
    DecisionTraceInput,
    McpToolRegistry,
    SummarizeProjectMemoryInput,
    parse_decision_trace_input,
    parse_summarize_project_memory_input,
)
from vault_graph.operation.concepts.concept_graph import empty_extraction


def _registry(tmp_path: Path) -> McpToolRegistry:
    services = fake_services(tmp_path)
    root = services.catalog.resolve("main").root_path
    assert vault(tmp_path) == root
    store = ConceptGraphStore(tmp_path / "graph-home")
    store.write(
        root,
        {
            **empty_extraction(),
            "nodes": [
                {"name": "배포 절차", "aliases": [], "description": "", "kind": None, "documents": ["spec.md"]},
                {"name": "스테이징 서버", "aliases": [], "description": "", "kind": None, "documents": ["spec.md"]},
            ],
            "edges": [
                {
                    "source": "배포 절차",
                    "predicate": "uses",
                    "target": "스테이징 서버",
                    "document": "spec.md",
                    "quote": "배포 절차는 스테이징 서버를 거친다.",
                    "factuality": None,
                }
            ],
        },
    )
    factory = fake_factory()
    cast(Any, factory).open_concept_graph_store = lambda: store
    return McpToolRegistry(services=services, service_factory=cast(Any, factory))


def test_recall_with_a_concept_alias_returns_current_and_replaced_pages_and_neighbours(tmp_path: Path) -> None:
    registry = _registry(tmp_path)

    payload = registry.summarize_project_memory(SummarizeProjectMemoryInput(concept="릴리스 절차")).payload
    found = cast(Any, payload)["found"]

    assert len(found) == 1
    concept = found[0]
    assert (concept["name"], concept["aliases"], concept["certified"]) == ("배포 절차", ["릴리스 절차"], True)
    assert [page["path"] for page in concept["current"]] == ["wiki/decisions/tag.md", "wiki/decisions/friday.md"]
    assert concept["current"][0]["id"] == memory_item_id("main", "wiki/decisions/tag.md")
    assert [page["path"] for page in concept["superseded"]] == ["wiki/decisions/old.md"]
    assert [(item["name"], item["approved"]) for item in concept["neighbours"]] == [
        ("롤백 절차", True),
        ("스테이징 서버", False),
    ]
    assert concept["neighbours"][1]["relations"][0]["quote"] == "배포 절차는 스테이징 서버를 거친다."
    assert concept["graph"]["approved_relations"] == 1 and concept["graph"]["extracted_relations"] == 1


def test_trace_with_two_concepts_returns_the_chain_between_them(tmp_path: Path) -> None:
    registry = _registry(tmp_path)

    request = parse_decision_trace_input(decision_or_topic="", concept="배포 절차", to_concept="스테이징 서버")
    payload = registry.get_decision_trace(request).payload
    chain = cast(Any, payload)["found"][0]["chain"]

    assert chain[0] == "배포 절차 -> 스테이징 서버: 1 step(s)"
    assert "uses" in chain[1]


def test_an_unknown_concept_returns_close_names_and_no_error(tmp_path: Path) -> None:
    registry = _registry(tmp_path)

    payload = registry.summarize_project_memory(SummarizeProjectMemoryInput(concept="절차")).payload
    data = cast(Any, payload)

    assert data["found"] == []
    assert "배포 절차" in data["close_names"] and "롤백 절차" in data["close_names"]


def test_concept_arguments_are_checked() -> None:
    assert parse_summarize_project_memory_input(concept=" 배포 절차 ").concept == "배포 절차"
    assert parse_decision_trace_input(decision_or_topic="x").concept is None
    with pytest.raises(McpProtocolError):
        parse_summarize_project_memory_input(concept="")
    with pytest.raises(McpProtocolError):
        parse_decision_trace_input(decision_or_topic="", concept=None)
    with pytest.raises(McpProtocolError):
        parse_decision_trace_input(decision_or_topic="x", to_concept="y")
    assert DecisionTraceInput(decision_or_topic="", concept="a").to_concept is None
