"""Application service that composes bounded code and Vault evidence."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, replace
from pathlib import Path, PurePosixPath
from typing import Literal, Protocol
from urllib.parse import quote

from vault_graph.context.pack.context_pack import ContextPack, ContextPackBudget, ContextPackRequest
from vault_graph.errors import VaultGraphError
from vault_graph.operation.scope.vault_catalog import DEFAULT_CONTENT_SCOPES, QueryScope, VaultCatalog
from vault_graph.project.context.project_binding import ProjectBinding
from vault_graph.project.context.project_context_models import (
    ProjectAuthorityFreshness,
    ProjectContext,
    ProjectContextBudget,
    ProjectContextRequest,
    ProjectContextWarning,
    ProjectEvidence,
    ProjectEvidenceRelation,
    ProjectFreshness,
    combine_freshness,
    estimate_project_context_tokens,
)
from vault_graph.retrieval.graph.graph_retrieval import GraphOutputFormat
from vault_graph.retrieval.search.search_response import SearchOutputFormat


class LiveRepositoryRef(Protocol):
    """A git repository read directly. ``label`` is ``git:<main worktree folder>``."""

    @property
    def root_path(self) -> Path: ...

    @property
    def label(self) -> str: ...

    @property
    def head(self) -> str | None: ...


class LiveCodeHitRef(Protocol):
    @property
    def kind(self) -> Literal["symbol", "line"]: ...

    @property
    def relative_path(self) -> str: ...

    @property
    def start_line(self) -> int: ...

    @property
    def end_line(self) -> int: ...

    @property
    def title(self) -> str: ...

    @property
    def summary(self) -> str: ...

    @property
    def symbol_id(self) -> str | None: ...


class LiveCodeSearchRef(Protocol):
    @property
    def hits(self) -> tuple[LiveCodeHitRef, ...]: ...

    @property
    def warnings(self) -> tuple[str, ...]: ...

    @property
    def truncated(self) -> bool: ...


class ProjectLiveCodeReader(Protocol):
    """Read an unregistered git repository without writing anything (spec 2026-11-25-explore-project-cwd-git-2)."""

    def find_repository(self, path: Path) -> LiveRepositoryRef | None: ...

    def git_available(self) -> bool: ...

    def search(self, repository: LiveRepositoryRef, task: str, *, limit: int) -> LiveCodeSearchRef: ...


class ProjectVaultResolver(Protocol):
    """Vaults of a folder from vault-map.json, then project bindings. Never the active Vault."""

    def resolve(self, path: Path) -> tuple[str, ...]: ...


@dataclass(frozen=True)
class _LiveTarget:
    repository: LiveRepositoryRef
    path: Path


NOT_A_GIT_REPOSITORY = "not_a_git_repository; The folder is not inside a git repository."
GIT_CANNOT_RUN = "not_a_git_repository; git could not be run."

_LIVE_WARNING_MESSAGES = {
    "code_live_read": (
        "The git working tree was read directly. The result is a text and symbol match, not a call graph."
    ),
    "code_live_files_skipped": "Some candidate files were skipped: symlinks, submodules, large or non-UTF-8 files.",
    "code_live_read_truncated": "The live code read stopped at its time or file limit; results are partial.",
    "code_live_no_terms": "The task has no words to search the repository with.",
    "code_live_no_match": "No repository file matched the words of the task.",
}


class ProjectContextPackBuilder(Protocol):
    def build(self, request: ContextPackRequest) -> ContextPack: ...


class ProjectVaultRetrievalService(Protocol):
    def search(
        self,
        *,
        query_text: str,
        requested_scope: QueryScope,
        limit: int = 10,
        output_format: SearchOutputFormat = "json",
        include_graph: bool = False,
        include_cross_vault: bool = False,
    ) -> object: ...


class ProjectVaultGraphService(Protocol):
    def related(
        self,
        *,
        target: str,
        requested_scope: QueryScope,
        depth: int = 1,
        direction: str = "both",
        relationship_types: tuple[str, ...] = (),
        include_cross_vault: bool = False,
        limit: int = 10,
        output_format: GraphOutputFormat = "json",
    ) -> object: ...


class ProjectVaultStatusService(Protocol):
    def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]: ...


class VaultIndexStatusReader(Protocol):
    def status(self, *, scope: QueryScope | None = None) -> object: ...


class IndexStatusVaultFreshness:
    """Stable adapter from the read-only Vault status boundary to project freshness."""

    def __init__(self, *, catalog: VaultCatalog, status_reader: VaultIndexStatusReader) -> None:
        self._catalog = catalog
        self._status_reader = status_reader

    def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]:
        statuses: list[ProjectAuthorityFreshness] = []
        for vault_id in vault_ids:
            entry = self._catalog.resolve(vault_id)
            try:
                report = self._status_reader.status(
                    scope=QueryScope(vault_ids=(vault_id,), content_scopes=entry.content_scopes)
                )
            except (OSError, VaultGraphError, ValueError):
                statuses.append(ProjectAuthorityFreshness("vault", vault_id, "unavailable"))
                continue
            state, warnings = _vault_freshness_from_status(report)
            statuses.append(
                ProjectAuthorityFreshness(
                    "vault",
                    vault_id,
                    state,
                    revision=getattr(report, "graph_last_success_revision", None),
                    warnings=warnings,
                )
            )
        return tuple(statuses)


class ProjectGraphRelationLookup(Protocol):
    def find_relations(
        self,
        *,
        task: str,
        repository_id: str,
        vault_ids: tuple[str, ...],
        content_scopes: tuple[str, ...],
        code_evidence: tuple[ProjectEvidence, ...],
        vault_evidence: tuple[ProjectEvidence, ...],
    ) -> tuple[ProjectEvidenceRelation, ...]: ...


class VaultGraphRelationLookup:
    """Use read-only Vault retrieval/graph adapters without merging authorities."""

    def __init__(
        self,
        *,
        retrieval_service: ProjectVaultRetrievalService,
        graph_service: ProjectVaultGraphService,
    ) -> None:
        self._retrieval_service = retrieval_service
        self._graph_service = graph_service

    def find_relations(
        self,
        *,
        task: str,
        repository_id: str,
        vault_ids: tuple[str, ...],
        content_scopes: tuple[str, ...],
        code_evidence: tuple[ProjectEvidence, ...],
        vault_evidence: tuple[ProjectEvidence, ...],
    ) -> tuple[ProjectEvidenceRelation, ...]:
        if not code_evidence or not vault_evidence:
            return ()
        scope = QueryScope(vault_ids=vault_ids, content_scopes=content_scopes)
        try:
            retrieval = self._retrieval_service.search(
                query_text=task, requested_scope=scope, limit=1, output_format="json"
            )
            graph = self._graph_service.related(
                target=task, requested_scope=scope, depth=1, limit=1, output_format="json"
            )
        except (OSError, VaultGraphError, ValueError):
            return (
                ProjectEvidenceRelation(
                    code_evidence_id=code_evidence[0].evidence_id,
                    vault_evidence_id=vault_evidence[0].evidence_id,
                    status="unresolved",
                    reason="Vault graph lookup is unavailable; no stable cross-authority identifier was resolved.",
                ),
            )
        resolved_vault_ids = _vault_evidence_ids_from_response(retrieval) | _vault_evidence_ids_from_response(graph)
        relations: list[ProjectEvidenceRelation] = []
        for code in code_evidence:
            stable_ids = {
                reason.removeprefix("vault-evidence:")
                for reason in code.reasons
                if reason.startswith("vault-evidence:")
            }
            for vault in vault_evidence:
                if vault.evidence_id in stable_ids and vault.evidence_id in resolved_vault_ids:
                    relations.append(
                        ProjectEvidenceRelation(
                            code_evidence_id=code.evidence_id,
                            vault_evidence_id=vault.evidence_id,
                            status="stated",
                            reason="Explicit stable evidence identifier configured on code evidence.",
                        )
                    )
        if relations:
            return tuple(sorted(relations, key=lambda item: (item.code_evidence_id, item.vault_evidence_id)))
        reason = (
            "An explicit mapping did not appear in selected Vault retrieval or graph evidence."
            if any(reason.startswith("vault-evidence:") for reason in code_evidence[0].reasons)
            else "No stable code-to-Vault identifier or explicit mapping is configured."
        )
        return (
            ProjectEvidenceRelation(
                code_evidence_id=code_evidence[0].evidence_id,
                vault_evidence_id=vault_evidence[0].evidence_id,
                status="unresolved",
                reason=reason,
            ),
        )


class ProjectContextService:
    """Return working context without giving either authority durable priority."""

    def __init__(
        self,
        *,
        context_pack_builder: ProjectContextPackBuilder,
        vault_status_service: ProjectVaultStatusService,
        live_code_reader: ProjectLiveCodeReader,
        graph_relation_lookup: ProjectGraphRelationLookup | None = None,
        vault_resolver: ProjectVaultResolver | None = None,
        working_folder: Callable[[], Path] = Path.cwd,
    ) -> None:
        self._live_code_reader = live_code_reader
        self._vault_resolver = vault_resolver
        self._working_folder = working_folder
        self._context_pack_builder = context_pack_builder
        self._vault_status_service = vault_status_service
        self._graph_relation_lookup = graph_relation_lookup

    def build(self, request: ProjectContextRequest) -> ProjectContext:
        """Compose deterministic, bounded evidence for the git repository of ``project_path``, ``cwd`` or here."""

        target_path = request.project_path if request.project_path is not None else request.cwd
        return self._build_live(
            request, self._live_target(Path(target_path) if target_path is not None else self._working_folder())
        )

    def _live_target(self, path: Path) -> _LiveTarget:
        reader = self._live_code_reader
        repository = reader.find_repository(path)
        if repository is None:
            raise ValueError(NOT_A_GIT_REPOSITORY if reader.git_available() else GIT_CANNOT_RUN)
        return _LiveTarget(repository=repository, path=path)

    def _build_live(self, request: ProjectContextRequest, target: _LiveTarget) -> ProjectContext:
        """Code evidence from the git working tree, Vault evidence only for Vaults that vault-map.json names."""

        repository = target.repository
        label = repository.label
        search = self._live_code_reader.search(repository, request.task, limit=_bounded_symbol_work(request))
        code_freshness: ProjectFreshness = "partial" if search.truncated else "fresh"
        revision = f"git:{repository.head}" if repository.head else None
        code_evidence = tuple(
            ProjectEvidence(
                evidence_id=(
                    f"code:{hit.symbol_id}"
                    if hit.kind == "symbol" and hit.symbol_id
                    else f"code:line:{hit.relative_path}:{hit.start_line}"
                ),
                authority="code",
                title=hit.title,
                summary=hit.summary,
                relationship_status="stated",
                revision=revision,
                freshness=code_freshness,
                source_uri=_live_source_uri(label, hit.relative_path, hit.start_line, hit.end_line),
                repository_id=label,
                relative_path=hit.relative_path,
                start_line=hit.start_line,
                end_line=hit.end_line,
                reasons=("live_symbol_match" if hit.kind == "symbol" else "live_line_match", "working_tree"),
            )
            for hit in search.hits
        )
        warnings: list[ProjectContextWarning] = [
            ProjectContextWarning(
                code=code,
                message=_LIVE_WARNING_MESSAGES.get(code, "The live code read emitted a warning."),
                freshness=code_freshness,
                authority_id=label,
            )
            for code in ("code_live_read", *sorted(set(search.warnings)))
        ]
        vault_ids = self._vault_resolver.resolve(target.path) if self._vault_resolver is not None else ()
        binding = ProjectBinding(repository_id=label, vault_ids=vault_ids) if vault_ids else None
        vault_evidence: tuple[ProjectEvidence, ...] = ()
        vault_freshness: tuple[ProjectAuthorityFreshness, ...] = ()
        relations: tuple[ProjectEvidenceRelation, ...] = ()
        if binding is None:
            warnings.append(
                ProjectContextWarning(
                    code="project_vault_scope_unresolved",
                    message="No vault-map project selects a Vault for this repository.",
                    freshness="unknown",
                    authority_id=label,
                    recovery_hint="Link the project to its Vaults in vault-map.json.",
                )
            )
        else:
            vault_freshness = self._vault_status_service.status(binding.vault_ids)
            self._validate_vault_statuses(binding=binding, statuses=vault_freshness)
            vault_scope = QueryScope(vault_ids=binding.vault_ids, content_scopes=DEFAULT_CONTENT_SCOPES)
            vault_evidence, vault_warnings = self._vault_evidence(request, vault_scope, vault_freshness)
            warnings.extend(vault_warnings)
            relations = self._relations(
                request=request,
                binding=binding,
                code_evidence=code_evidence,
                vault_evidence=vault_evidence,
                warnings=warnings,
            )
        authority_freshness = (
            ProjectAuthorityFreshness("code", label, code_freshness, revision=revision),
            *tuple(sorted(vault_freshness, key=lambda item: item.authority_id)),
        )
        return _fit_context_budget(
            task=_display_task(request.task, request.max_tokens),
            repository_id=label,
            binding=binding,
            freshness=combine_freshness(tuple(item.state for item in authority_freshness)),
            code_evidence=code_evidence,
            impact_evidence=(),
            test_evidence=(),
            vault_evidence=vault_evidence,
            relations=relations,
            authority_freshness=authority_freshness,
            warnings=tuple(sorted(warnings, key=lambda item: (item.code, item.authority_id or ""))),
            max_tokens=request.max_tokens,
        )

    def _vault_evidence(
        self,
        request: ProjectContextRequest,
        scope: QueryScope,
        authority_freshness: tuple[ProjectAuthorityFreshness, ...],
    ) -> tuple[tuple[ProjectEvidence, ...], tuple[ProjectContextWarning, ...]]:
        try:
            pack = self._context_pack_builder.build(
                ContextPackRequest(
                    goal=request.task,
                    requested_scope=scope,
                    budget=ContextPackBudget(max_tokens=request.max_tokens),
                    retrieval_limit=request.limit,
                )
            )
        except (OSError, VaultGraphError, ValueError):
            return (), (
                ProjectContextWarning(
                    code="vault_context_unavailable",
                    message="Vault context could not be assembled for the selected authority scope.",
                    freshness="unavailable",
                    recovery_hint="Run `vg index` for the selected Vault.",
                ),
            )
        evidence: list[ProjectEvidence] = []
        freshness_by_vault = {
            item.authority_id: item.state for item in authority_freshness if item.authority == "vault"
        }
        for item in sorted(
            pack.evidence,
            key=lambda item: (item.ref.vault_id, item.ref.document_id, item.ref.chunk_id),
        ):
            uri = _vault_uri(item.ref.vault_id, item.path)
            evidence.append(
                ProjectEvidence(
                    evidence_id=f"vault:{item.ref.vault_id}:{item.ref.document_id}:{item.ref.chunk_id}",
                    authority="vault",
                    title=item.section or item.path,
                    summary=item.anchor or item.path,
                    relationship_status="not_applicable",
                    revision=item.vault_revision or item.metadata_index_revision,
                    freshness=freshness_by_vault.get(item.ref.vault_id, "unknown"),
                    source_uri=uri,
                    vault_id=item.ref.vault_id,
                    relative_path=item.path,
                    reasons=tuple(item.retrieval_reasons),
                )
            )
        warnings = tuple(
            ProjectContextWarning(
                code=getattr(item, "code", "vault_context_warning"),
                message=getattr(item, "message", "Vault context emitted a warning."),
                freshness="unknown",
            )
            for item in pack.warnings
        )
        return tuple(evidence), warnings

    def _relations(
        self,
        *,
        request: ProjectContextRequest,
        binding: ProjectBinding,
        code_evidence: tuple[ProjectEvidence, ...],
        vault_evidence: tuple[ProjectEvidence, ...],
        warnings: list[ProjectContextWarning],
    ) -> tuple[ProjectEvidenceRelation, ...]:
        if self._graph_relation_lookup is None:
            return ()
        known_code = {item.evidence_id for item in code_evidence}
        known_vault = {item.evidence_id for item in vault_evidence}
        relations = self._graph_relation_lookup.find_relations(
            task=request.task,
            repository_id=binding.repository_id,
            vault_ids=binding.vault_ids,
            content_scopes=binding.content_scopes or DEFAULT_CONTENT_SCOPES,
            code_evidence=code_evidence,
            vault_evidence=vault_evidence,
        )
        allowed = tuple(
            relation
            for relation in relations
            if relation.code_evidence_id in known_code and relation.vault_evidence_id in known_vault
        )
        if len(allowed) != len(relations):
            warnings.append(
                ProjectContextWarning(
                    code="unresolved_cross_authority_relation",
                    message="A cross-authority relation did not resolve to selected evidence.",
                    freshness="unknown",
                )
            )
        return tuple(sorted(allowed, key=lambda item: (item.code_evidence_id, item.vault_evidence_id, item.status)))

    @staticmethod
    def _validate_vault_statuses(
        *,
        binding: ProjectBinding,
        statuses: tuple[ProjectAuthorityFreshness, ...],
    ) -> None:
        actual = tuple(sorted(item.authority_id for item in statuses if item.authority == "vault"))
        if actual != tuple(sorted(binding.vault_ids)):
            raise ValueError("vault status must include every selected Vault authority")


def _live_source_uri(label: str, relative_path: str, start_line: int, end_line: int) -> str:
    """The same opaque line URI ``SourceEvidenceReader`` emits for indexed code."""

    return f"vg-source://{quote(label, safe='')}/{quote(relative_path, safe='/')}#L{start_line}-L{end_line}"


def _fit_context_budget(
    *,
    task: str,
    repository_id: str,
    binding: ProjectBinding | None,
    freshness: ProjectFreshness,
    code_evidence: tuple[ProjectEvidence, ...],
    impact_evidence: tuple[ProjectEvidence, ...],
    test_evidence: tuple[ProjectEvidence, ...],
    vault_evidence: tuple[ProjectEvidence, ...],
    relations: tuple[ProjectEvidenceRelation, ...],
    authority_freshness: tuple[ProjectAuthorityFreshness, ...],
    warnings: tuple[ProjectContextWarning, ...],
    max_tokens: int,
) -> ProjectContext:
    kept_code: list[ProjectEvidence] = []
    kept_impact: list[ProjectEvidence] = []
    kept_tests: list[ProjectEvidence] = []
    kept_vault: list[ProjectEvidence] = []
    kept_relations: list[ProjectEvidenceRelation] = []
    kept_warnings: list[ProjectContextWarning] = []
    omitted = 0

    def context() -> ProjectContext:
        return ProjectContext(
            task=task,
            repository_id=repository_id,
            binding=binding,
            freshness=freshness,
            code_evidence=tuple(kept_code),
            impact_evidence=tuple(kept_impact),
            test_evidence=tuple(kept_tests),
            vault_evidence=tuple(kept_vault),
            relations=tuple(kept_relations),
            authority_freshness=authority_freshness,
            warnings=tuple(kept_warnings),
            budget=ProjectContextBudget(max_tokens=max_tokens, used_tokens=max_tokens, omitted_evidence=omitted),
        )

    for collection, candidates in (
        (kept_code, code_evidence),
        (kept_impact, impact_evidence),
        (kept_tests, test_evidence),
        (kept_vault, vault_evidence),
    ):
        for candidate in candidates:
            collection.append(candidate)
            if estimate_project_context_tokens(context()) > max_tokens:
                collection.pop()
                omitted += 1
    selected_ids = {item.evidence_id for item in (*kept_code, *kept_impact, *kept_tests, *kept_vault)}
    for relation in relations:
        if relation.code_evidence_id not in selected_ids or relation.vault_evidence_id not in selected_ids:
            omitted += 1
            continue
        kept_relations.append(relation)
        if estimate_project_context_tokens(context()) > max_tokens:
            kept_relations.pop()
            omitted += 1
    for warning in warnings:
        kept_warnings.append(warning)
        if estimate_project_context_tokens(context()) > max_tokens:
            kept_warnings.pop()
            omitted += 1
    provisional = context()
    actual_tokens = estimate_project_context_tokens(provisional)
    return replace(
        provisional,
        budget=ProjectContextBudget(max_tokens=max_tokens, used_tokens=actual_tokens, omitted_evidence=omitted),
    )


def _display_task(task: str, max_tokens: int) -> str:
    return task[: max(64, max_tokens * 2)]


def _unique_evidence(evidence: list[ProjectEvidence]) -> tuple[ProjectEvidence, ...]:
    return tuple({item.evidence_id: item for item in evidence}.values())


def _bounded_symbol_work(request: ProjectContextRequest) -> int:
    """Bound source/impact reads before live work based on the requested output budget."""

    return min(request.limit, max(1, request.max_tokens // 64), 20)


def _vault_freshness_from_status(report: object) -> tuple[ProjectFreshness, tuple[str, ...]]:
    """Map metadata, vector, and graph status without concealing a degraded authority."""

    if not bool(getattr(report, "metadata_ok", False)) or not bool(
        getattr(report, "metadata_schema_compatible", False)
    ):
        return "unavailable", ("metadata_unavailable",)
    states: list[ProjectFreshness] = ["fresh"]
    warnings: list[str] = []
    if not bool(getattr(report, "vector_schema_compatible", False)):
        states.append("unavailable")
        warnings.append("vector_schema_incompatible")
    elif not bool(getattr(report, "vector_ok", False)):
        states.append("partial")
        warnings.append("vector_unavailable")
    elif int(getattr(report, "vector_stale_count", 0)) > 0:
        states.append("stale")
        warnings.append("vector_stale")
    elif getattr(report, "vector_last_error", None):
        states.append("partial")
        warnings.append("vector_last_error")
    graph = getattr(report, "graph_readiness", None)
    graph_state = str(getattr(graph, "freshness", "unknown"))
    graph_map: dict[str, ProjectFreshness] = {
        "fresh": "fresh",
        "stale": "stale",
        "syncing": "syncing",
        "partial": "partial",
        "unknown": "unknown",
        "unavailable": "unavailable",
        "incompatible": "unavailable",
        "missing": "unknown",
        "empty": "unknown",
    }
    states.append(graph_map.get(graph_state, "unknown"))
    if graph_map.get(graph_state, "unknown") != "fresh":
        warnings.append(f"graph_{graph_state}")
    if getattr(report, "graph_last_error", None):
        states.append("partial")
        warnings.append("graph_last_error")
    return combine_freshness(tuple(states)), tuple(warnings)


def _vault_uri(vault_id: str, path: str) -> str | None:
    candidate = PurePosixPath(path)
    if candidate.is_absolute() or ".." in candidate.parts or not candidate.parts:
        return None
    return f"vault://{quote(vault_id, safe='')}/{quote(candidate.as_posix(), safe='/')}"


def _vault_evidence_ids_from_response(response: object) -> set[str]:
    """Read only stable Vault evidence identities from retrieval/graph response DTOs."""

    ids: set[str] = set()
    for item in (*tuple(getattr(response, "results", ())), *tuple(getattr(response, "items", ()))):
        for evidence in tuple(getattr(item, "evidence", ())):
            vault_id = getattr(evidence, "vault_id", None)
            document_id = getattr(evidence, "document_id", None)
            chunk_id = getattr(evidence, "chunk_id", None)
            if all(isinstance(value, str) and value for value in (vault_id, document_id, chunk_id)):
                ids.add(f"vault:{vault_id}:{document_id}:{chunk_id}")
    return ids


__all__ = [
    "ProjectContextPackBuilder",
    "ProjectContextService",
    "ProjectGraphRelationLookup",
    "ProjectVaultStatusService",
    "IndexStatusVaultFreshness",
    "ProjectVaultRetrievalService",
    "ProjectVaultGraphService",
    "VaultGraphRelationLookup",
]
