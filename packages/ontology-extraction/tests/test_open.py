from __future__ import annotations

import subprocess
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
    monkeypatch.setenv("ONTO_DATA_DIR", str(tmp_path / "data"))


def project_folder(project: Path) -> Path:
    return launch.default_out(str(project / "x.md"), launch.Settings()).parent


def test_open_extracts_into_the_data_folder_and_runs_the_second_model_behind_the_page(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    settings_file(tmp_path, monkeypatch, 'model = "main"\nshadow_model = "second"\n')
    monkeypatch.chdir(tmp_path)
    (tmp_path / "spec.md").write_text(TEXT, encoding="utf-8")
    out = project_folder(tmp_path) / "spec"
    assert out.parent.parent == tmp_path / "data" / "projects"
    served: list[Any] = []

    def serve(session: Any, port: int, open_browser: bool) -> None:
        """In place of the page: stay "open" until the second model has left its line."""
        served.append((session.out, open_browser))
        deadline = time.monotonic() + 5
        while len(record.load_history(out)) < 2 and time.monotonic() < deadline:
            time.sleep(0.02)

    monkeypatch.setattr("ontology_extraction.review.serve", serve)
    assert main(["open", "spec.md", "--no-open"]) == 0
    assert served == [(out, False)]
    assert sorted(p.name for p in tmp_path.iterdir()) == ["config.toml", "data", "spec.md"]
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
    assert not (tmp_path / "data").exists()


def test_settings(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.setenv("ONTO_CONFIG", str(tmp_path / "none.toml"))
    assert launch.load_settings().pipeline == "typed"  # no file: the defaults
    settings_file(tmp_path, monkeypatch, 'modle = "typo"\n')
    with pytest.raises(ValueError, match="modle"):
        launch.load_settings()


def test_output_folder_is_per_project_under_the_data_folder(tmp_path: Path, monkeypatch: Any) -> None:
    for name in ("ONTO_DATA_DIR", "XDG_DATA_HOME"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("HOME", str(tmp_path / "home"))
    settings = launch.Settings()
    assert launch.data_root(settings) == tmp_path / "home" / ".local" / "share" / "onto"
    monkeypatch.setenv("XDG_DATA_HOME", str(tmp_path / "xdg"))
    assert launch.data_root(settings) == tmp_path / "xdg" / "onto"
    assert launch.data_root(launch.Settings(data_dir=str(tmp_path / "set"))) == tmp_path / "set"
    monkeypatch.setenv("ONTO_DATA_DIR", str(tmp_path / "env"))
    assert launch.data_root(launch.Settings(data_dir=str(tmp_path / "set"))) == tmp_path / "env"

    # The project is the git repository that holds the document, wherever the command runs.
    repo = tmp_path / "a" / "shop"
    (repo / ".git").mkdir(parents=True)
    (repo / "docs").mkdir()
    monkeypatch.chdir(tmp_path)
    out = launch.default_out(str(repo / "docs"), settings)
    assert out.name == "docs" and out.parent.name.startswith("shop-")
    assert out.parent.parent == tmp_path / "env" / "projects"
    assert launch.default_out(str(repo / "docs" / "login.v2.md"), settings).parent == out.parent
    # Two projects with the same folder name do not share a folder.
    other = tmp_path / "b" / "shop"
    (other / ".git").mkdir(parents=True)
    assert project_folder(other) != out.parent
    # Outside a git repository the folder the command runs in is the project.
    monkeypatch.chdir(tmp_path / "b")
    assert launch.default_out("spec.md", settings).parent.name.startswith("b-")


def test_a_worktree_shares_the_folder_of_its_repository(tmp_path: Path, monkeypatch: Any) -> None:
    monkeypatch.setenv("ONTO_DATA_DIR", str(tmp_path / "data"))
    repo = tmp_path / "shop"
    (repo / "docs").mkdir(parents=True)

    def git(*args: str) -> None:
        subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True)

    git("init", "-q")
    git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x")
    git("worktree", "add", "-q", str(repo / ".worktrees" / "feat"))
    elsewhere = tmp_path / "feat"
    git("worktree", "add", "-q", "-b", "other", str(elsewhere))
    settings = launch.Settings()
    main = launch.default_out(str(repo / "docs" / "spec.md"), settings)
    assert main.parent.name.startswith("shop-")
    for worktree in (repo / ".worktrees" / "feat", elsewhere):
        (worktree / "docs").mkdir(exist_ok=True)
        assert launch.default_out(str(worktree / "docs" / "spec.md"), settings) == main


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
