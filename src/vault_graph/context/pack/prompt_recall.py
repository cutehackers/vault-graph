"""Memories put in front of one user prompt, only when the prompt names their concept.

Session start recall lists a few recent memories. Most decisions and rules are not in that list, and
Claude does not search for a rule it does not know exists. Prompt recall closes that gap from the
other side: when the user's prompt contains a term of the concept dictionary, the page that term
points at is shown before Claude answers.

It stays silent unless the match is strong (``_strong``), shows at most ``MAX_PROMPT_MEMORIES`` pages
for one prompt, and never shows a page twice in one session: a page that session start or an earlier
prompt already put in the session is skipped. Each shown page is logged as an ``injected`` event of
block ``P``.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Protocol

from vault_graph.context.pack.recall import (
    NAVIGATION_PAGE_TYPES,
    RecallPorts,
    _Entry,
    _injected_event,
    _Library,
    _one_line,
)
from vault_graph.operation.scope.term_match import matched_terms


class ConceptEntry(Protocol):
    """The part of a concept dictionary entry this module reads. Composition passes the real entries."""

    @property
    def name(self) -> str: ...
    @property
    def aliases(self) -> tuple[str, ...]: ...
    @property
    def path(self) -> str: ...
    @property
    def certified(self) -> bool: ...


class ConceptLinks(Protocol):
    """The part of a Vault's concept links this module reads."""

    @property
    def related(self) -> Mapping[str, tuple[str, ...]]: ...
    def paths(self, name: str, *, current_only: bool = True) -> tuple[str, ...]: ...


MAX_PROMPT_MEMORIES = 5
EXCERPT_CHARS = 280
PROMPT_BLOCK = "P"
PROMPT_RECALL_TITLE = "## 이 요청과 관련해 이미 정한 것"
STRONG_TERM_CHARS = 4


@dataclass(frozen=True)
class PromptRecall:
    """``text`` is printed as is. Empty when nothing matched strongly."""

    text: str = ""
    terms: tuple[str, ...] = ()
    injected_count: int = 0
    warnings: tuple[str, ...] = ()


@dataclass
class _Hit:
    entry: _Entry
    terms: list[str]
    tier: int
    """0: a page about a concept the prompt names. 1: that concept's own page. 2: a page about a related concept."""
    through: str = ""
    """The related concept that led here, for tier 2."""

    @property
    def weight(self) -> tuple[int, int, int]:
        return (-self.tier, len(self.terms), max(len(term) for term in self.terms))


def prompt_recall(
    cwd: Path,
    *,
    prompt: str,
    session_id: str,
    concepts: Mapping[str, Sequence[ConceptEntry]],
    ports: RecallPorts,
    links: Mapping[str, ConceptLinks] | None = None,
    now: datetime | None = None,
) -> PromptRecall:
    """Pages about the concepts the prompt names, and about the concepts a person tied to them.

    ``concepts`` maps a Vault id to its concept dictionary and ``links`` to its concept links. Without
    ``links`` only the page a term points at is found. Pages that are no longer current are left out.
    """
    if not prompt.strip():
        return PromptRecall()
    scope = ports.scope.resolve(cwd)
    indexed = tuple(vault_id for vault_id in scope.vault_ids if ports.documents.is_indexed(vault_id))
    if not indexed:
        return PromptRecall()
    library = _Library.load(
        ports.documents,
        indexed,
        project_id=scope.project_id,
        many_vaults=len(indexed) > 1,
        vault_names=scope.vault_names,
        vault_scopes=scope.vault_scopes,
    )
    hits: dict[str, _Hit] = {}

    def add(vault_id: str, path: str, terms: Sequence[str], tier: int, through: str = "") -> None:
        entry = library.by_path(vault_id, path)
        if entry is None or not _recallable(entry):
            return
        hit = hits.get(entry.item_id)
        if hit is None:
            hits[entry.item_id] = _Hit(entry, list(terms), tier, through)
            return
        hit.terms.extend(term for term in terms if term not in hit.terms)
        if tier < hit.tier:
            hit.tier, hit.through = tier, through

    for vault_id in indexed:
        entries = concepts.get(vault_id, ())
        by_term = {term: concept for concept in entries for term in (concept.name, *concept.aliases)}
        named: dict[str, list[str]] = {}
        for term in matched_terms(prompt, tuple(by_term)):
            named.setdefault(by_term[term].name, []).append(term)
        vault_links = (links or {}).get(vault_id)
        for name, terms in named.items():
            concept = by_term[terms[0]]
            own_tier = 1 if concept.certified else 0
            add(vault_id, concept.path, terms, own_tier)
            if vault_links is None or not _strong(terms):
                continue
            for path in vault_links.paths(name):
                add(vault_id, path, terms, 0)
            for other in vault_links.related.get(name, ()):
                if other in named:
                    continue
                for path in vault_links.paths(other):
                    add(vault_id, path, terms, 2, other)
    strong = [hit for hit in hits.values() if _strong(hit.terms)]
    if not strong:
        return PromptRecall()
    warnings: list[str] = []
    try:
        already = {
            event.get("item_id")
            for event in ports.usage.read_events()
            if event.get("event") == "injected" and event.get("session_id") == session_id and session_id
        }
    except OSError as exc:
        already = set()
        warnings.append(_one_line(f"Usage log was not read: {exc}"))
    fresh = [hit for hit in strong if hit.entry.item_id not in already]
    fresh.sort(key=lambda hit: (hit.weight, hit.entry.day, hit.entry.path), reverse=True)
    shown = fresh[:MAX_PROMPT_MEMORIES]
    if not shown:
        return PromptRecall(warnings=tuple(warnings))
    lines = [PROMPT_RECALL_TITLE]
    for hit in shown:
        lines.extend(_memory_lines(library, hit))
    lines.append("- 위 내용과 어긋나게 답하기 전에 본문을 확인한다. 본문은 MCP 도구 `recall`에 id를 `ids`로 넘겨 연다.")
    moment = now or datetime.now(UTC)
    events = [
        _injected_event(hit.entry, block=PROMPT_BLOCK, session_id=session_id, project_id=scope.project_id, at=moment)
        for hit in shown
    ]
    try:
        ports.usage.append_events(events)
    except OSError as exc:
        warnings.append(_one_line(f"Usage log was not written: {exc}"))
    shown_terms = tuple(dict.fromkeys(term for hit in shown for term in hit.terms))
    return PromptRecall(
        text="\n".join(lines) + "\n", terms=shown_terms, injected_count=len(events), warnings=tuple(warnings)
    )


def _strong(terms: Sequence[str]) -> bool:
    """One long or multi-word term, or two different terms of the same page."""
    return len(terms) >= 2 or any(len(term) >= STRONG_TERM_CHARS or " " in term for term in terms)


def _recallable(entry: _Entry) -> bool:
    return entry.in_scope and entry.is_current and entry.type.casefold() not in NAVIGATION_PAGE_TYPES


def _memory_lines(library: _Library, hit: _Hit) -> list[str]:
    entry = hit.entry
    head = (
        f"- [{entry.item_id}] {entry.type or '-'} · {entry.day} · {entry.title} "
        f"({library.location(entry)}) · 걸린 개념: {', '.join(hit.terms)}"
        + (f" → 관련 개념: {hit.through}" if hit.through else "")
    )
    excerpt = entry.summary or _excerpt(library.body_reader(entry.vault_id, entry.document_id), entry.title)
    return [head, f"  {excerpt}"] if excerpt else [head]


def _excerpt(body: str, title: str) -> str:
    """The first body lines that are not headings or the title, up to ``EXCERPT_CHARS``."""
    kept: list[str] = []
    for raw in body.splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or line == title:
            continue
        if line.casefold().startswith(("## evidence", "status:", "- evidence:")):
            break
        kept.append(line)
        if sum(len(part) for part in kept) >= EXCERPT_CHARS:
            break
    text = _one_line(" ".join(kept))
    return text if len(text) <= EXCERPT_CHARS else text[: EXCERPT_CHARS - 1].rstrip() + "…"


__all__ = ["MAX_PROMPT_MEMORIES", "PROMPT_RECALL_TITLE", "PromptRecall", "matched_terms", "prompt_recall"]
