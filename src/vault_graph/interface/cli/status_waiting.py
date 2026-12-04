"""What waits for the person, as `vg status` prints it. Reads only.

Two things wait: memory proposals in a Vault review queue, which `vg review` accepts or rejects, and the
cleanup backlog of the current folder's project, which Claude works through when told "기억 정리해".
The counts come from the counters the session-start hook uses: ``VaultReviewQueue`` and
``CandidateBacklogCounter``. A count that fails never fails `vg status`: the report says why instead.
"""

from __future__ import annotations

import threading
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Literal

from vault_graph.context.pack.recall import ProposalCounter
from vault_graph.context.pack.recall_backlog import BacklogCounter, MemoryBacklog
from vault_graph.interface.composition.adapters.vault_review_queue import VaultReviewQueue
from vault_graph.interface.composition.memory_candidate_sources import CandidateBacklogCounter
from vault_graph.interface.composition.query_scope_resolution import resolve_project_vaults
from vault_graph.operation.integration.vault_map import VaultMapOpening
from vault_graph.operation.scope.vault_catalog import VaultCatalog

CLEANUP_BUDGET_S = 3.0
REVIEW_ACTION = "Run `vg review`."
CLEANUP_ACTION = 'Say "기억 정리해" to Claude.'

WaitingKind = Literal["review", "cleanup"]


@dataclass(frozen=True)
class WaitingItem:
    """One thing that waits. ``detail`` is the counted part of the text line, ``action`` what the person does."""

    kind: WaitingKind
    vault_id: str | None
    count: int
    detail: str
    action: str

    def line(self) -> str:
        return f"{self.kind}: {self.detail}. {self.action}"

    def to_dict(self) -> dict[str, object]:
        return {"kind": self.kind, "vault_id": self.vault_id, "count": self.count, "action": self.action}


@dataclass(frozen=True)
class WaitingReport:
    """``unknown`` is the reason nothing could be counted. ``skipped`` lists counts that were left out."""

    items: tuple[WaitingItem, ...] = ()
    skipped: tuple[str, ...] = ()
    unknown: str | None = None

    def lines(self) -> list[str]:
        """The text block of `vg status`: the count line, then one indented line per item or skipped count."""
        if self.unknown is not None:
            return [f"waiting: unknown ({self.unknown})"]
        return [
            f"waiting: {len(self.items)}",
            *(f"  {item.line()}" for item in self.items),
            *(f"  {note}" for note in self.skipped),
        ]


def status_waiting(
    *,
    graph_home: Path,
    catalog: VaultCatalog,
    vault_ids: Sequence[str],
    cwd: Path,
    map_opening: VaultMapOpening,
    proposals: ProposalCounter | None = None,
    backlog: BacklogCounter | None = None,
    budget_s: float = CLEANUP_BUDGET_S,
) -> WaitingReport:
    """Proposals of ``vault_ids`` and the cleanup backlog of the ``cwd`` project. Never raises."""
    try:
        items = _review_items(proposals or VaultReviewQueue(catalog=catalog), vault_ids)
        skipped: list[str] = []
        if _is_linked_project(cwd, map_opening, catalog):
            counter = backlog or CandidateBacklogCounter(graph_home=graph_home, vault_map_path=map_opening.path)
            cleanup = _count_within(counter, cwd, budget_s)
            if cleanup is None:
                skipped.append(f"cleanup: count skipped, it passed the {budget_s:g} s time limit.")
            else:
                items.extend(_cleanup_items(cleanup))
        return WaitingReport(items=tuple(items), skipped=tuple(skipped))
    except Exception as exc:  # `vg status` must still print the rest of its report
        return WaitingReport(unknown=" ".join(str(exc).split()) or type(exc).__name__)


def _review_items(counter: ProposalCounter, vault_ids: Sequence[str]) -> list[WaitingItem]:
    items: list[WaitingItem] = []
    for vault_id in vault_ids:
        count = counter.pending_count(vault_id)
        if count:
            noun = "proposal" if count == 1 else "proposals"
            items.append(WaitingItem("review", vault_id, count, f"{vault_id} {count} {noun}", REVIEW_ACTION))
    return items


def _cleanup_items(backlog: MemoryBacklog) -> list[WaitingItem]:
    notes = backlog.l1_notes or 0
    exchanges = backlog.session_exchanges
    if not notes and not exchanges:
        return []
    detail = f"{exchanges} session exchange{'' if exchanges == 1 else 's'}"
    # l1_notes is None when the L1 folder cannot be read: the note part is then left out.
    if backlog.l1_notes is not None:
        detail = f"{notes} note{'' if notes == 1 else 's'}, {detail}"
    return [WaitingItem("cleanup", None, notes + exchanges, detail, CLEANUP_ACTION)]


def _is_linked_project(cwd: Path, map_opening: VaultMapOpening, catalog: VaultCatalog) -> bool:
    """Whether vault-map.json links ``cwd`` to a project with a registered Vault."""
    if map_opening.vault_map is None:
        return False
    resolution = resolve_project_vaults(cwd, vault_map=map_opening.vault_map, vault_catalog=catalog)
    return resolution.source == "vault-map" and resolution.project_id is not None and bool(resolution.vault_ids)


def _count_within(counter: BacklogCounter, cwd: Path, budget_s: float) -> MemoryBacklog | None:
    """The backlog, or None when the count is not done after ``budget_s``. The worker is a daemon thread."""
    outcome: list[MemoryBacklog | BaseException] = []

    def work() -> None:
        try:
            outcome.append(counter.count(cwd))
        except BaseException as exc:  # raised again on the calling thread below
            outcome.append(exc)

    worker = threading.Thread(target=work, name="status-backlog", daemon=True)
    worker.start()
    worker.join(budget_s)
    if not outcome:
        return None
    result = outcome[0]
    if isinstance(result, MemoryBacklog):
        return result
    if isinstance(result, Exception):
        raise result
    raise RuntimeError(f"cleanup count stopped: {result!r}")
