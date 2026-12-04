from __future__ import annotations

from pathlib import Path

from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.operation.scope.vault_catalog import VaultCatalog, VaultCatalogEntry


def init_graph_home(vault_root: Path | str, graph_home: Path | str, vault_id: str = "default") -> VaultCatalog:
    """Create the Data Home with one registered Vault and no index, as `vg setup --no-index` leaves it.

    Any earlier catalog in the Data Home is replaced. Errors raise instead of becoming an exit code.
    """
    descriptor = GraphHomeResolver().initialize(Path(graph_home), vault_roots=(Path(vault_root),))
    catalog_service = CatalogService(graph_home_path=descriptor.root_path)
    return catalog_service.create_default_catalog(vault_root=Path(vault_root), vault_id=vault_id)


def add_vault(graph_home: Path | str, vault_id: str, vault_root: Path | str) -> VaultCatalog:
    """Register one more Vault in an initialized Data Home. The active Vault stays the same."""
    descriptor = GraphHomeResolver().require_initialized(Path(graph_home))
    catalog_service = CatalogService(graph_home_path=descriptor.root_path)
    catalog = catalog_service.load_catalog()
    entry = VaultCatalogEntry.from_root(vault_id=vault_id, root_path=Path(vault_root))
    updated = VaultCatalog.from_entries(entries=(*catalog.entries(), entry), active_vault_id=catalog.active_vault_id)
    catalog_service.save_catalog(updated)
    return updated
