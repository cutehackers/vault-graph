"""The backfill's llama-server lifecycle (spec 2026-11-30-facts-backfill D11, D12, I4, F4, F13, A8).

Every test injects the process starter, `/health`, the clock and the signal sender, so no test starts a real
llama-server or signals another process (I6). The one test of the real starter runs this Python, not llama-server.
"""

from __future__ import annotations

import signal
import sys
from collections.abc import Sequence
from pathlib import Path

import pytest

from vault_graph.interface.composition.adapters.llama_server_process import (
    DEFAULT_SERVER_ARGS,
    LlamaServerProcess,
    start_server_process,
)

ENDPOINT = "http://127.0.0.1:8080"


class FakeClock:
    """A monotonic clock that only moves when the code sleeps."""

    def __init__(self) -> None:
        self.now = 0.0
        self.sleeps: list[float] = []

    def __call__(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.sleeps.append(seconds)
        self.now += seconds


class FakeProcess:
    """A started server. It exits when told to, or on a signal when `exits_on` names it."""

    def __init__(self, pid: int, *, exits_on: frozenset[int] = frozenset({signal.SIGTERM, signal.SIGKILL})) -> None:
        self.pid = pid
        self.returncode: int | None = None
        self.exits_on = exits_on
        self.waited = False

    def receive(self, sig: int) -> None:
        if sig in self.exits_on:
            self.returncode = -sig

    def poll(self) -> int | None:
        return self.returncode

    def wait(self, timeout: float | None = None) -> int:
        self.waited = True
        assert self.returncode is not None, "wait() on a live fake would block"
        return self.returncode


class FakeStarter:
    def __init__(self, process: FakeProcess | None = None, *, error: OSError | None = None) -> None:
        self.process = process if process is not None else FakeProcess(4242)
        self.error = error
        self.calls: list[tuple[list[str], Path]] = []

    def __call__(self, argv: Sequence[str], log_path: Path) -> FakeProcess:
        self.calls.append((list(argv), log_path))
        if self.error is not None:
            raise self.error
        return self.process


class FakeHealth:
    """Answers from a script of booleans; the last answer repeats."""

    def __init__(self, answers: Sequence[bool]) -> None:
        self.answers = list(answers)
        self.calls: list[str] = []

    def __call__(self, endpoint: str) -> bool:
        self.calls.append(endpoint)
        if len(self.answers) > 1:
            return self.answers.pop(0)
        return self.answers[0]


class FakeSignals:
    def __init__(self, processes: Sequence[FakeProcess]) -> None:
        self.by_pid = {process.pid: process for process in processes}
        self.sent: list[tuple[int, int]] = []

    def __call__(self, pid: int, sig: int) -> None:
        self.sent.append((pid, sig))
        self.by_pid[pid].receive(sig)


class DelayedExitProcess(FakeProcess):
    """Ignores signals and exits `delay` seconds after SIGTERM by the fake clock."""

    def __init__(self, pid: int, clock: FakeClock, *, delay: float) -> None:
        super().__init__(pid, exits_on=frozenset())
        self.clock = clock
        self.delay = delay
        self.exit_at: float | None = None

    def receive(self, sig: int) -> None:
        if sig == signal.SIGTERM:
            self.exit_at = self.clock.now + self.delay

    def poll(self) -> int | None:
        if self.exit_at is not None and self.clock.now >= self.exit_at:
            self.returncode = 0
        return self.returncode


class GoneSignals(FakeSignals):
    """The process ended on its own before the signal arrived."""

    def __call__(self, pid: int, sig: int) -> None:
        self.sent.append((pid, sig))
        self.by_pid[pid].returncode = -9
        raise ProcessLookupError(pid)


@pytest.fixture
def files(tmp_path: Path) -> tuple[Path, Path]:
    binary = tmp_path / "bin" / "llama-server"
    binary.parent.mkdir()
    binary.write_text("#!/bin/sh\nexit 0\n")
    binary.chmod(0o755)
    model = tmp_path / "models" / "model.gguf"
    model.parent.mkdir()
    model.write_bytes(b"gguf")
    return binary, model


def make_server(
    tmp_path: Path,
    files: tuple[Path, Path],
    *,
    starter: FakeStarter,
    health: FakeHealth,
    clock: FakeClock,
    signals: FakeSignals,
    ready_s: float = 600.0,
    server_args: Sequence[str] = DEFAULT_SERVER_ARGS,
    endpoint: str = ENDPOINT,
) -> LlamaServerProcess:
    binary, model = files
    return LlamaServerProcess(
        graph_home=tmp_path / "home",
        server_binary=str(binary),
        model=str(model),
        endpoint=endpoint,
        server_args=server_args,
        server_ready_s=ready_s,
        start=starter,
        health=health,
        clock=clock,
        sleep=clock.sleep,
        send_signal=signals,
    )


def test_default_server_args_are_128k_context() -> None:
    assert tuple(DEFAULT_SERVER_ARGS) == ("--ctx-size", "131072")


def test_server_already_answering_is_used_and_never_stopped(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter, health, clock = FakeStarter(), FakeHealth([True]), FakeClock()
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    readiness = server.ensure_ready()
    server.stop()

    assert readiness.status == "already_running"
    assert readiness.ready
    assert starter.calls == []
    assert signals.sent == []
    assert health.calls == [ENDPOINT]


def test_server_with_other_model_already_answering_is_kept(tmp_path: Path, files: tuple[Path, Path]) -> None:
    # F13: `/health` says nothing about the model; a running server is used as it is and left running.
    starter, health, clock = FakeStarter(), FakeHealth([True]), FakeClock()
    signals = FakeSignals([starter.process])
    binary, _ = files
    other_model = tmp_path / "not-the-running-model.gguf"
    server = LlamaServerProcess(
        graph_home=tmp_path / "home",
        server_binary=str(binary),
        model=str(other_model),
        endpoint=ENDPOINT,
        server_args=DEFAULT_SERVER_ARGS,
        server_ready_s=600.0,
        start=starter,
        health=health,
        clock=clock,
        sleep=clock.sleep,
        send_signal=signals,
    )

    assert server.ensure_ready().status == "already_running"
    server.stop()
    assert starter.calls == []
    assert signals.sent == []


def test_starts_server_with_command_line_and_log_then_waits_for_200(tmp_path: Path, files: tuple[Path, Path]) -> None:
    binary, model = files
    starter, clock = FakeStarter(), FakeClock()
    # Down before start, then 503 (loading) twice, then 200.
    health = FakeHealth([False, False, False, True])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    readiness = server.ensure_ready()

    assert readiness.status == "started"
    assert readiness.ready
    assert starter.calls == [
        (
            [str(binary), "-m", str(model), "--host", "127.0.0.1", "--port", "8080", "--ctx-size", "131072"],
            tmp_path / "home" / "logs" / "llama-server.log",
        )
    ]
    assert clock.sleeps == [5.0, 5.0, 5.0]
    assert len(health.calls) == 4
    assert signals.sent == []


def test_host_port_come_from_endpoint_and_server_args_follow(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter, clock = FakeStarter(), FakeClock()
    health = FakeHealth([False, True])
    signals = FakeSignals([starter.process])
    server = make_server(
        tmp_path,
        files,
        starter=starter,
        health=health,
        clock=clock,
        signals=signals,
        endpoint="http://localhost:9191/",
        server_args=["--ctx-size", "32768", "-ngl", "99"],
    )

    assert server.ensure_ready().status == "started"
    argv = starter.calls[0][0]
    assert argv[3:] == ["--host", "localhost", "--port", "9191", "--ctx-size", "32768", "-ngl", "99"]


def test_stop_sends_sigterm_only_to_started_pid(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter, clock = FakeStarter(FakeProcess(5150)), FakeClock()
    health = FakeHealth([False, True])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    server.ensure_ready()
    server.stop()
    server.stop()

    assert signals.sent == [(5150, signal.SIGTERM)]
    assert starter.process.waited


def test_stop_sends_sigkill_when_still_alive_after_30_seconds(tmp_path: Path, files: tuple[Path, Path]) -> None:
    process = FakeProcess(5151, exits_on=frozenset({signal.SIGKILL}))
    starter, clock = FakeStarter(process), FakeClock()
    health = FakeHealth([False, True])
    signals = FakeSignals([process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    server.ensure_ready()
    stop_started = clock.now
    server.stop()

    assert signals.sent == [(5151, signal.SIGTERM), (5151, signal.SIGKILL)]
    assert clock.now - stop_started >= 30.0
    assert process.waited


def test_stop_does_not_kill_when_process_ends_within_30_seconds(tmp_path: Path, files: tuple[Path, Path]) -> None:
    clock = FakeClock()
    process = DelayedExitProcess(5152, clock, delay=12.0)
    starter = FakeStarter(process)
    health = FakeHealth([False, True])
    signals = FakeSignals([process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)
    server.ensure_ready()

    server.stop()

    assert signals.sent == [(5152, signal.SIGTERM)]
    assert process.waited


def test_not_ready_within_server_ready_s_stops_started_process(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter, clock = FakeStarter(FakeProcess(6000)), FakeClock()
    health = FakeHealth([False])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals, ready_s=20.0)

    readiness = server.ensure_ready()

    assert readiness.status == "server_not_ready"
    assert not readiness.ready
    assert "20" in readiness.reason
    assert "time" in readiness.reason
    assert signals.sent == [(6000, signal.SIGTERM)]
    assert clock.now <= 20.0 + 5.0 + 30.0
    server.stop()
    assert signals.sent == [(6000, signal.SIGTERM)]


def test_missing_binary_is_not_ready_and_starts_nothing(tmp_path: Path, files: tuple[Path, Path]) -> None:
    _, model = files
    starter, clock, health = FakeStarter(), FakeClock(), FakeHealth([False])
    signals = FakeSignals([starter.process])
    server = LlamaServerProcess(
        graph_home=tmp_path / "home",
        server_binary=str(tmp_path / "missing" / "llama-server"),
        model=str(model),
        endpoint=ENDPOINT,
        server_args=DEFAULT_SERVER_ARGS,
        server_ready_s=600.0,
        start=starter,
        health=health,
        clock=clock,
        sleep=clock.sleep,
        send_signal=signals,
    )

    readiness = server.ensure_ready()

    assert readiness.status == "server_not_ready"
    assert "binary" in readiness.reason
    assert starter.calls == []
    assert signals.sent == []


def test_missing_model_is_not_ready_and_starts_nothing(tmp_path: Path, files: tuple[Path, Path]) -> None:
    binary, _ = files
    starter, clock, health = FakeStarter(), FakeClock(), FakeHealth([False])
    signals = FakeSignals([starter.process])
    server = LlamaServerProcess(
        graph_home=tmp_path / "home",
        server_binary=str(binary),
        model=str(tmp_path / "missing.gguf"),
        endpoint=ENDPOINT,
        server_args=DEFAULT_SERVER_ARGS,
        server_ready_s=600.0,
        start=starter,
        health=health,
        clock=clock,
        sleep=clock.sleep,
        send_signal=signals,
    )

    readiness = server.ensure_ready()

    assert readiness.status == "server_not_ready"
    assert "model" in readiness.reason
    assert starter.calls == []


def test_starter_error_is_not_ready(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter = FakeStarter(error=PermissionError("denied"))
    clock, health = FakeClock(), FakeHealth([False])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    readiness = server.ensure_ready()

    assert readiness.status == "server_not_ready"
    assert "denied" in readiness.reason
    assert signals.sent == []


def test_early_exit_is_not_ready_with_exit_code(tmp_path: Path, files: tuple[Path, Path]) -> None:
    # A port held by another program makes llama-server exit at once (F4).
    process = FakeProcess(7000)
    starter, clock = FakeStarter(process), FakeClock()
    health = FakeHealth([False])
    signals = FakeSignals([process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)
    process.returncode = 1

    readiness = server.ensure_ready()

    assert readiness.status == "server_not_ready"
    assert "exit" in readiness.reason
    assert "1" in readiness.reason
    assert signals.sent == []
    assert clock.now == 5.0


def test_answers_asks_health(tmp_path: Path, files: tuple[Path, Path]) -> None:
    starter, clock = FakeStarter(), FakeClock()
    health = FakeHealth([True, False])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    assert server.answers() is True
    assert server.answers() is False


def test_stop_ignores_process_already_gone(tmp_path: Path, files: tuple[Path, Path]) -> None:
    process = FakeProcess(8000)
    starter, clock = FakeStarter(process), FakeClock()
    health = FakeHealth([False, True])
    signals = GoneSignals([process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)
    server.ensure_ready()

    server.stop()

    assert signals.sent == [(8000, signal.SIGTERM)]


def test_real_starter_appends_log_in_new_session(tmp_path: Path) -> None:
    # Runs this Python, never llama-server.
    log_path = tmp_path / "home" / "logs" / "llama-server.log"
    log_path.parent.mkdir(parents=True)
    log_path.write_text("earlier\n")
    script = "import os, sys; print(os.getsid(0) == os.getpid()); print('err', file=sys.stderr)"

    process = start_server_process([sys.executable, "-c", script], log_path)
    assert process.wait(timeout=30) == 0

    lines = log_path.read_text().splitlines()
    assert lines[0] == "earlier"
    assert "True" in lines
    assert "err" in lines


def test_a_started_server_that_stops_answering_is_still_stopped_by_pid(
    tmp_path: Path, files: tuple[Path, Path]
) -> None:
    # A8, F5: backfill asks `answers` after a failed call, then stops what it started.
    starter, clock = FakeStarter(FakeProcess(7070)), FakeClock()
    health = FakeHealth([False, True, False])
    signals = FakeSignals([starter.process])
    server = make_server(tmp_path, files, starter=starter, health=health, clock=clock, signals=signals)

    assert server.ensure_ready().status == "started"
    assert not server.answers()
    server.stop()

    assert signals.sent == [(7070, signal.SIGTERM)]
