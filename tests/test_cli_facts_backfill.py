"""`vg facts backfill run|on|off|status|scheduled` (spec 2026-11-30-facts-backfill D1, D13, D14, F11, F12, A10).

Every test runs with a fake schedule, llama-server, attach command, Vault help check and worker lock, so no test
writes a real LaunchAgent, runs `launchctl` or starts llama-server.
"""

from __future__ import annotations

import json
import os
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from typer.testing import CliRunner

from tests.conftest import FakeFactExtractor
from tests.test_fact_backfill import (
    SESSIONS,
    FakeHelp,
    FakeServer,
    WallClock,
    WritingAttach,
    _files,
    _map,
    _session_part,
)
from tests.test_fact_worker import EX1, EX2, fact
from vault_graph.interface.cli import facts_commands
from vault_graph.interface.cli.main import app
from vault_graph.interface.composition.adapters.dream_schedule import ScheduleResult, ScheduleState
from vault_graph.interface.composition.adapters.fact_backfill import (
    BackfillRun,
    backfill_state_path,
    run_fact_backfill,
)
from vault_graph.interface.composition.adapters.fact_cache import fact_cache_dir
from vault_graph.interface.composition.adapters.llama_server_process import ServerReadiness
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import AttachFactsOutcome
from vault_graph.operation.scope.backfill_settings import (
    BackfillSettings,
    backfill_settings_path,
    load_backfill_settings,
    save_backfill_settings,
)

runner = CliRunner()
RUNS_LOG = Path("logs") / "facts-backfill-runs.jsonl"


class FakeBackfillSchedule:
    """The backfill schedule port. ``events`` is shared with the run log check so the order can be asserted."""

    def __init__(self, events: list[str]) -> None:
        self.events = events
        self.calls: list[tuple[str, str | None]] = []
        self.installed_at: str | None = None
        self.fail: str | None = None
        self.platform = "darwin"
        self.plist_path = Path("/fake/LaunchAgents/io.vault-graph.facts-backfill.fake.plist")

    def _unsupported(self) -> ScheduleResult | None:
        if self.platform == "darwin":
            return None
        return ScheduleResult(ok=True, status="unsupported", plist_path=None, reason=f"unsupported on {self.platform}")

    def install(self, run_at: str) -> ScheduleResult:
        self.calls.append(("install", run_at))
        if (unsupported := self._unsupported()) is not None:
            return unsupported
        if self.fail is not None:
            return ScheduleResult(ok=False, status="not_installed", plist_path=None, reason=self.fail)
        self.installed_at = run_at
        return ScheduleResult(ok=True, status="installed", plist_path=self.plist_path, reason="")

    def remove(self) -> ScheduleResult:
        self.calls.append(("remove", None))
        if (unsupported := self._unsupported()) is not None:
            return unsupported
        self.installed_at = None
        return ScheduleResult(ok=True, status="not_installed", plist_path=None, reason="")

    def retire(self) -> ScheduleResult:
        self.calls.append(("retire", None))
        self.events.append("retire")
        self.installed_at = None
        return ScheduleResult(ok=True, status="not_installed", plist_path=None, reason="")

    def state(self, run_at: str | None = None) -> ScheduleState:
        if self.platform != "darwin":
            return ScheduleState(status="unsupported", plist_path=None, reason=f"unsupported on {self.platform}")
        if self.installed_at is None:
            return ScheduleState(status="not_installed", plist_path=None, reason="")
        return ScheduleState(status="installed", plist_path=self.plist_path, reason="")


class Fakes:
    """What the CLI hands `run_fact_backfill` in place of the real server, Vault tool, lock and clock."""

    def __init__(self, graph_home: Path) -> None:
        self.graph_home = graph_home
        self.clock = WallClock(10)
        self.server = FakeServer()
        self.attach = WritingAttach()
        self.help = FakeHelp()
        self.lock_calls = 0
        self.lock_free = True
        self.events: list[str] = []
        self.schedule = FakeBackfillSchedule(self.events)

    def lock(self, graph_home: Path) -> int | None:
        self.lock_calls += 1
        if not self.lock_free:
            return None
        return os.open(graph_home / "fake-worker.lock", os.O_RDWR | os.O_CREAT, 0o644)

    def run(self, graph_home: Path, settings: BackfillSettings, **options: Any) -> BackfillRun:
        return run_fact_backfill(
            graph_home,
            settings,
            attach=self.attach,
            server=self.server.build,
            lock=self.lock,
            clock=self.clock,
            sleep=self.clock.sleep,
            help_check=self.help,
            **options,
        )


@pytest.fixture
def graph_home(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    vault = tmp_path / "vault"
    (vault / "wiki").mkdir(parents=True)
    home = tmp_path / "home"
    home.mkdir()
    monkeypatch.setenv("HOME", str(home))
    graph_home = home / ".vault-graph"
    init = runner.invoke(app, ["init", "--vault", str(vault), "--graph-home", str(graph_home)])
    assert init.exit_code == 0, init.output
    return graph_home


@pytest.fixture
def fakes(graph_home: Path, monkeypatch: pytest.MonkeyPatch, fake_fact_extractor: FakeFactExtractor) -> Fakes:
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    made = Fakes(graph_home)
    monkeypatch.setattr(facts_commands, "_run_backfill", made.run)
    monkeypatch.setattr(facts_commands, "_backfill_schedule_for", lambda home: made.schedule)
    return made


@pytest.fixture
def vaults(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Callable[[dict[str, Path]], None]:
    def use(roots: dict[str, Path]) -> None:
        monkeypatch.setenv("VAULT_GRAPH_VAULT_MAP", str(_map(tmp_path, roots)))

    return use


def backfill(graph_home: Path, *args: str) -> Any:
    return runner.invoke(app, ["facts", "backfill", *args, "--graph-home", str(graph_home)])


def runs(graph_home: Path) -> list[dict[str, Any]]:
    path = graph_home / RUNS_LOG
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]


def test_run_prints_a_line_per_part_and_summaries_and_records_the_run(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a1.md")
    _session_part(alpha, "a2.md", EX2)
    _session_part(beta, "b1.md")
    vaults({"alpha": alpha, "beta": beta})

    result = backfill(graph_home, "run")

    assert result.exit_code == 0, result.output
    lines = result.output.splitlines()
    assert f"alpha {SESSIONS}/a1.md none written" in lines
    assert f"alpha {SESSIONS}/a2.md none no_facts" in lines
    assert f"beta {SESSIONS}/b1.md none written" in lines
    assert "summary alpha targets=2 no_facts=1 written=1" in lines
    assert "summary beta targets=1 written=1" in lines
    assert "total targets=3 no_facts=1 written=2 remaining=0 blocked_parts=0" in lines
    assert lines[-1] == "stop: done"
    # The part lines come before the summaries.
    assert lines.index(f"beta {SESSIONS}/b1.md none written") < lines.index(
        "summary alpha targets=2 no_facts=1 written=1"
    )

    [record] = runs(graph_home)
    assert record["command"] == "run"
    assert record["stop"] == "done"
    assert record["counts"] == {"written": 2, "no_facts": 1}
    assert record["remaining"] == 0
    assert record["blocked"] == []
    assert record["blocked_parts"] == 0
    assert record["started_at"] and record["ended_at"]
    assert fakes.server.built


def test_a_failed_part_ends_with_1_and_blocked_vaults_are_shown(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a1.md")
    _session_part(alpha, "a2.md", EX1)
    _session_part(beta, "b1.md")
    vaults({"alpha": alpha, "beta": beta})
    fakes.attach.answers["a1.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_input")
    fakes.attach.answers["b1.md"] = AttachFactsOutcome("failed", message="timed out")

    result = backfill(graph_home, "run")

    assert result.exit_code == 1, result.output
    lines = result.output.splitlines()
    assert f"alpha {SESSIONS}/a1.md none skipped blocked: input/2" in lines
    assert f"beta {SESSIONS}/b1.md none failed failed timed out" in lines
    assert "blocked: alpha input/2" in lines
    [record] = runs(graph_home)
    assert record["blocked"] == [["alpha", "input/2"]]
    assert record["blocked_parts"] == 2
    assert record["remaining"] == 1
    assert record["counts"] == {"skipped": 2, "failed": 1}


def test_run_with_vault_runs_only_that_vault(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a.md")
    _session_part(beta, "b.md")
    vaults({"alpha": alpha, "beta": beta})

    result = backfill(graph_home, "run", "--vault", "beta")

    assert result.exit_code == 0, result.output
    assert f"beta {SESSIONS}/b.md none written" in result.output
    assert "alpha" not in result.output
    assert runs(graph_home)[0]["vault"] == "beta"


def test_run_with_an_unknown_vault_ends_with_1(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    vaults({"alpha": tmp_path / "alpha"})

    result = backfill(graph_home, "run", "--vault", "gamma")

    assert result.exit_code == 1
    assert "gamma" in result.output
    assert fakes.lock_calls == 0


def test_dry_run_lists_targets_and_counts_and_touches_nothing(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md")
    _session_part(root, "b.md")
    vaults({"alpha": root})
    before = _files(root)

    result = backfill(graph_home, "run", "--dry-run")

    assert result.exit_code == 0, result.output
    lines = result.output.splitlines()
    assert f"alpha {SESSIONS}/a.md none pending" in lines
    assert f"alpha {SESSIONS}/b.md none pending" in lines
    assert "summary alpha targets=2" in lines
    assert "total targets=2 (dry run)" in lines
    assert fakes.lock_calls == 0
    assert fakes.server.built == []
    assert fakes.attach.calls == []
    assert not fact_cache_dir(graph_home).exists()
    assert not backfill_state_path(graph_home).exists()
    assert not (graph_home / RUNS_LOG).exists()
    assert _files(root) == before


def test_retry_skipped_runs_recorded_parts_again(
    tmp_path: Path,
    graph_home: Path,
    fakes: Fakes,
    vaults: Callable[[dict[str, Path]], None],
    fake_fact_extractor: FakeFactExtractor,
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md", EX2)
    vaults({"alpha": root})
    assert backfill(graph_home, "run").exit_code == 0

    again = backfill(graph_home, "run")
    retried = backfill(graph_home, "run", "--retry-skipped")

    assert f"{SESSIONS}/a.md" not in again.output
    assert f"alpha {SESSIONS}/a.md none no_facts" in retried.output
    assert runs(graph_home)[-1]["retry_skipped"] is True


def test_a_server_that_is_not_ready_ends_with_1(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md")
    vaults({"alpha": root})
    fakes.server.readiness = ServerReadiness("server_not_ready", "binary missing: /nope")

    result = backfill(graph_home, "run")

    assert result.exit_code == 1
    assert result.output.splitlines()[-1] == "stop: server_not_ready binary missing: /nope"
    assert runs(graph_home)[0]["stop"] == "server_not_ready"
    assert runs(graph_home)[0]["reason"] == "binary missing: /nope"


def test_a_lock_held_too_long_ends_locked_with_0(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md")
    vaults({"alpha": root})
    fakes.lock_free = False

    result = backfill(graph_home, "run")

    assert result.exit_code == 0, result.output
    assert result.output.splitlines()[-1] == "stop: locked"
    assert runs(graph_home)[0]["stop"] == "locked"
    assert runs(graph_home)[0]["remaining"] is None
    assert fakes.server.built == []


def test_on_saves_the_window_and_installs_the_schedule(graph_home: Path, fakes: Fakes) -> None:
    result = backfill(graph_home, "on", "--at", "23:00", "--until", "05:00")

    assert result.exit_code == 0, result.output
    settings = load_backfill_settings(backfill_settings_path(graph_home))
    assert (settings.start, settings.stop) == ("23:00", "05:00")
    assert fakes.schedule.calls == [("install", "23:00")]
    assert f"schedule: installed at 23:00 {fakes.schedule.plist_path}" in result.output


def test_on_keeps_the_saved_window_and_server_options(graph_home: Path, fakes: Fakes) -> None:
    path = backfill_settings_path(graph_home)
    save_backfill_settings(path, BackfillSettings(start="01:30", stop="06:00", server_ready_s=30))

    result = backfill(graph_home, "on", "--until", "06:30")

    assert result.exit_code == 0, result.output
    settings = load_backfill_settings(path)
    assert (settings.start, settings.stop, settings.server_ready_s) == ("01:30", "06:30", 30)
    assert fakes.schedule.calls == [("install", "01:30")]


@pytest.mark.parametrize("args", [("--at", "25:00"), ("--until", "7:00"), ("--at", "07:00")])
def test_on_refuses_a_bad_window(graph_home: Path, fakes: Fakes, args: tuple[str, str]) -> None:
    # 07:00 to the default stop 07:00 is the same time.
    result = backfill(graph_home, "on", *args)

    assert result.exit_code == 1
    assert fakes.schedule.calls == []
    assert not backfill_settings_path(graph_home).exists()


def test_a_failed_install_keeps_the_settings_and_ends_with_1(graph_home: Path, fakes: Fakes) -> None:
    fakes.schedule.fail = "launchctl exited 5: Input/output error"

    result = backfill(graph_home, "on", "--at", "03:00")

    assert result.exit_code == 1
    assert "schedule: not installed: launchctl exited 5: Input/output error" in result.output
    assert load_backfill_settings(backfill_settings_path(graph_home)).start == "03:00"


def test_on_off_macos_says_unsupported(graph_home: Path, fakes: Fakes) -> None:
    fakes.schedule.platform = "linux"

    result = backfill(graph_home, "on")

    assert result.exit_code == 0, result.output
    assert "schedule: unsupported on linux" in result.output


def test_off_removes_the_schedule(graph_home: Path, fakes: Fakes) -> None:
    backfill(graph_home, "on")

    result = backfill(graph_home, "off")

    assert result.exit_code == 0, result.output
    assert fakes.schedule.calls[-1] == ("remove", None)
    assert "schedule: removed" in result.output


def test_status_shows_schedule_window_remaining_records_blocked_and_last_run(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    alpha, beta, gone = tmp_path / "alpha", tmp_path / "beta", tmp_path / "gone"
    _session_part(alpha, "a1.md")
    _session_part(alpha, "a2.md")
    _session_part(beta, "b1.md", EX2)
    _session_part(beta, "b2.md")
    vaults({"alpha": alpha, "beta": beta, "gone": gone})
    fakes.attach.answers["a1.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_input")
    backfill(graph_home, "on", "--at", "02:00", "--until", "07:00")
    backfill(graph_home, "run")

    result = backfill(graph_home, "status")

    assert result.exit_code == 0, result.output
    lines = result.output.splitlines()
    assert f"schedule: installed {fakes.schedule.plist_path}" in lines
    assert "window: 02:00-07:00 (local)" in lines
    assert "vault alpha remaining=2 none=2 v1=0" in lines
    assert "vault beta remaining=0 none=0 v1=0" in lines
    assert "vault gone vault_missing" in lines
    assert "recorded: 1 no_facts=1" in lines
    assert "blocked: alpha input/2" in lines
    last = next(line for line in lines if line.startswith("last_run: "))
    assert " run done " in last
    assert last.endswith("skipped=2 written=1 remaining=0")


def test_status_without_runs_or_vault_map(graph_home: Path, fakes: Fakes) -> None:
    result = backfill(graph_home, "status")

    assert result.exit_code == 0, result.output
    lines = result.output.splitlines()
    assert "schedule: not_installed" in lines
    assert "window: 02:00-07:00 (local)" in lines
    assert any(line.startswith("vaults: ") for line in lines)
    assert "recorded: 0" in lines
    assert "blocked: none" in lines
    assert "last_run: none" in lines


def test_scheduled_outside_the_window_records_and_keeps_the_schedule(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md")
    vaults({"alpha": root})
    fakes.clock.at(9, 0)

    result = backfill(graph_home, "scheduled")

    assert result.exit_code == 0, result.output
    assert result.output.splitlines()[-1] == "stop: outside_window"
    assert fakes.lock_calls == 0
    assert fakes.server.built == []
    assert ("retire", None) not in fakes.schedule.calls
    [record] = runs(graph_home)
    assert (record["command"], record["stop"], record["done"]) == ("scheduled", "outside_window", False)


def test_scheduled_with_nothing_left_records_then_retires(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a.md")
    _session_part(beta, "b.md")
    vaults({"alpha": alpha, "beta": beta})
    fakes.clock.at(2, 0)
    fakes.attach.answers["a.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_input")
    log = graph_home / RUNS_LOG
    fakes.attach.on_call = lambda part: fakes.events.append("attach")
    original_retire = fakes.schedule.retire

    def retire() -> ScheduleResult:
        # The run record is on disk before the plist goes.
        fakes.events.append(f"record_written={log.exists()}")
        return original_retire()

    fakes.schedule.retire = retire  # type: ignore[method-assign]

    result = backfill(graph_home, "scheduled")

    assert result.exit_code == 0, result.output
    assert fakes.events[-2:] == ["record_written=True", "retire"]
    assert "schedule: removed (nothing left)" in result.output
    [record] = runs(graph_home)
    assert record["command"] == "scheduled"
    assert record["stop"] == "done"
    assert record["done"] is True
    assert record["remaining"] == 0
    assert record["blocked_parts"] == 1


def test_scheduled_with_parts_left_keeps_the_schedule(
    tmp_path: Path, graph_home: Path, fakes: Fakes, vaults: Callable[[dict[str, Path]], None]
) -> None:
    root = tmp_path / "alpha"
    _session_part(root, "a.md")
    vaults({"alpha": root})
    fakes.clock.at(2, 0)
    fakes.attach.answers["a.md"] = AttachFactsOutcome("failed", message="timed out")

    result = backfill(graph_home, "scheduled")

    assert result.exit_code == 1
    assert ("retire", None) not in fakes.schedule.calls
    [record] = runs(graph_home)
    assert (record["done"], record["remaining"]) == (False, 1)


def test_scheduled_is_hidden_and_the_commands_are_listed(graph_home: Path) -> None:
    result = runner.invoke(app, ["facts", "backfill", "--help"])

    assert result.exit_code == 0, result.output
    for name in ("run", "on", "off", "status"):
        assert name in result.output
    assert "scheduled" not in result.output
