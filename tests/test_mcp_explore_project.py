from __future__ import annotations

import json
import subprocess
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, cast

import pytest

from tests.test_mcp_tools import RecordingToolServer, fake_services
from vault_graph.interface.mcp.mcp_errors import McpProtocolError
from vault_graph.interface.mcp.mcp_tool_serialization import (
    project_context_to_payload,
    resource_links_for_project_context,
)
from vault_graph.interface.mcp.mcp_tools import (
    ExploreProjectInput,
    McpToolRegistry,
    parse_explore_project_input,
    register_mcp_tools,
)
from vault_graph.project.code.live_repository_reader import GitResult, LiveRepositoryReader
from vault_graph.project.context.project_binding import ProjectBinding
from vault_graph.project.context.project_context_models import (
    ProjectAuthorityFreshness,
    ProjectContext,
    ProjectContextBudget,
    ProjectContextWarning,
    ProjectEvidence,
)
from vault_graph.project.context.project_context_service import ProjectContextService


def _context() -> ProjectContext:
    return ProjectContext(
        task="Trace the request flow",
        repository_id="demo",
        binding=ProjectBinding("demo", ("main",), ("wiki",)),
        freshness="fresh",
        code_evidence=(
            ProjectEvidence(
                evidence_id="code:symbol-1",
                authority="code",
                title="run",
                summary="def run()",
                relationship_status="stated",
                revision="git-1",
                freshness="fresh",
                source_uri="vg-source://demo/src/demo.py#L3-L5",
                repository_id="demo",
                relative_path="src/demo.py",
                start_line=3,
                end_line=5,
            ),
        ),
        vault_evidence=(
            ProjectEvidence(
                evidence_id="vault:main:doc-1:chunk-1",
                authority="vault",
                title="Decision",
                summary="Keep boundaries",
                relationship_status="stated",
                revision="vault-1",
                freshness="fresh",
                source_uri="vault://main/wiki/decision.md",
                vault_id="main",
                relative_path="wiki/decision.md",
            ),
        ),
        relations=(),
        authority_freshness=(
            ProjectAuthorityFreshness("code", "demo", "fresh", revision="git-1"),
            ProjectAuthorityFreshness("vault", "main", "fresh", revision="vault-1"),
        ),
        warnings=(),
        budget=ProjectContextBudget(max_tokens=4000, used_tokens=1),
    )


@dataclass
class _ProjectService:
    context: ProjectContext
    requests: list[object]

    def build(self, request: object) -> ProjectContext:
        self.requests.append(request)
        return self.context


class _Factory:
    def __init__(self, service: _ProjectService) -> None:
        self.service = service
        self.project_context_calls = 0

    def open_project_context_service(self) -> _ProjectService:
        self.project_context_calls += 1
        return self.service


class _ScopeFailureService:
    def build(self, request: object) -> ProjectContext:
        del request
        raise ValueError("scope_required; A folder inside a git repository is required.")


def test_parse_explore_project_input_defaults_to_bounded_project_context_contract() -> None:
    request = parse_explore_project_input(task="Trace the request flow")

    assert request == ExploreProjectInput(task="Trace the request flow")


@pytest.mark.parametrize(
    "kwargs",
    (
        {"task": "   "},
        {"task": "x" * 4097},
        {"task": "x", "depth": 9},
        {"task": "x", "limit": 101},
        {"task": "x", "max_tokens": 16001},
    ),
)
def test_parse_explore_project_input_rejects_invalid_or_ambiguous_scope_without_path_leakage(
    kwargs: dict[str, object],
) -> None:
    with pytest.raises(McpProtocolError) as exc_info:
        parse_explore_project_input(**cast(Any, kwargs))

    assert exc_info.value.kind == "invalid_parameter"
    assert "/private/repository" not in exc_info.value.payload.message


def test_explore_project_is_a_thin_service_adapter_with_compact_evidence_links(tmp_path: Path) -> None:
    service = _ProjectService(_context(), [])
    factory = _Factory(service)
    registry = McpToolRegistry(
        services=fake_services(tmp_path),
        service_factory=cast(Any, factory),
    )

    body = registry.explore_project(ExploreProjectInput(task="Trace the request flow"))

    assert factory.project_context_calls == 1
    assert service.requests == [ExploreProjectInput(task="Trace the request flow").to_project_context_request()]
    assert body.tool_name == "explore_project"
    assert body.payload["repository_id"] == "demo"
    assert "source_lines" not in repr(body.payload)
    assert {link.uri for link in body.resource_links} == {
        "vg-source://demo/src/demo.py#L3-L5",
        "vault://main/wiki/decision.md",
    }
    assert all("/private/" not in link.uri for link in body.resource_links)
    assert "Repository: demo" in body.text


def test_register_mcp_tools_registers_explore_project_once(tmp_path: Path) -> None:
    server = RecordingToolServer()
    service = _ProjectService(_context(), [])
    registry = register_mcp_tools(
        server,
        services=fake_services(tmp_path),
        service_factory=cast(Any, _Factory(service)),
    )

    assert registry.tool_names.count("explore_project") == 1
    assert "explore_project" in server.tools


def test_explore_project_maps_scope_required_to_recovery(tmp_path: Path) -> None:
    registry = McpToolRegistry(
        services=fake_services(tmp_path),
        service_factory=cast(Any, _Factory(cast(Any, _ScopeFailureService()))),
    )

    with pytest.raises(McpProtocolError) as exc_info:
        registry.explore_project(ExploreProjectInput(task="Trace request"))

    assert exc_info.value.kind == "invalid_parameter"
    assert exc_info.value.payload.code == "scope_required"
    assert exc_info.value.payload.recovery_hint is not None


def test_explore_project_wire_envelope_stays_within_requested_token_budget(tmp_path: Path) -> None:
    context = _context()
    code_evidence = tuple(
        replace(context.code_evidence[0], evidence_id=f"code:symbol-{index}", title=f"symbol-{index}")
        for index in range(8)
    )
    vault_evidence = tuple(
        replace(context.vault_evidence[0], evidence_id=f"vault:main:doc-{index}:chunk-{index}", title=f"doc-{index}")
        for index in range(8)
    )
    warnings = tuple(
        ProjectContextWarning(code=f"warning-{index}", message="w" * 96, recovery_hint="r" * 96) for index in range(8)
    )
    service = _ProjectService(
        replace(context, code_evidence=code_evidence, vault_evidence=vault_evidence, warnings=warnings),
        [],
    )
    registry = McpToolRegistry(
        services=fake_services(tmp_path),
        service_factory=cast(Any, _Factory(service)),
    )

    body = registry.explore_project(ExploreProjectInput(task="Trace request", max_tokens=512))
    wire_json = json.dumps(body.to_json_dict(), sort_keys=True, separators=(",", ":"), ensure_ascii=True)

    assert (len(wire_json) + 3) // 4 <= 512
    assert body.text


def test_project_context_serializer_drops_unsafe_repository_source_links() -> None:
    context = _context()
    unsafe = replace(context.code_evidence[0], source_uri="file:///private/repository/demo.py")

    assert resource_links_for_project_context(replace(context, code_evidence=(unsafe,))) == (
        resource_links_for_project_context(replace(context, code_evidence=()))[0],
    )


@pytest.mark.parametrize(
    ("source_uri", "relative_path"),
    (
        ("vg-source://demo/%2Fprivate%2Fsecret.py#L3-L5", "src/demo.py"),
        ("vg-source://other/src/demo.py#L3-L5", "src/demo.py"),
        ("vg-source://demo/src/demo.py#L0-L5", "src/demo.py"),
        ("vg-source://demo/src/demo.py#L5-L3", "src/demo.py"),
        ("vg-source://demo/src/demo.py#not-lines", "src/demo.py"),
        ("vg-source://demo/%2Fprivate%2Fsecret.py#L3-L5", "/private/secret.py"),
    ),
)
def test_project_context_serializer_drops_and_redacts_malformed_repository_evidence(
    source_uri: str,
    relative_path: str,
) -> None:
    context = _context()
    unsafe = replace(context.code_evidence[0], source_uri=source_uri, relative_path=relative_path)
    unsafe_context = replace(context, code_evidence=(unsafe,))

    payload = project_context_to_payload(unsafe_context)

    assert resource_links_for_project_context(unsafe_context) == (
        resource_links_for_project_context(replace(context, code_evidence=()))[0],
    )
    assert "/private/" not in repr(payload)
    code_evidence = cast(list[dict[str, object]], payload["code_evidence"])
    assert code_evidence[0]["source_uri"] is None
    if relative_path.startswith("/"):
        assert code_evidence[0]["relative_path"] is None


@pytest.mark.parametrize(
    ("source_uri", "relative_path"),
    (
        ("vault://main/%2Fprivate%2Fvault%2Fdecision.md", "wiki/decision.md"),
        ("vault://other/wiki/decision.md", "wiki/decision.md"),
        ("vault://main/wiki/decision.md#L1-L2", "wiki/decision.md"),
        ("vault://main/%2Fprivate%2Fvault%2Fdecision.md", "/private/vault/decision.md"),
    ),
)
def test_project_context_serializer_drops_and_redacts_malformed_vault_evidence(
    source_uri: str,
    relative_path: str,
) -> None:
    context = _context()
    unsafe = replace(context.vault_evidence[0], source_uri=source_uri, relative_path=relative_path)
    unsafe_context = replace(context, vault_evidence=(unsafe,))

    payload = project_context_to_payload(unsafe_context)

    assert all(link.uri != source_uri for link in resource_links_for_project_context(unsafe_context))
    assert "/private/" not in repr(payload)
    vault_evidence = cast(list[dict[str, object]], payload["vault_evidence"])
    assert vault_evidence[0]["source_uri"] is None
    if relative_path.startswith("/"):
        assert vault_evidence[0]["relative_path"] is None


class _NoVaults:
    def resolve(self, path: Path) -> tuple[str, ...]:
        del path
        return ()


class _UnusedVaultRead:
    def build(self, request: object) -> object:
        raise AssertionError(f"no Vault is linked, so no context pack is built: {request!r}")

    def status(self, vault_ids: tuple[str, ...]) -> tuple[ProjectAuthorityFreshness, ...]:
        assert vault_ids == ()
        return ()


def _git(folder: Path, *arguments: str) -> None:
    subprocess.run(("git", *arguments), cwd=folder, check=True, capture_output=True, text=True)


def _repository(root: Path) -> Path:
    (root / "pkg").mkdir(parents=True)
    (root / "pkg" / "flow.py").write_text("def run_request_flow():\n    return 1\n", encoding="utf-8")
    (root / "README.md").write_text("# Demo\n\nThe request flow lives in pkg.\n", encoding="utf-8")
    _git(root, "init", "-q", "-b", "main")
    _git(root, "config", "user.email", "test@example.com")
    _git(root, "config", "user.name", "Test")
    _git(root, "add", "-A")
    _git(root, "commit", "-q", "-m", "init")
    return root


def _live_service(*, working_folder: Path, reader: LiveRepositoryReader | None = None) -> ProjectContextService:
    return ProjectContextService(
        context_pack_builder=cast(Any, _UnusedVaultRead()),
        vault_status_service=_UnusedVaultRead(),
        live_code_reader=reader or LiveRepositoryReader(),
        vault_resolver=_NoVaults(),
        working_folder=lambda: working_folder,
    )


def _live_registry(tmp_path: Path, service: object) -> McpToolRegistry:
    return McpToolRegistry(
        services=fake_services(tmp_path),
        service_factory=cast(Any, _Factory(cast(Any, service))),
    )


def test_parse_explore_project_input_accepts_cwd_with_any_scope() -> None:
    plain = parse_explore_project_input(task="Trace", cwd="/work/demo")
    with_path = parse_explore_project_input(task="Trace", project_path="/work/a", cwd="/work/b")

    assert plain.cwd == "/work/demo"
    assert plain.to_project_context_request().cwd == "/work/demo"
    assert with_path.to_project_context_request().project_path == "/work/a"


def test_parse_explore_project_input_rejects_empty_cwd() -> None:
    with pytest.raises(McpProtocolError) as exc_info:
        parse_explore_project_input(task="Trace", cwd="  ")

    assert exc_info.value.kind == "invalid_parameter"


def test_registered_explore_project_tool_takes_cwd(tmp_path: Path) -> None:
    import inspect

    server = RecordingToolServer()
    register_mcp_tools(
        cast(Any, server),
        services=fake_services(tmp_path),
        service_factory=cast(Any, _Factory(_ProjectService(_context(), []))),
    )

    assert "cwd" in inspect.signature(server.tools["explore_project"]).parameters


@pytest.mark.parametrize("case", ["outside", "missing", "no-git"])
def test_explore_project_outside_git_returns_not_a_git_repository(tmp_path: Path, case: str) -> None:
    folder = tmp_path / "plain"
    if case != "missing":
        folder.mkdir()
    reader = None
    if case == "no-git":

        def broken(path: Path, arguments: tuple[str, ...], timeout_s: float) -> GitResult:
            del path, arguments, timeout_s
            return GitResult(returncode=None, stdout="")

        reader = LiveRepositoryReader(runner=broken)
    registry = _live_registry(tmp_path, _live_service(working_folder=tmp_path, reader=reader))

    with pytest.raises(McpProtocolError) as exc_info:
        registry.explore_project(ExploreProjectInput(task="Trace request", cwd=str(folder)))

    payload = exc_info.value.payload
    assert exc_info.value.kind == "invalid_parameter"
    assert payload.code == "not_a_git_repository"
    text = f"{payload.message} {payload.recovery_hint}"
    for word in ("register", "bind", "repository_id", str(tmp_path)):
        assert word not in text


def test_explore_project_reads_an_unregistered_git_repository(tmp_path: Path) -> None:
    root = _repository(tmp_path / "demo")
    registry = _live_registry(tmp_path, _live_service(working_folder=tmp_path))

    body = registry.explore_project(ExploreProjectInput(task="run request flow", cwd=str(root / "pkg")))

    payload = body.to_json_dict()
    serialized = json.dumps(payload)
    assert "run_request_flow" in serialized
    assert "git:demo" in serialized
    links = [link for link in body.resource_links if link.rel == "repository_evidence"]
    assert links
    assert links[0].uri.startswith("vg-source://git%3Ademo/pkg/flow.py#L")
    assert str(tmp_path) not in serialized
    structured = cast(dict[str, Any], payload["structuredContent"]) if "structuredContent" in payload else payload
    assert "binding" in json.dumps(structured)


def test_project_context_payload_allows_a_null_binding() -> None:
    context = replace(_context(), repository_id="git:demo", binding=None)

    payload = project_context_to_payload(context)

    assert payload["binding"] is None
