from __future__ import annotations

from dataclasses import dataclass, replace
from pathlib import Path
from typing import Literal, cast

import pytest

from vault_graph.context.pack.context_pack import ContextPack
from vault_graph.operation.scope.vault_catalog import QueryScope
from vault_graph.project.context.project_context_models import (
    ProjectAuthorityFreshness,
    ProjectContextRequest,
    ProjectFreshness,
)
from vault_graph.project.context.project_context_service import (
    LiveRepositoryRef,
    ProjectContextService,
    ProjectGraphRelationLookup,
    VaultGraphRelationLookup,
)


@dataclass(frozen=True)
class _Repository:
    root_path: Path
    label: str = "git:demo"
    head: str | None = "head-1"


@dataclass(frozen=True)
class _Hit:
    kind: Literal["symbol", "line"]
    relative_path: str
    start_line: int
    end_line: int
    title: str
    summary: str
    symbol_id: str | None = None


@dataclass(frozen=True)
class _Search:
    hits: tuple[_Hit, ...]
    warnings: tuple[str, ...] = ()
    truncated: bool = False


class _Code:
    """A live code reader that finds one symbol in every folder it is asked about."""

    def find_repository(self, path: Path) -> LiveRepositoryRef | None:
        return _Repository(path.resolve())

    def git_available(self) -> bool:
        return True

    def search(self, repository: LiveRepositoryRef, task: str, *, limit: int) -> _Search:
        return _Search(
            hits=(
                _Hit(
                    kind="symbol",
                    relative_path="src/demo.py",
                    start_line=3,
                    end_line=5,
                    title="function run",
                    summary="def run()",
                    symbol_id="symbol-1",
                ),
            )
        )


class _VaultResolver:
    def __init__(self, vault_ids: tuple[str, ...]) -> None:
        self._vault_ids = vault_ids

    def resolve(self, path: Path) -> tuple[str, ...]:
        return self._vault_ids


@dataclass(frozen=True)
class _Ref:
    vault_id: str
    document_id: str
    chunk_id: str


@dataclass(frozen=True)
class _VaultEvidence:
    ref: _Ref
    path: str
    section: str | None
    anchor: str | None
    content_hash: str
    metadata_index_revision: str
    vault_revision: str | None
    retrieval_reasons: tuple[str, ...]


@dataclass(frozen=True)
class _Pack:
    evidence: tuple[_VaultEvidence, ...]
    warnings: tuple[object, ...] = ()


class _ContextPacks:
    def build(self, request: object) -> ContextPack:
        return cast(
            ContextPack,
            _Pack(
                evidence=(
                    _VaultEvidence(
                        ref=_Ref("vault", "decision-1", "chunk-1"),
                        path="wiki/decision.md",
                        section="Decision",
                        anchor="decision",
                        content_hash="content-hash",
                        metadata_index_revision="metadata-1",
                        vault_revision="git-1",
                        retrieval_reasons=("keyword matched",),
                    ),
                )
            ),
        )


class _VaultStatus:
    def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]:
        return tuple(ProjectAuthorityFreshness("vault", vault_id, "fresh", revision="git-1") for vault_id in vault_ids)


def _service(
    tmp_path: Path,
    *,
    code: _Code | None = None,
    vault_state: ProjectFreshness = "fresh",
    authority_revision: str = "git-1",
    graph_relation_lookup: ProjectGraphRelationLookup | None = None,
) -> ProjectContextService:
    repository = tmp_path / "repository"
    repository.mkdir()

    class Status(_VaultStatus):
        def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]:
            return tuple(
                ProjectAuthorityFreshness("vault", vault_id, vault_state, revision=authority_revision)
                for vault_id in vault_ids
            )

    return ProjectContextService(
        context_pack_builder=_ContextPacks(),
        vault_status_service=Status(),
        live_code_reader=code or _Code(),
        graph_relation_lookup=graph_relation_lookup,
        vault_resolver=_VaultResolver(("vault",)),
        working_folder=lambda: repository,
    )


def test_project_context_reads_the_working_folder_repository_and_returns_compact_evidence(tmp_path: Path) -> None:
    context = _service(tmp_path, code=_Code()).build(ProjectContextRequest(task="Find the implementation"))

    assert context.repository_id == "git:demo"
    assert context.freshness == "fresh"
    assert context.code_evidence[0].evidence_id == "code:symbol-1"
    assert context.code_evidence[0].source_uri == "vg-source://git%3Ademo/src/demo.py#L3-L5"
    assert context.vault_evidence[0].source_uri == "vault://vault/wiki/decision.md"
    assert context.vault_evidence[0].freshness == "fresh"
    assert context.binding is not None
    assert context.binding.vault_ids == ("vault",)
    assert str(tmp_path) not in repr(context)


def test_vault_graph_relation_adapter_marks_unmapped_authorities_as_unresolved(tmp_path: Path) -> None:
    calls: list[tuple[str, QueryScope]] = []

    class Retrieval:
        def search(self, **_: object) -> object:
            calls.append(("retrieval", cast(QueryScope, _["requested_scope"])))
            return type(
                "Search",
                (),
                {
                    "results": (
                        type(
                            "Result",
                            (),
                            {
                                "evidence": (
                                    type(
                                        "Evidence",
                                        (),
                                        {"vault_id": "vault", "document_id": "decision-1", "chunk_id": "chunk-1"},
                                    )(),
                                )
                            },
                        )(),
                    )
                },
            )()

    class Graph:
        def related(self, **_: object) -> object:
            calls.append(("graph", cast(QueryScope, _["requested_scope"])))
            return object()

    context = _service(tmp_path, code=_Code()).build(ProjectContextRequest(task="Find the implementation"))
    lookup = VaultGraphRelationLookup(retrieval_service=Retrieval(), graph_service=Graph())
    relations = lookup.find_relations(
        task=context.task,
        repository_id=context.repository_id,
        vault_ids=("vault",),
        content_scopes=("wiki",),
        code_evidence=context.code_evidence,
        vault_evidence=context.vault_evidence,
    )

    assert [call[0] for call in calls] == ["retrieval", "graph"]
    assert all(call[1].content_scopes == ("wiki",) for call in calls)
    assert relations[0].status == "unresolved"


def test_vault_graph_relation_adapter_explains_an_unsupported_lookup_result(tmp_path: Path) -> None:
    class Retrieval:
        def search(self, **_: object) -> object:
            return object()

    class Graph:
        def related(self, **_: object) -> object:
            return object()

    context = _service(tmp_path, code=_Code()).build(ProjectContextRequest(task="Find the implementation"))
    relations = VaultGraphRelationLookup(retrieval_service=Retrieval(), graph_service=Graph()).find_relations(
        task=context.task,
        repository_id=context.repository_id,
        vault_ids=("vault",),
        content_scopes=("wiki",),
        code_evidence=context.code_evidence,
        vault_evidence=context.vault_evidence,
    )

    assert relations[0].status == "unresolved"
    assert "stable" in relations[0].reason


def test_project_context_never_reports_fresh_when_a_selected_vault_is_stale(tmp_path: Path) -> None:
    context = _service(tmp_path, code=_Code(), vault_state="stale").build(
        ProjectContextRequest(task="Find the implementation")
    )

    assert context.freshness == "stale"


@pytest.mark.parametrize("vault_state", ["stale", "partial", "syncing", "unknown", "unavailable"])
def test_project_context_is_never_fresh_when_any_selected_authority_is_not_fresh(
    tmp_path: Path, vault_state: ProjectFreshness
) -> None:
    context = _service(tmp_path, code=_Code(), vault_state=vault_state).build(
        ProjectContextRequest(task="Find the implementation")
    )

    assert context.freshness == vault_state


def test_project_context_applies_a_deterministic_output_budget(tmp_path: Path) -> None:
    context = _service(tmp_path, code=_Code()).build(
        ProjectContextRequest(task="Find the implementation", max_tokens=512)
    )

    assert context.budget.used_tokens <= 512
    assert context.budget.omitted_evidence == 0


def test_vault_graph_relation_adapter_emits_stated_relation_for_an_explicit_evidence_identifier(
    tmp_path: Path,
) -> None:
    class Retrieval:
        def search(self, **_: object) -> object:
            return type(
                "Search",
                (),
                {
                    "results": (
                        type(
                            "Result",
                            (),
                            {
                                "evidence": (
                                    type(
                                        "Evidence",
                                        (),
                                        {"vault_id": "vault", "document_id": "decision-1", "chunk_id": "chunk-1"},
                                    )(),
                                )
                            },
                        )(),
                    )
                },
            )()

    class Graph:
        def related(self, **_: object) -> object:
            return object()

    context = _service(tmp_path, code=_Code()).build(ProjectContextRequest(task="Find the implementation"))
    code = replace(
        context.code_evidence[0],
        reasons=(*context.code_evidence[0].reasons, "vault-evidence:vault:vault:decision-1:chunk-1"),
    )
    relations = VaultGraphRelationLookup(retrieval_service=Retrieval(), graph_service=Graph()).find_relations(
        task=context.task,
        repository_id=context.repository_id,
        vault_ids=("vault",),
        content_scopes=("wiki",),
        code_evidence=(code,),
        vault_evidence=context.vault_evidence,
    )

    assert [(item.code_evidence_id, item.vault_evidence_id, item.status) for item in relations] == [
        ("code:symbol-1", "vault:vault:decision-1:chunk-1", "stated")
    ]


def test_project_context_keeps_only_lookup_relations_between_selected_evidence(tmp_path: Path) -> None:
    class Retrieval:
        def search(self, **_: object) -> object:
            return object()

    class Graph:
        def related(self, **_: object) -> object:
            return object()

    lookup = VaultGraphRelationLookup(retrieval_service=Retrieval(), graph_service=Graph())
    context = _service(tmp_path, code=_Code(), graph_relation_lookup=lookup).build(
        ProjectContextRequest(task="Find the implementation")
    )

    assert [(item.code_evidence_id, item.vault_evidence_id, item.status) for item in context.relations] == [
        ("code:symbol-1", "vault:vault:decision-1:chunk-1", "unresolved")
    ]


def test_project_context_bounds_live_code_work_by_the_output_budget(tmp_path: Path) -> None:
    class ManyCode(_Code):
        def __init__(self) -> None:
            self.limits: list[int] = []

        def search(self, repository: LiveRepositoryRef, task: str, *, limit: int) -> _Search:
            self.limits.append(limit)
            return _Search(
                hits=tuple(
                    _Hit(
                        kind="symbol",
                        relative_path=f"src/demo_{index}.py",
                        start_line=1,
                        end_line=2,
                        title=f"function run_{index}",
                        summary="def run()",
                        symbol_id=f"symbol-{index}",
                    )
                    for index in range(limit)
                )
            )

    code = ManyCode()
    context = _service(tmp_path, code=code).build(ProjectContextRequest(task="Find", max_tokens=512, limit=100))

    assert code.limits == [8]
    assert len(context.code_evidence) <= 8


def test_truncated_live_read_downgrades_an_otherwise_fresh_code_authority(tmp_path: Path) -> None:
    class TruncatedCode(_Code):
        def search(self, repository: LiveRepositoryRef, task: str, *, limit: int) -> _Search:
            found = super().search(repository, task, limit=limit)
            return replace(found, warnings=("code_live_read_truncated",), truncated=True)

    context = _service(tmp_path, code=TruncatedCode()).build(ProjectContextRequest(task="Find the implementation"))

    assert context.authority_freshness[0].state == "partial"
    assert context.freshness == "partial"
    assert context.code_evidence[0].freshness == "partial"
    assert {"code_live_read", "code_live_read_truncated"} <= {warning.code for warning in context.warnings}


def test_project_context_compacts_long_authority_metadata_within_budget(tmp_path: Path) -> None:
    context = _service(tmp_path, code=_Code(), authority_revision="revision-" + "z" * 1000).build(
        ProjectContextRequest(task="Find the implementation", max_tokens=512)
    )

    assert context.budget.used_tokens <= 512
