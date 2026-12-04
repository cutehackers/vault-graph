"""Cleanup backlog count (spec 2026-11-05 §4.4.6, §4.4.4). Recall does not print it: ``vg status`` does."""

from __future__ import annotations

import shutil
from datetime import datetime, timedelta
from pathlib import Path

from pytest import MonkeyPatch

from tests.test_memory_candidates_merge_retire import (  # noqa: F401  (pytest fixture)
    BACKLOG_KINDS,
    NOW,
    _Project,
    _tree_hashes,
    project,
)
from tests.test_session_recall import doc, ports, run
from vault_graph.context.pack.recall import recall
from vault_graph.context.pack.recall_backlog import MemoryBacklog, median_age_days
from vault_graph.interface.composition.memory_candidate_sources import (
    CandidateBacklogCounter,
    memory_candidate_package,
)
from vault_graph.interface.composition.read_only_service_factory import ReadOnlyServiceFactory


def test_median_age_is_in_days_with_one_decimal() -> None:
    now = datetime(2026, 11, 12, 12, 0, tzinfo=NOW.tzinfo)
    started = (now - timedelta(days=10), now - timedelta(days=2), now - timedelta(days=4, hours=6))

    assert median_age_days(started, now=now) == 4.2
    assert median_age_days((), now=now) is None


def test_recall_never_asks_for_the_backlog_or_prints_a_cleanup_line() -> None:
    documents = (doc("wiki/decisions/a.md", title="A", type="decision"),)

    bundle = run(ports(documents))

    assert not hasattr(ports(documents), "backlog")
    assert "정리 대기" not in bundle.text
    assert bundle.warnings == ()


def test_counter_matches_the_full_cleanup_package_and_recall_prints_no_line_and_writes_no_vault_or_l1_file(
    project: _Project,  # noqa: F811
    monkeypatch: MonkeyPatch,
) -> None:
    for name, value in project.environ.items():
        monkeypatch.setenv(name, value)
    map_file = Path(project.environ["VAULT_GRAPH_VAULT_MAP"])
    full = memory_candidate_package(project.graph_home, project.repo, now=NOW)
    started = [candidate.started_at for candidate in full.candidates if candidate.kind == "session_exchange"]
    expected = MemoryBacklog(
        l1_notes=full.count("l1_note"),
        session_exchanges=full.count("session_exchange"),
        session_median_age_days=median_age_days((at for at in started if at is not None), now=NOW),
    )
    assert expected.l1_notes and expected.session_exchanges
    assert expected.session_median_age_days == 5.1
    before = _tree_hashes(project.vault, project.memory)

    recall_ports = ReadOnlyServiceFactory(graph_home_path=project.graph_home).open_session_recall(
        vault_map_path=map_file
    )
    counted = CandidateBacklogCounter(graph_home=project.graph_home, vault_map_path=map_file, clock=lambda: NOW).count(
        project.repo
    )
    bundle = recall(project.repo, source="startup", session_id="s-1", ports=recall_ports)

    assert counted == expected
    assert bundle.exit_code == 0 and "## 가져오는 방법" in bundle.text
    assert "정리 대기" not in bundle.text
    assert _tree_hashes(project.vault, project.memory) == before


def _no_search_or_embeddings(monkeypatch: MonkeyPatch) -> None:
    def refuse(*_: object, **__: object) -> object:
        raise AssertionError("search or embeddings were opened")

    monkeypatch.setattr(ReadOnlyServiceFactory, "open_retrieval_service", refuse)
    monkeypatch.setattr("vault_graph.interface.composition.adapters.text_embeddings.text_embeddings_for", refuse)


def test_package_without_comparison_has_the_same_candidates_and_opens_no_search(
    project: _Project,  # noqa: F811
    monkeypatch: MonkeyPatch,
) -> None:
    kinds = (*BACKLOG_KINDS, "retire")
    with_material = memory_candidate_package(project.graph_home, project.repo, environ=project.environ, kinds=kinds)
    assert any(candidate.comparison for candidate in with_material.candidates)
    _no_search_or_embeddings(monkeypatch)

    without = memory_candidate_package(
        project.graph_home, project.repo, environ=project.environ, kinds=kinds, with_comparison=False
    )

    assert [(c.key, c.kind, c.location) for c in without.candidates] == [
        (c.key, c.kind, c.location) for c in with_material.candidates
    ]
    assert all(candidate.comparison == () for candidate in without.candidates)


def test_backlog_counter_counts_like_the_full_package_without_search_or_embeddings(
    project: _Project,  # noqa: F811
    monkeypatch: MonkeyPatch,
) -> None:
    full = memory_candidate_package(project.graph_home, project.repo, environ=project.environ)
    _no_search_or_embeddings(monkeypatch)
    map_file = Path(project.environ["VAULT_GRAPH_VAULT_MAP"])

    counted = CandidateBacklogCounter(
        graph_home=project.graph_home, vault_map_path=map_file, environ=project.environ
    ).count(project.repo)

    assert (counted.l1_notes, counted.session_exchanges) == (full.count("l1_note"), full.count("session_exchange"))
    assert counted.session_median_age_days is not None and counted.session_median_age_days > 0
    assert counted.warnings == ()


def test_backlog_counter_counts_no_l1_notes_and_stays_quiet_without_an_l1_folder(
    project: _Project,  # noqa: F811
) -> None:
    """A project where Claude Code saved no auto memory has no folder; that is not a problem."""
    shutil.rmtree(project.memory)
    map_file = Path(project.environ["VAULT_GRAPH_VAULT_MAP"])

    counted = CandidateBacklogCounter(
        graph_home=project.graph_home, vault_map_path=map_file, environ=project.environ
    ).count(project.repo)

    assert counted.l1_notes == 0
    assert counted.session_exchanges == 1
    assert counted.warnings == ()


def test_backlog_counter_reports_an_unreadable_l1_folder(
    project: _Project,  # noqa: F811
) -> None:
    project.memory.chmod(0)
    map_file = Path(project.environ["VAULT_GRAPH_VAULT_MAP"])
    try:
        counted = CandidateBacklogCounter(
            graph_home=project.graph_home, vault_map_path=map_file, environ=project.environ
        ).count(project.repo)
    finally:
        project.memory.chmod(0o755)

    assert counted.l1_notes is None
    assert counted.session_exchanges == 1
    assert len(counted.warnings) == 1
    assert "L1 memory folder" in counted.warnings[0]


def test_l1_folder_problem_is_quiet_when_missing_and_names_a_file_or_unreadable_folder(tmp_path: Path) -> None:
    from vault_graph.interface.composition.adapters.auto_memory_reader import memory_folder_problem

    folder = tmp_path / "memory"
    assert memory_folder_problem(folder) is None
    folder.write_text("not a folder", encoding="utf-8")
    assert "is not a folder" in (memory_folder_problem(folder) or "")
    folder.unlink()
    folder.mkdir()
    assert memory_folder_problem(folder) is None
    folder.chmod(0)
    try:
        assert "cannot be read" in (memory_folder_problem(folder) or "")
    finally:
        folder.chmod(0o755)
