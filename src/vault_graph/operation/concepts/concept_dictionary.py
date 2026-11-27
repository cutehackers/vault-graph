"""Read the concept dictionary from a Vault's wiki pages and check concept terms.

Spec 2026-11-27-concept-dictionary-facts D1-D3, I1, I2, F9. A certified concept is a ``type: concept`` page:
its ``title`` is the name and its ``aliases`` are other names. Other wiki pages give uncertified seeds, one per
alias, and never their title. The Vault pages alone decide the dictionary: this module reads nothing from Graph
Home and writes nothing.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from vault_graph.operation.scope.vault_frontmatter import parse_vault_frontmatter, split_frontmatter

MAX_CONCEPT_LENGTH = 64
_CONCEPT_TYPE = "concept"
_SKIPPED_TYPES = frozenset({"index", "log", "map", "overview"})
_NOT_CURRENT_STATUSES = frozenset({"deprecated", "retired"})
_FORBIDDEN_CATEGORIES = frozenset({"Cc", "Zl", "Zp"})
_ID_SHAPES = (
    re.compile(r"#\d"),  # PR #121
    re.compile(r"(?<![0-9A-Za-z])[A-Z][A-Z0-9]*-\d+(?![0-9A-Za-z])"),  # APPS-2536, VS-03
    re.compile(r"\A[A-Za-z]{1,2}\d+\Z"),  # T1
    re.compile(r"\d+(?::\d+)+"),  # 3343:7024
    re.compile(
        r"\S\.(?:sh|bash|zsh|md|py|pyi|txt|json|jsonl|yaml|yml|toml|ini|cfg|lock|ts|tsx|jsx|dart|kt|kts|swift|java"
        r"|go|rs|rb|c|h|cc|cpp|hpp|m|mm|gradle|xml|html|css|scss|sql|csv|log|plist|env)\Z",
        re.IGNORECASE,
    ),  # verify.sh, x.md
    re.compile(r"(?<![0-9A-Za-z])(?:PR|MR|issue|ticket)\s*\d+|(?:이슈|티켓)\s*\d+", re.IGNORECASE),  # PR 117, 이슈 42
    re.compile(r"\A(?:feat|fix|chore|refactor|hotfix|bugfix|release|bake)[-/]\S*[-/]\S+\Z"),  # feat-jh-x
    re.compile(r"\A[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+\Z"),  # REGISTER_FAILED
    re.compile(r"(?<![0-9A-Za-z])(?=[0-9a-fA-F]*\d)[0-9a-fA-F]{7,}(?![0-9A-Za-z])"),  # a1b2c3d4e5
)


@dataclass(frozen=True)
class ConceptEntry:
    """One dictionary concept."""

    name: str
    aliases: tuple[str, ...]
    """Other names of a concept page, in page order. Seeds have none."""
    path: str
    """POSIX path of the page from the Vault root."""
    certified: bool
    """True for a ``type: concept`` page, False for a seed taken from another page's alias."""


def valid_concept(text: str) -> bool:
    """Contract §2 concept term: 1-64 characters, no outer spaces, comma, control or line separator characters."""
    if not 1 <= len(text) <= MAX_CONCEPT_LENGTH or text != text.strip() or "," in text:
        return False
    return not any(unicodedata.category(character) in _FORBIDDEN_CATEGORIES for character in text)


def id_like_phrase(text: str) -> bool:
    """True when ``text`` looks like an id, not a concept (spec 2026-11-27 D16).

    Ids are ticket, PR, issue and node numbers, spec item codes, file names and commit hashes. Only ``new:`` phrases
    are checked: dictionary names come from Vault pages and are never filtered.
    """
    return any(shape.search(text) for shape in _ID_SHAPES)


def read_concept_dictionary(vault_root: Path) -> tuple[ConceptEntry, ...]:
    """Concepts of the Vault's ``wiki/**/*.md`` pages, the same tuple for the same pages.

    Concept pages come first, then seeds, each in page path order. A name or alias that matches an earlier one
    without regard to case is dropped, so one term points at one concept.
    """
    concept_pages: list[tuple[str, dict[str, Any]]] = []
    other_pages: list[tuple[str, dict[str, Any]]] = []
    for relative, fields in _current_pages(vault_root):
        page_type = fields.get("type")
        if page_type == _CONCEPT_TYPE:
            concept_pages.append((relative, fields))
        elif page_type not in _SKIPPED_TYPES:
            other_pages.append((relative, fields))

    taken: set[str] = set()
    entries: list[ConceptEntry] = []
    for relative, fields in concept_pages:
        terms = _valid_terms([fields.get("title"), *_aliases(fields)])
        if not terms or terms[0].casefold() in taken:
            continue
        name, *others = terms
        taken.add(name.casefold())
        aliases = []
        for alias in others:
            if alias.casefold() not in taken:
                taken.add(alias.casefold())
                aliases.append(alias)
        entries.append(ConceptEntry(name=name, aliases=tuple(aliases), path=relative, certified=True))
    for relative, fields in other_pages:
        for alias in _valid_terms(_aliases(fields)):
            if alias.casefold() not in taken:
                taken.add(alias.casefold())
                entries.append(ConceptEntry(name=alias, aliases=(), path=relative, certified=False))
    return tuple(entries)


def _current_pages(vault_root: Path) -> list[tuple[str, dict[str, Any]]]:
    wiki = vault_root / "wiki"
    if not wiki.is_dir():
        return []
    pages: list[tuple[str, dict[str, Any]]] = []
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
        fields = parse_vault_frontmatter(parts[0])
        if fields.get("status") in _NOT_CURRENT_STATUSES:
            continue
        pages.append((path.relative_to(vault_root).as_posix(), fields))
    return pages


def _aliases(fields: dict[str, Any]) -> list[Any]:
    aliases = fields.get("aliases")
    return list(aliases) if isinstance(aliases, list) else []


def _valid_terms(values: list[Any]) -> list[str]:
    """String values that pass the concept rule, first spelling kept for case-only repeats."""
    seen: set[str] = set()
    terms: list[str] = []
    for value in values:
        if isinstance(value, str) and valid_concept(value) and value.casefold() not in seen:
            seen.add(value.casefold())
            terms.append(value)
    return terms


__all__ = ["MAX_CONCEPT_LENGTH", "ConceptEntry", "id_like_phrase", "read_concept_dictionary", "valid_concept"]
