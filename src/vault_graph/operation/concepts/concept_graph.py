"""The concept graph of one Vault: dictionary concepts joined with what `onto` extracted from documents.

Nodes are concepts. A dictionary concept (``concept_dictionary``) is always a node, relations or not. A
concept `onto` found in a document becomes a node under the dictionary name when one of its names is a
dictionary term, and under its own name otherwise. Edges are the relations `onto` extracted, each with
the document and the quote that states it, plus ``samePage`` between the aliases of one Vault page.

Everything here is computed without a model: the summary (``report_lines``), a lookup by term
(``query_lines``), the shortest chain between two concepts (``path_lines``) and one concept with its
evidence (``explain_lines``). The stored part (``merge_extraction``) is plain JSON data, kept by an adapter.
"""

from __future__ import annotations

from collections import Counter, deque
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from vault_graph.operation.concepts.concept_dictionary import ConceptEntry, id_like_phrase, valid_concept

GRAPH_VERSION = 1
MAX_LISTED = 10
MAX_QUOTE_CHARS = 160
SAME_PAGE = "samePage"
"""Relation between two seed terms that are aliases of one Vault page. It needs no extraction."""


@dataclass
class ConceptNode:
    name: str
    aliases: list[str] = field(default_factory=list)
    description: str = ""
    kind: str | None = None
    page: str | None = None
    """Vault path of the dictionary page. None for a concept only `onto` found."""
    certified: bool = False
    documents: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class ConceptEdge:
    source: str
    predicate: str
    target: str
    document: str
    quote: str
    factuality: str | None = None


@dataclass
class ConceptGraph:
    nodes: dict[str, ConceptNode]
    edges: list[ConceptEdge]
    _terms: dict[str, str] = field(default_factory=dict)

    def find(self, term: str) -> ConceptNode | None:
        """The concept with this exact name or alias, without regard to case."""
        name = self._terms.get(term.strip().casefold())
        return self.nodes.get(name) if name is not None else None

    def search(self, term: str) -> list[ConceptNode]:
        """The exact match first, then every concept one of whose names contains the term."""
        key = term.strip().casefold()
        if not key:
            return []
        exact = self.find(term)
        found = [exact] if exact is not None else []
        for text, name in sorted(self._terms.items()):
            node = self.nodes[name]
            if key in text and node not in found:
                found.append(node)
        return found

    def edges_of(self, name: str) -> list[ConceptEdge]:
        return [edge for edge in self.edges if name in (edge.source, edge.target)]

    def neighbours(self, name: str) -> list[str]:
        seen: dict[str, None] = {}
        for edge in self.edges_of(name):
            seen.setdefault(edge.target if edge.source == name else edge.source)
        return list(seen)


def empty_extraction() -> dict[str, Any]:
    return {"version": GRAPH_VERSION, "documents": {}, "nodes": [], "edges": []}


def merge_extraction(
    stored: Mapping[str, Any],
    ontology: Mapping[str, Any],
    *,
    extracted_at: str,
    model: str,
    include_review: bool = False,
) -> dict[str, Any]:
    """The stored extraction with one `onto` result added.

    ``ontology`` is `onto`'s ``ontology.json`` (entities and relationships with evidence). Only items `onto`
    decided to accept are kept, unless ``include_review``. A document extracted again replaces what it gave
    before: its old edges go, and a node no document mentions any more goes with them.
    """
    entities = [item for item in _items(ontology.get("entities")) if _kept(item, include_review)]
    relationships = [item for item in _items(ontology.get("relationships")) if _kept(item, include_review)]
    documents = {document for item in (*entities, *relationships) for document in _documents(item)}
    nodes: dict[str, dict[str, Any]] = {}
    for old in _items(stored.get("nodes")):
        remaining = [document for document in _strings(old.get("documents")) if document not in documents]
        if remaining:
            nodes[str(old.get("name"))] = {**old, "documents": remaining}
    edges = [edge for edge in _items(stored.get("edges")) if edge.get("document") not in documents]
    for entity in entities:
        name = str(entity.get("name") or "").strip()
        if not name:
            continue
        node = nodes.setdefault(name, {"name": name, "aliases": [], "description": "", "kind": None, "documents": []})
        node["aliases"] = _unique([*_strings(node.get("aliases")), *_strings(entity.get("aliases"))], skip=name)
        node["description"] = node.get("description") or str(entity.get("description") or "")
        node["kind"] = node.get("kind") or entity.get("kind")
        node["documents"] = _unique([*_strings(node.get("documents")), *_documents(entity)])
    for relationship in relationships:
        source, target = str(relationship.get("source") or ""), str(relationship.get("target") or "")
        predicate = str(relationship.get("predicate") or "")
        if not source or not target or not predicate:
            continue
        for evidence in _items(relationship.get("evidence"))[:1] or [{}]:
            edges.append(
                {
                    "source": source,
                    "predicate": predicate,
                    "target": target,
                    "document": str(evidence.get("document") or ""),
                    "quote": str(evidence.get("quote") or ""),
                    "factuality": relationship.get("factuality"),
                }
            )
    listed = dict(_mapping(stored.get("documents")))
    for document in sorted(documents):
        listed[document] = {"extracted_at": extracted_at, "model": model}
    return {
        "version": GRAPH_VERSION,
        "documents": listed,
        "nodes": sorted(nodes.values(), key=lambda node: str(node["name"]).casefold()),
        "edges": edges,
    }


def build_graph(dictionary: Sequence[ConceptEntry], extraction: Mapping[str, Any]) -> ConceptGraph:
    """Dictionary concepts and extracted concepts as one graph. A dictionary name wins over an extracted one."""
    nodes: dict[str, ConceptNode] = {}
    terms: dict[str, str] = {}
    for entry in dictionary:
        node = nodes.get(entry.name)
        if node is None:
            node = nodes[entry.name] = ConceptNode(name=entry.name, page=entry.path, certified=entry.certified)
        node.aliases = _unique([*node.aliases, *entry.aliases], skip=entry.name)
        for term in (entry.name, *entry.aliases):
            terms.setdefault(term.casefold(), entry.name)
    renamed: dict[str, str] = {}
    for raw in _items(extraction.get("nodes")):
        name = str(raw.get("name") or "").strip()
        if not name:
            continue
        names = [name, *_strings(raw.get("aliases"))]
        known = next((terms[text.casefold()] for text in names if text.casefold() in terms), None)
        target = known or name
        renamed[name] = target
        node = nodes.get(target)
        if node is None:
            node = nodes[target] = ConceptNode(name=target)
        node.aliases = _unique([*node.aliases, *names], skip=target)
        node.description = node.description or str(raw.get("description") or "")
        kind = raw.get("kind")
        node.kind = node.kind or (kind if isinstance(kind, str) else None)
        node.documents = _unique([*node.documents, *_strings(raw.get("documents"))])
        for text in names:
            terms.setdefault(text.casefold(), target)
    edges: list[ConceptEdge] = []
    seen: set[tuple[str, str, str, str]] = set()
    # Seeds are the aliases of one page that is not a concept page. They name the same page, so they are joined.
    first_seed: dict[str, str] = {}
    for entry in dictionary:
        if entry.certified:
            continue
        first = first_seed.setdefault(entry.path, entry.name)
        if first != entry.name:
            seen.add((first, SAME_PAGE, entry.name, entry.path))
            edges.append(ConceptEdge(first, SAME_PAGE, entry.name, entry.path, ""))
    for raw in _items(extraction.get("edges")):
        source = _resolve(str(raw.get("source") or ""), renamed, terms)
        target = _resolve(str(raw.get("target") or ""), renamed, terms)
        predicate = str(raw.get("predicate") or "")
        document = str(raw.get("document") or "")
        key = (source, predicate, target, document)
        if not source or not target or source == target or key in seen:
            continue
        seen.add(key)
        for name in (source, target):
            if name not in nodes:
                nodes[name] = ConceptNode(name=name)
                terms.setdefault(name.casefold(), name)
        factuality = raw.get("factuality")
        edges.append(
            ConceptEdge(
                source=source,
                predicate=predicate,
                target=target,
                document=document,
                quote=str(raw.get("quote") or ""),
                factuality=factuality if isinstance(factuality, str) else None,
            )
        )
    return ConceptGraph(nodes=nodes, edges=edges, _terms=terms)


def unknown_concepts(dictionary: Sequence[ConceptEntry], ontology: Mapping[str, Any]) -> list[tuple[str, str, str]]:
    """Accepted entities of one `onto` result that no dictionary term names, as (name, document, example).

    These are the candidates for new dictionary concepts. Names that are not valid concept terms or that look
    like ids are left out, the same rule the session fact extractor follows.
    """
    known = {term.casefold() for entry in dictionary for term in (entry.name, *entry.aliases)}
    found: list[tuple[str, str, str]] = []
    for entity in _items(ontology.get("entities")):
        if not _kept(entity, include_review=False):
            continue
        name = str(entity.get("name") or "").strip()
        names = [name, *_strings(entity.get("aliases"))]
        if not valid_concept(name) or id_like_phrase(name) or any(text.casefold() in known for text in names):
            continue
        evidence = _items(entity.get("evidence"))
        document = str(evidence[0].get("document") or "") if evidence else ""
        example = str(entity.get("description") or "") or (str(evidence[0].get("quote") or "") if evidence else "")
        if document:
            found.append((name, document, " ".join(example.split())))
    return found


def report_lines(graph: ConceptGraph, extraction: Mapping[str, Any]) -> list[str]:
    """What the graph holds and where it is thin, as printable lines."""
    nodes = list(graph.nodes.values())
    in_dictionary = [node for node in nodes if node.page is not None]
    extracted_only = [node for node in nodes if node.page is None]
    degree = Counter[str]()
    for edge in graph.edges:
        degree[edge.source] += 1
        degree[edge.target] += 1
    components = _components(graph)
    connected = [component for component in components if len(component) > 1]
    lines = [
        f"concepts: {len(nodes)} (dictionary {len(in_dictionary)}, only in documents {len(extracted_only)})",
        f"relations: {len(graph.edges)}",
        f"documents extracted: {len(_mapping(extraction.get('documents')))}",
        f"groups: {len(connected)} connected, largest {max((len(c) for c in connected), default=0)} concepts",
    ]
    if degree:
        lines.append("most connected:")
        lines += [f"  {name} ({count})" for name, count in degree.most_common(MAX_LISTED)]
    predicates = Counter(edge.predicate for edge in graph.edges)
    if predicates:
        lines.append("relation types: " + ", ".join(f"{name} {count}" for name, count in predicates.most_common(8)))
    lonely = sorted(node.name for node in in_dictionary if not degree[node.name])
    if lonely:
        lines.append(f"dictionary concepts with no relation yet: {len(lonely)}")
        lines += [f"  {name}" for name in lonely[:MAX_LISTED]]
    candidates = sorted(extracted_only, key=lambda node: (-degree[node.name], node.name.casefold()))
    if candidates:
        lines.append(f"concepts only in documents (candidates for the dictionary): {len(candidates)}")
        lines += [f"  {node.name} ({degree[node.name]})" for node in candidates[:MAX_LISTED]]
    bridges = _bridges(graph, degree)
    if bridges:
        lines.append("concepts that join otherwise separate groups:")
        lines += [f"  {name}" for name in bridges[:MAX_LISTED]]
    return lines


def query_lines(graph: ConceptGraph, term: str) -> list[str]:
    """Concepts whose name contains the term, each with its page and its relations."""
    found = graph.search(term)
    if not found:
        return [f"no concept matches {term!r}"]
    lines: list[str] = []
    for node in found[:MAX_LISTED]:
        lines.append(_node_line(node))
        lines += [f"  {_edge_text(edge)}" for edge in graph.edges_of(node.name)[:MAX_LISTED]]
    if len(found) > MAX_LISTED:
        lines.append(f"{len(found) - MAX_LISTED} more match; use a longer term")
    return lines


def path_lines(graph: ConceptGraph, start: str, end: str) -> list[str]:
    """The shortest chain of relations between two concepts, direction ignored."""
    first, last = graph.find(start), graph.find(end)
    for term, node in ((start, first), (end, last)):
        if node is None:
            return [f"no concept is named {term!r}; try `vg concepts query`"]
    assert first is not None and last is not None
    if first.name == last.name:
        return [f"{first.name}: the two names are the same concept"]
    previous: dict[str, tuple[str, ConceptEdge]] = {}
    queue = deque([first.name])
    seen = {first.name}
    while queue:
        current = queue.popleft()
        if current == last.name:
            break
        for edge in graph.edges_of(current):
            other = edge.target if edge.source == current else edge.source
            if other not in seen:
                seen.add(other)
                previous[other] = (current, edge)
                queue.append(other)
    if last.name not in previous:
        return [f"no chain of relations joins {first.name} and {last.name}"]
    steps: list[ConceptEdge] = []
    current = last.name
    while current != first.name:
        current, edge = previous[current]
        steps.append(edge)
    lines = [f"{first.name} -> {last.name}: {len(steps)} step(s)"]
    lines += [f"  {_edge_text(edge)}" for edge in reversed(steps)]
    return lines


def explain_lines(graph: ConceptGraph, term: str) -> list[str]:
    """One concept in full: names, page, description, and every relation with the quote that states it."""
    node = graph.find(term)
    if node is None:
        close = [found.name for found in graph.search(term)[:5]]
        hint = f"; close names: {', '.join(close)}" if close else ""
        return [f"no concept is named {term!r}{hint}"]
    lines = [f"name: {node.name}"]
    if node.aliases:
        lines.append(f"also called: {', '.join(node.aliases)}")
    lines.append(f"dictionary page: {node.page}" if node.page else "dictionary page: none (found only in documents)")
    if node.kind:
        lines.append(f"kind: {node.kind}")
    if node.description:
        lines.append(f"description: {node.description}")
    if node.documents:
        lines.append(f"documents: {', '.join(node.documents)}")
    edges = graph.edges_of(node.name)
    lines.append(f"relations: {len(edges)}")
    for edge in edges:
        lines.append(f"  {_edge_text(edge)}")
        if edge.quote:
            lines.append(f'    "{_short(edge.quote)}"')
    return lines


def _node_line(node: ConceptNode) -> str:
    names = f" (also: {', '.join(node.aliases)})" if node.aliases else ""
    return f"{node.name}{names} [{node.page or 'only in documents'}]"


def _edge_text(edge: ConceptEdge) -> str:
    mark = f" [{edge.factuality}]" if edge.factuality and edge.factuality != "asserted" else ""
    where = f" ({edge.document})" if edge.document else ""
    return f"{edge.source} -{edge.predicate}-> {edge.target}{mark}{where}"


def _short(text: str) -> str:
    flat = " ".join(text.split())
    return flat if len(flat) <= MAX_QUOTE_CHARS else flat[: MAX_QUOTE_CHARS - 1].rstrip() + "…"


def _components(graph: ConceptGraph, without: str | None = None) -> list[set[str]]:
    seen: set[str] = set()
    components: list[set[str]] = []
    for name in graph.nodes:
        if name in seen or name == without:
            continue
        component = {name}
        queue = deque([name])
        while queue:
            for other in graph.neighbours(queue.popleft()):
                if other not in component and other != without:
                    component.add(other)
                    queue.append(other)
        seen |= component
        components.append(component)
    return components


def _bridges(graph: ConceptGraph, degree: Mapping[str, int]) -> list[str]:
    """Concepts whose removal splits a group in two, most connected first."""
    base = sum(1 for component in _components(graph) if len(component) > 1)
    found = []
    for name in graph.nodes:
        if degree.get(name, 0) < 2:
            continue
        parts = sum(1 for component in _components(graph, without=name) if len(component) > 1)
        if parts > base:
            found.append(name)
    return sorted(found, key=lambda name: (-degree.get(name, 0), name.casefold()))


def _resolve(name: str, renamed: Mapping[str, str], terms: Mapping[str, str]) -> str:
    return renamed.get(name) or terms.get(name.casefold()) or name


def _kept(item: Mapping[str, Any], include_review: bool) -> bool:
    return include_review or item.get("decision") == "accepted"


def _documents(item: Mapping[str, Any]) -> list[str]:
    return _unique(str(evidence.get("document") or "") for evidence in _items(item.get("evidence")))


def _items(value: object) -> list[Mapping[str, Any]]:
    return [item for item in value if isinstance(item, Mapping)] if isinstance(value, list) else []


def _mapping(value: object) -> Mapping[str, Any]:
    return value if isinstance(value, Mapping) else {}


def _strings(value: object) -> list[str]:
    return [item for item in value if isinstance(item, str) and item] if isinstance(value, list) else []


def _unique(values: Iterable[str], *, skip: str | None = None) -> list[str]:
    seen = {skip.casefold()} if skip else set()
    kept: list[str] = []
    for value in values:
        if value and value.casefold() not in seen:
            seen.add(value.casefold())
            kept.append(value)
    return kept


__all__ = [
    "ConceptEdge",
    "ConceptGraph",
    "ConceptNode",
    "build_graph",
    "empty_extraction",
    "explain_lines",
    "merge_extraction",
    "path_lines",
    "query_lines",
    "report_lines",
    "unknown_concepts",
]
