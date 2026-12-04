from __future__ import annotations

from pathlib import Path

import pytest
from typer.testing import CliRunner

from tests.test_mcp_tool_serialization import make_search_response
from tests.test_read_only_boundary import file_bytes
from tests.test_sqlite_metadata_store import make_chunk, make_document
from vault_graph.interface.cli.main import app
from vault_graph.interface.mcp.mcp_errors import McpProtocolError
from vault_graph.interface.mcp.mcp_server import McpServerConfig, create_mcp_server
from vault_graph.interface.mcp.mcp_tools import SearchVaultInput, SummarizeProjectMemoryInput
from vault_graph.storage.local.sqlite_metadata_store import SQLiteMetadataStore

runner = CliRunner()


def initialized_state(tmp_path: Path, vault_root: Path) -> Path:
    graph_home_path = tmp_path / "state"
    assert runner.invoke(app, ["init", "--vault", str(vault_root), "--graph-home", str(graph_home_path)]).exit_code == 0
    return graph_home_path


def seed_search_indexes(graph_home_path: Path) -> None:
    document = make_document("default", "wiki/page.md", "hash")
    chunk = make_chunk("default", document.document_id, document.path, chunk_id="chunk-1", text="Indexed body")
    store = SQLiteMetadataStore(graph_home_path / "metadata" / "metadata.sqlite3", initialize=True)
    store.apply_metadata_revision(index_revision="metadata-1", documents=[document], chunks=[chunk], tombstones=[])


def test_invalid_tool_arguments_do_not_create_missing_state_or_open_graph(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = initialized_state(tmp_path, vault_root)
    registered = create_mcp_server(McpServerConfig(graph_home_path=graph_home_path))

    with pytest.raises(McpProtocolError):
        registered.tool_registry.search_vault(SearchVaultInput(query="", include_graph=True))

    assert not (graph_home_path / "metadata").exists()
    assert not (graph_home_path / "vector").exists()
    assert not (graph_home_path / "graph").exists()
    assert not (graph_home_path / "projection_cache").exists()


def test_search_does_not_mutate_vault_bytes(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    (vault_root / "wiki" / "page.md").write_text("# Page\nVault body\n", encoding="utf-8")
    graph_home_path = initialized_state(tmp_path, vault_root)
    before = file_bytes(vault_root)
    registered = create_mcp_server(McpServerConfig(graph_home_path=graph_home_path))

    monkeypatch.setattr(registered.services.retrieval_service, "search", lambda **_: make_search_response())

    body = registered.tool_registry.search_vault(SearchVaultInput(query="GraphRAG"))

    assert body.payload["result_count"] == 1
    assert file_bytes(vault_root) == before


def test_memory_tools_do_not_mutate_vault_bytes(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    (vault_root / "docs").mkdir(parents=True)
    (vault_root / "docs" / "status.md").write_text("# Status\nVault body\n", encoding="utf-8")
    graph_home_path = initialized_state(tmp_path, vault_root)
    seed_search_indexes(graph_home_path)
    before = file_bytes(vault_root)
    registered = create_mcp_server(McpServerConfig(graph_home_path=graph_home_path))

    registered.tool_registry.summarize_project_memory(SummarizeProjectMemoryInput())

    assert file_bytes(vault_root) == before


def test_memory_tool_metadata_error_does_not_create_memory_state(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = initialized_state(tmp_path, vault_root)
    registered = create_mcp_server(McpServerConfig(graph_home_path=graph_home_path))

    with pytest.raises(McpProtocolError):
        registered.tool_registry.summarize_project_memory(SummarizeProjectMemoryInput())

    assert not (graph_home_path / "memory").exists()
    assert not (graph_home_path / "data" / "memory").exists()
