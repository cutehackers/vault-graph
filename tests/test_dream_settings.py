"""Dreaming settings and `vg dream on|off|status` (spec 2026-11-19 OD2, OD3, OD4)."""

from __future__ import annotations

import json
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest
from typer.testing import CliRunner

from tests.conftest import FakeLlamaHealth
from vault_graph.errors import CatalogError
from vault_graph.interface.cli.main import app
from vault_graph.interface.composition.adapters.claude_dream_judge import ClaudeDreamJudge
from vault_graph.interface.composition.adapters.dream_worker import select_dream_judge
from vault_graph.interface.composition.adapters.llama_dream_judge import LlamaDreamJudge
from vault_graph.operation.scope.dream_settings import (
    CLAUDE_DREAM_MODEL,
    DREAM_JUDGES,
    LOCAL_DREAM_ENDPOINT,
    DreamSettings,
    default_dream_model,
    dream_judged_path,
    dream_runs_path,
    dream_settings_path,
    read_dream_settings,
    save_dream_settings,
)
from vault_graph.operation.scope.facts_settings import LOCAL_FACTS_ENDPOINT

runner = CliRunner()

GEMMA = str(Path.home() / "llm" / "models" / "gemma-4-31B-it-Q4_K_M.gguf")

# A file as written before the judge could be chosen: no `judge`, no `endpoint`, and the only model there was.
VALID = {
    "version": 1,
    "enabled": True,
    "model": "claude-sonnet-5-5",
    "pending_cap": 10,
    "proposals_per_run": 10,
    "interval_hours": 24,
    "bundle_limit": 40,
    "due_exchanges": 20,
}


def _init_graph_home(tmp_path: Path) -> Path:
    vault = tmp_path / "vault"
    (vault / "wiki").mkdir(parents=True)
    (vault / "wiki" / "page.md").write_text("# Page\nBody\n", encoding="utf-8")
    graph_home = tmp_path / "graph-home"
    result = runner.invoke(app, ["init", "--vault", str(vault), "--graph-home", str(graph_home)])
    assert result.exit_code == 0, result.output
    return graph_home


def _write(path: Path, payload: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(payload if isinstance(payload, str) else json.dumps(payload), encoding="utf-8")


def test_paths_live_in_graph_home(tmp_path: Path) -> None:
    assert dream_settings_path(tmp_path) == tmp_path / "configs" / "dream.json"
    assert dream_judged_path(tmp_path) == tmp_path / "dream" / "judged.jsonl"
    assert dream_runs_path(tmp_path) == tmp_path / "logs" / "dream-runs.jsonl"


def test_missing_file_means_off_with_the_approved_limits(tmp_path: Path) -> None:
    reading = read_dream_settings(dream_settings_path(tmp_path))

    assert reading.source == "default"
    assert reading.problem is None
    assert reading.settings == DreamSettings(
        enabled=False,
        judge="llama-server",
        endpoint="http://127.0.0.1:8080",
        model=GEMMA,
        pending_cap=10,
        proposals_per_run=10,
        interval_hours=24,
        bundle_limit=40,
        due_exchanges=20,
    )
    assert CLAUDE_DREAM_MODEL == "claude-sonnet-5-5"
    assert DREAM_JUDGES == ("llama-server", "claude")
    assert LOCAL_DREAM_ENDPOINT == LOCAL_FACTS_ENDPOINT
    assert (default_dream_model("llama-server"), default_dream_model("claude")) == (GEMMA, "claude-sonnet-5-5")
    assert not dream_settings_path(tmp_path).exists()


def test_save_then_read_round_trips(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    settings = DreamSettings(enabled=True, judge="claude", model="claude-opus-5-5", pending_cap=4, due_exchanges=7)

    save_dream_settings(path, settings)

    assert read_dream_settings(path) == type(read_dream_settings(path))(settings=settings, source="file")
    saved = json.loads(path.read_text(encoding="utf-8"))
    assert (saved["version"], saved["judge"], saved["endpoint"], saved["model"]) == (
        1,
        "claude",
        "http://127.0.0.1:8080",
        "claude-opus-5-5",
    )


def test_a_local_judge_round_trips_with_its_endpoint_and_model(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    settings = DreamSettings(enabled=True, judge="llama-server", endpoint="http://127.0.0.1:9000", model="/m.gguf")

    save_dream_settings(path, settings)

    assert read_dream_settings(path).settings == settings


def test_a_file_written_before_judges_reads_as_llama_server_with_the_local_model(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "run_at": "02:30", "pending_cap": 3})

    reading = read_dream_settings(path)

    assert reading.source == "file"
    assert reading.problem is None
    assert reading.settings == DreamSettings(
        enabled=True, judge="llama-server", endpoint=LOCAL_FACTS_ENDPOINT, model=GEMMA, pending_cap=3, run_at="02:30"
    )
    # Reading does not rewrite the file; the next save writes `judge`.
    assert "judge" not in json.loads(path.read_text(encoding="utf-8"))
    save_dream_settings(path, reading.settings)
    assert json.loads(path.read_text(encoding="utf-8"))["judge"] == "llama-server"


def test_a_file_that_names_claude_keeps_claude_and_its_model(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "judge": "claude", "model": "claude-opus-5-5"})

    settings = read_dream_settings(path).settings

    assert (settings.judge, settings.model, settings.endpoint) == ("claude", "claude-opus-5-5", LOCAL_FACTS_ENDPOINT)


def test_save_refuses_an_unknown_judge(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)

    with pytest.raises(CatalogError, match="judge"):
        save_dream_settings(path, DreamSettings(judge="auto"))
    assert not path.exists()


@pytest.mark.parametrize(
    ("payload", "words"),
    [
        ("{not json", "not valid JSON"),
        ([1], "JSON object"),
        ({**VALID, "extra": 1}, "unknown keys"),
        ({key: value for key, value in VALID.items() if key != "model"}, "missing keys"),
        ({**VALID, "version": 2}, "version must be 1"),
        ({**VALID, "enabled": "yes"}, "enabled must be true or false"),
        ({**VALID, "model": ""}, "model must be a non-empty string"),
        ({**VALID, "judge": "auto"}, "judge must be one of"),
        ({**VALID, "judge": "claude", "endpoint": "ftp://x"}, "endpoint must be an http(s) URL"),
        ({**VALID, "endpoint": None}, "endpoint must be an http(s) URL"),
        ({**VALID, "pending_cap": 0}, "pending_cap must be a whole number of at least 1"),
        ({**VALID, "interval_hours": 1.5}, "interval_hours must be a whole number"),
        ({**VALID, "bundle_limit": True}, "bundle_limit must be a whole number"),
    ],
)
def test_a_broken_file_reads_as_off_with_the_reason(tmp_path: Path, payload: object, words: str) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, payload)

    reading = read_dream_settings(path)

    assert reading.source == "broken"
    assert reading.settings == DreamSettings()
    assert reading.problem is not None and words in reading.problem


def test_missing_file_runs_at_one_in_the_morning(tmp_path: Path) -> None:
    reading = read_dream_settings(dream_settings_path(tmp_path))

    assert DreamSettings().run_at == "01:00"
    assert reading.settings.run_at == "01:00"


def test_a_version_1_file_without_run_at_still_reads_from_the_file(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "enabled": True, "pending_cap": 3, "due_exchanges": 7})

    reading = read_dream_settings(path)

    assert reading.source == "file"
    assert reading.problem is None
    assert reading.settings == replace(DreamSettings(), enabled=True, pending_cap=3, due_exchanges=7, run_at="01:00")


@pytest.mark.parametrize("run_at", ["00:00", "23:59", "13:05"])
def test_a_valid_run_at_is_read_from_the_file(tmp_path: Path, run_at: str) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "run_at": run_at})

    reading = read_dream_settings(path)

    assert reading.source == "file"
    assert reading.settings.run_at == run_at


@pytest.mark.parametrize(
    "run_at", ["1:00", "24:00", "01:60", 1, "", "01:00:00", "0100", " 01:00", "01:0", "１２:００", None]
)
def test_a_bad_run_at_breaks_the_whole_file(tmp_path: Path, run_at: object) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "run_at": run_at})

    reading = read_dream_settings(path)

    assert reading.source == "broken"
    assert reading.settings == DreamSettings()
    assert reading.problem is not None and "run_at must be HH:MM" in reading.problem


def test_saving_always_writes_run_at_with_version_1(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)
    _write(path, {**VALID, "enabled": False})

    save_dream_settings(path, replace(read_dream_settings(path).settings, enabled=True))
    first = json.loads(path.read_text(encoding="utf-8"))
    assert first["run_at"] == "01:00"
    assert first["version"] == 1

    save_dream_settings(path, replace(DreamSettings(), run_at="23:59"))
    second = json.loads(path.read_text(encoding="utf-8"))
    assert second["run_at"] == "23:59"
    assert second["version"] == 1
    assert read_dream_settings(path).settings.run_at == "23:59"


@pytest.mark.parametrize("run_at", ["24:00", "1:00", ""])
def test_saving_a_bad_run_at_raises_and_keeps_the_file(tmp_path: Path, run_at: str) -> None:
    path = dream_settings_path(tmp_path)
    save_dream_settings(path, DreamSettings())
    before = path.read_bytes()

    with pytest.raises(CatalogError):
        save_dream_settings(path, replace(DreamSettings(), run_at=run_at))

    assert path.read_bytes() == before


def test_saving_invalid_settings_raises_and_writes_nothing(tmp_path: Path) -> None:
    path = dream_settings_path(tmp_path)

    with pytest.raises(CatalogError):
        save_dream_settings(path, replace(DreamSettings(), proposals_per_run=0))

    assert not path.exists()


def test_cli_status_is_off_before_anything_is_saved(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)

    result = runner.invoke(app, ["dream", "status", "--graph-home", str(graph_home)])

    assert result.exit_code == 0, result.output
    assert result.output.splitlines()[:4] == [
        "dream: off",
        "judge: llama-server",
        f"model: {GEMMA}",
        "endpoint: http://127.0.0.1:8080",
    ]
    assert "claude-sonnet" not in result.output
    assert "pending_cap=10 proposals_per_run=10 interval_hours=24 bundle_limit=40 due_exchanges=20" in result.output
    assert "settings: default (no file)" in result.output


def test_cli_on_and_off_keep_saved_limits(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)
    path = dream_settings_path(graph_home)
    _write(path, {**VALID, "enabled": False, "pending_cap": 3})

    on = runner.invoke(app, ["dream", "on", "--graph-home", str(graph_home)])
    assert on.exit_code == 0, on.output
    assert "dream: on llama-server" in on.output
    assert read_dream_settings(path).settings == replace(DreamSettings(), enabled=True, pending_cap=3)
    assert json.loads(path.read_text(encoding="utf-8"))["judge"] == "llama-server"
    assert json.loads(path.read_text(encoding="utf-8"))["model"] == GEMMA

    off = runner.invoke(app, ["dream", "off", "--graph-home", str(graph_home)])
    assert off.exit_code == 0, off.output
    assert "dream: off" in off.output
    assert read_dream_settings(path).settings == replace(DreamSettings(), enabled=False, pending_cap=3)


def test_cli_on_replaces_a_broken_file_and_status_shows_the_problem(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)
    path = dream_settings_path(graph_home)
    _write(path, "{broken")

    status = runner.invoke(app, ["dream", "status", "--graph-home", str(graph_home)])
    assert "dream: off" in status.output
    assert "settings: broken" in status.output
    assert "problem: dream settings file is not valid JSON" in status.output

    on = runner.invoke(app, ["dream", "on", "--graph-home", str(graph_home)])
    assert on.exit_code == 0, on.output
    assert read_dream_settings(path).settings == replace(DreamSettings(), enabled=True)


def test_cli_needs_an_initialized_graph_home(tmp_path: Path) -> None:
    result = runner.invoke(app, ["dream", "on", "--graph-home", str(tmp_path / "none")])

    assert result.exit_code == 1
    assert "graph_home_not_initialized" in result.output


def _dream(graph_home: Path, *args: str) -> Any:
    return runner.invoke(app, ["dream", *args, "--graph-home", str(graph_home)])


def test_cli_on_uses_claude_only_when_the_judge_option_names_it(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)
    path = dream_settings_path(graph_home)

    plain = _dream(graph_home, "on")
    assert plain.exit_code == 0, plain.output
    assert "dream: on llama-server" in plain.output
    assert read_dream_settings(path).settings == replace(DreamSettings(), enabled=True)
    assert isinstance(select_dream_judge(read_dream_settings(path).settings), LlamaDreamJudge)

    chosen = _dream(graph_home, "on", "--judge", "claude")
    assert chosen.exit_code == 0, chosen.output
    assert "dream: on claude" in chosen.output
    settings = read_dream_settings(path).settings
    assert (settings.enabled, settings.judge, settings.model) == (True, "claude", "claude-sonnet-5-5")
    judge = select_dream_judge(settings)
    assert isinstance(judge, ClaudeDreamJudge) and judge.model == "claude-sonnet-5-5"

    status = _dream(graph_home, "status").output
    assert status.splitlines()[:3] == ["dream: on", "judge: claude", "model: claude-sonnet-5-5"]
    assert "endpoint:" not in status


def test_cli_on_keeps_a_saved_claude_judge_and_its_model_until_another_is_named(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)
    path = dream_settings_path(graph_home)
    save_dream_settings(path, DreamSettings(enabled=False, judge="claude", model="claude-opus-5-5"))

    assert _dream(graph_home, "off").exit_code == 0
    assert _dream(graph_home, "on").exit_code == 0
    kept = read_dream_settings(path).settings
    assert (kept.judge, kept.model) == ("claude", "claude-opus-5-5")
    assert _dream(graph_home, "on", "--judge", "claude").exit_code == 0
    assert read_dream_settings(path).settings.model == "claude-opus-5-5"

    back = _dream(graph_home, "on", "--judge", "llama-server")
    assert back.exit_code == 0, back.output
    local = read_dream_settings(path).settings
    assert (local.judge, local.model) == ("llama-server", GEMMA)
    assert isinstance(select_dream_judge(local), LlamaDreamJudge)


def test_cli_on_refuses_an_unknown_judge_and_writes_nothing(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)

    result = _dream(graph_home, "on", "--judge", "auto")

    assert result.exit_code == 1
    assert "unknown dream judge 'auto'; available: llama-server, claude" in result.output
    assert not dream_settings_path(graph_home).exists()


def test_cli_status_says_when_the_local_server_does_not_answer(
    tmp_path: Path, fake_llama_health: FakeLlamaHealth
) -> None:
    graph_home = _init_graph_home(tmp_path)
    assert _dream(graph_home, "on").exit_code == 0

    down = _dream(graph_home, "status").output
    fake_llama_health.up = True
    up = _dream(graph_home, "status").output

    assert (
        "judge: llama-server (not answering at http://127.0.0.1:8080; start llama-server there, "
        "or run `vg dream on --judge claude`)\n"
    ) in down
    assert "judge: llama-server\n" in up
    assert fake_llama_health.calls == [("http://127.0.0.1:8080", 1.0)] * 2


def test_cli_status_of_a_file_written_before_judges_shows_the_local_judge(tmp_path: Path) -> None:
    graph_home = _init_graph_home(tmp_path)
    _write(dream_settings_path(graph_home), {**VALID, "enabled": False})

    status = _dream(graph_home, "status").output

    assert status.splitlines()[:3] == ["dream: off", "judge: llama-server", f"model: {GEMMA}"]
    assert "settings: file" in status


def test_cli_help_names_both_judges() -> None:
    on_help = runner.invoke(app, ["dream", "on", "--help"]).output
    run_help = " ".join(runner.invoke(app, ["dream", "run", "--help"]).output.split())

    assert "--judge" in on_help and "llama-server" in on_help and "claude" in on_help
    assert "local llama-server unless" in run_help
    assert "It runs the logged-in Claude Code" not in run_help
