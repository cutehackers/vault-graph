"""One concept as recall and trace return it: its pages, older pages, neighbours and chains.

No model runs. The dictionary, the concept links and the extracted graph are read as they are.
A neighbour is ``approved`` when a concept page ties the two concepts, and not when only `onto` found
the relation in a document.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

from vault_graph.operation.concepts.concept_graph import ConceptEdge, ConceptGraph, path_lines
from vault_graph.operation.concepts.concept_links import BoundPage, ConceptLinks

MAX_VIEW_ITEMS = 20


def concept_view(graph: ConceptGraph, links: ConceptLinks, term: str) -> dict[str, Any] | None:
    """The concept named ``term`` (a name or an alias, case ignored), or None when no concept has that name."""
    node = graph.find(term)
    if node is None:
        return None
    bound = links.bound.get(node.name, ())
    approved = list(links.related.get(node.name, ()))
    neighbours: list[dict[str, Any]] = [{"name": name, "approved": True, "relations": []} for name in approved]
    by_name = {item["name"]: item for item in neighbours}
    for edge in graph.edges_of(node.name):
        other = edge.target if edge.source == node.name else edge.source
        item = by_name.get(other)
        if item is None:
            item = by_name[other] = {"name": other, "approved": False, "relations": []}
            neighbours.append(item)
        item["relations"].append(_edge(edge))
    return {
        "name": node.name,
        "aliases": list(node.aliases),
        "page": node.page,
        "certified": node.certified,
        "description": node.description,
        "documents": list(node.documents),
        "current": [_page(page) for page in bound if page.is_current][:MAX_VIEW_ITEMS],
        "superseded": [_page(page) for page in bound if not page.is_current][:MAX_VIEW_ITEMS],
        "neighbours": neighbours[:MAX_VIEW_ITEMS],
    }


def close_names(graph: ConceptGraph, term: str, limit: int = 5) -> list[str]:
    return [node.name for node in graph.search(term)[:limit]]


def concept_chain(graph: ConceptGraph, start: str, end: str) -> list[str]:
    """The shortest chain of extracted relations between two concepts as lines, direction ignored."""
    return path_lines(graph, start, end)


def graph_summary(graph: ConceptGraph, links: ConceptLinks) -> dict[str, int]:
    """Sizes of one Vault's concept graph, computed without a model."""
    return {
        "concepts": len(graph.nodes),
        "certified_concepts": sum(1 for node in graph.nodes.values() if node.certified),
        "extracted_relations": len(graph.edges),
        "approved_relations": sum(len(others) for others in links.related.values()) // 2,
        "concepts_with_pages_about_them": len(links.bound),
        "pages_about_a_concept": len({page.path for pages in links.bound.values() for page in pages}),
    }


def _page(page: BoundPage) -> dict[str, Any]:
    return {
        "path": page.path,
        "title": page.title,
        "type": page.type,
        "status": page.status,
        "memory_kind": page.memory_kind or None,
        "pinned": page.pinned,
        "updated": page.updated,
        "tied_by": page.how,
    }


def _edge(edge: ConceptEdge) -> dict[str, Any]:
    return {
        "source": edge.source,
        "predicate": edge.predicate,
        "target": edge.target,
        "document": edge.document,
        "quote": edge.quote,
    }


def repeated_corrections(links: ConceptLinks, *, minimum: int = 2) -> list[tuple[str, Sequence[BoundPage]]]:
    """Concepts with ``minimum`` or more current corrections or rules about them and none of them pinned.

    The same correction made again about one concept is the product's failure signal. Newest page first.
    """
    found: list[tuple[str, Sequence[BoundPage]]] = []
    for name in sorted(links.bound):
        pages = [page for page in links.bound[name] if page.is_current and page.is_correction]
        if len(pages) >= minimum and not any(page.pinned for page in pages):
            found.append((name, sorted(pages, key=lambda page: (page.updated, page.path), reverse=True)))
    return found


__all__ = ["MAX_VIEW_ITEMS", "close_names", "concept_chain", "concept_view", "graph_summary", "repeated_corrections"]
