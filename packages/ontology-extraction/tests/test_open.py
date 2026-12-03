from __future__ import annotations

import sys
import time
from pathlib import Path
from typing import Any

import pytest
from test_corrections import fake_clients
from test_typed import TEXT

from ontology_extraction import launch, record
from ontology_extraction.cli import main


def settings_file(tmp_path: Path, monkeypatch: Any, text: str) -> None:
    path = tmp_path / "config.toml"
    path.write_text(text, encoding="utf-8")
    monkeypatch.setenv("ONTO_CONFIG", str(path))


def test_open_extracts_into_the_project_and_runs_the_second_model_behind_the_page(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    settings_file(tmp_path, monkeypatch, 'model = "main"\nshadow_model = "second"\n')
    monkeypatch.chdir(tmp_path)
    (tmp_path / "spec.md").write_text(TEXT, encoding="utf-8")
    out = tmp_path / ".vg" / "ontology" / "spec"
    served: list[Any] = []

    def serve(session: Any, port: int, open_browser: bool) -> None:
        """In place of the page: stay "open" until the second model has left its line."""
        served.append((session.out, open_browser))
        deadline = time.monotonic() + 5
        while len(record.load_history(out)) < 2 and time.monotonic() < deadline:
            time.sleep(0.02)

    monkeypatch.setattr("ontology_extraction.review.serve", serve)
    assert main(["open", "spec.md", "--no-open"]) == 0
    assert served == [(Path(".vg/ontology/spec"), False)]
    assert (out / "ontology.html").exists() and (out / "ontology.json").exists()
    assert sorted(record.load_extracted(out)) == ["main", "second"]
    rows = record.load_history(out)
    assert [[m["model"] for m in row["models"]] for row in rows] == [["main"], ["main", "second"]]
    assert rows[1]["agreement"]["entities"]["shared"] == 3


def test_open_says_what_to_do_when_no_server_answers(tmp_path: Path, monkeypatch: Any, capsys: Any) -> None:
    settings_file(tmp_path, monkeypatch, 'base_url = "http://127.0.0.1:9/v1"\n')
    monkeypatch.chdir(tmp_path)
    (tmp_path / "spec.md").write_text(TEXT, encoding="utf-8")
    assert main(["open", "spec.md", "--no-open"]) == 2
    assert "server = [...]" in capsys.readouterr().err
    assert not (tmp_path / ".vg").exists()


def test_settings_and_output_folder(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.setenv("ONTO_CONFIG", str(tmp_path / "none.toml"))
    assert launch.load_settings().pipeline == "typed"  # no file: the defaults
    settings_file(tmp_path, monkeypatch, 'modle = "typo"\n')
    with pytest.raises(ValueError, match="modle"):
        launch.load_settings()
    (tmp_path / "docs").mkdir()
    assert launch.default_out(str(tmp_path / "docs")) == Path(".vg/ontology/docs")
    assert launch.default_out("specs/login.v2.md") == Path(".vg/ontology/login.v2")


def test_a_server_the_command_started_is_stopped_afterwards(tmp_path: Path) -> None:
    marker = tmp_path / "started"
    script = f"import pathlib, time; pathlib.Path({str(marker)!r}).touch(); time.sleep(60)"
    settings = launch.Settings(server=[sys.executable, "-c", script], server_start_seconds=10)
    with launch.model_server(settings, marker.exists):
        assert marker.exists()
    # Nothing to stop when a server already answers.
    with launch.model_server(launch.Settings(), lambda: True):
        pass
    quits = launch.Settings(server=[sys.executable, "-c", "pass"], server_start_seconds=10)
    with pytest.raises(RuntimeError, match="stopped as it started"), launch.model_server(quits, lambda: False):
        pass
