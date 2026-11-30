"""Check, start and stop the local llama-server for the fact backfill (spec 2026-11-30-facts-backfill D11, D12, I4).

``LlamaServerProcess.ensure_ready`` first asks `GET <endpoint>/health`. A server that already answers 200 is used
as it is and never stopped, even when it serves a different model (I4, F13). Otherwise it runs
`server_binary -m <model> --host <host> --port <port> <server_args>` in a new session, takes host and port from the
endpoint, and appends the output to `logs/llama-server.log` under the Graph Home. It then asks `/health` every
5 seconds: 503 while the model loads counts as not yet, 200 as ready. A missing binary or model file, a start
error, an early exit (for example the port is taken) or no 200 within `server_ready_s` all answer
``server_not_ready`` with the reason, after stopping the process it started (F4).

``stop`` signals only the process id this object started: SIGTERM, then SIGKILL when the process is still alive
30 seconds later. It does nothing when the server was already running.

The process starter, `/health`, the clock, the sleep and the signal sender are injected, so tests never start a
real llama-server or signal another process (I6).
"""

from __future__ import annotations

import os
import shutil
import signal
import subprocess
import time
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, Protocol
from urllib.parse import urlsplit

from vault_graph.interface.composition.adapters.llama_health import (
    WORKER_HEALTH_TIMEOUT_SECONDS,
    llama_server_answers,
)

DEFAULT_SERVER_ARGS: tuple[str, ...] = ("--ctx-size", "131072")
"""D12: the pilot server ran with a 128k context."""
LLAMA_SERVER_LOG = Path("logs") / "llama-server.log"
HEALTH_POLL_SECONDS = 5.0
STOP_GRACE_SECONDS = 30.0
_STOP_POLL_SECONDS = 0.5

ServerReadinessStatus = Literal["already_running", "started", "server_not_ready"]


class ServerProcess(Protocol):
    """The part of `subprocess.Popen` this module uses."""

    @property
    def pid(self) -> int: ...

    def poll(self) -> int | None: ...

    def wait(self, timeout: float | None = None) -> int: ...


ServerStarter = Callable[[Sequence[str], Path], ServerProcess]
HealthCheck = Callable[[str], bool]
SignalSender = Callable[[int, int], None]


@dataclass(frozen=True)
class ServerReadiness:
    """``already_running`` and ``started`` are ready; ``server_not_ready`` carries ``reason``."""

    status: ServerReadinessStatus
    reason: str = ""

    @property
    def ready(self) -> bool:
        return self.status != "server_not_ready"


def start_server_process(argv: Sequence[str], log_path: Path) -> ServerProcess:
    """Run ``argv`` in a new session with stdout and stderr appended to ``log_path``."""
    log_path.parent.mkdir(parents=True, exist_ok=True)
    with log_path.open("ab") as log:
        return subprocess.Popen(
            list(argv),
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )


def check_server_health(endpoint: str) -> bool:
    """True when `GET <endpoint>/health` answers 200."""
    return llama_server_answers(endpoint, timeout_seconds=WORKER_HEALTH_TIMEOUT_SECONDS)


def server_host_and_port(endpoint: str) -> tuple[str, int]:
    """Host and port of ``endpoint``. The port defaults to the scheme's port."""
    parts = urlsplit(endpoint)
    host = parts.hostname or "127.0.0.1"
    port = parts.port or (443 if parts.scheme == "https" else 80)
    return host, port


class LlamaServerProcess:
    """One backfill run's llama-server: use the running one, or start one and stop only that."""

    def __init__(
        self,
        *,
        graph_home: Path,
        server_binary: str,
        model: str,
        endpoint: str,
        server_ready_s: float,
        server_args: Sequence[str] = DEFAULT_SERVER_ARGS,
        start: ServerStarter = start_server_process,
        health: HealthCheck = check_server_health,
        clock: Callable[[], float] = time.monotonic,
        sleep: Callable[[float], None] = time.sleep,
        send_signal: SignalSender = os.kill,
    ) -> None:
        self._log_path = graph_home / LLAMA_SERVER_LOG
        self._server_binary = server_binary
        self._model = model
        self._endpoint = endpoint
        self._server_ready_s = server_ready_s
        self._server_args = tuple(server_args)
        self._start = start
        self._health = health
        self._clock = clock
        self._sleep = sleep
        self._send_signal = send_signal
        self._process: ServerProcess | None = None

    def command_line(self) -> list[str]:
        host, port = server_host_and_port(self._endpoint)
        return [
            self._server_binary,
            "-m",
            self._model,
            "--host",
            host,
            "--port",
            str(port),
            *self._server_args,
        ]

    def answers(self) -> bool:
        """True when `/health` answers 200 now."""
        return self._health(self._endpoint)

    def ensure_ready(self) -> ServerReadiness:
        """Use a server that already answers, or start one and wait up to ``server_ready_s`` for 200."""
        if self.answers():
            return ServerReadiness("already_running")
        if shutil.which(self._server_binary) is None:
            return ServerReadiness("server_not_ready", f"server binary not found: {self._server_binary}")
        if not Path(self._model).is_file():
            return ServerReadiness("server_not_ready", f"model file not found: {self._model}")
        try:
            self._process = self._start(self.command_line(), self._log_path)
        except OSError as error:
            return ServerReadiness("server_not_ready", f"server did not start: {error}")
        return self._wait_until_ready(self._process)

    def _wait_until_ready(self, process: ServerProcess) -> ServerReadiness:
        deadline = self._clock() + self._server_ready_s
        while True:
            self._sleep(HEALTH_POLL_SECONDS)
            exit_code = process.poll()
            if exit_code is not None:
                self._process = None
                return ServerReadiness("server_not_ready", f"server exited with code {exit_code}")
            if self.answers():
                return ServerReadiness("started")
            if self._clock() >= deadline:
                self.stop()
                return ServerReadiness(
                    "server_not_ready", f"server did not answer 200 within {self._server_ready_s:g}s (timed out)"
                )

    def stop(self) -> None:
        """SIGTERM the started process, SIGKILL it after 30 seconds. No-op when this object started nothing."""
        process, self._process = self._process, None
        if process is None:
            return
        if not self._signal(process, signal.SIGTERM):
            return
        deadline = self._clock() + STOP_GRACE_SECONDS
        while process.poll() is None:
            if self._clock() >= deadline:
                if self._signal(process, signal.SIGKILL):
                    process.wait()
                return
            self._sleep(_STOP_POLL_SECONDS)
        process.wait()

    def _signal(self, process: ServerProcess, sig: int) -> bool:
        """Send ``sig`` to the started pid. False when the process is already gone."""
        try:
            self._send_signal(process.pid, sig)
        except ProcessLookupError:
            return False
        return True
