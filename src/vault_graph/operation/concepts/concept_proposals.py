"""Group new concept phrases and propose concept pages to the Vault review queue.

Spec 2026-11-27-concept-dictionary-facts D9, D10, D12, I3, F11. Phrases seen in at least ``min_parts`` parts are
grouped by embedding cosine. A group close to a dictionary concept becomes an alias ``patch-page`` for that concept's
page. Any other group becomes a new ``wiki/concepts/<slug>.md`` ``upsert-page``. Each draft goes to ``propose`` once.

This module writes nothing itself. The caller passes the phrase rows, the embedding model, the propose runner, the
review status reader and the mark callback. The only Vault file a run creates is the review item ``propose`` makes
(I3): no attach runs here, and no page is written until a person accepts the item.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from datetime import date
from pathlib import Path
from typing import Any, Protocol

from vault_graph.operation.concepts.concept_dictionary import ConceptEntry, id_like_phrase, valid_concept
from vault_graph.operation.concepts.concept_drafts import build_alias_patch_draft, build_new_concept_draft
from vault_graph.operation.scope.vault_frontmatter import parse_vault_frontmatter, split_frontmatter

DEFAULT_MIN_PARTS = 2
CLUSTER_THRESHOLD = 0.85
"""Starting cosine for one group (D12). Pilot results may change it."""

_ACCEPTED_REVIEW_STATUSES = frozenset({"accepted", "resolved"})


@dataclass(frozen=True)
class PhraseRow:
    """One new phrase of a Vault, the same fields as the Graph Home phrase list keeps."""

    phrase: str
    parts: tuple[str, ...]
    example_fact: str
    state: str
    """``new``, ``pending``, ``rejected`` or ``accepted``."""
    review_path: str | None

    @property
    def part_count(self) -> int:
        return len(self.parts)


class PhraseEmbeddings(Protocol):
    def embed(self, texts: list[str]) -> Sequence[Sequence[float]]:
        """One vector per text, in order."""
        ...


ProposeDraft = Callable[[dict[str, object], str], str | None]
"""Send a draft with a one-line summary to ``review propose``. Returns the review path, or None when refused."""

ReviewStatus = Callable[[str], str | None]
"""Status of a review item (``pending``, ``accepted``, ``rejected``, ``resolved``), or None when it is gone."""

MarkPhrases = Callable[[Sequence[str], str, str | None], None]
"""Set the state and review path of the given phrases in the phrase list."""


@dataclass(frozen=True)
class ConceptProposal:
    kind: str
    """``new`` for a new concept page, ``alias`` for an alias patch."""
    path: str
    phrases: tuple[str, ...]
    review_path: str | None
    """None when the Vault refused the draft. The phrases stay ``new`` for the next run."""


@dataclass(frozen=True)
class ProposalRun:
    proposals: tuple[ConceptProposal, ...] = ()
    waiting: tuple[str, ...] = ()
    """Phrases not sent because their review item is still pending."""
    rejected: tuple[str, ...] = ()
    """Phrases not sent because a person rejected their review item."""
    unreadable: tuple[str, ...] = ()
    """Concept pages whose current aliases could not be read, so no alias patch was sent."""


@dataclass
class _Group:
    rows: list[PhraseRow]
    concept: ConceptEntry | None = None


def propose_concepts(
    vault_root: Path,
    rows: Sequence[PhraseRow],
    dictionary: Sequence[ConceptEntry],
    *,
    embeddings: PhraseEmbeddings,
    propose: ProposeDraft,
    review_status: ReviewStatus,
    mark: MarkPhrases,
    today: date,
    min_parts: int = DEFAULT_MIN_PARTS,
    threshold: float = CLUSTER_THRESHOLD,
) -> ProposalRun:
    """Propose one draft per group of phrases seen in ``min_parts`` parts or more (D9, D10, D12, F11).

    A phrase with a review item is checked first: a pending item keeps it out, a rejected one marks it rejected, an
    accepted one marks it accepted. Phrases already rejected or accepted are never sent again. A phrase equal to a
    dictionary name or alias, ignoring case, is not proposed, nor is one that looks like an id (spec 2026-11-27 D16).
    """
    waiting: list[str] = []
    rejected: list[str] = []
    eligible: list[PhraseRow] = []
    known = {term.casefold() for entry in dictionary for term in (entry.name, *entry.aliases)}
    for row in rows:
        state = _current_state(row, review_status, mark)
        if state == "pending":
            waiting.append(row.phrase)
            continue
        if state == "rejected":
            rejected.append(row.phrase)
        if state != "new":
            continue
        if row.part_count < min_parts or row.phrase.casefold() in known:
            continue
        if not valid_concept(row.phrase) or id_like_phrase(row.phrase):
            continue
        eligible.append(row)

    eligible.sort(key=lambda row: (-row.part_count, row.phrase.casefold()))
    groups = _group(eligible, dictionary, embeddings, threshold)

    proposals: list[ConceptProposal] = []
    unreadable: list[str] = []
    for group in groups:
        phrases = tuple(row.phrase for row in group.rows)
        if group.concept is None:
            draft = build_new_concept_draft(
                phrases[0],
                phrases[1:],
                [part for row in group.rows for part in row.parts],
                [row.example_fact for row in group.rows],
                today=today,
            )
            kind, summary = "new", f"New concept: {phrases[0]}"
        else:
            current = _page_aliases(vault_root, group.concept.path)
            if current is None:
                unreadable.append(group.concept.path)
                continue
            draft = build_alias_patch_draft(group.concept.path, current, phrases)
            kind, summary = "alias", f"New aliases for {group.concept.name}: {', '.join(phrases)}"
        review_path = propose(draft, summary)
        if review_path is not None:
            mark(phrases, "pending", review_path)
        proposals.append(ConceptProposal(kind, str(draft["path"]), phrases, review_path))
    return ProposalRun(tuple(proposals), tuple(waiting), tuple(rejected), tuple(unreadable))


def _current_state(row: PhraseRow, review_status: ReviewStatus, mark: MarkPhrases) -> str:
    """The row state after reading its review item. A gone item makes the phrase ``new`` again."""
    if row.state != "pending" or row.review_path is None:
        return row.state
    status = review_status(row.review_path)
    if status == "pending":
        return "pending"
    if status == "rejected":
        mark([row.phrase], "rejected", row.review_path)
        return "rejected"
    if status in _ACCEPTED_REVIEW_STATUSES:
        mark([row.phrase], "accepted", row.review_path)
        return "accepted"
    mark([row.phrase], "new", None)
    return "new"


def _group(
    rows: list[PhraseRow], dictionary: Sequence[ConceptEntry], embeddings: PhraseEmbeddings, threshold: float
) -> list[_Group]:
    """Walk phrases most parts first. A phrase joins the closest dictionary concept at ``threshold`` or above, else
    the closest group leader at ``threshold`` or above, else starts a group."""
    if not rows:
        return []
    terms = [(entry, term) for entry in dictionary for term in (entry.name, *entry.aliases)]
    vectors = [_unit(vector) for vector in embeddings.embed([row.phrase for row in rows] + [t for _, t in terms])]
    phrase_vectors, term_vectors = vectors[: len(rows)], vectors[len(rows) :]
    concept_vectors = [(entry, vector) for (entry, _), vector in zip(terms, term_vectors, strict=True)]

    groups: list[_Group] = []
    concept_groups: dict[str, _Group] = {}
    leaders: list[tuple[_Group, list[float]]] = []
    for row, vector in zip(rows, phrase_vectors, strict=True):
        concept = _closest(vector, concept_vectors)
        if concept is not None and concept[1] >= threshold:
            entry = concept[0]
            group = concept_groups.get(entry.path)
            if group is None:
                group = _Group([], entry)
                concept_groups[entry.path] = group
                groups.append(group)
            group.rows.append(row)
            continue
        leader = _closest(vector, leaders)
        if leader is not None and leader[1] >= threshold:
            leader[0].rows.append(row)
            continue
        group = _Group([row])
        groups.append(group)
        leaders.append((group, vector))
    return groups


def _closest[T](vector: list[float], candidates: Sequence[tuple[T, list[float]]]) -> tuple[T, float] | None:
    best: tuple[T, float] | None = None
    for item, other in candidates:
        score = sum(a * b for a, b in zip(vector, other, strict=True))
        if best is None or score > best[1]:
            best = (item, score)
    return best


def _unit(vector: Sequence[float]) -> list[float]:
    norm = math.sqrt(sum(value * value for value in vector))
    return [value / norm for value in vector] if norm else [0.0 for _ in vector]


def _page_aliases(vault_root: Path, relative: str) -> list[Any] | None:
    """Current ``aliases`` of a page as the page has them, or None when the page cannot be read."""
    try:
        text = (vault_root / relative).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    block = split_frontmatter(text)
    if block is None:
        return None
    aliases = parse_vault_frontmatter(block[0]).get("aliases")
    return list(aliases) if isinstance(aliases, list) else []


__all__ = [
    "CLUSTER_THRESHOLD",
    "DEFAULT_MIN_PARTS",
    "ConceptProposal",
    "MarkPhrases",
    "PhraseEmbeddings",
    "PhraseRow",
    "ProposalRun",
    "ProposeDraft",
    "ReviewStatus",
    "propose_concepts",
]
