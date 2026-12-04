"""Find what changed in the linked Vaults at session start and leave the indexing to the background.

``vg hook session-start`` must print memory at once, so it never indexes. It only scans: each
``*.md`` file's SHA-256 is compared with the index (``indexing.change_scan``), with a time limit
checked after every file. Recall then reads the index as it is.

Right after the scan, ``on_scanned`` receives the Vaults that need ``vg index`` (changed, or unknown
because the scan ran out of time) and the other linked Vaults, which need it only when
``vectors_need_catch_up`` says so. The hook starts the background ``vg index`` from there, so a file
changed outside vault-graph reaches recall and search when that run ends. Pages written through
``remember`` or accepted with ``vg review`` are indexed by the command that wrote them.

Vaults without an index are never scanned. When none of the linked Vaults has an index, as at the
first session start after install, ``on_scanned`` receives them as the third argument, so the
background run builds their first index (spec 2026-11-11 §4.4.2). When some linked Vaults have an
index, the others stay unindexed until ``vg index`` (spec 2026-11-05 A-7).

Until 2026-12 the hook also indexed the changed files itself within a time limit. Measured on real
Vaults of 400 to 670 pages it took 7 to 10 seconds per session start, because staging a generation
copies the whole index. It was removed. Nothing here writes the index or a Vault file.
"""

from __future__ import annotations

import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from time import monotonic
from typing import Literal

from vault_graph.context.pack.recall import RecallPorts
from vault_graph.errors import TextEmbeddingsError
from vault_graph.indexing.change_scan import scan_changes
from vault_graph.operation.scope.active_projection import active_projection_layout
from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.storage.interfaces.text_embeddings import TextEmbeddings
from vault_graph.storage.local.sqlite_metadata_store import SQLiteMetadataStore

# Seconds the change scan may take. p12 measured a scan of 500 files at well under a second.
DEFAULT_REFRESH_BUDGET_S = 2.0

# "queued": files changed and the background `vg index` was asked to bring them in.
RefreshStatus = Literal["unchanged", "queued", "skipped", "failed"]
# Called once after the change scan with (Vaults to index, Vaults to check for stale vectors,
# Vaults without any index, which get a keyword index before their vectors).
ScanCallback = Callable[[tuple[str, ...], tuple[str, ...], tuple[str, ...]], None]


@dataclass(frozen=True)
class RecallIndexRefresh:
    status: RefreshStatus
    vault_ids: tuple[str, ...] = ()
    changed: int = 0
    deleted: int = 0
    reason: str | None = None
    # ``vault_id:path`` of files the index has never seen. Recall names them until the index has them.
    pending_pages: tuple[str, ...] = ()
    catch_up_vault_ids: tuple[str, ...] = ()

    @property
    def warning(self) -> str | None:
        """One line for stderr when the scan did not finish."""
        if self.status in ("unchanged", "queued") or self.reason is None:
            return None
        return " ".join(f"Change scan {self.status}: {self.reason} Recall uses the existing index.".split())


def refresh_linked_vaults(
    cwd: Path,
    *,
    ports: RecallPorts,
    graph_home_path: Path,
    budget_s: float,
    on_scanned: ScanCallback | None = None,
) -> RecallIndexRefresh:
    """Scan the indexed Vaults linked to ``cwd``. Never raises: a failure becomes a warning."""
    if budget_s <= 0:
        return RecallIndexRefresh(status="skipped")
    try:
        scope = ports.scope.resolve(cwd)
        vault_ids = tuple(vault_id for vault_id in scope.vault_ids if ports.documents.is_indexed(vault_id))
        if not vault_ids:
            if scope.vault_ids and on_scanned is not None:
                # No linked Vault has an index yet: the catch-up builds a keyword index first.
                on_scanned((), (), tuple(scope.vault_ids))
            return RecallIndexRefresh(status="skipped")
        return refresh_recall_index(
            graph_home_path=graph_home_path, vault_ids=vault_ids, budget_s=budget_s, on_scanned=on_scanned
        )
    except Exception as exc:  # noqa: BLE001 - the hook must print recall whatever the scan did
        return RecallIndexRefresh(status="failed", reason=f"{type(exc).__name__}: {exc}.")


def refresh_recall_index(
    *,
    graph_home_path: Path,
    vault_ids: tuple[str, ...],
    budget_s: float,
    on_scanned: ScanCallback | None = None,
) -> RecallIndexRefresh:
    deadline = monotonic() + budget_s
    catalog_service = CatalogService(graph_home_path=graph_home_path)
    catalog = catalog_service.load_catalog()
    if active_projection_layout(catalog_service.graph_home_path) is None:
        return RecallIndexRefresh(
            status="skipped", vault_ids=vault_ids, reason="the index was not published by `vg index`."
        )
    scan = scan_changes(
        catalog, SQLiteMetadataStore(catalog_service.metadata_path, initialize=False), vault_ids, deadline=deadline
    )
    if scan is None:
        # The scan did not finish, so any linked Vault may have changed.
        if on_scanned is not None:
            on_scanned(vault_ids, (), ())
        return RecallIndexRefresh(
            status="skipped",
            vault_ids=vault_ids,
            reason=f"the {budget_s:g} s time limit was reached. `vg index` runs in the background.",
            catch_up_vault_ids=vault_ids,
        )
    changes = scan.changes
    changed_vault_ids = tuple(vault_id for vault_id in vault_ids if any(changes[vault_id]))
    if on_scanned is not None:
        on_scanned(
            changed_vault_ids, tuple(vault_id for vault_id in vault_ids if vault_id not in changed_vault_ids), ()
        )
    if not changed_vault_ids:
        return RecallIndexRefresh(status="unchanged", vault_ids=vault_ids)
    return RecallIndexRefresh(
        status="queued",
        vault_ids=vault_ids,
        changed=sum(len(paths) for paths, _ in changes.values()),
        deleted=sum(len(paths) for _, paths in changes.values()),
        catch_up_vault_ids=changed_vault_ids,
        pending_pages=tuple(
            f"{vault_id}:{path}" for vault_id in vault_ids for path in sorted(scan.added.get(vault_id, ()))
        ),
    )


def vectors_need_catch_up(graph_home_path: Path, vault_id: str) -> bool:
    """True when the active index has chunks of the Vault without a current vector, or stray vectors.

    Used by the background catch-up so a ``vg index`` that was killed is run again. It reads the
    whole Vault's chunks and vectors (about 2 s for 10,000 files), so it never runs in the hook.
    An unknown Vault, a Graph Home without a published index, or a vector store whose health check
    fails returns False, so a problem ``vg index`` cannot fix does not start it at every session.
    """
    from vault_graph.interface.composition.read_only_service_factory import VectorIndexerStaleCounter
    from vault_graph.operation.scope.catalog_query_scopes import actual_query_scopes
    from vault_graph.storage.local.chroma_vector_store import ChromaVectorStore

    catalog_service = CatalogService(graph_home_path=graph_home_path)
    catalog = catalog_service.load_catalog()
    if active_projection_layout(catalog_service.graph_home_path) is None:
        return False
    try:
        scope = catalog.scope_for_vault_ids((vault_id,))
    except Exception:  # noqa: BLE001 - an unknown or disabled Vault has nothing to catch up
        return False
    if not catalog_service.vector_path.exists():
        return True
    metadata_store = SQLiteMetadataStore(catalog_service.metadata_path, initialize=False)
    vector_store = ChromaVectorStore(catalog_service.vector_path, initialize=False, read_only=True)
    try:
        health = vector_store.health()
        if not health.ok or not health.schema_compatible:
            return False
        try:
            text_embeddings = _catch_up_text_embeddings(catalog_service)
        except TextEmbeddingsError as exc:
            # The catch-up process sends stderr to <graph home>/logs/session-start-index.log.
            print(f"vector catch-up skipped: {exc}", file=sys.stderr)
            return False
        counter = VectorIndexerStaleCounter(
            metadata_store=metadata_store,
            vector_store=vector_store,
            text_embeddings=text_embeddings,
        )
        return any(
            (counter.stale_count(scope=actual) or 0) > 0 for actual in actual_query_scopes(catalog=catalog, scope=scope)
        )
    finally:
        close = getattr(vector_store, "close", None)
        if callable(close):
            close()


def _catch_up_text_embeddings(catalog_service: CatalogService) -> TextEmbeddings:
    """The embedding model spec ``vg index`` uses. Only its spec is read, nothing is downloaded."""
    from vault_graph.interface.composition.adapters.text_embeddings import text_embeddings_for

    return text_embeddings_for(catalog_service, local_files_only=True)


__all__ = [
    "DEFAULT_REFRESH_BUDGET_S",
    "RecallIndexRefresh",
    "ScanCallback",
    "refresh_linked_vaults",
    "refresh_recall_index",
    "vectors_need_catch_up",
]
