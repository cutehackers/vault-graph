"""Deterministic integration benchmark for the project-context MCP entry point.

The benchmark measures orchestration work rather than wall-clock time. It
creates a real git repository, reads it with LiveRepositoryReader through a real
ProjectContextService for every scenario; no LLM or network service is used.
"""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any, cast

import pytest

from vault_graph.context.pack.context_pack import (
    CONTEXT_PACK_SCHEMA_VERSION,
    ContextEvidence,
    ContextEvidenceRef,
    ContextPack,
    ContextPackBackend,
    ContextPackBackendUse,
    ContextPackBudget,
    ContextPackRequest,
    ContextPackStoreRevision,
    ContextPackVault,
    ContextPackVaultRevision,
    context_scope_from_query_scopes,
)
from vault_graph.interface.mcp.mcp_tools import ExploreProjectInput, McpToolRegistry
from vault_graph.project.code.live_repository_reader import LiveRepositoryReader
from vault_graph.project.context.project_context_models import ProjectAuthorityFreshness, ProjectContextRequest
from vault_graph.project.context.project_context_service import ProjectContextService

FIXTURE_ROOT = Path(__file__).parents[1] / "fixtures" / "project_context"
MAX_TOKENS = 1200
VAULT_EVIDENCE_ID = "vault:project-vault:pricing-decision:chunk-1"


@dataclass(frozen=True)
class Scenario:
    name: str
    task: str
    expected_path: str
    depth: int = 2
    limit: int = 20


@dataclass(frozen=True)
class BenchmarkResult:
    application_tool_calls: int
    prompt_instruction_tokens: int
    output_tokens: int
    evidence_ids: frozenset[str]
    code_paths: frozenset[str]
    warning_codes: frozenset[str]
    wire_json: str


SCENARIOS = (
    Scenario("structure", "calculate_total", "src/billing.py", depth=1, limit=1),
    Scenario("bug_scope", "calculate_total", "src/billing.py", depth=2, limit=2),
    Scenario("impact", "calculate_total", "src/billing.py", depth=1, limit=1),
    Scenario("consistency", "formatTotal", "lib/billing.dart", depth=0, limit=1),
)


@dataclass(frozen=True)
class _Runtime:
    repository_path: Path
    vault_path: Path
    project_context_service: ProjectContextService
    vault_context_builder: _FixtureVaultContextPackBuilder


class _FixtureVaultContextPackBuilder:
    """Protocol adapter that reads the copied Vault fixture for every request."""

    def __init__(self, vault_path: Path) -> None:
        self._vault_path = vault_path
        self.requests: list[ContextPackRequest] = []

    def build(self, request: ContextPackRequest) -> ContextPack:
        self.requests.append(request)
        source_path = self._vault_path / "wiki" / "pricing-decision.md"
        source = source_path.read_text(encoding="utf-8")
        content_hash = hashlib.sha256(source.encode("utf-8")).hexdigest()
        scope = request.requested_scope
        evidence = ContextEvidence(
            ref=ContextEvidenceRef("project-vault", "pricing-decision", "chunk-1"),
            path="wiki/pricing-decision.md",
            section="Pricing calculation decision",
            anchor="pricing-calculation-decision",
            content_hash=content_hash,
            raw_sha256=content_hash,
            metadata_index_revision=f"fixture-metadata:{content_hash[:12]}",
            vault_revision=f"fixture-vault:{content_hash[:12]}",
            excerpt=source,
            excerpt_token_count=max(1, (len(source) + 3) // 4),
            truncated=False,
            retrieval_reasons=("fixture Vault decision matched",),
            warnings=(),
        )
        return ContextPack(
            context_pack_schema_version=CONTEXT_PACK_SCHEMA_VERSION,
            pack_id="fixture-project-context",
            goal=request.goal,
            scope=context_scope_from_query_scopes(requested_scope=scope, actual_scopes=(scope,)),
            vaults=(ContextPackVault("project-vault", "Project Vault"),),
            vault_revisions=(ContextPackVaultRevision("project-vault", evidence.vault_revision, "snapshot"),),
            backend=ContextPackBackend(
                metadata_store=ContextPackBackendUse("fixture-vault-reader", True),
                keyword_index=ContextPackBackendUse(None, False),
                vector_store=ContextPackBackendUse(None, False),
                graph_store=ContextPackBackendUse(None, False),
                graph_projection=ContextPackBackendUse(None, False),
            ),
            store_revisions=(
                ContextPackStoreRevision(
                    "metadata", evidence.metadata_index_revision, "project-vault", "project-vault:wiki:local"
                ),
            ),
            retrieval_policy_version="fixture-vault-reader-v1",
            budget=ContextPackBudget(max_tokens=request.budget.max_tokens, used_tokens=1),
            generated_at="2026-08-03T00:00:00+00:00",
            current_state=(),
            relevant_pages=(),
            relevant_sources=(),
            decisions=(),
            constraints=(),
            open_questions=(),
            warnings=(),
            evidence=(evidence,),
        )


class _FixtureVaultStatus:
    def __init__(self, vault_path: Path) -> None:
        self._vault_path = vault_path

    def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]:
        source = (self._vault_path / "wiki" / "pricing-decision.md").read_bytes()
        revision = f"fixture-vault:{hashlib.sha256(source).hexdigest()[:12]}"
        return tuple(ProjectAuthorityFreshness("vault", vault_id, "fresh", revision=revision) for vault_id in vault_ids)


class _FixtureVaultResolver:
    """Stands in for vault-map.json: the fixture project is linked to the fixture Vault."""

    def resolve(self, path: Path) -> tuple[str, ...]:
        return ("project-vault",)


class _ProjectContextFactory:
    """MCP-facing factory whose service is a real ProjectContextService."""

    def __init__(self, service: ProjectContextService) -> None:
        self._service = service

    def open_project_context_service(self) -> ProjectContextService:
        return self._service


def _fixture_manifest() -> dict[str, object]:
    loaded = json.loads((FIXTURE_ROOT / "fixture.json").read_text(encoding="utf-8"))
    if not isinstance(loaded, dict):  # pragma: no cover - versioned fixture contract
        raise TypeError("project context fixture must be an object")
    return cast(dict[str, object], loaded)


def _mapping(value: object) -> dict[str, object]:
    if not isinstance(value, dict):  # pragma: no cover - fixture contract
        raise TypeError("expected object mapping")
    return cast(dict[str, object], value)


def _tree_fingerprint(root: Path) -> str:
    digest = hashlib.sha256()
    for path in sorted(item for item in root.rglob("*") if item.is_file()):
        digest.update(path.relative_to(root).as_posix().encode("utf-8"))
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest()


def _git(folder: Path, *arguments: str) -> None:
    subprocess.run(("git", *arguments), cwd=folder, check=True, capture_output=True, text=True)


def _initialize_runtime(tmp_path: Path) -> _Runtime:
    """Copy the fixture repository and Vault, and make the repository a real git repository."""

    repository_path = tmp_path / "repository"
    vault_path = tmp_path / "vault"
    shutil.copytree(FIXTURE_ROOT / "repository", repository_path)
    shutil.copytree(FIXTURE_ROOT / "vault", vault_path)
    _git(repository_path, "init", "-q", "-b", "main")
    _git(repository_path, "config", "user.email", "test@example.com")
    _git(repository_path, "config", "user.name", "Test")
    _git(repository_path, "add", "-A")
    _git(repository_path, "commit", "-q", "-m", "init")

    vault_context_builder = _FixtureVaultContextPackBuilder(vault_path)
    project_context_service = ProjectContextService(
        context_pack_builder=vault_context_builder,
        vault_status_service=_FixtureVaultStatus(vault_path),
        live_code_reader=LiveRepositoryReader(),
        vault_resolver=_FixtureVaultResolver(),
        working_folder=lambda: tmp_path,
    )
    return _Runtime(repository_path, vault_path, project_context_service, vault_context_builder)


def _instruction_tokens(instructions: tuple[str, ...]) -> int:
    return sum(max(1, (len(item) + 3) // 4) for item in instructions)


def _evidence_ids(payload: dict[str, object]) -> frozenset[str]:
    evidence_ids: set[str] = set()
    for section in ("code_evidence", "impact_evidence", "test_evidence", "vault_evidence"):
        values = cast(list[dict[str, object]], payload.get(section, []))
        evidence_ids.update(cast(str, item["evidence_id"]) for item in values)
    return frozenset(evidence_ids)


def _run_explore_project(runtime: _Runtime, scenario: Scenario) -> BenchmarkResult:
    registry = McpToolRegistry(
        services=cast(Any, object()),
        service_factory=cast(Any, _ProjectContextFactory(runtime.project_context_service)),
    )
    body = registry.explore_project(
        ExploreProjectInput(
            task=scenario.task,
            cwd=str(runtime.repository_path),
            max_tokens=MAX_TOKENS,
            depth=scenario.depth,
            limit=scenario.limit,
        )
    )
    evidence_ids = _evidence_ids(body.payload)
    code_evidence = cast(list[dict[str, object]], body.payload["code_evidence"])
    warnings = cast(list[dict[str, object]], body.payload["warnings"])
    wire_json = json.dumps(body.to_json_dict(), sort_keys=True, separators=(",", ":"))
    return BenchmarkResult(
        application_tool_calls=1,
        prompt_instruction_tokens=_instruction_tokens(("Call explore_project once with task and cwd.",)),
        output_tokens=max(1, (len(wire_json) + 3) // 4),
        evidence_ids=evidence_ids,
        code_paths=frozenset(cast(str, item["relative_path"]) for item in code_evidence),
        warning_codes=frozenset(cast(str, warning["code"]) for warning in warnings),
        wire_json=wire_json,
    )


def test_project_context_fixture_declares_the_repository_and_vault_it_reads() -> None:
    manifest = _fixture_manifest()
    vault = _mapping(manifest["vault"])

    assert vault["vault_id"] == "project-vault"
    assert (FIXTURE_ROOT / "vault" / cast(str, vault["decision"])).is_file()
    for scenario in SCENARIOS:
        assert scenario.task in (FIXTURE_ROOT / "repository" / scenario.expected_path).read_text(encoding="utf-8")


@pytest.mark.parametrize("scenario", SCENARIOS, ids=lambda item: item.name)
def test_explore_project_reads_the_live_repository_and_meets_orchestration_thresholds(
    tmp_path: Path, scenario: Scenario
) -> None:
    runtime = _initialize_runtime(tmp_path)
    repository_before = _tree_fingerprint(runtime.repository_path)
    vault_before = _tree_fingerprint(runtime.vault_path)

    explored = _run_explore_project(runtime, scenario)

    assert explored.application_tool_calls == 1
    assert scenario.expected_path in explored.code_paths
    assert VAULT_EVIDENCE_ID in explored.evidence_ids
    assert "code_live_read" in explored.warning_codes
    assert explored.output_tokens <= MAX_TOKENS
    assert len(explored.evidence_ids) <= scenario.limit + 1
    assert len(runtime.vault_context_builder.requests) == 1
    assert _tree_fingerprint(runtime.repository_path) == repository_before
    assert _tree_fingerprint(runtime.vault_path) == vault_before


def test_explore_project_applies_actual_depth_and_limit_bounds(tmp_path: Path) -> None:
    runtime = _initialize_runtime(tmp_path)
    context = runtime.project_context_service.build(
        ProjectContextRequest(
            task="calculate_total", cwd=str(runtime.repository_path), max_tokens=MAX_TOKENS, depth=0, limit=1
        )
    )

    assert len(context.code_evidence) == 1
    assert context.impact_evidence == ()
    assert context.test_evidence == ()


def test_no_code_match_fallback_uses_the_vault_adapter_and_is_deterministic(tmp_path: Path) -> None:
    runtime = _initialize_runtime(tmp_path)
    repository_before = _tree_fingerprint(runtime.repository_path)
    vault_before = _tree_fingerprint(runtime.vault_path)
    scenario = Scenario("no_match", "zzzunmatchedterm", "src/billing.py", depth=1, limit=1)

    first = _run_explore_project(runtime, scenario)
    second = _run_explore_project(runtime, scenario)

    assert first.evidence_ids == frozenset({VAULT_EVIDENCE_ID})
    assert "code_live_no_match" in first.warning_codes
    assert first.wire_json == second.wire_json
    assert _tree_fingerprint(runtime.repository_path) == repository_before
    assert _tree_fingerprint(runtime.vault_path) == vault_before
