from __future__ import annotations

import json
from collections.abc import Callable
from datetime import UTC, date, datetime
from functools import partial
from pathlib import Path
from typing import TYPE_CHECKING, cast

import typer

from vault_graph.context.pack import (
    DEFAULT_CONTEXT_MAX_TOKENS,
    DEFAULT_CONTEXT_RETRIEVAL_LIMIT,
    ContextPackBudget,
    ContextPackRenderer,
    ContextPackRequest,
    DefaultContextPackRenderer,
    MetadataContextEvidenceResolver,
    SearchContextPackBuilder,
)
from vault_graph.context.pack.recall_usage import RecallUsageSummary, recall_usage_summary
from vault_graph.errors import CatalogError, VaultGraphError
from vault_graph.indexing.index_service import IndexRunReport, IndexService, IndexStatusReport
from vault_graph.indexing.publication.projection_generation import ProjectionGenerationManager
from vault_graph.indexing.vector_failure_log import clear_vector_failure, record_vector_failure
from vault_graph.interface.cli.code_commands import code_app
from vault_graph.interface.cli.concept_commands import concepts_app
from vault_graph.interface.cli.doctor_commands import doctor
from vault_graph.interface.cli.dream_commands import dream_app
from vault_graph.interface.cli.embedding_commands import embedding_app
from vault_graph.interface.cli.facts_commands import facts_app
from vault_graph.interface.cli.harness_commands import harness_app
from vault_graph.interface.cli.hook_commands import hook_app
from vault_graph.interface.cli.project_commands import project_app
from vault_graph.interface.cli.reranker_commands import reranker_app
from vault_graph.interface.cli.review_commands import review_app
from vault_graph.interface.cli.session_commands import session_app
from vault_graph.interface.composition.adapters.text_embeddings import (
    FastEmbedTextEmbeddings,
    text_embeddings_for,
)
from vault_graph.interface.composition.graph_store_factory import GraphBackend, open_graph_store, selected_graph_backend
from vault_graph.interface.composition.local_index_service_factory import (
    LocalIndexServiceFactory,
    ProjectionCommitResult,
    open_projection_hygiene_service,
)
from vault_graph.interface.composition.query_scope_resolution import (
    PROJECT_SCOPE_WARNING_CODE,
    ProjectQuerySelection,
    empty_project_search_json,
    metadata_index_check,
    project_query_selection,
    project_scope_warning_json,
    registered_vault_ids,
)
from vault_graph.interface.composition.read_only_service_factory import VectorIndexerStaleCounter
from vault_graph.interface.composition.vault_labels import label_fields
from vault_graph.operation.integration.vault_map import VAULT_MAP_ENV, VaultMapOpening, open_vault_map, vault_map_path
from vault_graph.operation.readiness.graph_readiness_service import ReadOnlyGraphReadiness
from vault_graph.operation.readiness.search_readiness_service import ReadOnlySearchReadiness
from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.operation.scope.vault_catalog import QueryScope, VaultCatalog, VaultCatalogEntry
from vault_graph.retrieval.graph.graph_contracts import (
    EntityRecord,
    GraphEvidenceRef,
    RelationshipRecord,
    current_graph_extraction_spec,
)
from vault_graph.retrieval.graph.graph_identity import graph_scope_key
from vault_graph.retrieval.graph.graph_retrieval import (
    DecisionTraceResponse,
    GraphOutputFormat,
    GraphRetrievalRevision,
    GraphRetrievalWarning,
    RelatedResponse,
)
from vault_graph.retrieval.graph.graph_retrieval_service import GraphRetrievalService
from vault_graph.retrieval.search import (
    GraphSearchCandidateProvider,
    RetrievalResult,
    RetrievalService,
    RetrievalSignal,
    RetrievalWarning,
    SearchResponse,
    SearchStoreRevision,
    SearchWarning,
    StoreRevision,
)
from vault_graph.retrieval.search.date_expression import (
    DateArgumentError,
    DateRange,
    date_range_from_arguments,
    resolve_date_expression,
)
from vault_graph.retrieval.search.search_response import SearchMode
from vault_graph.storage.interfaces.metadata_store import EvidenceReference
from vault_graph.storage.local.chroma_vector_store import ChromaVectorStore
from vault_graph.storage.local.sqlite_graph_store import SQLiteGraphStore as SQLiteGraphStore
from vault_graph.storage.local.sqlite_keyword_index import SQLiteKeywordIndex
from vault_graph.storage.local.sqlite_metadata_store import SQLiteMetadataStore
from vault_graph.storage.local.usage_log import JsonlUsageLog

if TYPE_CHECKING:
    from vault_graph.context.answer.answer_service import AnswerService
    from vault_graph.operation.runtime.setup_service import SetupReport

VAULT_MAP_OPTION_HELP = (
    f"vault-map.json path. Defaults to ${VAULT_MAP_ENV}, then $CLAUDE_CONFIG_DIR/vault-builder/vault-map.json "
    "when CLAUDE_CONFIG_DIR is set, then $HOME/.claude/vault-builder/vault-map.json."
)

app = typer.Typer(no_args_is_help=True)
vault_app = typer.Typer(no_args_is_help=True)
mcp_app = typer.Typer(no_args_is_help=True)
app.add_typer(vault_app, name="vault")
app.add_typer(mcp_app, name="mcp")
app.add_typer(code_app, name="code")
app.add_typer(project_app, name="project")
app.add_typer(harness_app, name="harness")
app.add_typer(hook_app, name="hook")
app.add_typer(embedding_app, name="embedding")
app.add_typer(facts_app, name="facts")
app.add_typer(dream_app, name="dream")
app.add_typer(reranker_app, name="reranker")
app.add_typer(review_app, name="review")
app.add_typer(concepts_app, name="concepts")
app.add_typer(session_app, name="session")
app.command("doctor")(doctor)


def _catalog(state: Path) -> tuple[CatalogService, VaultCatalog]:
    descriptor = GraphHomeResolver().require_initialized(state)
    config = CatalogService(graph_home_path=descriptor.root_path)
    catalog = config.load_catalog()
    return config, catalog


def _service(state: Path, *, initialize_store: bool) -> tuple[CatalogService, VaultCatalog, IndexService]:
    bundle = LocalIndexServiceFactory(text_embeddings_factory=_text_embeddings).open(
        graph_home_path=state,
        initialize_store=initialize_store,
    )
    return bundle.catalog_service, bundle.catalog, bundle.index_service


def _search_service(
    state: Path,
    *,
    include_graph: bool = False,
) -> tuple[CatalogService, VaultCatalog, RetrievalService]:
    config, catalog, _, service = _search_service_with_metadata(state, include_graph=include_graph)
    return config, catalog, service


def _search_service_with_metadata(
    state: Path,
    *,
    include_graph: bool = False,
) -> tuple[CatalogService, VaultCatalog, SQLiteMetadataStore, RetrievalService]:
    config, catalog = _catalog(state)
    metadata_store, service = _read_only_search_components(
        state,
        config=config,
        catalog=catalog,
        include_graph=include_graph,
    )
    return config, catalog, metadata_store, service


def _read_only_search_components(
    state: Path,
    *,
    config: CatalogService,
    catalog: VaultCatalog,
    include_graph: bool = False,
) -> tuple[SQLiteMetadataStore, RetrievalService]:
    from vault_graph.interface.composition.read_only_service_factory import search_reranker_for
    from vault_graph.retrieval.search.context_expansion import ContextExpander

    metadata_store = SQLiteMetadataStore(config.metadata_path, initialize=False)
    keyword_index = SQLiteKeywordIndex(config.metadata_path)
    vector_store = ChromaVectorStore(config.vector_path, initialize=False, read_only=True)
    text_embeddings = _search_text_embeddings(config)
    reranker, reranker_config_error = search_reranker_for(config)
    graph_candidate_provider = None
    if include_graph:
        _, _, graph_service = _graph_retrieval_service(state)
        graph_candidate_provider = GraphSearchCandidateProvider(graph_retrieval_service=graph_service)
    return (
        metadata_store,
        RetrievalService(
            catalog=catalog,
            metadata_store=metadata_store,
            keyword_index=keyword_index,
            vector_store=vector_store,
            text_embeddings=text_embeddings,
            readiness=ReadOnlySearchReadiness(
                metadata_store=metadata_store,
                keyword_index=keyword_index,
                vector_store=vector_store,
                text_embeddings=text_embeddings,
                vector_stale_counter=VectorIndexerStaleCounter(
                    metadata_store=metadata_store,
                    vector_store=vector_store,
                    text_embeddings=text_embeddings,
                ),
            ),
            graph_candidate_provider=graph_candidate_provider,
            context_expander=ContextExpander(metadata_store=metadata_store),
            reranker=reranker,
            reranker_config_error=reranker_config_error,
        ),
    )


def _context_builder_service(
    state: Path,
    *,
    config: CatalogService,
    catalog: VaultCatalog,
    include_graph: bool = False,
) -> tuple[SearchContextPackBuilder, ContextPackRenderer]:
    metadata_store, retrieval_service = _read_only_search_components(
        state,
        config=config,
        catalog=catalog,
        include_graph=include_graph,
    )
    return (
        SearchContextPackBuilder(
            catalog=catalog,
            retrieval_service=retrieval_service,
            evidence_resolver=MetadataContextEvidenceResolver(metadata_store=metadata_store),
        ),
        DefaultContextPackRenderer(),
    )


def _query_selection(
    catalog: VaultCatalog, *, explicit: bool, is_indexed: Callable[[str], bool] | None = None
) -> ProjectQuerySelection:
    """Read vault-map.json for one query (spec V2). Without a Vault option the process folder picks the project."""
    return project_query_selection(
        None if explicit else Path.cwd(), catalog=catalog, vault_map_file=vault_map_path(), is_indexed=is_indexed
    )


def _project_or_default_scope(catalog: VaultCatalog) -> QueryScope:
    """Scope of `vg ask` and `vg context` without a Vault option: the cwd project's Vaults, else the active one.

    Warnings go to stderr so JSON on stdout stays unchanged. A project with no searchable Vault is an
    error here, because an answer or context pack needs at least one Vault.
    """
    selection = _query_selection(catalog, explicit=False)
    for message in selection.warnings:
        typer.echo(f"warning: {PROJECT_SCOPE_WARNING_CODE} {message}", err=True)
    if selection.vault_ids is None:
        return catalog.default_scope()
    if not selection.vault_ids:
        raise CatalogError(" ".join(selection.warnings))
    return catalog.scope_for_vault_ids(selection.vault_ids)


def _context_scope_for_flags(
    catalog: VaultCatalog,
    *,
    vault_id: str | None,
    all_vaults: bool,
    include_cross_vault: bool,
) -> QueryScope:
    if all_vaults:
        scope = catalog.scope_for_all_enabled()
    elif vault_id is not None:
        scope = catalog.scope_for_vault_ids([vault_id])
    else:
        scope = _project_or_default_scope(catalog)
    if include_cross_vault:
        return QueryScope(
            vault_ids=scope.vault_ids,
            content_scopes=scope.content_scopes,
            include_cross_vault=True,
        )
    return scope


def _graph_retrieval_service(state: Path) -> tuple[CatalogService, VaultCatalog, GraphRetrievalService]:
    from vault_graph.retrieval.graph.projection.vault_graph_projection_adapter import VaultGraphProjectionAdapter

    config, catalog = _catalog(state)
    metadata_store = SQLiteMetadataStore(config.metadata_path, initialize=False)
    graph_store = open_graph_store(config, metadata_store=metadata_store)
    readiness = ReadOnlyGraphReadiness(
        metadata_store=metadata_store,
        graph_store=graph_store,
        expected_spec=current_graph_extraction_spec(),
    )
    return (
        config,
        catalog,
        GraphRetrievalService(
            catalog=catalog,
            metadata_store=metadata_store,
            graph_store=graph_store,
            graph_readiness=readiness,
            projection=VaultGraphProjectionAdapter(),
        ),
    )


def _answer_service(
    state: Path,
    *,
    include_graph: bool = False,
) -> tuple[CatalogService, VaultCatalog, AnswerService]:
    from vault_graph.context.answer.answer_composer import ExtractiveAnswerComposer
    from vault_graph.context.answer.answer_service import AnswerService
    from vault_graph.context.answer.citation_guard import CitationGuard
    from vault_graph.context.answer.evidence_planner import EvidencePlanner

    config, catalog, retrieval_service = _search_service(state, include_graph=include_graph)
    graph_service = _graph_retrieval_service(state)[2] if include_graph else None
    return (
        config,
        catalog,
        AnswerService(
            planner=EvidencePlanner(retrieval_service=retrieval_service, graph_service=graph_service),
            composer=ExtractiveAnswerComposer(),
            citation_guard=CitationGuard(),
        ),
    )


def _text_embeddings(config: CatalogService) -> FastEmbedTextEmbeddings:
    return text_embeddings_for(config, local_files_only=False)


def _search_text_embeddings(config: CatalogService) -> FastEmbedTextEmbeddings:
    return text_embeddings_for(config, local_files_only=True)


@app.command()
def init(
    vault: Path = typer.Option(..., "--vault", help="Vault repository root."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str = typer.Option("default", "--vault-id", help="Registered Vault ID."),
) -> None:
    descriptor = _exit_on_domain_error(lambda: GraphHomeResolver().initialize(state, vault_roots=(vault,)))
    config = CatalogService(graph_home_path=descriptor.root_path)
    catalog = _exit_on_domain_error(lambda: config.create_default_catalog(vault_root=vault, vault_id=vault_id))
    typer.echo(f"initialized vault_id: {catalog.active_vault_id}")
    typer.echo(f"graph_home: {config.graph_home_path}")


@vault_app.command("add")
def vault_add(
    vault_id: str,
    path: Path = typer.Option(..., "--path", help="Vault repository root."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
) -> None:
    config, catalog = _exit_on_domain_error(lambda: _catalog(state))
    entries = list(catalog.entries())
    entries.append(_exit_on_domain_error(lambda: VaultCatalogEntry.from_root(vault_id=vault_id, root_path=path)))
    updated = _exit_on_domain_error(
        lambda: VaultCatalog.from_entries(entries=entries, active_vault_id=catalog.active_vault_id)
    )
    _exit_on_domain_error(lambda: config.save_catalog(updated))
    typer.echo(f"added vault_id: {vault_id}")


@vault_app.command("list")
def vault_list(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
) -> None:
    _, catalog = _exit_on_domain_error(lambda: _catalog(state))
    for entry in catalog.entries():
        active = " active" if entry.vault_id == catalog.active_vault_id else ""
        typer.echo(f"{entry.vault_id}{active} {entry.root_path}")


@mcp_app.command("config")
def mcp_config(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    agent: str = typer.Option("codex", "--agent", help="Agent config format: codex or claude."),
    print_config: bool = typer.Option(False, "--print", help="Print config JSON to stdout."),
) -> None:
    if not print_config:
        typer.echo("mcp_config_requires_print")
        raise typer.Exit(1)
    from vault_graph.operation.integration.mcp.mcp_config_registration import (
        McpAgent,
        McpConfigRenderer,
        McpConfigRequest,
    )

    rendered = _exit_on_domain_error(
        lambda: McpConfigRenderer().render(
            McpConfigRequest(agent=cast(McpAgent, agent), graph_home_path=state),
        )
    )
    typer.echo(rendered, nl=False)


@mcp_app.command("register")
def mcp_register(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    agent: str = typer.Option("codex", "--agent", help="Agent config format: codex or claude."),
    config_path: Path = typer.Option(..., "--config-path", help="Explicit agent MCP config file path."),
    dry_run: bool = typer.Option(False, "--dry-run", help="Report changes without writing config."),
) -> None:
    from vault_graph.operation.integration.mcp.mcp_config_registration import (
        McpAgent,
        McpConfigRegistrar,
        McpRegistrationRequest,
    )

    report = _exit_on_domain_error(
        lambda: McpConfigRegistrar().register(
            McpRegistrationRequest(
                agent=cast(McpAgent, agent),
                graph_home_path=state,
                config_path=config_path,
                dry_run=dry_run,
            )
        )
    )
    typer.echo(f"agent: {report.agent}")
    typer.echo(f"config_path: {report.config_path}")
    typer.echo(f"server_name: {report.server_name}")
    typer.echo(f"changed: {report.changed}")
    typer.echo(f"dry_run: {report.dry_run}")
    if report.backup_path is not None:
        typer.echo(f"backup_path: {report.backup_path}")


@mcp_app.command("unregister")
def mcp_unregister(
    agent: str = typer.Option("claude", "--agent", help="Agent config format: claude."),
    config_path: Path | None = typer.Option(
        None, "--config-path", help="Agent MCP config file path. Defaults to the path register uses."
    ),
    dry_run: bool = typer.Option(False, "--dry-run", help="Report changes without writing config."),
) -> None:
    from vault_graph.operation.integration.mcp.mcp_config_registration import (
        McpAgent,
        McpConfigRegistrar,
        McpUnregistrationRequest,
    )

    registrar = McpConfigRegistrar()
    report = _exit_on_domain_error(
        lambda: registrar.unregister(
            McpUnregistrationRequest(
                agent=cast(McpAgent, agent),
                config_path=config_path or registrar.default_config_path(cast(McpAgent, agent)),
                dry_run=dry_run,
            )
        )
    )
    typer.echo(f"agent: {report.agent}")
    typer.echo(f"config_path: {report.config_path}")
    typer.echo(f"server_name: {report.server_name}")
    typer.echo(f"changed: {report.changed}")
    typer.echo(f"dry_run: {report.dry_run}")
    if report.backup_path is not None:
        typer.echo(f"backup_path: {report.backup_path}")


@app.command()
def setup(
    vault: Path | None = typer.Option(
        None, "--vault", help="Vault repository root. When omitted, every Vault in vault-map.json is set up."
    ),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str = typer.Option("default", "--vault-id", help="Registered Vault ID."),
    agent: str | None = typer.Option("codex", "--agent", help="Agent config format: codex or claude."),
    mcp: bool = typer.Option(False, "--mcp", help="Register the MCP server in the selected agent config."),
    mcp_config_path: Path | None = typer.Option(None, "--mcp-config-path", help="Explicit agent MCP config path."),
    print_mcp_config: bool = typer.Option(False, "--print-mcp-config", help="Print MCP config JSON."),
    dry_run: bool = typer.Option(False, "--dry-run", help="Report setup without writing state."),
    vault_map: Path | None = typer.Option(None, "--vault-map", help=VAULT_MAP_OPTION_HELP),
    run_index: bool = typer.Option(
        True,
        "--index/--no-index",
        help=(
            "Index each Vault after setup. --no-index only registers Vaults, initializes the Data Home "
            "and registers MCP; run `vg index --all-vaults` later to build the index."
        ),
    ),
) -> None:
    from vault_graph.operation.integration.mcp.mcp_config_registration import McpAgent
    from vault_graph.operation.runtime.setup_service import SetupRequest, SetupService

    setup_service = SetupService(
        index_factory=LocalIndexServiceFactory(text_embeddings_factory=_text_embeddings),
    )
    targets = ((vault, vault_id),) if vault is not None else _vault_map_setup_targets(state, vault_map, dry_run=dry_run)
    failures: list[str] = []
    for position, (target_path, target_id) in enumerate(targets):
        last = position == len(targets) - 1
        request = SetupRequest(
            vault_path=target_path,
            graph_home_path=state,
            vault_id=target_id,
            # MCP output and registration happen once, after the last Vault.
            agent=cast(McpAgent, agent) if agent is not None and last else None,
            register_mcp=mcp and last,
            mcp_config_path=mcp_config_path,
            print_mcp_config=print_mcp_config and last,
            dry_run=dry_run,
            run_index=run_index,
        )
        if vault is not None:
            _echo_setup_report(_exit_on_domain_error(partial(setup_service.setup, request)))
            continue
        # With a vault map, one failing Vault must not stop setup of the Vaults after it.
        try:
            if not dry_run:
                _register_map_vault(state, vault_path=target_path, vault_id=target_id)
            _echo_setup_report(_exit_on_domain_error(partial(setup_service.setup, request)))
        except typer.Exit as exc:
            if not exc.exit_code:
                raise
            failures.append(f"setup_failed: vault_id={target_id} vault_path={target_path} exit_code={exc.exit_code}")
        except Exception as exc:  # noqa: BLE001 - reported per Vault, then setup exits non-zero.
            reason = " ".join(f"{type(exc).__name__}: {exc}".split())
            failures.append(f"setup_failed: vault_id={target_id} vault_path={target_path} error={reason}")
    if agent == "claude":
        # Only Claude Code runs the vault-builder hooks. Codex users have none to report on.
        _echo_hook_status()
    for line in failures:
        typer.echo(line)
    if failures:
        raise typer.Exit(1)


def _echo_hook_status() -> None:
    """Report, read-only, whether the vault-builder hooks run this vg. vault-builder setup fixes it."""
    from vault_graph.operation.integration import hook_status

    warning = hook_status.hook_status_warning(hook_status.vault_hooks_path(), hook_status.running_vg_path())
    if warning is not None:
        # stderr keeps stdout machine-readable, for example the --print-mcp-config JSON.
        typer.echo(f"warning: {warning}", err=True)


def _vault_map_setup_targets(state: Path, explicit: Path | None, *, dry_run: bool) -> tuple[tuple[Path, str], ...]:
    """Return (path, vault_id) for every map Vault. A Vault already registered keeps its id."""
    opening = open_vault_map(vault_map_path(explicit))
    if opening.vault_map is None or not opening.vault_map.vaults:
        if opening.warning is not None:
            typer.echo(f"warning: {opening.warning}", err=True)
        typer.echo(f"setup_vault_required: pass --vault, or provide a version 2 vault map at {opening.path}")
        raise typer.Exit(1)
    descriptor = _exit_on_domain_error(lambda: GraphHomeResolver().resolve(state))
    catalog = None
    if descriptor.initialized:
        config = CatalogService(graph_home_path=descriptor.root_path)
        if config.config_path.exists():
            catalog = _exit_on_domain_error(config.load_catalog)
    mapped = opening.vault_map.vaults
    if catalog is None:
        return tuple((item.path, item.name) for item in mapped)
    by_path = {entry.root_path.resolve(): entry.vault_id for entry in catalog.entries()}
    return tuple((item.path, by_path.get(item.path.resolve(), item.name)) for item in mapped)


def _register_map_vault(state: Path, *, vault_path: Path, vault_id: str) -> None:
    """Add a map Vault to an existing catalog so SetupService can index it. A new catalog is left to SetupService."""
    descriptor = _exit_on_domain_error(lambda: GraphHomeResolver().resolve(state))
    if not descriptor.initialized:
        return
    config = CatalogService(graph_home_path=descriptor.root_path)
    if not config.config_path.exists():
        return
    catalog = _exit_on_domain_error(config.load_catalog)
    if any(entry.vault_id == vault_id for entry in catalog.entries()):
        return
    entry = _exit_on_domain_error(lambda: VaultCatalogEntry.from_root(vault_id=vault_id, root_path=vault_path))
    updated = _exit_on_domain_error(
        lambda: VaultCatalog.from_entries(entries=(*catalog.entries(), entry), active_vault_id=catalog.active_vault_id)
    )
    _exit_on_domain_error(lambda: config.save_catalog(updated))


def _echo_setup_report(report: SetupReport) -> None:
    typer.echo(f"graph_home: {report.graph_home_path}")
    typer.echo(f"vault_id: {report.vault_id}")
    typer.echo(f"vault_path: {report.vault_path}")
    typer.echo(f"created_catalog: {report.created_catalog}")
    typer.echo(f"indexed: {report.indexed}")
    typer.echo(f"ready: {report.ready}")
    typer.echo(f"dry_run: {report.dry_run}")
    if report.index_report is not None:
        typer.echo(f"index_revision: {report.index_report.metadata.index_revision}")
        typer.echo(f"changed: {len(report.index_report.metadata.changed_paths)}")
        typer.echo(f"unchanged: {len(report.index_report.metadata.unchanged_paths)}")
        typer.echo(f"deleted: {len(report.index_report.metadata.deleted_paths)}")
    if report.mcp_registration is not None:
        typer.echo(f"mcp_config_path: {report.mcp_registration.config_path}")
        typer.echo(f"mcp_changed: {report.mcp_registration.changed}")
        if report.mcp_registration.backup_path is not None:
            typer.echo(f"mcp_backup_path: {report.mcp_registration.backup_path}")
    if report.index_report is not None:
        for warning in report.index_report.metadata.warnings:
            typer.echo(f"warning: {warning}")
    for warning in report.warnings:
        typer.echo(f"warning: {warning}")
    if report.recovery_hint is not None:
        typer.echo(f"recovery_hint: {report.recovery_hint}")
    if report.mcp_config is not None:
        typer.echo("mcp_config:")
        typer.echo(report.mcp_config, nl=False)
    if report.index_report is not None and report.index_report.exit_code:
        raise typer.Exit(report.index_report.exit_code)


@app.command()
def index(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Index one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Index all enabled registered Vaults."),
    full: bool = typer.Option(False, "--full", help="Rebuild selected metadata projection."),
    dry_run: bool = typer.Option(False, "--dry-run", help="Plan changes without mutating the Data Home."),
    graph_backend: str | None = typer.Option(None, "--graph-backend", help="Select document or legacy graph storage."),
    no_vector: bool = typer.Option(
        False,
        "--no-vector",
        help="Index metadata and graph only. Vectors of removed chunks are dropped; no embeddings are built.",
    ),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    config, catalog = _exit_on_domain_error(lambda: _catalog(state))
    if graph_backend not in (None, "legacy", "document"):
        typer.echo("--graph-backend must be document or legacy.")
        raise typer.Exit(1)
    selected_backend = _exit_on_domain_error(lambda: selected_graph_backend(config))
    changing_backend = graph_backend is not None and graph_backend != selected_backend
    if changing_backend and len([entry for entry in catalog.entries() if entry.enabled]) > 1 and not all_vaults:
        typer.echo("A graph backend transition requires --all-vaults.")
        raise typer.Exit(1)
    # Rebuild legacy state before publishing rollback, even after source edits.
    if changing_backend and graph_backend == "legacy":
        full = True
    if dry_run and changing_backend:
        typer.echo(f"graph_backend_transition: {selected_backend} -> {graph_backend}")
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    bundle = _exit_on_domain_error(
        lambda: LocalIndexServiceFactory(text_embeddings_factory=_text_embeddings).open(
            graph_home_path=state,
            initialize_store=not dry_run,
            transactional=not dry_run,
            full=full,
            graph_backend=cast(GraphBackend | None, graph_backend),
            requested_scope=scope,
        )
    )
    _, catalog, service = bundle.catalog_service, bundle.catalog, bundle.index_service
    bundle.scan_auto_memory = True
    committed: ProjectionCommitResult | None = None
    try:
        report = (
            service.run_plan(scope=scope, full=full)
            if dry_run
            else service.run_apply(scope=scope, full=full, skip_vector=no_vector)
        )
        if not dry_run and report.publishable:
            committed = bundle.commit_projection(report)
        if not dry_run:
            _record_vector_outcome(state, report)
    finally:
        bundle.close()
    metadata = report.metadata
    typer.echo(f"mode: {metadata.mode}")
    typer.echo(f"vault_ids: {', '.join(metadata.vault_ids)}")
    typer.echo(f"index_revision: {metadata.index_revision}")
    typer.echo(f"changed: {len(metadata.changed_paths)}")
    typer.echo(f"unchanged: {len(metadata.unchanged_paths)}")
    typer.echo(f"deleted: {len(metadata.deleted_paths)}")
    for warning in metadata.warnings:
        typer.echo(f"warning: {warning}")
    if committed is not None and committed.removed_vector_collections:
        typer.echo(f"removed_vector_collections: {len(committed.removed_vector_collections)}")
    if committed is not None and committed.vector_cleanup_error is not None:
        typer.echo(f"warning: vector collection cleanup failed: {committed.vector_cleanup_error}")
    if report.vector is not None:
        vector = report.vector
        typer.echo(f"vector_mode: {vector.mode}")
        typer.echo(f"vector_revision: {vector.vector_index_revision}")
        typer.echo(f"vector_upserts: {vector.upsert_count}")
        typer.echo(f"vector_tombstones: {vector.tombstone_count}")
        typer.echo(f"vector_unchanged: {vector.unchanged_count}")
        typer.echo(f"vector_stale: {vector.upsert_count + vector.tombstone_count}")
        typer.echo(f"embedding_model: {vector.embedding_spec.model_name}")
        typer.echo(f"embedding_model_version: {vector.embedding_spec.model_version}")
        typer.echo(f"embedding_dimensions: {vector.embedding_spec.dimensions}")
        typer.echo(f"embedding_spec_version: {vector.embedding_spec.spec_version}")
        typer.echo(f"embedding_batch_size: {vector.embedding_batch_size}")
        typer.echo(f"embedding_parallelism: {vector.embedding_parallelism}")
        typer.echo(f"embedding_lazy_load: {vector.embedding_lazy_load}")
        # Vector plan warnings: model-limit windows, manifest rebuilds, backend health (spec 2026-11-05).
        for vector_warning in getattr(vector, "warnings", ()):
            typer.echo(f"vector_warning: {vector_warning}")
        if getattr(vector, "failed", False):
            typer.echo("vector_failed: True")
            typer.echo(f"vector_last_error: {getattr(vector, 'error', None)}")
    if report.graph is not None:
        graph = report.graph
        plan = graph.reconcile_plan
        typer.echo(f"graph_mode: {graph.mode}")
        typer.echo(f"graph_run_id: {plan.graph_run_id if plan is not None else None}")
        typer.echo(f"graph_revision: {_graph_revision_text(graph)}")
        typer.echo(f"graph_entities_upserted: {len(plan.entity_upserts) if plan is not None else 0}")
        typer.echo(f"graph_relationships_upserted: {len(plan.relationship_upserts) if plan is not None else 0}")
        typer.echo(f"graph_evidence_refs_upserted: {len(plan.evidence_ref_upserts) if plan is not None else 0}")
        typer.echo(f"graph_tombstones: {_graph_tombstone_count(plan)}")
        typer.echo(f"graph_stale: {graph.stale_count}")
        spec = current_graph_extraction_spec()
        typer.echo(f"graph_extraction_spec_version: {spec.spec_version}")
        typer.echo(f"graph_extraction_spec_digest: {spec.spec_digest}")
        typer.echo(f"graph_failed: {getattr(graph, 'failed', False)}")
        typer.echo(f"graph_last_error: {getattr(graph, 'error', None)}")
        for warning in graph.warnings:
            typer.echo(f"graph_warning: {warning}")
    if report.exit_code:
        raise typer.Exit(report.exit_code)


def _record_vector_outcome(graph_home: Path, report: IndexRunReport) -> None:
    """Keep the per-Vault vector failure record the session-start catch-up reads (spec 2026-11-05 §4.3.1)."""

    vector = report.vector
    if vector is None:
        return
    now = datetime.now(UTC)
    for indexed_vault_id in report.metadata.vault_ids:
        try:
            if getattr(vector, "failed", False):
                record_vector_failure(graph_home, indexed_vault_id, getattr(vector, "error", None) or "", now=now)
            else:
                clear_vector_failure(graph_home, indexed_vault_id)
        except OSError as exc:
            typer.echo(f"warning: cannot update the vector failure record: {exc}")


@app.command()
def ask(
    question: str = typer.Argument(..., help="Natural-language question."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Ask one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Ask all enabled registered Vaults."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
    include_graph: bool = typer.Option(False, "--include-graph", help="Include explicit graph retrieval signals."),
    include_cross_vault: bool = typer.Option(
        False,
        "--include-cross-vault",
        help="Include explicit cross-Vault graph relationships.",
    ),
    limit: int = typer.Option(10, "--limit", help="Maximum retrieval results before answer composition."),
    max_evidence_tokens: int = typer.Option(8000, "--max-evidence-tokens", help="Estimated evidence token budget."),
) -> None:
    if not question.strip():
        typer.echo("empty_question")
        raise typer.Exit(1)
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if include_cross_vault and not (include_graph and all_vaults):
        typer.echo("include_cross_vault_requires_multi_vault_graph_scope")
        raise typer.Exit(1)
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    from vault_graph.context.answer.answer_plan import AnswerRequest
    from vault_graph.context.answer.answer_renderer import DefaultAnswerRenderer

    _, catalog, service = _exit_on_domain_error(lambda: _answer_service(state, include_graph=include_graph))
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(lambda: _project_or_default_scope(catalog))
    if include_cross_vault:
        scope = QueryScope(
            vault_ids=scope.vault_ids,
            content_scopes=scope.content_scopes,
            include_cross_vault=True,
        )
    response = _exit_on_domain_error(
        lambda: service.ask(
            AnswerRequest(
                question=question,
                requested_scope=scope,
                include_graph=include_graph,
                include_cross_vault=include_cross_vault,
                retrieval_limit=limit,
                max_evidence_tokens=max_evidence_tokens,
            )
        )
    )
    renderer = DefaultAnswerRenderer()
    if output_format == "json":
        typer.echo(renderer.render_json(response), nl=False)
    else:
        typer.echo(renderer.render_text(response), nl=False)


@app.command()
def context(
    goal: str = typer.Argument(..., help="Concrete task or goal."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Build context for one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Build context for all enabled registered Vaults."),
    output_format: str = typer.Option("markdown", "--format", help="Output format: json or markdown."),
    max_tokens: int = typer.Option(DEFAULT_CONTEXT_MAX_TOKENS, "--max-tokens", help="Estimated context token budget."),
    limit: int = typer.Option(DEFAULT_CONTEXT_RETRIEVAL_LIMIT, "--limit", help="Retrieval results before packing."),
    include_graph: bool = typer.Option(False, "--include-graph", help="Include explicit graph retrieval signals."),
    include_cross_vault: bool = typer.Option(
        False,
        "--include-cross-vault",
        help="Include explicit cross-Vault graph relationships.",
    ),
) -> None:
    if not goal.strip():
        typer.echo("empty_goal")
        raise typer.Exit(1)
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if output_format not in {"json", "markdown"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    if max_tokens < 1000:
        typer.echo("context_budget_too_small")
        raise typer.Exit(1)
    if limit <= 0:
        typer.echo("context_limit_must_be_positive")
        raise typer.Exit(1)
    if include_cross_vault and not (include_graph and all_vaults):
        typer.echo("include_cross_vault_requires_multi_vault_graph_scope")
        raise typer.Exit(1)
    config, catalog = _exit_on_domain_error(lambda: _catalog(state))
    scope = _exit_on_domain_error(
        lambda: _context_scope_for_flags(
            catalog,
            vault_id=vault_id,
            all_vaults=all_vaults,
            include_cross_vault=include_cross_vault,
        )
    )
    request = _exit_on_domain_error(
        lambda: ContextPackRequest(
            goal=goal,
            requested_scope=scope,
            budget=ContextPackBudget(max_tokens=max_tokens),
            retrieval_limit=limit,
            include_graph=include_graph,
            include_cross_vault=include_cross_vault,
        )
    )
    builder, renderer = _exit_on_domain_error(
        lambda: _context_builder_service(
            state,
            config=config,
            catalog=catalog,
            include_graph=include_graph,
        )
    )
    pack = _exit_on_domain_error(lambda: builder.build(request))
    if output_format == "json":
        typer.echo(renderer.render_json(pack), nl=False)
    else:
        typer.echo(renderer.render_markdown(pack), nl=False)


@app.command()
def search(
    query: str = typer.Argument(..., help="Search query text."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Search one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Search all enabled registered Vaults."),
    limit: int = typer.Option(10, "--limit", help="Maximum number of final results."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
    include_graph: bool = typer.Option(False, "--include-graph", help="Include explicit graph retrieval signals."),
    include_cross_vault: bool = typer.Option(
        False,
        "--include-cross-vault",
        help="Include explicit cross-Vault graph relationships.",
    ),
    mode: str = typer.Option("knowledge", "--mode", help="Search mode: knowledge, evidence, operating, audit, or all."),
    include_retired: bool = typer.Option(
        False,
        "--include-retired",
        help="Include retired pages and show each result's status, retired_reason, retired_at and superseded_by.",
    ),
    since: str | None = typer.Option(
        None,
        "--since",
        help="Put results dated on or after this local date (YYYY-MM-DD) first. A session counts by when it "
        "happened or by the dates of its extracted facts.",
    ),
    until: str | None = typer.Option(
        None, "--until", help="Put results dated on or before this local date (YYYY-MM-DD) first."
    ),
    when: str | None = typer.Option(
        None,
        "--when",
        help='Date expression resolved against today, e.g. "last week", "3 days ago", "in May", "지난주". '
        "Cannot be used with --since or --until.",
    ),
    date_strict: bool = typer.Option(
        False,
        "--date-strict",
        help="With a date range, return only results in the range instead of filling the rest with other results.",
    ),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if include_cross_vault and not (include_graph and all_vaults):
        typer.echo("include_cross_vault_requires_multi_vault_graph_scope")
        raise typer.Exit(1)
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    if mode not in {"knowledge", "evidence", "operating", "audit", "all"}:
        typer.echo("unsupported_search_mode")
        raise typer.Exit(1)
    date_range = _search_date_range(since=since, until=until, when=when)
    config, catalog, service = _exit_on_domain_error(lambda: _search_service(state, include_graph=include_graph))
    selection = _query_selection(
        catalog,
        explicit=all_vaults or vault_id is not None,
        is_indexed=lambda checked_vault_id: metadata_index_check(
            SQLiteMetadataStore(config.metadata_path, initialize=False)
        )(checked_vault_id),
    )
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    elif selection.vault_ids == ():
        _render_empty_project_search(query, limit=limit, selection=selection, output_format=output_format)
        return
    elif selection.vault_ids is not None:
        project_vault_ids = selection.vault_ids
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids(project_vault_ids))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    response = _exit_on_domain_error(
        lambda: service.search(
            query_text=query,
            requested_scope=scope,
            limit=limit,
            output_format=output_format,  # type: ignore[arg-type]
            include_graph=include_graph,
            include_cross_vault=include_cross_vault,
            mode=cast(SearchMode, mode),
            include_retired=include_retired,
            since=None if date_range is None else date_range.since,
            until=None if date_range is None else date_range.until,
            date_strict=date_strict,
        )
    )
    if output_format == "json":
        typer.echo(json.dumps(_search_response_json(response, selection=selection), sort_keys=True, indent=2))
    else:
        _render_search_response(response, selection=selection)


def _local_today() -> date:
    """Today's date on this computer's calendar: `--when` counts from it (spec 2026-11-16 D10, D13)."""
    return date.today()


def _search_date_range(*, since: str | None, until: str | None, when: str | None) -> DateRange | None:
    """Turn `--since`/`--until` or `--when` into the search range (spec 2026-11-16 D10, D13, F5).

    A bad argument exits with code 2 and one reason line on stderr. It never falls back to searching without
    the range."""
    try:
        if when is not None:
            if since is not None or until is not None:
                raise DateArgumentError("--when cannot be used with --since or --until")
            return resolve_date_expression(when, _local_today())
        return date_range_from_arguments(since, until)
    except DateArgumentError as exc:
        typer.echo(str(exc), err=True)
        raise typer.Exit(2) from exc


@app.command("projection-audit")
def projection_audit(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
) -> None:
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    config, catalog = _exit_on_domain_error(lambda: _catalog(state))
    active_layout = _exit_on_domain_error(lambda: ProjectionGenerationManager(config.graph_home_path).active_layout())
    report = _exit_on_domain_error(
        lambda: open_projection_hygiene_service(config).audit(
            scope=catalog.scope_for_all_enabled(),
            active_generation_id=active_layout.generation_id if active_layout is not None else None,
        )
    )
    if output_format == "json":
        typer.echo(json.dumps(report.to_dict(), sort_keys=True, indent=2))
        return
    typer.echo(f"plaintext_amplification: {report.plaintext_amplification}")
    typer.echo(f"canonical_blob_count: {report.canonical_blob_count}")
    typer.echo(f"canonical_blob_bytes: {report.canonical_blob_bytes}")
    typer.echo(f"logical_chunk_bytes: {report.logical_chunk_bytes}")
    typer.echo(f"persisted_search_projection_plaintext_bytes: {report.persisted_search_projection_plaintext_bytes}")
    typer.echo(f"dangling_keyword_refs: {report.dangling_keyword_refs}")
    typer.echo(f"dangling_vector_refs: {report.dangling_vector_refs}")
    typer.echo(f"dangling_graph_refs: {report.dangling_graph_refs}")
    typer.echo(f"bundle_manifest_valid: {report.bundle_manifest_valid}")
    typer.echo(f"component_capabilities: {', '.join(report.component_capabilities)}")
    typer.echo(f"source_snapshot_id: {report.source_snapshot_id}")


@app.command()
def related(
    target: str = typer.Argument(..., help="Graph target entity, path, alias, or entity ID."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Search one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Search all enabled registered Vaults."),
    include_cross_vault: bool = typer.Option(
        False,
        "--include-cross-vault",
        help="Include explicit cross-Vault graph relationships.",
    ),
    depth: int = typer.Option(1, "--depth", help="Graph traversal depth, max 2."),
    relationship_type: list[str] | None = typer.Option(
        None,
        "--relationship-type",
        help="Relationship type filter.",
    ),
    limit: int = typer.Option(10, "--limit", help="Maximum related items."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if include_cross_vault and not all_vaults:
        typer.echo("include_cross_vault_requires_multi_vault_graph_scope")
        raise typer.Exit(1)
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    _, catalog, service = _exit_on_domain_error(lambda: _graph_retrieval_service(state))
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    response = _exit_on_domain_error(
        lambda: service.related(
            target=target,
            requested_scope=scope,
            depth=depth,
            relationship_types=tuple(relationship_type or ()),
            include_cross_vault=include_cross_vault,
            limit=limit,
            output_format=cast(GraphOutputFormat, output_format),
        )
    )
    if output_format == "json":
        typer.echo(json.dumps(_related_response_json(response), sort_keys=True, indent=2))
    else:
        _render_related_response(response)


@app.command("decision-trace")
def decision_trace(
    topic: str = typer.Argument(..., help="Decision entity, topic, path, alias, or entity ID."),
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Search one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Search all enabled registered Vaults."),
    include_cross_vault: bool = typer.Option(
        False,
        "--include-cross-vault",
        help="Include explicit cross-Vault graph relationships.",
    ),
    limit: int = typer.Option(10, "--limit", help="Maximum trace steps."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if include_cross_vault and not all_vaults:
        typer.echo("include_cross_vault_requires_multi_vault_graph_scope")
        raise typer.Exit(1)
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    _, catalog, service = _exit_on_domain_error(lambda: _graph_retrieval_service(state))
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    response = _exit_on_domain_error(
        lambda: service.decision_trace(
            topic=topic,
            requested_scope=scope,
            include_cross_vault=include_cross_vault,
            limit=limit,
            output_format=cast(GraphOutputFormat, output_format),
        )
    )
    if output_format == "json":
        typer.echo(json.dumps(_decision_trace_response_json(response), sort_keys=True, indent=2))
    else:
        _render_decision_trace_response(response)


@app.command()
def watch(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Watch one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Watch all enabled registered Vaults."),
    interval: float = typer.Option(5.0, "--interval", help="Polling interval in seconds."),
    full: bool = typer.Option(False, "--full", help="Run full indexing each iteration."),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if interval <= 0:
        typer.echo("watch_interval_must_be_positive")
        raise typer.Exit(1)
    from vault_graph.operation.runtime.watch_service import WatchService

    _, catalog = _exit_on_domain_error(lambda: _catalog(state))
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    report = _exit_on_domain_error(
        lambda: WatchService(graph_home_path=state).run(scope=scope, interval_seconds=interval, full=full)
    )
    for iteration in report.iterations:
        typer.echo(f"iteration: {iteration.iteration}")
        typer.echo(f"index_revision: {iteration.index_revision}")
        typer.echo(f"changed: {iteration.changed}")
        typer.echo(f"unchanged: {iteration.unchanged}")
        typer.echo(f"deleted: {iteration.deleted}")
        typer.echo(f"vector_failed: {iteration.vector_failed}")
        typer.echo(f"graph_failed: {iteration.graph_failed}")
    if report.interrupted:
        typer.echo("interrupted: True")
    if report.exit_code:
        raise typer.Exit(report.exit_code)


@app.command()
def status(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_id: str | None = typer.Option(None, "--vault-id", help="Report one registered Vault ID."),
    all_vaults: bool = typer.Option(False, "--all-vaults", help="Report all enabled registered Vaults."),
    output_format: str = typer.Option("text", "--format", help="Output format: text or json."),
    vault_map: Path | None = typer.Option(None, "--vault-map", help=VAULT_MAP_OPTION_HELP),
) -> None:
    if all_vaults and vault_id:
        typer.echo("Use either --vault-id or --all-vaults, not both.")
        raise typer.Exit(1)
    if output_format not in {"text", "json"}:
        typer.echo("unsupported_format")
        raise typer.Exit(1)
    map_opening = open_vault_map(vault_map_path(vault_map))
    config, _, service = _exit_on_domain_error(lambda: _service(state, initialize_store=False))
    _, catalog = _exit_on_domain_error(lambda: _catalog(state))
    if all_vaults:
        scope = _exit_on_domain_error(catalog.scope_for_all_enabled)
    elif vault_id is not None:
        selected_vault_id = vault_id
        scope = _exit_on_domain_error(lambda: catalog.scope_for_vault_ids([selected_vault_id]))
    else:
        scope = _exit_on_domain_error(catalog.default_scope)
    try:
        report = service.status(scope=scope)
    finally:
        service.close()
    active_generation = _exit_on_domain_error(
        lambda: ProjectionGenerationManager(config.graph_home_path).active_layout()
    )
    if output_format == "json":
        payload = _status_report_json(report, config=config, selected_scope=scope)
        payload["vault_map"] = _vault_map_status(map_opening, catalog)
        payload["vault_map_default_write_vaults"] = _vault_map_default_write_vaults(map_opening)
        payload["vault_map_field_warnings"] = list(map_opening.vault_map.warnings if map_opening.vault_map else ())
        payload["vault_map_sharable_notices"] = list(
            map_opening.vault_map.sharable_notices() if map_opening.vault_map else ()
        )
        payload["recall_usage"] = _recall_usage(config.graph_home_path).to_dict()
        typer.echo(json.dumps(payload, sort_keys=True, indent=2))
        return
    typer.echo(f"graph_home: {config.graph_home_path}")
    usage = _recall_usage(config.graph_home_path)
    typer.echo(
        f"recall_usage: sessions={usage.sessions} injected={usage.injected} fetched={usage.fetched} "
        f"used={usage.used} used_share={usage.used_share:.1%}"
    )
    typer.echo(f"active_generation_id: {active_generation.generation_id if active_generation is not None else None}")
    typer.echo(f"active_generation_path: {active_generation.root_path if active_generation is not None else None}")
    bundle_status = _projection_bundle_status(active_generation)
    typer.echo(f"projection_bundle_valid: {bundle_status['valid']}")
    typer.echo(f"projection_components: {', '.join(cast(list[str], bundle_status['components']))}")
    typer.echo(f"projection_source_snapshot_id: {bundle_status['source_snapshot_id']}")
    typer.echo(f"projection_recovery_hint: {bundle_status['recovery_hint']}")
    typer.echo(f"active_vault_id: {report.active_vault_id}")
    for report_vault_id, root_path in report.vaults:
        typer.echo(f"{report_vault_id} {root_path}")
    typer.echo(f"metadata_ok: {report.metadata_ok}")
    typer.echo(f"metadata_schema_compatible: {report.metadata_schema_compatible}")
    typer.echo(f"metadata: {report.metadata_message}")
    typer.echo(f"vector_ok: {report.vector_ok}")
    typer.echo(f"vector_backend: {report.vector_backend}")
    typer.echo(f"vector_schema_compatible: {report.vector_schema_compatible}")
    typer.echo(f"vector_message: {report.vector_message}")
    typer.echo(f"embedding_model: {report.embedding_model}")
    typer.echo(f"embedding_model_version: {report.embedding_model_version}")
    typer.echo(f"embedding_dimensions: {report.embedding_dimensions}")
    typer.echo(f"embedding_spec_version: {report.embedding_spec_version}")
    typer.echo(f"embedding_batch_size: {report.embedding_batch_size}")
    typer.echo(f"embedding_parallelism: {report.embedding_parallelism}")
    typer.echo(f"embedding_lazy_load: {report.embedding_lazy_load}")
    typer.echo(f"vector_revision: {report.vector_revision}")
    typer.echo(f"vector_last_success_at: {report.vector_last_success_at}")
    typer.echo(f"vector_last_error_at: {report.vector_last_error_at}")
    typer.echo(f"vector_stale_count: {report.vector_stale_count}")
    typer.echo(f"vector_last_error: {report.vector_last_error}")
    typer.echo(f"vector_status_scope: {report.vector_status_scope}")
    graph = report.graph_readiness
    typer.echo(f"graph_backend: {graph.backend_name}")
    typer.echo(f"graph_backend_available: {graph.backend_available}")
    typer.echo(f"graph_schema_version: {graph.schema_version}")
    typer.echo(f"graph_schema_compatible: {graph.schema_compatible}")
    typer.echo(f"graph_extraction_spec_version: {graph.graph_extraction_spec_version}")
    typer.echo(f"graph_extraction_spec_digest: {graph.graph_extraction_spec_digest}")
    typer.echo(f"graph_extraction_spec_compatible: {graph.graph_extraction_spec_compatible}")
    typer.echo(f"graph_freshness: {graph.freshness}")
    typer.echo(f"graph_stale_count: {graph.stale_count}")
    typer.echo(f"graph_tombstone_count: {graph.tombstone_count}")
    typer.echo(f"graph_last_revision: {graph.last_graph_revision}")
    typer.echo(f"graph_status_scope: {report.graph_status_scope}")
    typer.echo(f"graph_last_success_revision: {report.graph_last_success_revision}")
    typer.echo(f"graph_last_success_at: {report.graph_last_success_at}")
    typer.echo(f"graph_last_error_at: {report.graph_last_error_at}")
    typer.echo(f"graph_last_error: {report.graph_last_error}")
    for row in graph.scope_readiness:
        typer.echo(f"graph_scope: {row.actual_scope} {row.freshness} {row.last_graph_revision}")
    typer.echo(f"graph_recovery_hint: {graph.recovery_hint}")
    map_status = _vault_map_status(map_opening, catalog)
    typer.echo(f"vault_map_path: {map_status['path']}")
    typer.echo(f"vault_map_state: {map_status['state']}")
    typer.echo(f"vault_map_version: {map_status['version']}")
    if map_status["warning"] is not None:
        typer.echo(f"vault_map_warning: {map_status['warning']}")
    for unregistered in cast(list[dict[str, str]], map_status["unregistered_vaults"]):
        typer.echo(f"vault_map_unregistered_vault: {unregistered['name']} {unregistered['path']}")
    for default_row in _vault_map_default_write_vaults(map_opening):
        typer.echo(f"vault_map_default_write_vault: {default_row['project']} {default_row['vault']}")
    for warning in map_opening.vault_map.warnings if map_opening.vault_map else ():
        typer.echo(f"vault_map_field_warning: {warning}")
    # Vaults linked to several projects without `sharable` (spec 2026-11-05 §4.4.2).
    for notice in map_opening.vault_map.sharable_notices() if map_opening.vault_map else ():
        typer.echo(f"vault_map_sharable_notice: {notice}")


def _recall_usage(graph_home: Path) -> RecallUsageSummary:
    """Share of session-start memories that a session opened or used. An unreadable log counts as empty."""
    try:
        return recall_usage_summary(JsonlUsageLog(graph_home).read_events())
    except OSError:
        return recall_usage_summary(())


def _vault_map_default_write_vaults(opening: VaultMapOpening) -> list[dict[str, str | None]]:
    """List each map project with its default write Vault name, or None when it has none."""
    if opening.vault_map is None:
        return []
    return [{"project": pid, "vault": name} for pid, name in opening.vault_map.default_write_vaults.items()]


def _vault_map_status(opening: VaultMapOpening, catalog: VaultCatalog) -> dict[str, object]:
    """Describe the map for status. Map Vaults match registered Vaults by real path."""
    unregistered = registered_vault_ids(opening.vault_map.vaults, catalog)[1] if opening.vault_map else ()
    return {
        "path": str(opening.path),
        "state": opening.state,
        "version": opening.version,
        "warning": opening.warning,
        "unregistered_vaults": [{"name": item.name, "path": str(item.path)} for item in unregistered],
    }


@app.command()
def serve(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    mcp: bool = typer.Option(False, "--mcp", help="Start the local stdio MCP server."),
    http: bool = typer.Option(False, "--http", help="Start the local read-only HTTP server."),
    host: str = typer.Option("127.0.0.1", "--host", help="HTTP bind host. Only 127.0.0.1 is supported."),
    port: int = typer.Option(8765, "--port", help="HTTP bind port."),
) -> None:
    if mcp and http:
        typer.echo("Use either --mcp or --http, not both.", err=True)
        raise typer.Exit(1)
    if http:
        from vault_graph.interface.http.http_errors import HttpServerConfig
        from vault_graph.interface.http.http_server import run_http_server

        http_config = _exit_on_domain_error_stderr(
            lambda: HttpServerConfig(graph_home_path=state, host=host, port=port)
        )
        _exit_on_domain_error_stderr(lambda: run_http_server(http_config))
        return
    if not mcp:
        typer.echo("select one server transport: --mcp or --http", err=True)
        raise typer.Exit(1)
    from vault_graph.interface.mcp.mcp_server import McpServerConfig, create_mcp_server, run_mcp_server

    mcp_config = _exit_on_domain_error_stderr(lambda: McpServerConfig(graph_home_path=state))
    registered = _exit_on_domain_error_stderr(lambda: create_mcp_server(mcp_config))
    _exit_on_domain_error_stderr(lambda: run_mcp_server(registered, config=mcp_config))


def _render_empty_project_search(
    query: str, *, limit: int, selection: ProjectQuerySelection, output_format: str
) -> None:
    """The cwd project has no searchable Vault: print no results and the warnings, never the active Vault."""
    if output_format == "json":
        payload = empty_project_search_json(query_text=query, limit=limit, warnings=selection.warnings)
        typer.echo(json.dumps(payload, sort_keys=True, indent=2))
        return
    for message in selection.warnings:
        typer.echo(f"warning: {PROJECT_SCOPE_WARNING_CODE} [] {message}")
    typer.echo(f"query: {query}")
    typer.echo("vault_ids: ")
    typer.echo("actual_scopes: ")
    typer.echo("results: 0")


def _render_search_response(response: SearchResponse, *, selection: ProjectQuerySelection | None = None) -> None:
    labels = selection.labels if selection is not None else {}
    for message in selection.warnings if selection is not None else ():
        typer.echo(f"warning: {PROJECT_SCOPE_WARNING_CODE} [] {message}")
    if response.warnings:
        for warning in response.warnings:
            scope = ",".join(warning.affected_vault_ids)
            scope_key = f" {warning.scope_key}" if warning.scope_key else ""
            typer.echo(f"warning: {warning.code} [{scope}]{scope_key} {warning.message}")
    typer.echo(f"query: {response.query_text}")
    typer.echo(f"vault_ids: {','.join(response.requested_scope.vault_ids)}")
    typer.echo(f"actual_scopes: {','.join(_scope_text(scope) for scope in response.actual_scopes)}")
    typer.echo(f"results: {response.result_count}")
    for result in response.results:
        evidence = result.evidence[0]
        label = labels.get(result.vault_id)
        prefix = f"[{label.name}·{label.role}] " if label is not None else ""
        typer.echo(f"{prefix}{result.rank}. [{result.vault_id}] {result.title}")
        typer.echo(f"   path: {evidence.path}")
        if evidence.section:
            typer.echo(f"   section: {evidence.section}")
        typer.echo(f"   summary: {result.summary}")
        if result.lifecycle is not None and result.lifecycle.status is not None:
            reason = f" ({result.lifecycle.retired_reason})" if result.lifecycle.retired_reason else ""
            typer.echo(f"   status: {result.lifecycle.status}{reason}")
        signal_text = ", ".join(f"{signal.kind}:{signal.rank}" for signal in result.signals)
        typer.echo(f"   signals: {signal_text}")


def _render_related_response(response: RelatedResponse) -> None:
    if response.warnings:
        for warning in response.warnings:
            scope = ",".join(warning.affected_vault_ids)
            scope_key = f" {warning.scope_key}" if warning.scope_key else ""
            typer.echo(f"warning: {warning.code} [{scope}]{scope_key} {warning.message}")
    typer.echo(f"target: {response.target}")
    if response.resolved_target is not None:
        typer.echo(f"resolved: {_entity_text(response.resolved_target)}")
    for candidate in response.target_candidates:
        if response.resolved_target is not None and (
            candidate.vault_id,
            candidate.entity_id,
        ) == (
            response.resolved_target.vault_id,
            response.resolved_target.entity_id,
        ):
            continue
        typer.echo(f"candidate: {_entity_text(candidate)}")
    typer.echo(f"actual_scopes: {','.join(graph_scope_key(scope) for scope in response.actual_scopes)}")
    build_id = response.projection_build_id or "none"
    typer.echo(f"projection: {response.graph_projection_version} {build_id}")
    typer.echo(f"results: {response.result_count}")
    for item in response.items:
        typer.echo(f"{item.rank}. {_entity_text(item.entity)}")
        typer.echo(f"   score: {item.score:.4f}")
        typer.echo(f"   depth: {len(item.relationship_path)}")
        typer.echo(f"   relationship: {_relationship_path_text(item.relationship_path)}")
        for evidence in item.evidence:
            typer.echo(f"   evidence: {_evidence_ref_text(evidence)}")
        typer.echo(f"   explanation: {item.explanation}")
        typer.echo("   signals: graph")


def _related_response_json(response: RelatedResponse) -> dict[str, object]:
    return {
        "target": response.target,
        "resolved_target": _entity_json(response.resolved_target),
        "target_candidates": [_entity_json(candidate) for candidate in response.target_candidates],
        "requested_scope": _scope_json(response.requested_scope),
        "actual_scopes": [_scope_json(scope) for scope in response.actual_scopes],
        "projection_build_id": response.projection_build_id,
        "graph_projection_version": response.graph_projection_version,
        "result_count": response.result_count,
        "items": [
            {
                "rank": item.rank,
                "entity": _entity_json(item.entity),
                "relationship_path": [_relationship_json(relationship) for relationship in item.relationship_path],
                "evidence": [_evidence_json(evidence) for evidence in item.evidence],
                "score": item.score,
                "explanation": item.explanation,
            }
            for item in response.items
        ],
        "warnings": [_graph_warning_json(warning) for warning in response.warnings],
        "store_revisions": [_graph_revision_json(revision) for revision in response.store_revisions],
        "generated_at": response.generated_at,
    }


def _render_decision_trace_response(response: DecisionTraceResponse) -> None:
    if response.warnings:
        for warning in response.warnings:
            scope = ",".join(warning.affected_vault_ids)
            scope_key = f" {warning.scope_key}" if warning.scope_key else ""
            typer.echo(f"warning: {warning.code} [{scope}]{scope_key} {warning.message}")
    typer.echo(f"topic: {response.topic}")
    typer.echo(f"trace_kind: {response.trace_kind}")
    if response.resolved_target is not None:
        typer.echo(f"resolved: {_entity_text(response.resolved_target)}")
    for candidate in response.target_candidates:
        if response.resolved_target is not None and (
            candidate.vault_id,
            candidate.entity_id,
        ) == (
            response.resolved_target.vault_id,
            response.resolved_target.entity_id,
        ):
            continue
        typer.echo(f"candidate: {_entity_text(candidate)}")
    build_id = response.projection_build_id or "none"
    typer.echo(f"projection: {response.graph_projection_version} {build_id}")
    typer.echo(f"steps: {len(response.steps)}")
    for step in response.steps:
        typer.echo(f"{step.rank}. {step.role} {_entity_text(step.entity)}")
        typer.echo(f"   status: {step.relationship_status}")
        if step.relationship_path:
            typer.echo(f"   relationship: {_relationship_path_text(step.relationship_path)}")
        for evidence in step.evidence:
            typer.echo(f"   evidence: {_evidence_ref_text(evidence)}")
        typer.echo(f"   explanation: {step.explanation}")


def _decision_trace_response_json(response: DecisionTraceResponse) -> dict[str, object]:
    return {
        "topic": response.topic,
        "trace_kind": response.trace_kind,
        "resolved_target": _entity_json(response.resolved_target),
        "target_candidates": [_entity_json(candidate) for candidate in response.target_candidates],
        "requested_scope": _scope_json(response.requested_scope),
        "actual_scopes": [_scope_json(scope) for scope in response.actual_scopes],
        "projection_build_id": response.projection_build_id,
        "graph_projection_version": response.graph_projection_version,
        "steps": [
            {
                "rank": step.rank,
                "role": step.role,
                "entity": _entity_json(step.entity),
                "relationship_path": [_relationship_json(relationship) for relationship in step.relationship_path],
                "evidence": [_evidence_json(evidence) for evidence in step.evidence],
                "relationship_status": step.relationship_status,
                "explanation": step.explanation,
            }
            for step in response.steps
        ],
        "warnings": [_graph_warning_json(warning) for warning in response.warnings],
        "store_revisions": [_graph_revision_json(revision) for revision in response.store_revisions],
        "generated_at": response.generated_at,
    }


def _search_response_json(
    response: SearchResponse, *, selection: ProjectQuerySelection | None = None
) -> dict[str, object]:
    labels = selection.labels if selection is not None else {}
    scope_warnings = [project_scope_warning_json(message) for message in selection.warnings] if selection else []
    return {
        "query_text": response.query_text,
        "requested_scope": _scope_json(response.requested_scope),
        "actual_scopes": [_scope_json(scope) for scope in response.actual_scopes],
        "limit": response.limit,
        "result_count": response.result_count,
        "candidate_count": response.candidate_count,
        "dropped_candidate_count": response.dropped_candidate_count,
        "results": [{**_result_json(result), **label_fields(labels, result.vault_id)} for result in response.results],
        "warnings": [*scope_warnings, *(_warning_json(warning) for warning in response.warnings)],
        "degraded": response.degraded,
        "store_revisions": [_store_revision_json(revision) for revision in response.store_revisions],
        "generated_at": response.generated_at,
        "result_family_duplication": response.result_family_duplication,
    }


def _scope_json(scope: QueryScope) -> dict[str, object]:
    return {
        "vault_ids": list(scope.vault_ids),
        "content_scopes": list(scope.content_scopes),
        "include_cross_vault": scope.include_cross_vault,
    }


def _status_report_json(
    report: IndexStatusReport,
    *,
    config: CatalogService,
    selected_scope: QueryScope,
) -> dict[str, object]:
    graph = report.graph_readiness
    active_generation = ProjectionGenerationManager(config.graph_home_path).active_layout()
    return {
        "graph_home": str(config.graph_home_path),
        "active_generation": {
            "id": active_generation.generation_id if active_generation is not None else None,
            "path": str(active_generation.root_path) if active_generation is not None else None,
        },
        "projection_bundle": _projection_bundle_status(active_generation),
        "active_vault_id": report.active_vault_id,
        "vaults": [{"vault_id": vault_id, "root_path": root_path} for vault_id, root_path in report.vaults],
        "selected_scope": _scope_json(selected_scope),
        "metadata": {
            "ok": report.metadata_ok,
            "schema_compatible": report.metadata_schema_compatible,
            "message": report.metadata_message,
        },
        "vector": {
            "ok": report.vector_ok,
            "backend": report.vector_backend,
            "schema_compatible": report.vector_schema_compatible,
            "message": report.vector_message,
            "embedding_model": report.embedding_model,
            "embedding_model_version": report.embedding_model_version,
            "embedding_dimensions": report.embedding_dimensions,
            "embedding_spec_version": report.embedding_spec_version,
            "embedding_batch_size": report.embedding_batch_size,
            "embedding_parallelism": report.embedding_parallelism,
            "embedding_lazy_load": report.embedding_lazy_load,
            "revision": report.vector_revision,
            "last_success_at": report.vector_last_success_at,
            "last_error_at": report.vector_last_error_at,
            "stale_count": report.vector_stale_count,
            "last_error": report.vector_last_error,
            "status_scope": report.vector_status_scope,
        },
        "graph": {
            "backend_name": graph.backend_name,
            "backend_available": graph.backend_available,
            "schema_version": graph.schema_version,
            "schema_compatible": graph.schema_compatible,
            "graph_extraction_spec_version": graph.graph_extraction_spec_version,
            "graph_extraction_spec_digest": graph.graph_extraction_spec_digest,
            "graph_extraction_spec_compatible": graph.graph_extraction_spec_compatible,
            "freshness": graph.freshness,
            "stale_count": graph.stale_count,
            "tombstone_count": graph.tombstone_count,
            "last_graph_revision": graph.last_graph_revision,
            "status_scope": report.graph_status_scope,
            "last_success_revision": report.graph_last_success_revision,
            "last_success_at": report.graph_last_success_at,
            "last_error_at": report.graph_last_error_at,
            "last_error": report.graph_last_error,
            "affected_vault_ids": list(graph.affected_vault_ids),
            "scope_readiness": [
                {
                    "vault_id": row.vault_id,
                    "actual_scope": row.actual_scope,
                    "freshness": row.freshness,
                    "stale_count": row.stale_count,
                    "tombstone_count": row.tombstone_count,
                    "last_graph_revision": row.last_graph_revision,
                    "warnings": list(row.warnings),
                }
                for row in graph.scope_readiness
            ],
            "warnings": list(graph.warnings),
            "recovery_hint": graph.recovery_hint,
        },
    }


def _projection_bundle_status(active_layout: object) -> dict[str, object]:
    if active_layout is None:
        return {
            "valid": False,
            "components": [],
            "source_snapshot_id": None,
            "revisions": {},
            "recovery_hint": "run `vg index --graph-home PATH` to publish a projection bundle",
        }
    root_path = getattr(active_layout, "root_path", None)
    if not isinstance(root_path, Path):
        return {
            "valid": False,
            "components": [],
            "source_snapshot_id": None,
            "revisions": {},
            "recovery_hint": "active projection generation is unavailable",
        }
    manifest_path = root_path / "bundle-manifest.json"
    try:
        payload = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return {
            "valid": False,
            "components": [],
            "source_snapshot_id": None,
            "revisions": {},
            "recovery_hint": "run `vg index --graph-home PATH` to rebuild the active bundle",
        }
    if not isinstance(payload, dict):
        return {
            "valid": False,
            "components": [],
            "source_snapshot_id": None,
            "revisions": {},
            "recovery_hint": "active projection bundle manifest is invalid",
        }
    components = payload.get("components")
    revisions = payload.get("component_revisions")
    valid = (
        payload.get("format") == "vault-graph-projection-bundle-v1"
        and payload.get("generation_id") == getattr(active_layout, "generation_id", None)
        and isinstance(components, list)
        and all(isinstance(component, str) for component in components)
        and isinstance(revisions, dict)
    )
    return {
        "valid": valid,
        "components": sorted(set(components)) if isinstance(components, list) else [],
        "source_snapshot_id": payload.get("source_snapshot_id"),
        "revisions": revisions if isinstance(revisions, dict) else {},
        "recovery_hint": None if valid else "run `vg index --graph-home PATH` to rebuild the active bundle",
    }


def _scope_text(scope: QueryScope) -> str:
    return f"{','.join(scope.vault_ids)}:{','.join(scope.content_scopes)}"


def _entity_text(entity: EntityRecord) -> str:
    return f"[{entity.vault_id}] {entity.name} ({entity.type})"


def _relationship_path_text(relationships: tuple[RelationshipRecord, ...]) -> str:
    return " -> ".join(f"{relationship.type} {relationship.status}" for relationship in relationships)


def _evidence_ref_text(evidence: EvidenceReference) -> str:
    if evidence.anchor:
        return f"[{evidence.vault_id}] {evidence.path}#{evidence.anchor}"
    if evidence.section:
        return f"[{evidence.vault_id}] {evidence.path}#{evidence.section}"
    return f"[{evidence.vault_id}] {evidence.path}"


def _result_json(result: RetrievalResult) -> dict[str, object]:
    payload: dict[str, object] = {
        "result_id": result.result_id,
        "vault_id": result.vault_id,
        "kind": result.kind,
        "title": result.title,
        "summary": result.summary,
        "rank": result.rank,
        "evidence": [_evidence_json(evidence) for evidence in result.evidence],
        "signals": [_signal_json(signal) for signal in result.signals],
        "relationship_status": result.relationship_status,
        "warnings": [_result_warning_json(warning) for warning in result.warnings],
        "store_revisions": [_store_revision_json(revision) for revision in result.store_revisions],
        "provenance_family_id": result.provenance_family_id,
        "supporting_evidence": [_evidence_json(evidence) for evidence in result.supporting_evidence],
        "audit_records": [_evidence_json(evidence) for evidence in result.audit_records],
        "matched_chunk_id": result.matched_chunk_id,
        "context_chunk_ids": list(result.context_chunk_ids),
        "context_policy_version": result.context_policy_version,
    }
    if result.lifecycle is not None:
        # Spec 2026-11-05 §4.4.13-1: lifecycle keys appear only for `--include-retired` searches.
        payload.update(
            status=result.lifecycle.status,
            retired_reason=result.lifecycle.retired_reason,
            retired_at=result.lifecycle.retired_at,
            superseded_by=list(result.lifecycle.superseded_by),
        )
    return payload


def _evidence_json(evidence: EvidenceReference) -> dict[str, object]:
    return {
        "vault_id": evidence.vault_id,
        "document_id": evidence.document_id,
        "chunk_id": evidence.chunk_id,
        "path": evidence.path,
        "section": evidence.section,
        "anchor": evidence.anchor,
        "content_hash": evidence.content_hash,
        "raw_sha256": evidence.raw_sha256,
        "metadata_index_revision": evidence.metadata_index_revision,
        "vault_revision": evidence.vault_revision,
        "source_role": evidence.source_role,
        "provenance_family_id": evidence.provenance_family_id,
        "section_path": list(evidence.section_path),
        "source_locators": [locator.to_dict() for locator in evidence.source_locators],
    }


def _entity_json(entity: EntityRecord | None) -> dict[str, object] | None:
    if entity is None:
        return None
    return {
        "vault_id": entity.vault_id,
        "entity_id": entity.entity_id,
        "type": entity.type,
        "name": entity.name,
        "normalized_name": entity.normalized_name,
        "aliases": list(entity.aliases),
        "canonical_path": entity.canonical_path,
        "evidence_refs": [_graph_evidence_ref_json(ref) for ref in entity.evidence_refs],
        "confidence": entity.confidence,
        "extraction_method": entity.extraction_method,
        "graph_extraction_spec_version": entity.graph_extraction_spec_version,
        "graph_extraction_spec_digest": entity.graph_extraction_spec_digest,
        "status": entity.status,
        "created_at": entity.created_at,
        "updated_at": entity.updated_at,
        "graph_index_revision": entity.graph_index_revision,
    }


def _relationship_json(relationship: RelationshipRecord) -> dict[str, object]:
    return {
        "relationship_id": relationship.relationship_id,
        "type": relationship.type,
        "source_vault_id": relationship.source_vault_id,
        "source_entity_id": relationship.source_entity_id,
        "target_vault_id": relationship.target_vault_id,
        "target_entity_id": relationship.target_entity_id,
        "evidence_refs": [_graph_evidence_ref_json(ref) for ref in relationship.evidence_refs],
        "status": relationship.status,
        "confidence": relationship.confidence,
        "extraction_method": relationship.extraction_method,
        "graph_extraction_spec_version": relationship.graph_extraction_spec_version,
        "graph_extraction_spec_digest": relationship.graph_extraction_spec_digest,
        "created_at": relationship.created_at,
        "updated_at": relationship.updated_at,
        "graph_index_revision": relationship.graph_index_revision,
    }


def _graph_evidence_ref_json(ref: GraphEvidenceRef) -> dict[str, object]:
    return {
        "evidence_ref_id": ref.evidence_ref_id,
        "owner_kind": ref.owner_kind,
        "owner_vault_id": ref.owner_vault_id,
        "owner_id": ref.owner_id,
        "evidence_vault_id": ref.evidence_vault_id,
        "document_id": ref.document_id,
        "chunk_id": ref.chunk_id,
        "content_hash": ref.content_hash,
        "section": ref.section,
        "anchor": ref.anchor,
        "path": ref.path,
    }


def _graph_warning_json(warning: GraphRetrievalWarning) -> dict[str, object]:
    return {
        "code": warning.code,
        "message": warning.message,
        "severity": warning.severity,
        "affected_vault_ids": list(warning.affected_vault_ids),
        "scope_key": warning.scope_key,
        "entity_id": warning.entity_id,
        "relationship_id": warning.relationship_id,
        "evidence_ref_id": warning.evidence_ref_id,
    }


def _graph_revision_json(revision: GraphRetrievalRevision) -> dict[str, object]:
    return {
        "kind": revision.kind,
        "revision": revision.revision,
        "scope_key": revision.scope_key,
        "vault_id": revision.vault_id,
    }


def _signal_json(signal: RetrievalSignal) -> dict[str, object]:
    return {
        "kind": signal.kind,
        "source_id": signal.source_id,
        "rank": signal.rank,
        "score": signal.score,
        "backend": signal.backend,
        "index_revision": signal.index_revision,
        "explanation": signal.explanation,
    }


def _result_warning_json(warning: RetrievalWarning) -> dict[str, object]:
    return {
        "code": warning.code,
        "message": warning.message,
        "severity": warning.severity,
    }


def _store_revision_json(revision: StoreRevision | SearchStoreRevision) -> dict[str, object]:
    payload: dict[str, object] = {
        "kind": revision.kind,
        "revision": revision.revision,
    }
    scope_key = getattr(revision, "scope_key", None)
    vault_id = getattr(revision, "vault_id", None)
    if scope_key is not None:
        payload["scope_key"] = scope_key
    if vault_id is not None:
        payload["vault_id"] = vault_id
    return payload


def _graph_revision_text(graph: object) -> str | None:
    apply_result = getattr(graph, "apply_result", None)
    if apply_result is not None:
        revisions = tuple(revision.graph_index_revision for revision in apply_result.graph_revision_rows)
        return ",".join(sorted(set(revisions))) if revisions else None
    plan = getattr(graph, "reconcile_plan", None)
    if plan is None:
        return None
    revisions = tuple(revision.graph_index_revision for revision in plan.graph_revision_rows)
    return ",".join(sorted(set(revisions))) if revisions else None


def _graph_tombstone_count(plan: object | None) -> int:
    if plan is None:
        return 0
    return len(plan.entity_tombstones) + len(plan.relationship_tombstones)  # type: ignore[attr-defined]


def _warning_json(warning: SearchWarning) -> dict[str, object]:
    return {
        "code": warning.code,
        "message": warning.message,
        "severity": warning.severity,
        "affected_vault_ids": list(warning.affected_vault_ids),
        "scope_key": warning.scope_key,
        "document_id": warning.document_id,
        "chunk_id": warning.chunk_id,
        "source_id": warning.source_id,
    }


def _exit_on_domain_error[T](operation: Callable[[], T]) -> T:
    try:
        return operation()
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc


def _exit_on_domain_error_stderr[T](operation: Callable[[], T]) -> T:
    try:
        return operation()
    except VaultGraphError as exc:
        typer.echo(str(exc), err=True)
        raise typer.Exit(1) from exc
