"""Cleanup backlog count and the brief line of recall block D (spec 2026-11-05 §4.4.6, §4.4.7).

``MemoryBacklog`` is how much cleanup waits for a project: L1 notes and session exchanges, counted
the way ``list_memory_candidates`` does, through a ``BacklogCounter`` port. Recall does not count it:
reading every session took up to 1.5 s per session start. ``vg status`` shows the count, and the
dream worker uses the median age of the waiting session exchanges (``median_age_days``,
``BACKLOG_ALERT_MEDIAN_DAYS``, spec 2026-11-11 §4.3.3) to decide whether a run is due. Cleanup
itself is ``curate_memory``, started by the user.

The brief line (§4.4.7, A-35) comes from ``brief.project_brief_staleness`` over the documents recall
already read, so it needs no port and no time limit. vg only says the brief needs an update.
"""

from __future__ import annotations

import statistics
from collections.abc import Iterable
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import TYPE_CHECKING, Protocol

if TYPE_CHECKING:
    from vault_graph.context.memory.brief import BriefStaleness

# Goal 7 of spec 2026-11-11 §2.1: the median age of waiting session exchanges stays at or under 7 days.
BACKLOG_ALERT_MEDIAN_DAYS = 7.0


@dataclass(frozen=True)
class MemoryBacklog:
    """Cleanup candidates of the ``cwd`` project. ``warnings`` are one line each.

    ``l1_notes`` is None when the L1 folder is missing or unreadable: the L1 count is then left out.
    ``session_median_age_days`` is the median age of the waiting session exchanges, None when unknown.
    """

    l1_notes: int | None
    session_exchanges: int
    warnings: tuple[str, ...] = ()
    session_median_age_days: float | None = None


class BacklogCounter(Protocol):
    def count(self, cwd: Path) -> MemoryBacklog: ...


def median_age_days(started: Iterable[datetime], *, now: datetime) -> float | None:
    """Median age in days, one decimal, of exchanges started at ``started``. None when there are none."""
    ages = [(now - at).total_seconds() / 86400 for at in started]
    return round(statistics.median(ages), 1) if ages else None


def brief_staleness_line(staleness: BriefStaleness) -> str | None:
    """The block D brief line, or None when the brief does not need an update."""
    if not staleness.stale:
        return None
    return f'- brief 갱신 필요: brief 이후 새 결정 {staleness.count}개. "기억 정리해"로 갱신하세요.'


__all__ = [
    "BACKLOG_ALERT_MEDIAN_DAYS",
    "BacklogCounter",
    "MemoryBacklog",
    "brief_staleness_line",
    "median_age_days",
]
