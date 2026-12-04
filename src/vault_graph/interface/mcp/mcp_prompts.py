from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Any, Protocol

from vault_graph.interface.mcp.mcp_errors import McpErrorPayload, McpProtocolError


class McpPromptServer(Protocol):
    def prompt(
        self,
        name: str | None = None,
        title: str | None = None,
        description: str | None = None,
        icons: list[Any] | None = None,
    ) -> Callable[[Callable[..., Any]], Callable[..., Any]]:
        raise NotImplementedError


# Spec 2026-11-05 §4.4.4: the memory cleanup prompt the agent runs when the user says "기억 정리해".
MCP_PROMPT_NAMES = ("curate_memory",)


@dataclass(frozen=True)
class McpPromptRegistry:
    prompt_names: tuple[str, ...] = MCP_PROMPT_NAMES

    def render(self, name: str, arguments: dict[str, object]) -> str:
        if name == "curate_memory":
            return _curate_memory(_optional_argument(arguments, "cwd"))
        raise _invalid_prompt(f"unknown MCP prompt: {name}")


def register_mcp_prompts(server: McpPromptServer) -> McpPromptRegistry:
    registry = McpPromptRegistry()

    @server.prompt("curate_memory")
    def curate_memory(cwd: str | None = None) -> str:
        """Clean up project memory: candidates, one decision each, evidence and basis rules (기억 정리)."""
        return registry.render("curate_memory", {"cwd": cwd})

    return registry


def _curate_memory(cwd: str | None) -> str:
    """The six cleanup steps of spec 2026-11-05 §4.4.4, in Korean for the agent."""
    cwd_argument = f'cwd="{cwd}"' if cwd is not None else "cwd=<지금 작업하는 프로젝트 폴더>"
    return _join_prompt_lines(
        "기억 정리 흐름",
        f"프로젝트 폴더: 모든 도구 호출에 {cwd_argument}를 넘긴다.",
        (
            "vault-graph는 판단 재료만 만든다. 무엇을 기억하고 고치고 폐기할지는 당신이 정하고, "
            "모든 쓰기는 Vault 도구의 검증을 거친다. 아래 순서를 지킨다."
        ),
        (
            f"1. list_memory_candidates({cwd_argument})를 부른다. 이 호출이 새 정리를 시작한다. "
            "후보마다 후보 키(key), 근거 위치(location), 비교 재료(comparison)가 있다. "
            '비교 재료에 "폐기됨: <이유>" 표시가 있으면 폐기된 페이지다.'
        ),
        "2. 후보마다 하나를 고른다.",
        "   - 새 사실이면 remember.",
        "   - 기존 페이지의 claim 하나가 새 사실로 바뀌었으면 supersede_claim.",
        "   - 기존 페이지를 보강하면 update_memory.",
        "   - 페이지 전체가 바뀌었으면 retire_memory(replaced_by=...).",
        "   - 폐기된 기억이 다시 맞게 되었으면 restore_memory. 같은 내용을 새로 쓰지 않는다.",
        "   - 가치가 없으면 건너뛰고, 건너뛴 후보의 키를 모아 mark_candidates_reviewed(keys=[...])로 기록한다.",
        (
            "   - 모든 쓰기 도구 호출에 그 후보의 키를 candidate_key로 함께 넘긴다. 결과가 published나 proposed면 "
            "처리 기록이 남고, rejected나 error면 남지 않아 후보가 다음 정리에 다시 나온다."
        ),
        "3. 근거를 이렇게 적는다.",
        (
            "   - L1 노트(kind l1_note)를 근거로 쓸 때는 먼저 "
            "import_auto_memory(note=<location>, candidate_key=<key>)로 "
            "Vault에 사본을 남기고, 돌려받은 raw/imports/... 경로(raw_path)를 근거로 쓴다."
        ),
        (
            "   - 세션 교환(kind session_exchange)을 근거로 쓸 때는 후보 결과의 교환 위치 <path> L<a>-L<b>를 "
            "그대로 적는다. 파일 경로만 적으면 그 교환을 근거로 쓴 것으로 보지 않는다."
        ),
        (
            '   - 세션 내용을 더 찾아야 하면 search(mode="evidence")로 찾는다. 세션 파일은 원본 근거라 '
            "기본 knowledge 모드 검색에는 나오지 않는다."
        ),
        (
            "4. 근거 원문에 사용자 자신의 말이 있고 그 문장을 인용할 때만 basis: stated로 쓴다. "
            "그 밖은 basis: inferred다. 경계 사례도 inferred다. 세션 교환을 근거로 stated를 쓸 때는 "
            "사용자가 친 문장을 글자 그대로 quote 인자에 넣는다. 도구가 그 교환의 사용자 글에 quote가 "
            "있는지 확인하고, 없으면 rejected로 돌려준다."
        ),
        (
            "5. 한 번의 정리에서 inferred 제안은 10개까지다. 11번째부터는 rejected로 돌아온다. "
            "남은 후보는 다음 정리에서 다룬다."
        ),
        (
            "6. brief 갱신 후보(키가 brief:로 시작)가 있으면 정리 마지막에 brief를 고친다. "
            'brief가 없으면 remember(kind="project"), 있으면 update_memory로 쓴다.'
        ),
        ("정리가 끝나면 사용자에게 stated로 쓴 수, inferred로 제안한 수와 review_path, 건너뛴 후보 수를 짧게 알린다."),
    )


def _join_prompt_lines(*lines: str) -> str:
    return "\n".join(line for line in lines if line.strip())


def _optional_argument(arguments: dict[str, object], name: str) -> str | None:
    value = arguments.get(name)
    if value is None:
        return None
    if not isinstance(value, str):
        raise _invalid_prompt(f"{name} must be a string")
    return value.strip() or None


def _invalid_prompt(message: str) -> McpProtocolError:
    return McpProtocolError(
        kind="invalid_parameter",
        payload=McpErrorPayload(
            code="invalid_prompt",
            message=message,
            severity="error",
            affected_vault_ids=(),
            recovery_hint="Use the curate_memory prompt.",
        ),
    )
