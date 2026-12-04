from __future__ import annotations

import json
import re
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime
from pathlib import Path, PurePosixPath
from typing import TYPE_CHECKING, Literal, cast

from vault_graph.context.memory.memory_candidates import CANDIDATE_KINDS, CandidateKind
from vault_graph.context.memory.memory_models import MemoryWarning, ProjectMemoryProjection
from vault_graph.errors import CatalogError
from vault_graph.interface.composition.query_scope_resolution import (
    PROJECT_SCOPE_WARNING_CODE,
    ProjectQuerySelection,
    empty_project_search_json,
    metadata_index_check,
    project_query_selection,
    project_scope_warning_json,
)
from vault_graph.interface.composition.vault_labels import label_payload
from vault_graph.interface.mcp.mcp_errors import McpErrorPayload, McpProtocolError
from vault_graph.interface.mcp.mcp_memory_tools import ImportAutoMemoryInput as ImportAutoMemoryInput
from vault_graph.interface.mcp.mcp_memory_tools import McpMemoryTools as McpMemoryTools
from vault_graph.interface.mcp.mcp_memory_tools import MemoryBasis as MemoryBasis
from vault_graph.interface.mcp.mcp_memory_tools import MemoryKind as MemoryKind
from vault_graph.interface.mcp.mcp_memory_tools import PageKind as PageKind
from vault_graph.interface.mcp.mcp_memory_tools import RememberInput as RememberInput
from vault_graph.interface.mcp.mcp_memory_tools import RestoreMemoryInput as RestoreMemoryInput
from vault_graph.interface.mcp.mcp_memory_tools import RetireMemoryInput as RetireMemoryInput
from vault_graph.interface.mcp.mcp_memory_tools import SupersedeClaimInput as SupersedeClaimInput
from vault_graph.interface.mcp.mcp_memory_tools import UpdateMemoryInput as UpdateMemoryInput
from vault_graph.interface.mcp.mcp_memory_tools import background_index_message as background_index_message
from vault_graph.interface.mcp.mcp_memory_tools import parse_remember_input as parse_remember_input
from vault_graph.interface.mcp.mcp_memory_tools import parse_retire_memory_input as parse_retire_memory_input
from vault_graph.interface.mcp.mcp_memory_tools import parse_update_memory_input as parse_update_memory_input
from vault_graph.interface.mcp.mcp_memory_tools import register_memory_tools
from vault_graph.interface.mcp.mcp_resource_models import McpResourceLink as McpResourceLink
from vault_graph.interface.mcp.mcp_scope import McpScopeInput, scope_from_mcp_input
from vault_graph.interface.mcp.mcp_service_factory import CurrentMcpServices, McpServiceFactory, McpServices
from vault_graph.interface.mcp.mcp_tool_body import McpToolBody as McpToolBody
from vault_graph.interface.mcp.mcp_tool_body import McpToolName as McpToolName
from vault_graph.interface.mcp.mcp_tool_body import McpToolServer as McpToolServer
from vault_graph.interface.mcp.mcp_tool_body import invalid_arguments as _invalid_arguments
from vault_graph.interface.mcp.mcp_tool_body import map_tool_exception as _map_tool_exception
from vault_graph.interface.mcp.mcp_tool_body import tool_body as _tool_body
from vault_graph.operation.integration.vault_map import vault_map_path
from vault_graph.operation.scope.vault_catalog import QueryScope, VaultCatalog
from vault_graph.project.context import (
    DEFAULT_PROJECT_CONTEXT_DEPTH,
    DEFAULT_PROJECT_CONTEXT_LIMIT,
    DEFAULT_PROJECT_CONTEXT_TOKENS,
    MAX_PROJECT_CONTEXT_DEPTH,
    MAX_PROJECT_CONTEXT_LIMIT,
    MAX_PROJECT_CONTEXT_TOKENS,
    MIN_PROJECT_CONTEXT_TOKENS,
    ProjectContextRequest,
)
from vault_graph.retrieval.graph.projection.graph_projection import (
    DEFAULT_GRAPH_RESULT_LIMIT,
)
from vault_graph.retrieval.search.date_expression import DateArgumentError, date_range_from_arguments
from vault_graph.retrieval.search.search_response import SearchMode

if TYPE_CHECKING:
    from vault_graph.context.memory.project_memory import L3Entry, ProjectL3List

MAX_MCP_TOOL_LIMIT = 50
MAX_MCP_PROJECT_TASK_CHARS = 4096
DEFAULT_MEMORY_CANDIDATE_LIMIT = 20  # spec 2026-11-05 §4.4.4
SKIPPED_OUTCOME = "skipped"
MEMORY_CANDIDATES_WARNING_CODE = "memory_candidates"


@dataclass(frozen=True)
class SearchVaultInput:
    query: str
    scope: McpScopeInput | None = None
    limit: int = 10
    include_graph: bool = False
    include_cross_vault: bool = False
    mode: SearchMode = "knowledge"
    cwd: str | None = None
    include_retired: bool = False
    since: date | None = None
    until: date | None = None


@dataclass(frozen=True)
class DecisionTraceInput:
    decision_or_topic: str
    scope: McpScopeInput | None = None
    limit: int = DEFAULT_GRAPH_RESULT_LIMIT
    include_cross_vault: bool = False
    cwd: str | None = None
    concept: str | None = None
    to_concept: str | None = None


@dataclass(frozen=True)
class SummarizeProjectMemoryInput:
    scope: McpScopeInput | None = None
    limit: int = 10
    cwd: str | None = None
    ids: tuple[str, ...] = ()
    concept: str | None = None


@dataclass(frozen=True)
class ExploreProjectInput:
    task: str
    project_path: str | None = None
    max_tokens: int = DEFAULT_PROJECT_CONTEXT_TOKENS
    depth: int = DEFAULT_PROJECT_CONTEXT_DEPTH
    limit: int = DEFAULT_PROJECT_CONTEXT_LIMIT
    cwd: str | None = None

    def to_project_context_request(self) -> ProjectContextRequest:
        return ProjectContextRequest(
            task=self.task,
            project_path=self.project_path,
            max_tokens=self.max_tokens,
            depth=self.depth,
            limit=self.limit,
            cwd=self.cwd,
        )


@dataclass(frozen=True)
class ListMemoryCandidatesInput:
    cwd: str | None = None
    kinds: tuple[CandidateKind, ...] | None = None
    limit: int = DEFAULT_MEMORY_CANDIDATE_LIMIT


@dataclass(frozen=True)
class MarkCandidatesReviewedInput:
    keys: tuple[str, ...]
    cwd: str | None = None


class McpToolRegistry:
    tool_names: tuple[McpToolName, ...]

    def __init__(
        self,
        *,
        services: McpServices,
        service_factory: McpServiceFactory,
        services_holder: CurrentMcpServices | None = None,
    ) -> None:
        self.services_holder = services_holder or CurrentMcpServices(services=services, service_factory=service_factory)
        self._service_factory = service_factory
        self._memory_tools = McpMemoryTools(
            service_factory=service_factory, on_index_finished=self._refresh_services_after_index
        )
        self.tool_names = (
            "search",
            "trace",
            "recall",
            "explore_project",
            "list_memory_candidates",
            "mark_candidates_reviewed",
            "remember",
            "update_memory",
            "retire_memory",
            "import_auto_memory",
            "supersede_claim",
            "restore_memory",
        )

    def search_vault(self, request: SearchVaultInput) -> McpToolBody:
        try:
            services = self._current_services()
            _validate_search_vault_request(request)
            selected_scope, selection = self._query_scope(
                services, request.scope, request.cwd, allow_graph_cross_vault=request.include_graph
            )
            _reject_cross_vault_without_graph(request.include_cross_vault, include_graph=request.include_graph)
            from vault_graph.interface.mcp.mcp_tool_serialization import (
                mcp_warning_from_search,
                resource_links_for_search,
                search_response_to_payload,
            )

            if selected_scope is None:
                return _tool_body(
                    tool_name="search",
                    payload=empty_project_search_json(
                        query_text=request.query, limit=request.limit, warnings=selection.warnings
                    ),
                    resource_links=(),
                    warnings=_scope_warnings(selection),
                )
            retrieval_service = (
                self._service_factory.open_retrieval_service(include_graph=True)
                if request.include_graph
                else services.retrieval_service
            )
            response = retrieval_service.search(
                query_text=request.query,
                requested_scope=selected_scope,
                limit=request.limit,
                output_format="json",
                include_graph=request.include_graph,
                include_cross_vault=request.include_cross_vault,
                mode=request.mode,
                include_retired=request.include_retired,
                since=request.since,
                until=request.until,
            )
            payload = search_response_to_payload(response, labels=selection.labels)
            if selection.warnings:
                payload["warnings"] = [
                    *(project_scope_warning_json(message) for message in selection.warnings),
                    *cast(list[dict[str, object]], payload["warnings"]),
                ]
            body = _tool_body(
                tool_name="search",
                payload=payload,
                resource_links=resource_links_for_search(response),
                warnings=(
                    *_scope_warnings(selection),
                    *(mcp_warning_from_search(warning) for warning in response.warnings),
                ),
            )
            return body
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def _query_scope(
        self,
        services: McpServices,
        scope_input: McpScopeInput | None,
        cwd: str | None,
        *,
        allow_graph_cross_vault: bool,
    ) -> tuple[QueryScope | None, ProjectQuerySelection]:
        """Pick the scope of a query tool (spec V2) and the labels for its results.

        A request that names ``vault_ids`` or ``all_vaults`` keeps its scope. Otherwise the
        registered Vaults of the ``cwd`` project are used, ``cwd`` defaulting to the server working
        directory. Outside a project the active Vault is used. None means the project has no
        searchable Vault.
        """
        explicit = scope_input is not None and bool(scope_input.vault_ids or scope_input.all_vaults)
        selection = project_query_selection(
            None if explicit else Path(cwd) if cwd is not None else Path.cwd(),
            catalog=services.catalog,
            vault_map_file=vault_map_path(),
            is_indexed=metadata_index_check(services.metadata_store),
        )
        if selection.vault_ids == ():
            return None, selection
        if selection.vault_ids is not None:
            scope_input = McpScopeInput(
                vault_ids=selection.vault_ids,
                content_scopes=scope_input.content_scopes if scope_input is not None else None,
                include_cross_vault=scope_input.include_cross_vault if scope_input is not None else False,
            )
        scope = _scope_for_tool(scope_input, catalog=services.catalog, allow_graph_cross_vault=allow_graph_cross_vault)
        return scope, selection

    def _project_scope(
        self,
        services: McpServices,
        scope_input: McpScopeInput | None,
        cwd: str | None,
        *,
        allow_graph_cross_vault: bool = False,
    ) -> tuple[QueryScope, ProjectQuerySelection]:
        """``_query_scope`` for tools that need at least one Vault: a project with none is an error."""
        selected_scope, selection = self._query_scope(
            services, scope_input, cwd, allow_graph_cross_vault=allow_graph_cross_vault
        )
        return _require_project_scope(selected_scope, selection), selection

    def get_decision_trace(self, request: DecisionTraceInput) -> McpToolBody:
        try:
            services = self._current_services()
            _validate_decision_trace_request(request)
            selected_scope, selection = self._project_scope(
                services, request.scope, request.cwd, allow_graph_cross_vault=True
            )
            _validate_graph_cross_vault_request(selected_scope, include_cross_vault=request.include_cross_vault)
            if request.concept is not None:
                return self._concept_body(
                    "trace", services, request.concept, selected_scope, selection, to_concept=request.to_concept
                )
            response = self._service_factory.open_graph_retrieval_service().decision_trace(
                topic=request.decision_or_topic,
                requested_scope=selected_scope,
                include_cross_vault=request.include_cross_vault,
                limit=request.limit,
                output_format="json",
            )
            from vault_graph.interface.mcp.mcp_tool_serialization import (
                decision_trace_response_to_payload,
                mcp_warning_from_graph,
                resource_links_for_decision_trace,
            )

            body = _tool_body(
                tool_name="trace",
                payload=_labeled(decision_trace_response_to_payload(response), selection),
                resource_links=resource_links_for_decision_trace(response),
                warnings=(
                    *_scope_warnings(selection),
                    *(mcp_warning_from_graph(warning) for warning in response.warnings),
                ),
            )
            return body
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def summarize_project_memory(self, request: SummarizeProjectMemoryInput) -> McpToolBody:
        try:
            services = self._current_services()
            _validate_summarize_project_memory_request(request)
            selected_scope, selection = self._project_scope(services, request.scope, request.cwd)
            if request.ids:
                return self._recall_memories(services, request.ids, selected_scope, selection)
            if request.concept is not None:
                return self._concept_body("recall", services, request.concept, selected_scope, selection)
            from vault_graph.interface.composition.read_only_service_factory import project_memory_scope

            memory_scope = project_memory_scope(
                Path(request.cwd) if request.cwd is not None else Path.cwd(),
                vault_map_file=vault_map_path(),
                catalog=services.catalog,
            )
            from vault_graph.interface.composition.read_only_service_factory import metadata_body_reader

            project_memory = self._service_factory.open_project_memory_service()
            project_id = memory_scope.project_id if memory_scope is not None else None
            projection = project_memory.summarize(
                requested_scope=selected_scope,
                limit=request.limit,
                project_id=project_id,
                vault_scopes=memory_scope.vault_scopes if memory_scope is not None else None,
            )
            # The same L3 list as session start recall block L3 (spec 2026-11-05 §4.4.7, A-27).
            l3_list = project_memory.l3_list(
                requested_scope=selected_scope,
                project_id=project_id,
                vault_scopes=memory_scope.vault_scopes if memory_scope is not None else {},
                body_reader=metadata_body_reader(services.metadata_store),
                limit=request.limit,
            )
            from vault_graph.interface.mcp.mcp_memory_serialization import (
                memory_warning_to_mcp_error,
                project_memory_projection_to_payload,
                resource_links_for_memory_projection,
            )

            warnings = (
                *_scope_warnings(selection),
                *(memory_warning_to_mcp_error(warning) for warning in _project_memory_warnings(projection)),
            )
            return _tool_body(
                tool_name="recall",
                payload=_labeled(
                    {**project_memory_projection_to_payload(projection), "l3_list": _l3_list_payload(l3_list)},
                    selection,
                ),
                resource_links=resource_links_for_memory_projection(projection),
                warnings=warnings,
            )
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def _concept_body(
        self,
        tool_name: Literal["trace", "recall"],
        services: McpServices,
        concept: str,
        selected_scope: QueryScope,
        selection: ProjectQuerySelection,
        *,
        to_concept: str | None = None,
    ) -> McpToolBody:
        """One concept of each Vault in scope: the pages about it, older pages, neighbours. No model runs.

        ``recall`` gives the pages an id each, so their text can be opened with ``ids``. ``trace`` adds
        the chain of extracted relations to ``to_concept``.
        """
        from vault_graph.context.pack.recall import memory_item_id
        from vault_graph.interface.mcp.mcp_uri import encode_resource_segment
        from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
        from vault_graph.operation.concepts.concept_graph import build_graph
        from vault_graph.operation.concepts.concept_links import read_concept_links
        from vault_graph.operation.concepts.concept_view import close_names, concept_chain, concept_view, graph_summary

        store = self._service_factory.open_concept_graph_store()
        found: list[dict[str, object]] = []
        close: list[str] = []
        links: list[McpResourceLink] = []
        for vault_id in selected_scope.vault_ids:
            root = services.catalog.resolve(vault_id).root_path
            dictionary = read_concept_dictionary(root)
            vault_links = read_concept_links(root, dictionary)
            graph = build_graph(dictionary, store.read(root))
            view = concept_view(graph, vault_links, concept)
            if view is None:
                close.extend(name for name in close_names(graph, concept) if name not in close)
                continue
            for page in (*view["current"], *view["superseded"]):
                page["id"] = memory_item_id(vault_id, page["path"])
                page["uri"] = f"vault://{vault_id}/pages/{encode_resource_segment(page['path'])}"
                links.append(
                    McpResourceLink(rel="page", uri=page["uri"], vault_id=vault_id, relative_path=page["path"])
                )
            entry: dict[str, object] = {"vault_id": vault_id, **view, "graph": graph_summary(graph, vault_links)}
            if to_concept is not None:
                entry["chain"] = concept_chain(graph, concept, to_concept)
            found.append(entry)
        payload: dict[str, object] = {"concept": concept, "found": found}
        if not found:
            payload["close_names"] = close
        return _tool_body(
            tool_name=tool_name,
            payload=_labeled(payload, selection),
            resource_links=tuple(links),
            warnings=tuple(_scope_warnings(selection)),
        )

    def _recall_memories(
        self,
        services: McpServices,
        ids: tuple[str, ...],
        selected_scope: QueryScope,
        selection: ProjectQuerySelection,
    ) -> McpToolBody:
        """The indexed text of the memories named by item id (``m:...``), and one ``fetched`` event for each."""
        from vault_graph.context.pack.recall import fetched_event, memory_item_id
        from vault_graph.interface.composition.read_only_service_factory import metadata_body_reader
        from vault_graph.interface.mcp.mcp_uri import encode_resource_segment

        documents = {
            memory_item_id(document.vault_id, document.path): document
            for document in services.metadata_store.list_documents(selected_scope)
        }
        body_text = metadata_body_reader(services.metadata_store)
        now = datetime.now(UTC)
        memories: list[dict[str, object]] = []
        not_found: list[str] = []
        events: list[dict[str, object]] = []
        links: list[McpResourceLink] = []
        for item_id in ids:
            document = documents.get(item_id)
            if document is None:
                not_found.append(item_id)
                continue
            title = document.frontmatter.get("title")
            uri = f"vault://{document.vault_id}/pages/{encode_resource_segment(document.path)}"
            memories.append(
                {
                    "id": item_id,
                    "vault_id": document.vault_id,
                    "path": document.path,
                    "title": title if isinstance(title, str) and title else PurePosixPath(document.path).stem,
                    "type": document.frontmatter.get("type"),
                    "status": document.frontmatter.get("status"),
                    "text": body_text(document.vault_id, document.document_id),
                    "uri": uri,
                }
            )
            events.append(fetched_event(vault_id=document.vault_id, path=document.path, at=now))
            links.append(McpResourceLink(rel="page", uri=uri, vault_id=document.vault_id, relative_path=document.path))
        warnings = list(_scope_warnings(selection))
        try:
            self._service_factory.open_usage_log().append_events(events)
        except OSError as exc:
            warnings.append(
                McpErrorPayload(
                    code="usage_log_not_written",
                    message=" ".join(str(exc).split()),
                    severity="warning",
                    affected_vault_ids=(),
                )
            )
        return _tool_body(
            tool_name="recall",
            payload=_labeled({"memories": memories, "not_found": not_found}, selection),
            resource_links=tuple(links),
            warnings=tuple(warnings),
        )

    def explore_project(self, request: ExploreProjectInput) -> McpToolBody:
        """Expose only the project-context application boundary to MCP."""

        try:
            self._current_services()
            _validate_explore_project_request(request)
            context = self._service_factory.open_project_context_service().build(request.to_project_context_request())
            from vault_graph.interface.mcp.mcp_tool_serialization import (
                mcp_warnings_for_project_context,
                project_context_text_mirror,
                project_context_to_payload,
                resource_links_for_project_context,
            )

            payload = project_context_to_payload(context)
            return _bounded_project_context_body(
                payload=payload,
                resource_links=resource_links_for_project_context(context),
                warnings=mcp_warnings_for_project_context(context),
                text=project_context_text_mirror(context),
                max_tokens=request.max_tokens,
            )
        except ValueError as exc:
            if _is_project_scope_error(exc):
                raise _project_scope_error(exc) from exc
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def list_memory_candidates(self, request: ListMemoryCandidatesInput) -> McpToolBody:
        """Return the cleanup bundle of the ``cwd`` project and start a new cleanup (spec 2026-11-05 §4.4.4).

        A cleanup runs from one call to the next in this server process, so every call resets the
        inferred proposal count, also when the bundle is empty.
        """

        try:
            self._service_factory.start_curation()
            cwd = Path(request.cwd) if request.cwd is not None else Path.cwd()
            package = self._service_factory.memory_candidate_package(cwd, kinds=request.kinds, limit=request.limit)
            from vault_graph.interface.mcp.mcp_tool_serialization import memory_candidate_package_to_payload

            return _tool_body(
                tool_name="list_memory_candidates",
                payload=memory_candidate_package_to_payload(package),
                resource_links=(),
                warnings=tuple(
                    McpErrorPayload(
                        code=MEMORY_CANDIDATES_WARNING_CODE, message=message, severity="warning", affected_vault_ids=()
                    )
                    for message in package.warnings
                ),
            )
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def mark_candidates_reviewed(self, request: MarkCandidatesReviewedInput) -> McpToolBody:
        """Record skipped candidates in the Graph Home ``memory/reviewed.jsonl``. Writes nothing to a Vault."""

        try:
            self._service_factory.open_reviewed_log().append(request.keys, outcome=SKIPPED_OUTCOME)
            return _tool_body(
                tool_name="mark_candidates_reviewed",
                payload={"recorded": list(request.keys), "outcome": SKIPPED_OUTCOME},
                resource_links=(),
                warnings=(),
            )
        except Exception as exc:
            raise _map_tool_exception(exc, service_factory=self._service_factory) from exc

    def remember(self, request: RememberInput) -> McpToolBody:
        return self._memory_tools.remember(request)

    def update_memory(self, request: UpdateMemoryInput) -> McpToolBody:
        return self._memory_tools.update_memory(request)

    def retire_memory(self, request: RetireMemoryInput) -> McpToolBody:
        return self._memory_tools.retire_memory(request)

    def import_auto_memory(self, request: ImportAutoMemoryInput) -> McpToolBody:
        return self._memory_tools.import_auto_memory(request)

    def supersede_claim(self, request: SupersedeClaimInput) -> McpToolBody:
        return self._memory_tools.supersede_claim(request)

    def restore_memory(self, request: RestoreMemoryInput) -> McpToolBody:
        return self._memory_tools.restore_memory(request)

    def _current_services(self) -> McpServices:
        """Return read services on the active index generation, reopening them when it changed (finding 발견2)."""
        return self.services_holder.get()

    def _refresh_services_after_index(self, succeeded: bool) -> None:
        """Reopen the shared read services so search reads the index generation just published."""
        if succeeded:
            self.services_holder.reopen()


def register_mcp_tools(
    server: McpToolServer,
    *,
    services: McpServices,
    service_factory: McpServiceFactory,
    services_holder: CurrentMcpServices | None = None,
) -> McpToolRegistry:
    registry = McpToolRegistry(
        services=services,
        service_factory=service_factory,
        services_holder=services_holder,
    )

    @server.tool("search", structured_output=True)
    def search_vault(
        query: str,
        scope: dict[str, object] | None = None,
        limit: int = 10,
        include_graph: bool = False,
        include_cross_vault: bool = False,
        mode: str = "knowledge",
        cwd: str | None = None,
        include_retired: bool = False,
        since: str | None = None,
        until: str | None = None,
    ) -> dict[str, object]:
        """Search Vault pages and return ranked paths with line ranges to read.

        ``query`` is matched by keywords and meaning. Write 3 to 4 core keywords, not a full sentence, in the
        language the Vault pages are written in. When the question's language differs from the pages, put it
        into keywords in the pages' language. When the pages are in several languages, search once per
        language. Example for English pages: "임베딩 기본 모델을 왜 바꿨지?" becomes "default embedding model
        decision". Several narrow searches find more than one broad search.

        ``since`` and ``until`` give a date range. Each is a YYYY-MM-DD date, both ends are included, and dates
        are read in this computer's time zone. Either may be left out. The range may describe when a conversation
        happened or when an event discussed in it happened. Results in the range come first, and the other
        results, including results without a date, follow. To search a time span, turn relative dates such as
        "last week", "지난주" or "in May" into YYYY-MM-DD dates counted from today's date, pass them as ``since`` and
        ``until``, and leave them out of the query. Example: on 2026-11-16, "what did we decide last week about
        search" becomes query "search decision" with since "2026-11-09" and until "2026-11-15".

        ``mode`` picks which pages are searched:
        "knowledge" (default): wiki pages such as decisions, rules and concepts, plus source pages.
        "evidence": source pages and raw evidence, including session transcripts.
        "operating": operating rules of the Vault.
        "audit": generated views, operation logs and audit records.
        "all": every page.

        ``cwd`` is the project folder. Without ``scope``, the tool reads every registered Vault linked to that
        project in vault-map.json. Without ``cwd``, the server working folder is used. Outside a project the
        active Vault is used. ``scope`` with ``vault_ids`` or ``all_vaults`` overrides the project choice.
        """
        request = parse_search_vault_input(
            query=query,
            scope=scope,
            limit=limit,
            include_graph=include_graph,
            include_cross_vault=include_cross_vault,
            mode=mode,
            cwd=cwd,
            include_retired=include_retired,
            since=since,
            until=until,
        )
        return registry.search_vault(request).to_json_dict()

    @server.tool("trace", structured_output=True)
    def get_decision_trace(
        decision_or_topic: str = "",
        scope: dict[str, object] | None = None,
        limit: int = DEFAULT_GRAPH_RESULT_LIMIT,
        include_cross_vault: bool = False,
        cwd: str | None = None,
        concept: str | None = None,
        to_concept: str | None = None,
    ) -> dict[str, object]:
        """Trace a decision or topic through the graph: what led to it and what it replaced.

        With ``concept`` (a concept name or alias) the tool instead returns that concept from the concept
        dictionary: its names, the current and replaced pages about it, and its neighbour concepts with the
        document quote that states each relation. Add ``to_concept`` to get the shortest chain of relations
        between the two concepts. ``decision_or_topic`` is not needed then.

        ``cwd`` is the project folder. Without ``scope``, the tool reads every registered Vault linked to that
        project in vault-map.json. Without ``cwd``, the server working folder is used. Outside a project the
        active Vault is used. ``scope`` with ``vault_ids`` or ``all_vaults`` overrides the project choice.
        """
        request = parse_decision_trace_input(
            decision_or_topic=decision_or_topic,
            scope=scope,
            limit=limit,
            include_cross_vault=include_cross_vault,
            cwd=cwd,
            concept=concept,
            to_concept=to_concept,
        )
        return registry.get_decision_trace(request).to_json_dict()

    @server.tool("recall", structured_output=True)
    def summarize_project_memory(
        scope: dict[str, object] | None = None,
        limit: int = 10,
        cwd: str | None = None,
        ids: list[str] | None = None,
        concept: str | None = None,
    ) -> dict[str, object]:
        """Recall project memory: a summary, the text of the memories named in ``ids``, or one concept.

        Without ``ids`` the tool summarizes current state, decisions, open questions, constraints and next
        priorities. With ``ids`` it returns the text of those memories instead. An id is the ``m:...`` label
        that session start recall and prompt recall print in front of each memory line. Pass the ids of the
        lines that bear on the task before you act on them.

        With ``concept`` (a concept name or alias) it returns what is already decided about that concept:
        the current decisions, rules and corrections about it, the older ones they replaced, and the
        neighbour concepts. Each page has an id to pass back in ``ids``. Use it before you change
        something the user has a name for.

        ``cwd`` is the project folder. Without ``scope``, the tool reads every registered Vault linked to that
        project in vault-map.json. Without ``cwd``, the server working folder is used. Outside a project the
        active Vault is used. ``scope`` with ``vault_ids`` or ``all_vaults`` overrides the project choice.
        """
        request = parse_summarize_project_memory_input(scope=scope, limit=limit, cwd=cwd, ids=ids, concept=concept)
        return registry.summarize_project_memory(request).to_json_dict()

    @server.tool("explore_project", structured_output=True)
    def explore_project(
        task: str,
        project_path: str | None = None,
        max_tokens: int | None = None,
        depth: int = DEFAULT_PROJECT_CONTEXT_DEPTH,
        limit: int = DEFAULT_PROJECT_CONTEXT_LIMIT,
        cwd: str | None = None,
    ) -> dict[str, object]:
        """Bounded code and Vault evidence for a coding task.

        Pass ``cwd`` set to the project folder. The git repository that holds it is read directly, and the
        Vaults that vault-map.json links to it give the decisions, rules and past work about the task.
        ``project_path`` wins over ``cwd``. Outside any git repository the tool returns ``not_a_git_repository``.
        """
        request = parse_explore_project_input(
            task=task,
            project_path=project_path,
            max_tokens=max_tokens,
            depth=depth,
            limit=limit,
            cwd=cwd,
        )
        return registry.explore_project(request).to_json_dict()

    @server.tool("list_memory_candidates", structured_output=True)
    def list_memory_candidates(
        cwd: str | None = None,
        kinds: list[CandidateKind] | None = None,
        limit: int = DEFAULT_MEMORY_CANDIDATE_LIMIT,
    ) -> dict[str, object]:
        """List memory cleanup candidates of a project and start a new cleanup. Reads only; writes nothing.

        Kinds: ``l1_note`` (a Claude Code auto-memory note no linked Vault keeps yet; ``location`` is the note
        path), ``session_exchange`` (an indexed session exchange no wiki page cites yet; ``location`` is
        ``<path> L<a>-L<b>``, cite it as is), ``merge`` (two very similar current pages) and ``retire`` (a page
        whose cited code is gone or that recall injected for 90 days and nobody opened) and ``brief`` (five or
        more decision pages since the project brief; ``location`` is the brief path, ``comparison`` the new
        decision pages; write the brief last, with remember kind project when it does not exist yet, else
        update_memory). Each candidate has a
        ``key``; pass it as ``candidate_key`` to the write tool that handles it, or to mark_candidates_reviewed
        to skip it. ``comparison`` lists similar existing pages with ``status`` and ``superseded_by``; a
        retired page has ``label`` "폐기됨: <reason>": use restore_memory instead of writing it again.

        Each call starts a new cleanup: at most 10 ``basis: inferred`` proposals until the next call.
        ``cwd`` is the project folder; without it the server working folder is used. Outside a project the
        bundle is empty and ``reason`` says why. The prompt curate_memory gives the full order of steps.
        """
        request = parse_list_memory_candidates_input(cwd=cwd, kinds=kinds, limit=limit)
        return registry.list_memory_candidates(request).to_json_dict()

    @server.tool("mark_candidates_reviewed", structured_output=True)
    def mark_candidates_reviewed(keys: list[str], cwd: str | None = None) -> dict[str, object]:
        """Record cleanup candidates you decided to skip, so list_memory_candidates does not offer them again.

        ``keys`` are candidate ``key`` values from list_memory_candidates. The record goes to the vault-graph
        Graph Home (``memory/reviewed.jsonl``) with outcome ``skipped``; nothing is written to a Vault.
        Candidates handled by a write tool with ``candidate_key`` are recorded by that tool. ``cwd`` is
        accepted like in list_memory_candidates; the record is one Graph Home file for every project.
        """
        request = parse_mark_candidates_reviewed_input(keys=keys, cwd=cwd)
        return registry.mark_candidates_reviewed(request).to_json_dict()

    register_memory_tools(server, registry)
    return registry


def mcp_scope_input_from_raw(
    scope: object | None,
    *,
    include_cross_vault: bool = False,
) -> McpScopeInput | None:
    if scope is None:
        return McpScopeInput(include_cross_vault=include_cross_vault) if include_cross_vault else None
    if not isinstance(scope, dict):
        raise _invalid_arguments("scope must be an object")
    allowed = {"vault_ids", "all_vaults", "content_scopes", "include_cross_vault"}
    extra = set(scope) - allowed
    if extra:
        raise _invalid_arguments(f"unsupported scope keys: {', '.join(sorted(str(key) for key in extra))}")
    scope_cross_vault = _optional_bool(
        scope.get("include_cross_vault"),
        "include_cross_vault",
        default=include_cross_vault,
    )
    if scope_cross_vault != include_cross_vault:
        raise _invalid_arguments("scope.include_cross_vault must match include_cross_vault")
    vault_ids = _optional_string_tuple(scope.get("vault_ids"), "vault_ids")
    all_vaults = _optional_bool(scope.get("all_vaults"), "all_vaults", default=False)
    if all_vaults and vault_ids:
        raise _invalid_arguments("Use either all_vaults or vault_ids, not both.")
    return McpScopeInput(
        vault_ids=vault_ids,
        all_vaults=all_vaults,
        content_scopes=_optional_string_tuple(scope.get("content_scopes"), "content_scopes"),
        include_cross_vault=include_cross_vault,
    )


def parse_list_memory_candidates_input(
    *,
    cwd: str | None = None,
    kinds: Sequence[str] | None = None,
    limit: int = DEFAULT_MEMORY_CANDIDATE_LIMIT,
) -> ListMemoryCandidatesInput:
    kind_values = _optional_string_tuple(kinds, "kinds")
    if kind_values is not None:
        unknown = sorted(set(kind_values) - set(CANDIDATE_KINDS))
        if unknown:
            raise _invalid_arguments(f"kinds must be among {', '.join(CANDIDATE_KINDS)}; got {', '.join(unknown)}")
    return ListMemoryCandidatesInput(
        cwd=_optional_cwd(cwd),
        kinds=cast(tuple[CandidateKind, ...], kind_values) if kind_values is not None else None,
        limit=_limit(limit),
    )


def parse_mark_candidates_reviewed_input(*, keys: list[str], cwd: str | None = None) -> MarkCandidatesReviewedInput:
    values = _string_tuple(keys, "keys")
    if not values:
        raise _invalid_arguments("keys must list at least one candidate key")
    if any("\n" in value or "\r" in value for value in values):
        raise _invalid_arguments("keys must contain only single-line strings")
    return MarkCandidatesReviewedInput(keys=values, cwd=_optional_cwd(cwd))


def parse_search_vault_input(
    *,
    query: str,
    scope: dict[str, object] | None = None,
    limit: int = 10,
    include_graph: bool = False,
    include_cross_vault: bool = False,
    mode: str = "knowledge",
    cwd: str | None = None,
    include_retired: bool = False,
    since: object = None,
    until: object = None,
) -> SearchVaultInput:
    parsed_since, parsed_until = _date_arguments(since, until)
    request = SearchVaultInput(
        query=_required_string(query, "query"),
        scope=mcp_scope_input_from_raw(scope, include_cross_vault=include_cross_vault),
        limit=_limit(limit),
        include_graph=_required_bool(include_graph, "include_graph"),
        include_cross_vault=_required_bool(include_cross_vault, "include_cross_vault"),
        mode=cast(SearchMode, mode),
        cwd=_optional_cwd(cwd),
        include_retired=_required_bool(include_retired, "include_retired"),
        since=parsed_since,
        until=parsed_until,
    )
    _validate_search_vault_request(request)
    return request


def parse_decision_trace_input(
    *,
    decision_or_topic: str,
    scope: dict[str, object] | None = None,
    limit: int = DEFAULT_GRAPH_RESULT_LIMIT,
    include_cross_vault: bool = False,
    cwd: str | None = None,
    concept: object = None,
    to_concept: object = None,
) -> DecisionTraceInput:
    concept_name = _optional_concept(concept, "concept")
    request = DecisionTraceInput(
        decision_or_topic=(
            _required_string(decision_or_topic, "decision_or_topic") if concept_name is None else decision_or_topic
        ),
        scope=mcp_scope_input_from_raw(scope, include_cross_vault=include_cross_vault),
        limit=_limit(limit),
        include_cross_vault=_required_bool(include_cross_vault, "include_cross_vault"),
        cwd=_optional_cwd(cwd),
        concept=concept_name,
        to_concept=_optional_concept(to_concept, "to_concept"),
    )
    _validate_decision_trace_request(request)
    return request


def parse_summarize_project_memory_input(
    *,
    scope: dict[str, object] | None = None,
    limit: int = 10,
    cwd: str | None = None,
    ids: object = None,
    concept: object = None,
) -> SummarizeProjectMemoryInput:
    request = SummarizeProjectMemoryInput(
        scope=mcp_scope_input_from_raw(scope),
        limit=_limit(limit),
        cwd=_optional_cwd(cwd),
        ids=_memory_ids(ids),
        concept=_optional_concept(concept, "concept"),
    )
    _validate_summarize_project_memory_request(request)
    return request


def parse_explore_project_input(
    *,
    task: str,
    project_path: str | None = None,
    max_tokens: int | None = None,
    depth: int = DEFAULT_PROJECT_CONTEXT_DEPTH,
    limit: int = DEFAULT_PROJECT_CONTEXT_LIMIT,
    cwd: str | None = None,
) -> ExploreProjectInput:
    request = ExploreProjectInput(
        task=_project_task(task),
        project_path=_optional_project_scope(project_path, "project_path"),
        max_tokens=_project_token_budget(max_tokens),
        depth=_project_depth(depth),
        limit=_project_limit(limit),
        cwd=_optional_cwd(cwd),
    )
    _validate_explore_project_request(request)
    return request


def _validate_search_vault_request(request: SearchVaultInput) -> None:
    _required_string(request.query, "query")
    _limit(request.limit)
    _reject_cross_vault_without_graph(request.include_cross_vault, include_graph=request.include_graph)
    if request.mode not in ("knowledge", "evidence", "operating", "audit", "all"):
        raise _invalid_arguments("unsupported search mode")
    _date_order(request.since, request.until)


def _date_arguments(since: object, until: object) -> tuple[date | None, date | None]:
    """Parse the ``since``/``until`` tool inputs (spec 2026-11-16 D10, F5).

    The calling agent turns relative dates into these dates. This path never resolves date expressions (D12).
    """
    for value, name in ((since, "since"), (until, "until")):
        if value is not None and not isinstance(value, str):
            raise _invalid_arguments(f"{name} must be a YYYY-MM-DD date string")
    try:
        date_range = date_range_from_arguments(cast(str | None, since), cast(str | None, until))
    except DateArgumentError as exc:
        raise _invalid_arguments(str(exc)) from exc
    return (None, None) if date_range is None else (date_range.since, date_range.until)


def _date_order(since: date | None, until: date | None) -> None:
    if since is not None and until is not None and since > until:
        raise _invalid_arguments(f"since {since.isoformat()} is after until {until.isoformat()}")


def _validate_decision_trace_request(request: DecisionTraceInput) -> None:
    if request.concept is None:
        _required_string(request.decision_or_topic, "decision_or_topic")
        if request.to_concept is not None:
            raise _invalid_arguments("to_concept needs concept")
    _limit(request.limit)


def _validate_summarize_project_memory_request(request: SummarizeProjectMemoryInput) -> None:
    _limit(request.limit)
    _memory_ids(list(request.ids))


def _optional_concept(value: object, name: str) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str) or not value.strip() or len(value) > 200:
        raise _invalid_arguments(f"{name} must be a concept name or alias of 1 to 200 characters")
    return value.strip()


MAX_RECALL_IDS = 20
_MEMORY_ID = re.compile(r"^m:[0-9a-f]{8}$")


def _memory_ids(value: object) -> tuple[str, ...]:
    """Item ids as recall prints them. Square brackets around an id are dropped, repeats are kept once."""
    if value is None:
        return ()
    if not isinstance(value, list):
        raise _invalid_arguments("ids must be a list of memory ids such as m:1a2b3c4d")
    ids: list[str] = []
    for item in value:
        text = item.strip().strip("[]") if isinstance(item, str) else ""
        if not _MEMORY_ID.match(text):
            raise _invalid_arguments("ids must be memory ids such as m:1a2b3c4d")
        if text not in ids:
            ids.append(text)
    if len(ids) > MAX_RECALL_IDS:
        raise _invalid_arguments(f"ids must name at most {MAX_RECALL_IDS} memories")
    return tuple(ids)


def _validate_explore_project_request(request: ExploreProjectInput) -> None:
    _project_task(request.task)
    _optional_project_scope(request.project_path, "project_path")
    _optional_cwd(request.cwd)
    _project_token_budget(request.max_tokens)
    _project_depth(request.depth)
    _project_limit(request.limit)


def _scope_for_tool(
    scope: McpScopeInput | None,
    *,
    catalog: VaultCatalog,
    allow_graph_cross_vault: bool = False,
) -> QueryScope:
    return scope_from_mcp_input(scope, catalog=catalog, allow_graph_cross_vault=allow_graph_cross_vault)


def _optional_cwd(value: object) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str) or not value.strip():
        raise _invalid_arguments("cwd must be a non-empty string")
    return value


def _scope_warnings(selection: ProjectQuerySelection) -> tuple[McpErrorPayload, ...]:
    return tuple(
        McpErrorPayload(code=PROJECT_SCOPE_WARNING_CODE, message=message, severity="warning", affected_vault_ids=())
        for message in selection.warnings
    )


def _l3_list_payload(l3_list: ProjectL3List) -> dict[str, object]:
    """Open work, current decisions, corrections and rules of the project; ``superseded`` claim rows are left out."""

    def entries(items: tuple[L3Entry, ...]) -> list[dict[str, object]]:
        return [
            {
                "vault_id": entry.vault_id,
                "path": entry.path,
                "title": entry.title,
                "day": entry.day,
                "status": entry.status,
                "claims": [
                    {"claim": row.claim, "status": row.status, "evidence": row.evidence} for row in entry.claims
                ],
            }
            for entry in items
        ]

    return {
        "open_work": entries(l3_list.open_work),
        "decisions": entries(l3_list.decisions),
        "corrections_and_rules": entries(l3_list.corrections_and_rules),
        "warnings": list(l3_list.warnings),
    }


def _labeled(payload: dict[str, object], selection: ProjectQuerySelection) -> dict[str, object]:
    """Name the source Vault of every result in a read tool payload (§0 rule 4, F12)."""
    return cast(dict[str, object], label_payload(payload, selection.labels))


def _require_project_scope(scope: QueryScope | None, selection: ProjectQuerySelection) -> QueryScope:
    """Answers and context packs need at least one Vault. A project with none is an error, not a fallback."""
    if scope is None:
        raise CatalogError(" ".join(selection.warnings) or "The project has no searchable Vault. Run `vg setup`.")
    return scope


def _reject_cross_vault_without_graph(include_cross_vault: bool, *, include_graph: bool) -> None:
    if include_cross_vault and not include_graph:
        raise _invalid_arguments("include_cross_vault requires include_graph")


def _validate_graph_cross_vault_request(selected_scope: QueryScope, *, include_cross_vault: bool) -> None:
    if include_cross_vault and len(selected_scope.vault_ids) < 2:
        raise _invalid_arguments("include_cross_vault requires at least two selected vault_ids")


def _project_memory_warnings(projection: ProjectMemoryProjection) -> tuple[MemoryWarning, ...]:
    return tuple(
        (
            *projection.warnings,
            *(warning for vault in projection.vaults for warning in vault.warnings),
            *(warning for vault in projection.vaults for item in vault.current_state for warning in item.warnings),
            *(warning for vault in projection.vaults for item in vault.decisions for warning in item.warnings),
            *(warning for vault in projection.vaults for item in vault.open_questions for warning in item.warnings),
            *(warning for vault in projection.vaults for item in vault.constraints for warning in item.warnings),
            *(warning for vault in projection.vaults for item in vault.next_priorities for warning in item.warnings),
            *(warning for vault in projection.vaults for item in vault.stale_areas for warning in item.warnings),
        )
    )


def _required_string(value: object, field_name: str) -> str:
    if not isinstance(value, str):
        raise _invalid_arguments(f"{field_name} must be a string")
    stripped = value.strip()
    if not stripped:
        raise _invalid_arguments(f"{field_name} is required")
    return stripped


def _limit(value: object) -> int:
    if not isinstance(value, int) or isinstance(value, bool):
        raise _invalid_arguments("limit must be an integer")
    if value < 1 or value > MAX_MCP_TOOL_LIMIT:
        raise _invalid_arguments(f"limit must be between 1 and {MAX_MCP_TOOL_LIMIT}")
    return value


def _project_task(value: object) -> str:
    task = _required_string(value, "task")
    if len(task) > MAX_MCP_PROJECT_TASK_CHARS:
        raise _invalid_arguments(f"task must be at most {MAX_MCP_PROJECT_TASK_CHARS} characters")
    return task


def _optional_project_scope(value: object | None, field_name: str) -> str | None:
    if value is None:
        return None
    return _required_string(value, field_name)


def _project_token_budget(value: object | None) -> int:
    if value is None:
        return DEFAULT_PROJECT_CONTEXT_TOKENS
    if not isinstance(value, int) or isinstance(value, bool):
        raise _invalid_arguments("max_tokens must be an integer")
    if value < MIN_PROJECT_CONTEXT_TOKENS or value > MAX_PROJECT_CONTEXT_TOKENS:
        raise _invalid_arguments(
            f"max_tokens must be between {MIN_PROJECT_CONTEXT_TOKENS} and {MAX_PROJECT_CONTEXT_TOKENS}"
        )
    return value


def _project_depth(value: object) -> int:
    if not isinstance(value, int) or isinstance(value, bool):
        raise _invalid_arguments("depth must be an integer")
    if value < 0 or value > MAX_PROJECT_CONTEXT_DEPTH:
        raise _invalid_arguments(f"depth must be between 0 and {MAX_PROJECT_CONTEXT_DEPTH}")
    return value


def _project_limit(value: object) -> int:
    if not isinstance(value, int) or isinstance(value, bool):
        raise _invalid_arguments("limit must be an integer")
    if value < 1 or value > MAX_PROJECT_CONTEXT_LIMIT:
        raise _invalid_arguments(f"limit must be between 1 and {MAX_PROJECT_CONTEXT_LIMIT}")
    return value


def _project_scope_error(exc: ValueError) -> McpProtocolError:
    raw_message = str(exc)
    code, _, detail = raw_message.partition(";")
    if code == "not_a_git_repository":
        return McpProtocolError(
            kind="invalid_parameter",
            payload=McpErrorPayload(
                code=code,
                message=detail.strip() or "The folder is not inside a git repository.",
                severity="error",
                affected_vault_ids=(),
                recovery_hint="Pass cwd set to a folder inside a git repository.",
            ),
        )
    return McpProtocolError(
        kind="invalid_parameter",
        payload=McpErrorPayload(
            code=code,
            message=detail.strip() or "A folder inside a git repository is required.",
            severity="error",
            affected_vault_ids=(),
            recovery_hint="Pass cwd set to a folder inside a git repository.",
        ),
    )


def _is_project_scope_error(exc: ValueError) -> bool:
    message = str(exc)
    return message.startswith(
        (
            "scope_required",
            "not_a_git_repository",
        )
    )


def _bounded_project_context_body(
    *,
    payload: dict[str, object],
    resource_links: tuple[McpResourceLink, ...],
    warnings: tuple[McpErrorPayload, ...],
    text: str,
    max_tokens: int,
) -> McpToolBody:
    """Fit the whole MCP envelope, not just the nested project-context DTO."""

    selected_links = list(resource_links)
    selected_warnings = list(warnings)
    selected_text = text
    body = _project_context_body(payload, selected_links, selected_warnings, selected_text)
    if _estimate_mcp_body_tokens(body) <= max_tokens:
        return body

    selected_text = "Project context: see structured payload."
    body = _project_context_body(payload, selected_links, selected_warnings, selected_text)
    while selected_links and _estimate_mcp_body_tokens(body) > max_tokens:
        selected_links.pop()
        body = _project_context_body(payload, selected_links, selected_warnings, selected_text)
    while selected_warnings and _estimate_mcp_body_tokens(body) > max_tokens:
        selected_warnings.pop()
        body = _project_context_body(payload, selected_links, selected_warnings, selected_text)
    while _estimate_mcp_body_tokens(body) > max_tokens and _trim_project_context_payload(payload):
        body = _project_context_body(payload, selected_links, selected_warnings, selected_text)
    if _estimate_mcp_body_tokens(body) > max_tokens:
        raise _invalid_arguments("project context cannot fit the requested max_tokens")
    return body


def _project_context_body(
    payload: dict[str, object],
    resource_links: list[McpResourceLink],
    warnings: list[McpErrorPayload],
    text: str,
) -> McpToolBody:
    return McpToolBody(
        tool_name="explore_project",
        payload=payload,
        resource_links=tuple(resource_links),
        warnings=tuple(warnings),
        text=text,
    )


def _estimate_mcp_body_tokens(body: McpToolBody) -> int:
    serialized = json.dumps(body.to_json_dict(), sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return max(1, (len(serialized) + 3) // 4)


def _trim_project_context_payload(payload: dict[str, object]) -> bool:
    for field_name in ("warnings", "relations", "impact_evidence", "test_evidence"):
        if _drop_last_payload_item(payload, field_name, keep=0):
            return True
    for field_name in ("code_evidence", "vault_evidence"):
        if _drop_last_payload_item(payload, field_name, keep=1):
            return True
    binding = payload.get("binding")
    if isinstance(binding, dict) and _drop_last_mapping_item(binding, "evidence_mappings"):
        return True
    for field_name in ("code_evidence", "vault_evidence", "authority_freshness"):
        if _drop_last_payload_item(payload, field_name, keep=0):
            return True
    return False


def _drop_last_payload_item(payload: dict[str, object], field_name: str, *, keep: int) -> bool:
    values = payload.get(field_name)
    if not isinstance(values, tuple | list) or len(values) <= keep:
        return False
    payload[field_name] = values[:-1]
    return True


def _drop_last_mapping_item(mapping: dict[object, object], field_name: str) -> bool:
    values = mapping.get(field_name)
    if not isinstance(values, tuple | list) or not values:
        return False
    mapping[field_name] = values[:-1]
    return True


def _required_bool(value: object, field_name: str) -> bool:
    if not isinstance(value, bool):
        raise _invalid_arguments(f"{field_name} must be a boolean")
    return value


def _optional_bool(value: object, field_name: str, *, default: bool) -> bool:
    if value is None:
        return default
    return _required_bool(value, field_name)


def _optional_string_tuple(value: object, field_name: str) -> tuple[str, ...] | None:
    if value is None:
        return None
    return _string_tuple(value, field_name)


def _string_tuple(value: object, field_name: str) -> tuple[str, ...]:
    if not isinstance(value, list | tuple):
        raise _invalid_arguments(f"{field_name} must be a list of strings")
    strings: list[str] = []
    for item in value:
        if not isinstance(item, str) or not item.strip():
            raise _invalid_arguments(f"{field_name} must contain only non-empty strings")
        strings.append(item.strip())
    return tuple(strings)
