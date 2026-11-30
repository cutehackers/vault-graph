"""The backfill settings file `configs/backfill.json` (spec 2026-11-30-facts-backfill D9, D12, A9)."""

from __future__ import annotations

import json
from datetime import datetime
from pathlib import Path
from typing import Any

import pytest

from vault_graph.errors import CatalogError
from vault_graph.operation.scope.backfill_settings import (
    DEFAULT_SERVER_ARGS,
    BackfillSettings,
    backfill_settings_path,
    backfill_window,
    load_backfill_settings,
    save_backfill_settings,
)


def write(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload), encoding="utf-8")


def test_the_file_lives_in_configs(tmp_path: Path) -> None:
    assert backfill_settings_path(tmp_path) == tmp_path / "configs" / "backfill.json"


def test_a_missing_file_reads_as_the_defaults(tmp_path: Path) -> None:
    path = backfill_settings_path(tmp_path)

    settings = load_backfill_settings(path)

    assert settings == BackfillSettings()
    assert settings.start == "02:00"
    assert settings.stop == "07:00"
    assert settings.server_binary == "/opt/homebrew/bin/llama-server"
    assert settings.server_args == ("--ctx-size", "131072")
    assert DEFAULT_SERVER_ARGS == ("--ctx-size", "131072")
    assert settings.server_ready_s == 600
    assert not path.exists()


def test_save_writes_every_key_and_reads_back(tmp_path: Path) -> None:
    path = backfill_settings_path(tmp_path)
    settings = BackfillSettings(
        start="23:00",
        stop="05:00",
        server_binary="/usr/local/bin/llama-server",
        server_args=("--ctx-size", "65536", "--flash-attn"),
        server_ready_s=300,
    )

    save_backfill_settings(path, settings)

    assert json.loads(path.read_text(encoding="utf-8")) == {
        "version": 1,
        "start": "23:00",
        "stop": "05:00",
        "server_binary": "/usr/local/bin/llama-server",
        "server_args": ["--ctx-size", "65536", "--flash-attn"],
        "server_ready_s": 300,
    }
    assert load_backfill_settings(path) == settings
    assert [entry.name for entry in path.parent.iterdir()] == ["backfill.json"]


def test_a_file_with_only_some_keys_fills_in_the_defaults(tmp_path: Path) -> None:
    path = backfill_settings_path(tmp_path)
    write(path, {"version": 1, "start": "01:30"})

    assert load_backfill_settings(path) == BackfillSettings(start="01:30")


@pytest.mark.parametrize(
    ("payload", "words"),
    [
        ({"version": 1, "start": "02:00", "stop": "02:00"}, "same"),
        ({"version": 1, "extra": True}, "unknown keys"),
        ({"start": "02:00"}, "version"),
        ({"version": 2}, "version"),
        ({"version": True}, "version"),
        ({"version": 1, "start": "2:00"}, "start"),
        ({"version": 1, "stop": "24:00"}, "stop"),
        ({"version": 1, "server_binary": ""}, "server_binary"),
        ({"version": 1, "server_args": "--ctx-size 131072"}, "server_args"),
        ({"version": 1, "server_args": ["--ctx-size", 131072]}, "server_args"),
        ({"version": 1, "server_args": ["--port", "9000"]}, "--port"),
        ({"version": 1, "server_args": ["-m", "/models/x.gguf"]}, "-m"),
        ({"version": 1, "server_args": ["--host=0.0.0.0"]}, "--host"),
        ({"version": 1, "server_args": ["--model", "/models/x.gguf"]}, "--model"),
        ({"version": 1, "server_ready_s": 0}, "server_ready_s"),
        ({"version": 1, "server_ready_s": 1.5}, "server_ready_s"),
        ({"version": 1, "server_ready_s": True}, "server_ready_s"),
        (["version", 1], "object"),
    ],
)
def test_a_bad_file_is_refused(tmp_path: Path, payload: Any, words: str) -> None:
    path = backfill_settings_path(tmp_path)
    write(path, payload)

    with pytest.raises(CatalogError, match=words):
        load_backfill_settings(path)


def test_a_file_that_is_not_json_is_refused(tmp_path: Path) -> None:
    path = backfill_settings_path(tmp_path)
    path.parent.mkdir(parents=True)
    path.write_text("{not json", encoding="utf-8")

    with pytest.raises(CatalogError, match="JSON"):
        load_backfill_settings(path)


def test_save_refuses_the_same_start_and_stop_and_writes_nothing(tmp_path: Path) -> None:
    path = backfill_settings_path(tmp_path)

    with pytest.raises(CatalogError, match="same"):
        save_backfill_settings(path, BackfillSettings(start="03:00", stop="03:00"))

    assert not path.exists()


def test_the_window_ends_the_same_day_when_stop_is_later() -> None:
    settings = BackfillSettings(start="02:00", stop="07:00")

    assert backfill_window(settings, datetime(2026, 12, 1, 2, 0)) == (
        datetime(2026, 12, 1, 2, 0),
        datetime(2026, 12, 1, 7, 0),
    )
    assert backfill_window(settings, datetime(2026, 12, 1, 6, 59)) == (
        datetime(2026, 12, 1, 2, 0),
        datetime(2026, 12, 1, 7, 0),
    )
    assert backfill_window(settings, datetime(2026, 12, 1, 7, 0)) is None
    assert backfill_window(settings, datetime(2026, 12, 1, 1, 59)) is None


def test_the_window_runs_into_the_next_day_when_stop_is_earlier() -> None:
    settings = BackfillSettings(start="23:00", stop="05:00")

    assert backfill_window(settings, datetime(2026, 12, 1, 23, 30)) == (
        datetime(2026, 12, 1, 23, 0),
        datetime(2026, 12, 2, 5, 0),
    )
    assert backfill_window(settings, datetime(2026, 12, 2, 0, 30)) == (
        datetime(2026, 12, 1, 23, 0),
        datetime(2026, 12, 2, 5, 0),
    )
    assert backfill_window(settings, datetime(2026, 12, 2, 5, 0)) is None
    assert backfill_window(settings, datetime(2026, 12, 2, 12, 0)) is None
