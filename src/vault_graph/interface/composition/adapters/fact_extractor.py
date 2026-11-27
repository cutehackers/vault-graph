"""Port for session fact extractors (spec 2026-11-16 §4 B.2, D17, D18).

The fact worker hands the exchanges it has no cached result for to one `FactExtractor`. The Claude CLI adapter
(`claude_fact_extractor.py`) and the `llama-server` adapter (`llama_fact_extractor.py`) implement it. Only
`fact_extractor_selection.select_fact_extractor` builds one. Search, indexing and recall never import this
port or its adapters (I2).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Protocol, runtime_checkable

from vault_graph.errors import VaultGraphError


@dataclass(frozen=True)
class FactExchange:
    """One exchange of a captured session, as the extractor sees it."""

    exchange_id: str
    date: str
    """`YYYY-MM-DD` of the exchange start."""
    text: str
    candidates: tuple[str, ...] = ()
    """Dictionary concept names near this exchange, which the extractor may answer as they are (spec 2026-11-27 D5)."""


MAX_CONCEPTS = 8
"""Most concepts one fact keeps (contract §2, spec 2026-11-27 I1)."""

NEW_CONCEPT_PREFIX = "new:"
"""Marks a concept the extractor proposes because no candidate fits (spec 2026-11-27 D5)."""

FACT_KINDS: tuple[str, ...] = ("decision", "change", "problem", "preference", "question", "other")
"""Kinds the extractor must answer for each fact. `other` means no kind and is never sent (spec 2026-11-26 D8)."""

NAMED_FACT_KINDS: frozenset[str] = frozenset(FACT_KINDS) - {"other"}
"""The kinds of `vault-session-facts-input/2`: every value of `FACT_KINDS` but `other`."""


@dataclass(frozen=True)
class ExtractedFact:
    """One fact: a sentence in the session's language, its date, its exchange, its kind and its concepts."""

    text: str
    date: str
    exchange_id: str
    kind: str | None = None
    """One of `NAMED_FACT_KINDS`, or None when the extractor answered `other`."""
    concepts: tuple[str, ...] = ()
    """The model's concepts, at most `MAX_CONCEPTS`, no two equal ignoring case. A candidate name is kept as it is.
    A new phrase keeps its `new:` prefix, so the worker can tell the two apart and strip it. Every entry, prefix
    removed, passes `valid_concept` (spec 2026-11-27 D6, I1)."""


class FactExtractorUnavailable(VaultGraphError):
    """The extractor cannot run now: missing command, not logged in, usage limit, timeout, no answer (F7)."""


class FactOutputInvalid(VaultGraphError):
    """The extractor answered, but the answer does not match the fact schema (F8)."""


@runtime_checkable
class FactExtractor(Protocol):
    extractor: str
    """`claude` or `llama-server`. Part of the cache key (D20)."""
    model: str
    """Model name or file. Part of the cache key (D20)."""

    def extract(self, exchanges: Sequence[FactExchange]) -> list[ExtractedFact]:
        """Return the facts of `exchanges`.

        Raises `FactExtractorUnavailable` when the extractor cannot run and `FactOutputInvalid` when its
        answer does not match the schema.
        """
        ...
