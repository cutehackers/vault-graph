"""The launchd schedule for the facts backfill (spec 2026-11-30-facts-backfill D9, D13, I6, F11, F12, A9).

Every test gives `LaunchdBackfillSchedule` a temporary LaunchAgents folder and a `launchctl` function that only
records its arguments, so no test writes under `$HOME/Library/LaunchAgents` or runs the real `launchctl`.
"""

from __future__ import annotations

import hashlib
import plistlib
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import pytest

from vault_graph.interface.composition.adapters.dream_schedule import (
    LaunchctlResult,
    ScheduleResult,
    ScheduleState,
)
from vault_graph.interface.composition.adapters.fact_backfill_schedule import (
    BACKFILL_SCHEDULE_LOG,
    BackfillSchedule,
    LaunchdBackfillSchedule,
    backfill_schedule_label,
    finish_scheduled_backfill,
)

WORKER_SCRIPT = "from vault_graph.interface.cli.main import app; app()"
UID = 501


class RecordingLaunchctl:
    """Records each `launchctl` call and answers from a queue of results (success when the queue is empty).

    ``events`` is shared with the test so the order against plist deletion and the run record can be checked.
    """

    def __init__(self, answers: Sequence[LaunchctlResult] = (), events: list[str] | None = None) -> None:
        self.calls: list[tuple[str, ...]] = []
        self.events = events if events is not None else []
        self.plist_seen: list[bool] = []
        self.watch: Path | None = None
        self._answers = list(answers)

    def __call__(self, arguments: Sequence[str]) -> LaunchctlResult:
        self.calls.append(tuple(arguments))
        self.events.append(f"launchctl {arguments[0]}")
        if self.watch is not None:
            self.plist_seen.append(self.watch.exists())
        if self._answers:
            return self._answers.pop(0)
        return LaunchctlResult(returncode=0, output="")


@pytest.fixture(autouse=True)
def fake_home(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    """Point HOME at a temporary folder so a stray default would land there, not in the real LaunchAgents."""
    home = tmp_path / "home"
    home.mkdir()
    monkeypatch.setenv("HOME", str(home))
    return home


def make_schedule(
    tmp_path: Path,
    launchctl: RecordingLaunchctl,
    *,
    platform: str = "darwin",
    environ: dict[str, str] | None = None,
) -> LaunchdBackfillSchedule:
    return LaunchdBackfillSchedule(
        tmp_path / "graph-home",
        worker_script=WORKER_SCRIPT,
        launch_agents=tmp_path / "LaunchAgents",
        launchctl=launchctl,
        platform=platform,
        python=sys.executable,
        environ=environ if environ is not None else {"PATH": "/usr/bin:/bin", "HOME": "/Users/someone"},
        uid=UID,
    )


def read_plist(path: Path) -> dict[str, Any]:
    with path.open("rb") as handle:
        loaded: dict[str, Any] = plistlib.load(handle)
    return loaded


def test_label_carries_the_graph_home_hash(tmp_path: Path) -> None:
    graph_home = tmp_path / "graph-home"
    digest = hashlib.sha256(str(graph_home.resolve()).encode("utf-8")).hexdigest()[:8]

    assert backfill_schedule_label(graph_home) == f"io.vault-graph.facts-backfill.{digest}"
    assert make_schedule(tmp_path, RecordingLaunchctl()).label == f"io.vault-graph.facts-backfill.{digest}"


def test_install_writes_the_plist_then_bootstraps(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(
        tmp_path,
        launchctl,
        environ={
            "PATH": "/usr/bin:/bin",
            "HOME": "/Users/someone",
            "VAULT_GRAPH_VAULT_MAP": "/Users/someone/vault-map.json",
            "ANTHROPIC_API_KEY": "secret",
        },
    )
    graph_home = tmp_path / "graph-home"
    label = backfill_schedule_label(graph_home)
    plist_path = tmp_path / "LaunchAgents" / f"{label}.plist"

    result = schedule.install("02:00")

    assert result == ScheduleResult(ok=True, status="installed", plist_path=plist_path, reason="")
    loaded = read_plist(plist_path)
    assert loaded["Label"] == label
    assert loaded["StartCalendarInterval"] == {"Hour": 2, "Minute": 0}
    assert loaded["ProgramArguments"] == [
        sys.executable,
        "-c",
        WORKER_SCRIPT,
        "facts",
        "backfill",
        "scheduled",
        "--graph-home",
        str(graph_home),
    ]
    assert loaded["ProcessType"] == "Background"
    assert loaded["EnvironmentVariables"] == {
        "PATH": "/usr/bin:/bin",
        "HOME": "/Users/someone",
        "VAULT_GRAPH_VAULT_MAP": "/Users/someone/vault-map.json",
    }
    assert Path("logs/facts-backfill.log") == BACKFILL_SCHEDULE_LOG
    assert loaded["StandardOutPath"] == str(graph_home / BACKFILL_SCHEDULE_LOG)
    assert loaded["StandardErrorPath"] == str(graph_home / BACKFILL_SCHEDULE_LOG)
    assert (graph_home / "logs").is_dir()
    assert launchctl.calls[-1] == ("bootstrap", f"gui/{UID}", str(plist_path))


def test_a_failed_bootstrap_reports_the_launchctl_reason(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl(
        [
            LaunchctlResult(returncode=3, output="Boot-out failed: 3: No such process"),
            LaunchctlResult(returncode=5, output="Bootstrap failed: 5: Input/output error"),
        ]
    )
    schedule = make_schedule(tmp_path, launchctl)

    result = schedule.install("02:00")

    assert (result.ok, result.status, result.plist_path) == (False, "not_installed", None)
    assert "Bootstrap failed: 5" in result.reason
    assert list((tmp_path / "LaunchAgents").glob("*.plist")) == []


def test_remove_and_state(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(tmp_path, launchctl)
    installed = schedule.install("02:00")

    assert schedule.state("02:00") == ScheduleState(status="installed", plist_path=installed.plist_path, reason="")
    stale = schedule.state("03:00")
    assert stale.status == "stale"
    assert "start is 03:00" in stale.reason

    removed = schedule.remove()

    assert removed.ok
    assert schedule.state().status == "not_installed"


def test_other_platforms_are_unsupported_and_touch_nothing(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(tmp_path, launchctl, platform="linux")

    results = [schedule.install("02:00"), schedule.remove(), schedule.retire()]

    assert all(result == ScheduleResult(True, "unsupported", None, "unsupported on linux") for result in results)
    assert schedule.state().status == "unsupported"
    assert launchctl.calls == []
    assert not (tmp_path / "LaunchAgents").exists()
    assert not (tmp_path / "graph-home").exists()


def test_the_schedule_meets_the_protocol(tmp_path: Path) -> None:
    schedule: BackfillSchedule = make_schedule(tmp_path, RecordingLaunchctl())

    assert schedule.state().status == "not_installed"


def test_retire_deletes_the_plist_before_bootout(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(tmp_path, launchctl)
    installed = schedule.install("02:00")
    assert installed.plist_path is not None
    launchctl.calls.clear()
    launchctl.watch = installed.plist_path

    result = schedule.retire()

    assert result == ScheduleResult(ok=True, status="not_installed", plist_path=None, reason="")
    assert launchctl.calls == [("bootout", f"gui/{UID}/{schedule.label}")]
    assert launchctl.plist_seen == [False]


def test_a_finished_run_records_then_deletes_the_plist_then_boots_out(tmp_path: Path) -> None:
    events: list[str] = []
    launchctl = RecordingLaunchctl(events=events)
    schedule = make_schedule(tmp_path, launchctl)
    installed = schedule.install("02:00")
    assert installed.plist_path is not None
    events.clear()
    launchctl.watch = installed.plist_path

    def record(done: bool) -> None:
        events.append(f"record done={done}")
        assert installed.plist_path is not None
        assert installed.plist_path.exists()

    # `remaining` already leaves out parts recorded in the state file and parts blocked by the Vault tool (D13).
    result = finish_scheduled_backfill(schedule, remaining=0, record=record)

    assert events == ["record done=True", "launchctl bootout"]
    assert launchctl.plist_seen == [False]
    assert result is not None
    assert result.ok
    assert not installed.plist_path.exists()


def test_a_run_with_parts_left_records_and_keeps_the_schedule(tmp_path: Path) -> None:
    events: list[str] = []
    launchctl = RecordingLaunchctl(events=events)
    schedule = make_schedule(tmp_path, launchctl)
    installed = schedule.install("02:00")
    assert installed.plist_path is not None
    events.clear()

    result = finish_scheduled_backfill(schedule, remaining=3, record=lambda done: events.append(f"record {done}"))

    assert result is None
    assert events == ["record False"]
    assert installed.plist_path.exists()


def test_a_failed_bootout_leaves_no_plist(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(tmp_path, launchctl)
    installed = schedule.install("02:00")
    assert installed.plist_path is not None
    launchctl._answers.append(LaunchctlResult(returncode=1, output="Operation not permitted"))

    result = finish_scheduled_backfill(schedule, remaining=0, record=lambda done: None)

    assert result is not None
    assert (result.ok, result.status, result.plist_path) == (False, "not_installed", None)
    assert "Operation not permitted" in result.reason
    assert not installed.plist_path.exists()
    assert schedule.state().status == "not_installed"


def test_a_job_that_is_not_loaded_still_retires(tmp_path: Path) -> None:
    launchctl = RecordingLaunchctl([LaunchctlResult(returncode=113, output="Could not find specified service")])
    schedule = make_schedule(tmp_path, launchctl)

    result = schedule.retire()

    assert result.ok
    assert result.status == "not_installed"


def test_a_plist_that_cannot_be_deleted_skips_the_bootout(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    launchctl = RecordingLaunchctl()
    schedule = make_schedule(tmp_path, launchctl)
    assert schedule.install("02:00").ok
    launchctl.calls.clear()

    def refuse(self: Path, missing_ok: bool = False) -> None:
        raise PermissionError(13, "Permission denied", str(self))

    monkeypatch.setattr(Path, "unlink", refuse)
    result = schedule.retire()

    assert (result.ok, result.status) == (False, "installed")
    assert "cannot delete plist" in result.reason
    assert launchctl.calls == []


def test_default_folder_is_the_user_launch_agents_and_tests_never_touch_it(tmp_path: Path, fake_home: Path) -> None:
    launchctl = RecordingLaunchctl()
    default = LaunchdBackfillSchedule(tmp_path / "graph-home", worker_script=WORKER_SCRIPT, launchctl=launchctl)
    schedule = make_schedule(tmp_path, launchctl)

    schedule.install("02:00")
    finish_scheduled_backfill(schedule, remaining=0, record=lambda done: None)

    assert default.launch_agents == fake_home / "Library" / "LaunchAgents"
    assert not (fake_home / "Library").exists()
