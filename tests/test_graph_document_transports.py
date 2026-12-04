from __future__ import annotations

import os
import sys
from pathlib import Path

import anyio
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from pytest import MonkeyPatch
from typer.testing import CliRunner

from tests.test_graph_module_public_integration import fingerprints, indexed_home
from vault_graph.interface.cli.main import app
from vault_graph.operation.scope.catalog_service import CatalogService


def document_backend_home(tmp_path: Path, monkeypatch: MonkeyPatch) -> tuple[Path, Path, dict[str, str]]:
    vault, home = indexed_home(tmp_path, monkeypatch)
    switched = CliRunner().invoke(app, ["index", "--graph-home", str(home), "--graph-backend", "document"])
    assert switched.exit_code == 0, switched.output
    CatalogService(graph_home_path=home).graph_path.unlink()
    return vault, home, fingerprints(vault) | {f"home:{key}": value for key, value in fingerprints(home).items()}


def assert_source_and_home_unchanged(vault: Path, home: Path, before: dict[str, str]) -> None:
    after = fingerprints(vault) | {f"home:{key}": value for key, value in fingerprints(home).items()}
    assert after == before


def test_document_backend_mcp_stdio_trace_in_separate_process(tmp_path: Path, monkeypatch: MonkeyPatch) -> None:
    vault, home, before = document_backend_home(tmp_path, monkeypatch)
    source_root = Path(__file__).resolve().parents[1] / "src"
    params = StdioServerParameters(
        command=sys.executable,
        args=[
            "-c",
            "from vault_graph.interface.cli.main import app; app()",
            "serve",
            "--mcp",
            "--graph-home",
            str(home),
        ],
        env={**os.environ, "PYTHONPATH": str(source_root)},
    )

    async def query_trace() -> None:
        with anyio.fail_after(30):
            async with stdio_client(params) as (read_stream, write_stream):
                async with ClientSession(read_stream, write_stream) as session:
                    await session.initialize()
                    result = await session.call_tool("trace", {"decision_or_topic": "Source"})
                    assert not result.isError
                    assert result.structuredContent is not None
                    payload = result.structuredContent["payload"]
                    assert payload["resolved_target"] is not None
                    assert payload["projection_build_id"]

    anyio.run(query_trace)
    assert_source_and_home_unchanged(vault, home, before)
