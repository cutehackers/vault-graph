"""The problems `vg status` prints, each with the command that fixes it. Reads only.

The checks are in ``operation/diagnostics/doctor_service.py``. This module gathers what they read.
"""

from __future__ import annotations

import json
import os
import tomllib
from pathlib import Path

from vault_graph.errors import VaultGraphError
from vault_graph.interface.composition.adapters.text_embeddings import (
    DEFAULT_EMBEDDING_PRESET,
    EMBEDDING_PRESETS,
    embedding_model_downloaded,
)
from vault_graph.interface.composition.query_scope_resolution import metadata_index_check
from vault_graph.operation.diagnostics.doctor_service import (
    DoctorFinding,
    DoctorInputs,
    EmbeddingModelState,
    McpRegistrationState,
    diagnose,
)
from vault_graph.operation.integration.mcp.mcp_config_registration import (
    McpAgent,
    McpConfigRegistrar,
)
from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.operation.scope.embedding_selection import DEFAULT_MODELS_DIR, load_embedding_selection
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.storage.local.sqlite_metadata_store import SQLiteMetadataStore

_SERVER_NAME = "vault-graph"


def status_problems(state: Path, *, agent: McpAgent = "claude") -> tuple[DoctorFinding, ...]:
    """Index, model and MCP registration problems of the Data Home. Empty when it cannot be read."""
    try:
        return diagnose(_inputs(state, agent, None))
    except VaultGraphError:
        return ()


def _inputs(state: Path, agent: McpAgent, mcp_config_path: Path | None) -> DoctorInputs:
    descriptor = GraphHomeResolver().resolve(state)
    config_path = mcp_config_path or McpConfigRegistrar().default_config_path(agent)
    mcp = McpRegistrationState(agent=agent, config_path=config_path, registered=_mcp_registered(config_path))
    if not descriptor.initialized:
        return DoctorInputs(
            graph_home_path=descriptor.root_path,
            vault_ids=None,
            is_indexed=lambda _: False,
            embedding_model=lambda: EmbeddingModelState(DEFAULT_EMBEDDING_PRESET, DEFAULT_MODELS_DIR, False),
            mcp_registration=mcp,
        )
    catalog_service = CatalogService(graph_home_path=descriptor.root_path)
    catalog = catalog_service.load_catalog()
    # initialize=False opens SQLite read-only and never creates the file.
    metadata_store = SQLiteMetadataStore(catalog_service.metadata_path, initialize=False)
    return DoctorInputs(
        graph_home_path=descriptor.root_path,
        vault_ids=tuple(entry.vault_id for entry in catalog.entries() if entry.enabled),
        is_indexed=metadata_index_check(metadata_store),
        embedding_model=lambda: _embedding_model(catalog_service),
        mcp_registration=mcp,
    )


def _embedding_model(catalog_service: CatalogService) -> EmbeddingModelState:
    """The selected model and whether its files are on disk. An unreadable or unknown selection counts as missing."""
    try:
        selection = load_embedding_selection(catalog_service.embedding_config_path)
    except VaultGraphError:
        return EmbeddingModelState(DEFAULT_EMBEDDING_PRESET, _absolute(DEFAULT_MODELS_DIR), False)
    models_dir = _absolute(selection.models_dir)
    preset = EMBEDDING_PRESETS.get(selection.model or DEFAULT_EMBEDDING_PRESET)
    if preset is None:
        return EmbeddingModelState(DEFAULT_EMBEDDING_PRESET, models_dir, False)
    return EmbeddingModelState(preset.name, models_dir, embedding_model_downloaded(preset, models_dir))


def _mcp_registered(config_path: Path) -> bool:
    """Whether the agent config names the vault-graph server. A missing or unreadable file counts as not registered."""
    path = config_path.expanduser()
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return False
    try:
        if path.suffix == ".toml":
            servers = tomllib.loads(text).get("mcp_servers")
        else:
            payload = json.loads(text)
            servers = payload.get("mcpServers") if isinstance(payload, dict) else None
    except (tomllib.TOMLDecodeError, json.JSONDecodeError):
        return False
    return isinstance(servers, dict) and _SERVER_NAME in servers


def _absolute(path: Path) -> Path:
    """Expand `~` and make the path absolute without following symlinks."""
    return Path(os.path.abspath(path.expanduser()))
