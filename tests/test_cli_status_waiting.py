"""`vg status` prints what waits for the person: proposals to review and the cleanup backlog."""

from __future__ import annotations

import json
import threading
from pathlib import Path

import pytest
from typer.testing import CliRunner

from tests.helpers.graph_home import add_vault, init_graph_home
from vault_graph.context.pack.recall_backlog import MemoryBacklog
from vault_graph.interface.cli import status_waiting as waiting_module
from vault_graph.interface.cli.main import app
from vault_graph.interface.cli.status_waiting import CLEANUP_ACTION, REVIEW_ACTION, status_waiting
from vault_graph.interface.composition.adapters.vault_review_queue import VaultReviewQueue
from vault_graph.operation.integration.vault_map import open_vault_map
from vault_graph.operation.scope.vault_catalog import VaultCatalog

runner = CliRunner()


def _home(tmp_path: Path) -> tuple[Path, Path]:
    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    graph_home = tmp_path / "graph-home"
    init_graph_home(vault_root, graph_home)
    return graph_home, vault_root


def _proposal(vault_root: Path, review_id: str, *, status: str = "pending", kind: str = "memory-proposal") -> None:
    queue = vault_root / "scratch" / "review"
    queue.mkdir(parents=True, exist_ok=True)
    (queue / f"{review_id}.md").write_text(
        f"---\nreview_id: {review_id}\ntype: {kind}\nstatus: {status}\nsummary: s\n---\n# s\n", encoding="utf-8"
    )


class _Backlog:
    def __init__(self, backlog: MemoryBacklog | None = None, *, error: Exception | None = None) -> None:
        self._backlog = backlog
        self._error = error
        self.release = threading.Event()

    def count(self, cwd: Path) -> MemoryBacklog:
        if self._error is not None:
            raise self._error
        if self._backlog is None:
            self.release.wait(5)
            return MemoryBacklog(l1_notes=0, session_exchanges=0)
        return self._backlog


def _report(
    tmp_path: Path, catalog: VaultCatalog, backlog: _Backlog, *, budget_s: float = 3.0
) -> waiting_module.WaitingReport:
    return status_waiting(
        graph_home=tmp_path / "graph-home",
        catalog=catalog,
        vault_ids=tuple(entry.vault_id for entry in catalog.entries()),
        cwd=tmp_path,
        map_opening=open_vault_map(tmp_path / "vault-map.json"),
        backlog=backlog,
        budget_s=budget_s,
    )


@pytest.fixture
def linked(monkeypatch: pytest.MonkeyPatch) -> None:
    """Treat the folder as a project that vault-map.json links."""
    monkeypatch.setattr(waiting_module, "_is_linked_project", lambda cwd, map_opening, catalog: True)


def test_status_says_nothing_waits(tmp_path: Path) -> None:
    graph_home, _ = _home(tmp_path)

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home)])

    assert result.exit_code == 0, result.output
    lines = result.stdout.splitlines()
    assert "waiting: 0" in lines
    assert lines.index("waiting: 0") > next(i for i, line in enumerate(lines) if line.startswith("problems: "))


def test_status_counts_pending_proposals_and_names_vg_review(tmp_path: Path) -> None:
    graph_home, vault_root = _home(tmp_path)
    _proposal(vault_root, "a")
    _proposal(vault_root, "b")
    _proposal(vault_root, "done", status="accepted")
    _proposal(vault_root, "other", kind="lint")

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home)])

    assert result.exit_code == 0, result.output
    lines = result.stdout.splitlines()
    assert "waiting: 1" in lines
    assert "  review: default 2 proposals. Run `vg review`." in lines


def test_status_json_lists_what_waits(tmp_path: Path) -> None:
    graph_home, vault_root = _home(tmp_path)
    _proposal(vault_root, "a")

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home), "--format", "json"])

    payload = json.loads(result.stdout)
    assert payload["waiting"] == [{"kind": "review", "vault_id": "default", "count": 1, "action": REVIEW_ACTION}]
    assert payload["waiting_skipped"] == []
    assert payload["waiting_unknown"] is None


def test_every_registered_vault_with_proposals_gets_a_line_whichever_is_active(tmp_path: Path) -> None:
    graph_home, vault_root = _home(tmp_path)
    second = tmp_path / "second"
    (second / "wiki").mkdir(parents=True)
    add_vault(graph_home, "second", second)
    _proposal(vault_root, "a")
    _proposal(second, "b")

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home)])

    lines = result.stdout.splitlines()
    assert "waiting: 2" in lines
    assert "  review: default 1 proposal. Run `vg review`." in lines
    assert "  review: second 1 proposal. Run `vg review`." in lines


def test_a_folder_that_is_not_a_linked_project_gets_no_cleanup_line(tmp_path: Path) -> None:
    graph_home, vault_root = _home(tmp_path)
    catalog = init_graph_home(vault_root, graph_home)

    report = _report(tmp_path, catalog, _Backlog(MemoryBacklog(l1_notes=4, session_exchanges=457)))

    assert report.lines() == ["waiting: 0"]


def test_cleanup_backlog_of_a_linked_project_is_one_line(tmp_path: Path, linked: None) -> None:
    graph_home, vault_root = _home(tmp_path)
    catalog = init_graph_home(vault_root, graph_home)
    _proposal(vault_root, "a")

    report = _report(tmp_path, catalog, _Backlog(MemoryBacklog(l1_notes=4, session_exchanges=457)))

    assert report.lines() == [
        "waiting: 2",
        "  review: default 1 proposal. Run `vg review`.",
        '  cleanup: 4 notes, 457 session exchanges. Say "기억 정리해" to Claude.',
    ]
    assert report.items[1].to_dict() == {"kind": "cleanup", "vault_id": None, "count": 461, "action": CLEANUP_ACTION}


def test_cleanup_line_leaves_out_notes_when_the_l1_folder_is_unreadable(tmp_path: Path, linked: None) -> None:
    graph_home, vault_root = _home(tmp_path)
    catalog = init_graph_home(vault_root, graph_home)

    report = _report(tmp_path, catalog, _Backlog(MemoryBacklog(l1_notes=None, session_exchanges=1)))

    assert report.lines() == ["waiting: 1", '  cleanup: 1 session exchange. Say "기억 정리해" to Claude.']


def test_a_cleanup_count_over_the_time_limit_is_skipped(tmp_path: Path, linked: None) -> None:
    graph_home, vault_root = _home(tmp_path)
    catalog = init_graph_home(vault_root, graph_home)
    slow = _Backlog()

    try:
        report = _report(tmp_path, catalog, slow, budget_s=0.05)
    finally:
        slow.release.set()

    assert report.lines() == ["waiting: 0", "  cleanup: count skipped, it passed the 0.05 s time limit."]


def test_a_count_that_fails_is_one_unknown_line(tmp_path: Path, linked: None) -> None:
    graph_home, vault_root = _home(tmp_path)
    catalog = init_graph_home(vault_root, graph_home)

    report = _report(tmp_path, catalog, _Backlog(error=OSError("disk\nunreadable")))

    assert report.items == ()
    assert report.lines() == ["waiting: unknown (disk unreadable)"]


def test_status_still_succeeds_when_the_review_queue_cannot_be_read(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    graph_home, _ = _home(tmp_path)

    def broken(self: object, vault_id: str) -> int:
        raise OSError("queue unreadable")

    monkeypatch.setattr(VaultReviewQueue, "pending_count", broken)

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home)])

    assert result.exit_code == 0, result.output
    assert "waiting: unknown (queue unreadable)" in result.stdout.splitlines()


def test_short_status_prints_no_detail_lines_and_points_to_verbose(tmp_path: Path) -> None:
    graph_home, _ = _home(tmp_path)

    short = CliRunner().invoke(app, ["status", "--graph-home", str(graph_home)])
    full = CliRunner().invoke(app, ["status", "--graph-home", str(graph_home), "--verbose"])

    assert short.exit_code == 0, short.output
    assert "problems:" in short.output
    assert "details: run `vg status --verbose`" in short.output
    assert "vector_stale_count" not in short.output
    assert full.exit_code == 0, full.output
    assert "vector_stale_count" in full.output
    assert "details:" not in full.output
