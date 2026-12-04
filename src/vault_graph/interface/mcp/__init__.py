from __future__ import annotations

from importlib import import_module
from typing import Any

_EXPORTS = {
    "McpServerConfig": "mcp_server",
    "RegisteredMcpServer": "mcp_server",
    "create_mcp_server": "mcp_server",
    "run_mcp_server": "mcp_server",
    "McpServiceFactory": "mcp_service_factory",
    "McpServices": "mcp_service_factory",
    "McpScopeInput": "mcp_scope",
    "scope_from_mcp_input": "mcp_scope",
    "McpErrorPayload": "mcp_errors",
    "McpProtocolError": "mcp_errors",
    "map_exception_to_mcp_error": "mcp_errors",
    "McpResourceUri": "mcp_uri",
    "parse_mcp_resource_uri": "mcp_uri",
    "encode_resource_segment": "mcp_uri",
    "decode_resource_segment": "mcp_uri",
    "McpResourceRequest": "mcp_resources",
    "McpResourceBody": "mcp_resources",
    "McpResourceRegistry": "mcp_resources",
    "McpPromptRegistry": "mcp_prompts",
    "register_mcp_prompts": "mcp_prompts",
    "ExploreProjectInput": "mcp_tools",
    "McpResourceLink": "mcp_tools",
    "McpToolBody": "mcp_tools",
    "McpToolRegistry": "mcp_tools",
    "parse_explore_project_input": "mcp_tools",
    "register_mcp_tools": "mcp_tools",
}

__all__ = sorted(_EXPORTS)


def __getattr__(name: str) -> Any:
    module = _EXPORTS.get(name)
    if module is None:
        raise AttributeError(name)
    return getattr(import_module(f"{__name__}.{module}"), name)


def __dir__() -> list[str]:
    return sorted(__all__)
