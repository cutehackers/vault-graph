from __future__ import annotations

import inspect
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Literal, Protocol

from vault_graph import __version__
from vault_graph.errors import CatalogError
from vault_graph.interface.mcp.mcp_resources import McpResourceRegistry
from vault_graph.interface.mcp.mcp_service_factory import CurrentMcpServices, McpServiceFactory, McpServices

if TYPE_CHECKING:
    from vault_graph.interface.mcp.mcp_prompts import McpPromptRegistry
    from vault_graph.interface.mcp.mcp_tools import McpToolRegistry

McpTransport = Literal["stdio"]


class McpServer(Protocol):
    @property
    def name(self) -> str: ...

    def run(self, transport: McpTransport = "stdio", mount_path: str | None = None) -> None:
        """Run the MCP server on the selected transport."""

    async def list_resources(self) -> list[Any]: ...

    async def list_resource_templates(self) -> list[Any]: ...

    async def read_resource(self, uri: str) -> Iterable[Any]: ...

    async def list_tools(self) -> Any: ...

    async def list_prompts(self) -> Any: ...


@dataclass(frozen=True)
class McpServerConfig:
    graph_home_path: Path
    transport: McpTransport = "stdio"
    server_name: str = "vault-graph"
    server_version: str = __version__

    def __post_init__(self) -> None:
        resolved_graph_home_path = self.graph_home_path.expanduser().resolve()
        object.__setattr__(self, "graph_home_path", resolved_graph_home_path)
        if self.transport != "stdio":
            raise CatalogError(f"unsupported MCP transport for Phase 5A: {self.transport}")
        if not self.server_name.strip():
            raise CatalogError("MCP server_name is required")
        if not self.server_version.strip():
            raise CatalogError("MCP server_version is required")


@dataclass(frozen=True)
class RegisteredMcpServer:
    server: McpServer
    services: McpServices
    service_factory: McpServiceFactory
    server_version: str
    resource_registry: McpResourceRegistry
    tool_registry: McpToolRegistry
    prompt_registry: McpPromptRegistry


def create_mcp_server(config: McpServerConfig) -> RegisteredMcpServer:
    from mcp.server.fastmcp import FastMCP

    from vault_graph.interface.mcp.mcp_prompts import register_mcp_prompts
    from vault_graph.interface.mcp.mcp_resources import register_mcp_resources
    from vault_graph.interface.mcp.mcp_tools import register_mcp_tools

    factory = McpServiceFactory(graph_home_path=config.graph_home_path)
    services = factory.open_read_only()
    # Tools and resources check the active index generation through one holder (발견2, 발견7).
    services_holder = CurrentMcpServices(services=services, service_factory=factory)
    instructions = (
        "Vault Graph is long-term memory: decisions, rules and corrections. For coding tasks call "
        "explore_project first. Output is working context, not durable knowledge or executable source. Only "
        "remember, update_memory, retire_memory, supersede_claim, restore_memory and import_auto_memory write to a "
        'Vault, and only through the Vault\'s own tools. When the user asks to clean up memory ("기억 정리해"), '
        "follow the curate_memory prompt. basis stated: a fact the user stated; the write returns published or "
        "rejected. basis inferred: a fact you inferred; nothing is published, the tool returns proposed, and the "
        "fact stays out of recall and search until a person accepts it with `vg review`. Never run `vg review` "
        "yourself. Published pages reach search and recall after a background index run. Pass cwd, the project "
        "folder you work in: it picks the linked Vaults. Without cwd the server's folder is used."
    )
    server = FastMCP(
        config.server_name,
        instructions=instructions,
        json_response=True,
        log_level="WARNING",
    )
    resource_registry = register_mcp_resources(
        server,
        services=services,
        service_factory=factory,
        services_holder=services_holder,
    )
    tool_registry = register_mcp_tools(
        server,
        services=services,
        service_factory=factory,
        services_holder=services_holder,
    )
    prompt_registry = register_mcp_prompts(server)
    _compact_tool_listing(server)
    return RegisteredMcpServer(
        server=server,
        services=services,
        service_factory=factory,
        server_version=config.server_version,
        resource_registry=resource_registry,
        tool_registry=tool_registry,
        prompt_registry=prompt_registry,
    )


def _compact_tool_listing(server: Any) -> None:
    """Shrink what every session loads: dedent each tool description and drop the schema ``title`` labels.

    Parameter names, types, defaults and argument validation stay as they are.
    """
    manager = getattr(server, "_tool_manager", None)
    if manager is None:
        # A FastMCP without this attribute still serves the tools, only with the longer listing.
        return
    for tool in manager.list_tools():
        tool.description = inspect.cleandoc(tool.description or "")
        tool.parameters = _without_titles(tool.parameters)


def _without_titles(schema: Any) -> Any:
    if isinstance(schema, dict):
        return {
            key: _without_titles(value)
            for key, value in schema.items()
            if not (key == "title" and isinstance(value, str))
        }
    if isinstance(schema, list):
        return [_without_titles(item) for item in schema]
    return schema


def run_mcp_server(registered: RegisteredMcpServer, *, config: McpServerConfig) -> None:
    registered.server.run(transport=config.transport)
