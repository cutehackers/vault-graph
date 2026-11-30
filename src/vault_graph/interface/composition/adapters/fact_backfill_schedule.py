"""Port of the facts backfill schedule and its launchd implementation (spec 2026-11-30-facts-backfill D9, D13, I6).

The schedule runs `vg facts backfill scheduled --graph-home <Graph Home>` once a day at the window ``start``
("HH:MM") from `configs/backfill.json`. ``BackfillSchedule`` is the port the CLI uses: ``install(start)``,
``remove()``, ``state(start)``, and ``retire()``, which a scheduled run calls on itself when nothing is left.

``LaunchdBackfillSchedule`` shares the plist and `launchctl` code of the dream schedule: one LaunchAgent per Graph
Home with the label `io.vault-graph.facts-backfill.<first 8 hex of sha256(Graph Home absolute path)>`, the Python
and environment of the installing process, `ProcessType: Background`, and output in `logs/facts-backfill.log`.

``retire`` deletes the plist first and calls `launchctl bootout` last. Bootout of the job a process runs in also
ends that process, so booting out first, as ``remove`` does, would leave the plist behind (D13, F12).
"""

from __future__ import annotations

import contextlib
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Protocol

from vault_graph.interface.composition.adapters.dream_schedule import (
    LaunchdAgentSchedule,
    ScheduleResult,
    ScheduleState,
    schedule_label,
)

BACKFILL_SCHEDULE_LOG = Path("logs") / "facts-backfill.log"
LABEL_PREFIX = "io.vault-graph.facts-backfill."
BACKFILL_COMMAND: tuple[str, ...] = ("facts", "backfill", "scheduled")


class BackfillSchedule(Protocol):
    """Installs, removes, retires, and reports the OS job that starts the backfill at ``start`` each day."""

    def install(self, run_at: str) -> ScheduleResult: ...

    def remove(self) -> ScheduleResult: ...

    def retire(self) -> ScheduleResult: ...

    def state(self, run_at: str | None = None) -> ScheduleState: ...


def backfill_schedule_label(graph_home: Path) -> str:
    """The launchd label for ``graph_home``: one backfill job per Graph Home."""
    return schedule_label(LABEL_PREFIX, graph_home)


class LaunchdBackfillSchedule(LaunchdAgentSchedule):
    """``BackfillSchedule`` over a macOS LaunchAgent. ``launch_agents`` and ``launchctl`` default to the real ones."""

    label_prefix = LABEL_PREFIX
    command = BACKFILL_COMMAND
    log = BACKFILL_SCHEDULE_LOG
    time_name = "start"

    def retire(self) -> ScheduleResult:
        """Delete the plist, then boot the job out. Called from inside the job, so bootout may end this process.

        When the plist cannot be deleted the job stays loaded and the next night tries again. When bootout fails
        the plist is already gone, so the job does not come back after the next login.
        """
        if not self._supported:
            return ScheduleResult(ok=True, status="unsupported", plist_path=None, reason=self._unsupported_reason)
        try:
            self.plist_path.unlink(missing_ok=True)
        except OSError as error:
            reason = f"cannot delete plist: {error}"
            return ScheduleResult(ok=False, status="installed", plist_path=self.plist_path, reason=reason)
        booted_out = self._bootout()
        if booted_out is not None:
            return ScheduleResult(ok=False, status="not_installed", plist_path=None, reason=booted_out)
        return ScheduleResult(ok=True, status="not_installed", plist_path=None, reason="")


def finish_scheduled_backfill(
    schedule: BackfillSchedule, *, remaining: int, record: Callable[[bool], None]
) -> ScheduleResult | None:
    """End a scheduled run. ``record(done)`` writes the run record first, always.

    ``remaining`` counts the parts still to do, leaving out parts the state file records and parts blocked by the
    Vault tool (D13). When it is 0 the run is done: after the record, ``schedule.retire()`` deletes the plist and
    boots the job out, and its result is returned (if bootout ends this process, nothing is left to do). Otherwise
    the schedule stays and the result is None.
    """
    done = remaining <= 0
    record(done)
    if not done:
        return None
    # Bootout can end this process, so what it printed goes to the log first.
    for stream in (sys.stdout, sys.stderr):
        with contextlib.suppress(OSError, ValueError):
            stream.flush()
    return schedule.retire()


__all__ = [
    "BACKFILL_COMMAND",
    "BACKFILL_SCHEDULE_LOG",
    "LABEL_PREFIX",
    "BackfillSchedule",
    "LaunchdBackfillSchedule",
    "backfill_schedule_label",
    "finish_scheduled_backfill",
]
