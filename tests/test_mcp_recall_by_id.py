"""`recall` with ``ids`` returns the text of the named memories and records that they were opened."""

from __future__ import annotations

from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast

import pytest

from tests.test_mcp_tools import fake_factory, fake_services
from vault_graph.context.pack.recall import memory_item_id
from vault_graph.indexing.ingestion.document_snapshots import ChunkSnapshot
from vault_graph.interface.mcp.mcp_errors import McpProtocolError
from vault_graph.interface.mcp.mcp_tools import (
    McpToolRegistry,
    SummarizeProjectMemoryInput,
    parse_summarize_project_memory_input,
)

PATH = "wiki/decisions/deploy-day.md"


class _Store:
    def __init__(self) -> None:
        self.document = SimpleNamespace(
            vault_id="main",
            document_id="doc-1",
            path=PATH,
            frontmatter={"title": "배포 요일", "type": "decision", "status": "active"},
        )

    def list_documents(self, scope: object) -> tuple[object, ...]:
        return (self.document,)

    def list_document_chunks(self, *, vault_id: str, document_id: str) -> tuple[ChunkSnapshot, ...]:
        return (
            ChunkSnapshot(
                vault_id=vault_id,
                chunk_id="c1",
                document_id=document_id,
                path=PATH,
                section="결정",
                anchor=None,
                text="배포는 금요일에 하지 않는다.",
                token_count=5,
                content_hash="h",
                chunker_version="v",
                index_revision=None,
            ),
        )


class _UsageLog:
    def __init__(self) -> None:
        self.events: list[dict[str, object]] = []

    def append_events(self, events: list[dict[str, object]]) -> None:
        self.events.extend(events)


def _registry(tmp_path: Path) -> tuple[McpToolRegistry, _UsageLog, Any]:
    factory = fake_factory()
    log = _UsageLog()
    cast(Any, factory).open_usage_log = lambda: log
    services = replace(fake_services(tmp_path), metadata_store=cast(Any, _Store()))
    return McpToolRegistry(services=services, service_factory=cast(Any, factory)), log, factory


def test_recall_with_ids_returns_the_memory_text_and_records_a_fetch(tmp_path: Path) -> None:
    registry, log, factory = _registry(tmp_path)
    item_id = memory_item_id("main", PATH)

    body = registry.summarize_project_memory(SummarizeProjectMemoryInput(ids=(item_id, "m:00000000")))

    assert body.tool_name == "recall"
    memory = cast(list[dict[str, object]], body.payload["memories"])[0]
    assert memory["id"] == item_id and memory["title"] == "배포 요일" and memory["path"] == PATH
    assert memory["text"] == "## 결정\n\n배포는 금요일에 하지 않는다."
    assert memory["uri"] == "vault://main/pages/wiki%2Fdecisions%2Fdeploy-day.md"
    assert body.payload["not_found"] == ["m:00000000"]
    assert [(event["event"], event["item_id"], event["path"]) for event in log.events] == [("fetched", item_id, PATH)]
    assert factory.project_memory_calls == 0


def test_recall_ids_accept_the_bracketed_label_and_reject_other_text() -> None:
    request = parse_summarize_project_memory_input(ids=["[m:1a2b3c4d]", "m:1a2b3c4d", " m:00ff00ff "])
    assert request.ids == ("m:1a2b3c4d", "m:00ff00ff")

    for bad in (["wiki/page.md"], "m:1a2b3c4d", [7], [f"m:{index:08x}" for index in range(21)]):
        with pytest.raises(McpProtocolError):
            parse_summarize_project_memory_input(ids=bad)
