"""Which pages are about which concept, and which concepts a person tied together.

The concept dictionary names concepts. This module adds the two kinds of lines recall follows:

- A page is *about* a concept when the page says so. In order of strength: the concept is one of the
  page's own aliases (``alias``), the page lists it in its ``concepts`` field (``field``), the page links
  to the concept page (``link``), or the page title, summary or body names the concept (``mention``).
  A body mention counts only for a concept page's own names, and needs a term of ``STRONG_TERM_CHARS``
  characters or one with a space. A seed alias such as ``hook`` is too common a word to tie a page by its body.
- Two concepts are *related* when a concept page names the other in its ``related`` field or links to it.
  Concept pages change only through the Vault's review, so a person approved every such line. Relations
  `onto` extracted are not followed until a person accepts them into ``related``.

Everything is read from the Vault's ``wiki/**/*.md`` pages. Nothing is written.
"""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from vault_graph.operation.concepts.concept_dictionary import ConceptEntry
from vault_graph.operation.scope.term_match import matched_terms
from vault_graph.operation.scope.vault_frontmatter import parse_vault_frontmatter, split_frontmatter

STRONG_TERM_CHARS = 4
_CONCEPT_TYPE = "concept"
_SKIPPED_TYPES = frozenset({"index", "log", "map", "overview"})
_NOT_CURRENT_STATUSES = frozenset({"deprecated", "retired", "superseded", "rejected"})
_CORRECTION_KINDS = frozenset({"correction", "rule"})
_WIKILINK = re.compile(r"\[\[([^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]")
_HOW_ORDER = {"alias": 0, "field": 1, "link": 2, "mention": 3}


@dataclass(frozen=True)
class BoundPage:
    """One page that is about a concept."""

    path: str
    title: str
    type: str
    status: str
    memory_kind: str
    pinned: bool
    updated: str
    how: str
    """``alias``, ``field``, ``link`` or ``mention``."""

    @property
    def is_current(self) -> bool:
        return self.status.casefold() not in _NOT_CURRENT_STATUSES

    @property
    def is_correction(self) -> bool:
        return self.memory_kind.casefold() in _CORRECTION_KINDS


@dataclass(frozen=True)
class ConceptLinks:
    bound: Mapping[str, tuple[BoundPage, ...]] = field(default_factory=dict)
    """Concept name to the pages about it, strongest tie first, then newest."""
    related: Mapping[str, tuple[str, ...]] = field(default_factory=dict)
    """Concept name to the concepts a concept page ties it to, in both directions."""

    def paths(self, name: str, *, current_only: bool = True) -> tuple[str, ...]:
        return tuple(page.path for page in self.bound.get(name, ()) if page.is_current or not current_only)


def read_concept_links(vault_root: Path, dictionary: Sequence[ConceptEntry]) -> ConceptLinks:
    """The lines of one Vault. The same pages and dictionary give the same result."""
    terms: dict[str, str] = {}
    concept_pages: dict[str, str] = {}
    certified_terms: list[str] = []
    for entry in dictionary:
        for term in (entry.name, *entry.aliases):
            terms.setdefault(term, entry.name)
        if entry.certified:
            concept_pages[entry.path] = entry.name
            certified_terms.extend((entry.name, *entry.aliases))
    own_terms = {(entry.path, entry.name) for entry in dictionary if not entry.certified}
    link_targets = _link_targets(concept_pages)

    bound: dict[str, dict[str, BoundPage]] = {}
    related: dict[str, list[str]] = {}
    for relative, fields, body in _pages(vault_root):
        page_type = str(fields.get("type") or "")
        linked = _linked_concepts([*_strings(fields.get("related")), body], link_targets)
        if page_type == _CONCEPT_TYPE:
            name = concept_pages.get(relative)
            if name is None:
                continue
            for other in linked:
                if other != name:
                    related.setdefault(name, []).append(other)
                    related.setdefault(other, []).append(name)
            continue
        if page_type in _SKIPPED_TYPES:
            continue
        title = str(fields.get("title") or "")
        found: dict[str, str] = {}
        for path, name in own_terms:
            if path == relative:
                found[name] = "alias"
        listed = {text.casefold() for text in _strings(fields.get("concepts"))}
        for term, name in terms.items():
            if term.casefold() in listed:
                found.setdefault(name, "field")
        for name in linked:
            found.setdefault(name, "link")
        head = f"{title}\n{fields.get('summary') or ''}"
        for term in matched_terms(head, tuple(terms)):
            found.setdefault(terms[term], "mention")
        strong = tuple(term for term in certified_terms if len(term) >= STRONG_TERM_CHARS or " " in term)
        for term in matched_terms(body, strong):
            found.setdefault(terms[term], "mention")
        for name, how in found.items():
            bound.setdefault(name, {})[relative] = BoundPage(
                path=relative,
                title=title,
                type=page_type,
                status=str(fields.get("status") or ""),
                memory_kind=_memory_kind(fields),
                pinned=fields.get("pin") is True,
                updated=str(fields.get("updated") or fields.get("created") or ""),
                how=how,
            )
    return ConceptLinks(
        bound={name: tuple(sorted(pages.values(), key=_bound_order)) for name, pages in bound.items()},
        related={name: tuple(dict.fromkeys(others)) for name, others in related.items()},
    )


def _bound_order(page: BoundPage) -> tuple[int, str, str]:
    # Newest first inside one strength: the date string is inverted character by character.
    inverted = "".join(chr(0x10FFFF - ord(character)) for character in page.updated)
    return (_HOW_ORDER.get(page.how, 9), inverted, page.path)


def _memory_kind(fields: Mapping[str, Any]) -> str:
    kind = fields.get("memory_kind")
    if isinstance(kind, str) and kind:
        return kind
    tags = {text.casefold() for text in _strings(fields.get("tags"))}
    return next((kind for kind in sorted(_CORRECTION_KINDS) if kind in tags), "")


def _link_targets(concept_pages: Mapping[str, str]) -> dict[str, str]:
    """Every way a wiki link can name a concept page, case ignored, to the concept name."""
    targets: dict[str, str] = {}
    for path, name in concept_pages.items():
        without_suffix = path.removesuffix(".md")
        for form in (path, without_suffix, without_suffix.removeprefix("wiki/"), Path(path).stem, name):
            targets.setdefault(form.casefold(), name)
    return targets


def _linked_concepts(texts: Sequence[str], link_targets: Mapping[str, str]) -> list[str]:
    found: list[str] = []
    for text in texts:
        candidates = [match.group(1) for match in _WIKILINK.finditer(text)] or ([text] if "\n" not in text else [])
        for candidate in candidates:
            name = link_targets.get(candidate.strip().casefold())
            if name is not None and name not in found:
                found.append(name)
    return found


def _pages(vault_root: Path) -> list[tuple[str, dict[str, Any], str]]:
    wiki = vault_root / "wiki"
    if not wiki.is_dir():
        return []
    pages: list[tuple[str, dict[str, Any], str]] = []
    for path in sorted(wiki.rglob("*.md"), key=lambda item: item.relative_to(vault_root).as_posix()):
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        parts = split_frontmatter(text)
        if parts is None:
            continue
        pages.append((path.relative_to(vault_root).as_posix(), parse_vault_frontmatter(parts[0]), parts[1]))
    return pages


def _strings(value: object) -> list[str]:
    return [item for item in value if isinstance(item, str)] if isinstance(value, list) else []


__all__ = ["STRONG_TERM_CHARS", "BoundPage", "ConceptLinks", "read_concept_links"]
