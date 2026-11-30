"""Read and write the facts backfill settings file `<graph-home>/configs/backfill.json` (spec 2026-11-30-facts-backfill
D9, D12).

The file holds `version`, the nightly window `start` and `stop` (local "HH:MM"), and how backfill starts
llama-server: `server_binary`, `server_args`, and `server_ready_s`, the seconds it waits for `/health`. A missing
file means the defaults. A file that exists must have `version`; every other key it leaves out takes its default,
and every save writes all keys. A broken file raises `CatalogError` rather than falling back, so a scheduled run
never works outside the hours the person chose.

When `stop` is earlier than `start` the window runs into the next day (23:00 to 05:00). The same `start` and `stop`
is refused. `server_args` never holds the model path, host, or port: backfill adds those from `facts.json` (D12).

The settings live apart from `facts.json` because an older install reads unknown keys there as a broken file and
turns extraction off (D9).
"""

from __future__ import annotations

import json
import os
import stat
import tempfile
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any

from vault_graph.errors import CatalogError
from vault_graph.operation.scope.dream_settings import is_valid_run_at

_FORMAT_VERSION = 1
_MAX_BYTES = 4096
_KEYS = frozenset({"version", "start", "stop", "server_binary", "server_args", "server_ready_s"})
# Backfill passes these itself from the `facts.json` endpoint and model (D11, D12).
_RESERVED_SERVER_FLAGS = ("-m", "--model", "--host", "--port")

DEFAULT_START = "02:00"
DEFAULT_STOP = "07:00"
DEFAULT_SERVER_BINARY = "/opt/homebrew/bin/llama-server"
DEFAULT_SERVER_ARGS: tuple[str, ...] = ("--ctx-size", "131072")
DEFAULT_SERVER_READY_S = 600


@dataclass(frozen=True)
class BackfillSettings:
    start: str = DEFAULT_START
    stop: str = DEFAULT_STOP
    server_binary: str = DEFAULT_SERVER_BINARY
    server_args: tuple[str, ...] = DEFAULT_SERVER_ARGS
    server_ready_s: int = DEFAULT_SERVER_READY_S


def backfill_settings_path(graph_home_path: Path) -> Path:
    """The only place that names the backfill settings file inside a Graph Home."""
    return graph_home_path / "configs" / "backfill.json"


def load_backfill_settings(path: Path) -> BackfillSettings:
    """The settings in ``path``, or the defaults when it does not exist. Any other problem raises `CatalogError`."""
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except FileNotFoundError:
        return BackfillSettings()
    except OSError as exc:
        raise CatalogError(f"backfill settings file is not a readable regular file: {path}") from exc
    try:
        with os.fdopen(fd, "rb") as stream:
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                raise CatalogError(f"backfill settings file is not a regular file: {path}")
            raw = stream.read(_MAX_BYTES + 1)
    except OSError as exc:
        raise CatalogError(f"backfill settings file cannot be read: {path}") from exc
    if len(raw) > _MAX_BYTES:
        raise CatalogError(f"backfill settings file is larger than {_MAX_BYTES} bytes: {path}")
    try:
        payload = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise CatalogError(f"backfill settings file is not valid JSON: {path}") from exc
    return _settings_from_payload(path, payload)


def save_backfill_settings(path: Path, settings: BackfillSettings) -> None:
    """Write every key through a temporary file and `os.replace`. Invalid settings raise `CatalogError`."""
    payload: dict[str, Any] = {
        "version": _FORMAT_VERSION,
        "start": settings.start,
        "stop": settings.stop,
        "server_binary": settings.server_binary,
        "server_args": list(settings.server_args),
        "server_ready_s": settings.server_ready_s,
    }
    _settings_from_payload(path, payload)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, prefix=".backfill-", suffix=".tmp", delete=False
        ) as stream:
            temporary = stream.name
            json.dump(payload, stream)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None and os.path.exists(temporary):
            os.unlink(temporary)


def backfill_window(settings: BackfillSettings, now: datetime) -> tuple[datetime, datetime] | None:
    """The ``(start, stop)`` of the window that holds ``now``, or None when ``now`` is outside every window.

    The window is ``[start, stop)``. When ``stop`` is earlier than ``start`` it ends the next day, so with 23:00 to
    05:00 a run at 00:30 belongs to the window that began at 23:00 the day before. The result keeps the
    ``tzinfo`` of ``now``.
    """
    start_hour, start_minute = _hour_minute(settings.start)
    stop_hour, stop_minute = _hour_minute(settings.stop)
    length = timedelta(hours=stop_hour - start_hour, minutes=stop_minute - start_minute)
    if length <= timedelta(0):
        length += timedelta(days=1)
    today_start = now.replace(hour=start_hour, minute=start_minute, second=0, microsecond=0)
    for window_start in (today_start, today_start - timedelta(days=1)):
        window_stop = window_start + length
        if window_start <= now < window_stop:
            return window_start, window_stop
    return None


def _hour_minute(value: str) -> tuple[int, int]:
    hour, minute = value.split(":")
    return int(hour), int(minute)


def _settings_from_payload(path: Path, payload: Any) -> BackfillSettings:
    if not isinstance(payload, dict):
        raise CatalogError(f"backfill settings file must contain a JSON object: {path}")
    if unknown := sorted(set(payload) - _KEYS):
        raise CatalogError(f"backfill settings file has unknown keys {unknown}: {path}")
    if "version" not in payload:
        raise CatalogError(f"backfill settings file is missing keys ['version']: {path}")
    version = payload["version"]
    if type(version) is not int or version != _FORMAT_VERSION:
        raise CatalogError(f"backfill settings file version must be {_FORMAT_VERSION}, got {version!r}: {path}")
    start = payload.get("start", DEFAULT_START)
    stop = payload.get("stop", DEFAULT_STOP)
    for key, value in (("start", start), ("stop", stop)):
        if not is_valid_run_at(value):
            raise CatalogError(f"backfill settings file {key} must be HH:MM from 00:00 to 23:59, got {value!r}: {path}")
    if start == stop:
        raise CatalogError(f"backfill settings file start and stop are the same ({start}): {path}")
    server_binary = payload.get("server_binary", DEFAULT_SERVER_BINARY)
    if not isinstance(server_binary, str) or not server_binary:
        raise CatalogError(f"backfill settings file server_binary must be a non-empty string: {path}")
    server_args = payload.get("server_args", list(DEFAULT_SERVER_ARGS))
    if not isinstance(server_args, list) or not all(isinstance(item, str) for item in server_args):
        raise CatalogError(f"backfill settings file server_args must be a list of strings: {path}")
    for item in server_args:
        flag = item.split("=", 1)[0]
        if flag in _RESERVED_SERVER_FLAGS:
            raise CatalogError(
                f"backfill settings file server_args must not hold {flag}: backfill adds the model, host and port"
                f" from facts.json: {path}"
            )
    server_ready_s = payload.get("server_ready_s", DEFAULT_SERVER_READY_S)
    if type(server_ready_s) is not int or server_ready_s < 1:
        raise CatalogError(f"backfill settings file server_ready_s must be a whole number of at least 1: {path}")
    return BackfillSettings(
        start=start,
        stop=stop,
        server_binary=server_binary,
        server_args=tuple(server_args),
        server_ready_s=server_ready_s,
    )


__all__ = [
    "DEFAULT_SERVER_ARGS",
    "DEFAULT_SERVER_BINARY",
    "DEFAULT_SERVER_READY_S",
    "DEFAULT_START",
    "DEFAULT_STOP",
    "BackfillSettings",
    "backfill_settings_path",
    "backfill_window",
    "load_backfill_settings",
    "save_backfill_settings",
]
