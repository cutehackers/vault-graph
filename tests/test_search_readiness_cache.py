"""Spec 2026-11-11 §4.2.6: stale counts and store revisions are computed again only when the store files change."""

from __future__ import annotations

from collections.abc import Hashable
from pathlib import Path

from tests.fakes.deterministic_text_embeddings import DeterministicTextEmbeddings
from tests.fakes.in_memory_vector_store import InMemoryVectorStore
from tests.test_app_search_readiness_service import HealthyKeywordIndex, metadata_store_with_chunk
from tests.test_search_readiness_vector_stale_counter import FixedStaleCounter
from tests.test_vector_indexer import SPEC
from vault_graph.operation.readiness import search_readiness_service
from vault_graph.operation.readiness.search_readiness_service import (
    ReadOnlySearchReadiness,
    SavedScopeResults,
    sqlite_files_signature,
)
from vault_graph.operation.scope.vault_catalog import QueryScope


def _readiness(
    tmp_path: Path,
    counter: FixedStaleCounter,
    signature: list[Hashable] | None,
    saved: SavedScopeResults | None = None,
) -> tuple[ReadOnlySearchReadiness, QueryScope]:
    metadata_store, scope = metadata_store_with_chunk(tmp_path)
    readiness = ReadOnlySearchReadiness(
        metadata_store=metadata_store,
        keyword_index=HealthyKeywordIndex(),
        vector_store=InMemoryVectorStore(),
        text_embeddings=DeterministicTextEmbeddings(SPEC),
        vector_stale_counter=counter,
        store_signature=None if signature is None else (lambda: signature[0]),
        saved_results=saved,
    )
    return readiness, scope


def test_unchanged_signature_reuses_stale_count(tmp_path: Path) -> None:
    counter = FixedStaleCounter(2)
    signature: list[Hashable] = [("unchanged", str(tmp_path))]
    readiness, scope = _readiness(tmp_path, counter, signature)

    first = readiness.check(actual_scopes=(scope,))
    second = readiness.check(actual_scopes=(scope,))

    assert counter.scopes == [scope]
    assert first.scope_readiness == second.scope_readiness
    assert first.store_revisions == second.store_revisions


def test_changed_signature_counts_again(tmp_path: Path) -> None:
    counter = FixedStaleCounter(2)
    signature: list[Hashable] = [("before", str(tmp_path))]
    readiness, scope = _readiness(tmp_path, counter, signature)
    readiness.check(actual_scopes=(scope,))

    signature[0] = ("after", str(tmp_path))
    counter.count = 5
    report = readiness.check(actual_scopes=(scope,))

    assert counter.scopes == [scope, scope]
    assert report.vector_stale_count == 5


def test_without_signature_counts_on_every_check(tmp_path: Path) -> None:
    counter = FixedStaleCounter(2)
    readiness, scope = _readiness(tmp_path, counter, None)

    readiness.check(actual_scopes=(scope,))
    readiness.check(actual_scopes=(scope,))

    assert counter.scopes == [scope, scope]


def test_signature_changes_when_the_file_or_its_wal_changes(tmp_path: Path) -> None:
    database = tmp_path / "store.sqlite3"
    database.write_bytes(b"one")
    first = sqlite_files_signature((database,))

    (tmp_path / "store.sqlite3-wal").write_bytes(b"wal")
    second = sqlite_files_signature((database,))
    database.write_bytes(b"one two")
    third = sqlite_files_signature((database,))

    assert len({first, second, third}) == 3
    assert sqlite_files_signature((database,)) == third


def _new_process() -> None:
    """Forget what this process counted, as a new `vg search` process starts."""
    search_readiness_service._SCOPE_RESULTS.clear()


def test_a_new_process_reuses_what_the_indexing_run_saved(tmp_path: Path) -> None:
    saved = SavedScopeResults(tmp_path / "cache" / "search-readiness.json")
    signature: list[Hashable] = [("index-1", str(tmp_path))]
    indexing, scope = _readiness(tmp_path, FixedStaleCounter(2), signature, saved)
    indexing.save_scope_results(actual_scopes=(scope,))
    counted = indexing.check(actual_scopes=(scope,))
    _new_process()

    counter = FixedStaleCounter(9)
    search, _ = _readiness(tmp_path, counter, signature, saved)
    report = search.check(actual_scopes=(scope,))

    assert counter.scopes == []
    assert report.vector_stale_count == 2
    assert report.scope_readiness == counted.scope_readiness
    assert report.store_revisions == counted.store_revisions


def test_saved_results_of_another_index_state_are_not_used(tmp_path: Path) -> None:
    saved = SavedScopeResults(tmp_path / "cache" / "search-readiness.json")
    signature: list[Hashable] = [("index-1", str(tmp_path))]
    indexing, scope = _readiness(tmp_path, FixedStaleCounter(2), signature, saved)
    indexing.save_scope_results(actual_scopes=(scope,))
    _new_process()

    signature[0] = ("index-2", str(tmp_path))
    counter = FixedStaleCounter(5)
    search, _ = _readiness(tmp_path, counter, signature, saved)

    assert search.check(actual_scopes=(scope,)).vector_stale_count == 5
    assert counter.scopes == [scope]


def test_a_damaged_saved_file_only_means_counting_again(tmp_path: Path) -> None:
    path = tmp_path / "cache" / "search-readiness.json"
    path.parent.mkdir()
    path.write_text("{not json", encoding="utf-8")
    counter = FixedStaleCounter(4)
    search, scope = _readiness(tmp_path, counter, [("index-1", str(tmp_path))], SavedScopeResults(path))
    _new_process()

    assert search.check(actual_scopes=(scope,)).vector_stale_count == 4
    assert counter.scopes == [scope]


def test_a_check_never_writes_the_saved_file(tmp_path: Path) -> None:
    path = tmp_path / "cache" / "search-readiness.json"
    search, scope = _readiness(tmp_path, FixedStaleCounter(1), [("index-1", str(tmp_path))], SavedScopeResults(path))
    _new_process()

    search.check(actual_scopes=(scope,))

    assert not path.exists()
    assert not path.parent.exists()


def test_scopes_are_kept_one_by_one_so_a_wider_query_counts_only_the_new_scope(tmp_path: Path) -> None:
    counter = FixedStaleCounter(1)
    readiness, scope = _readiness(tmp_path, counter, [("index-1", str(tmp_path))])
    other = QueryScope(("other",), scope.content_scopes)
    _new_process()

    readiness.check(actual_scopes=(scope,))
    report = readiness.check(actual_scopes=(scope, other))

    assert counter.scopes == [scope, other]
    assert [row.scope_key for row in report.scope_readiness] == [
        f"{','.join(item.vault_ids)}:{','.join(item.content_scopes)}" for item in (scope, other)
    ]


def test_vg_index_saves_the_counts_and_a_later_search_reads_them_without_counting(tmp_path: Path) -> None:
    import json

    from typer.testing import CliRunner

    from tests.helpers import init_graph_home
    from vault_graph.interface.cli.main import app

    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    (vault_root / "wiki" / "page.md").write_text("# Page\n\nThe deploy runs on Friday.\n", encoding="utf-8")
    graph_home = tmp_path / "graph-home"
    init_graph_home(vault_root, graph_home)
    runner = CliRunner()

    indexed = runner.invoke(app, ["index", "--graph-home", str(graph_home), "--no-vector"])

    assert indexed.exit_code == 0, indexed.output
    saved = graph_home / "cache" / "search-readiness.json"
    entries = json.loads(saved.read_text(encoding="utf-8"))["entries"]
    assert [entry["vault_ids"] for entry in entries.values()] == [["default"]]
    before = saved.read_bytes()
    _new_process()

    found = runner.invoke(app, ["search", "deploy", "--graph-home", str(graph_home)])

    assert found.exit_code == 0, found.output
    assert "wiki/page.md" in found.output
    assert saved.read_bytes() == before
