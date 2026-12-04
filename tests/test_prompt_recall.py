"""Prompt recall shows a memory only when the prompt names its concept strongly."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from typer.testing import CliRunner

from tests.test_session_recall import CWD, NOW, FakeUsage, day, doc, ports
from vault_graph.context.pack.prompt_recall import PROMPT_RECALL_TITLE, matched_terms, prompt_recall
from vault_graph.context.pack.recall import memory_item_id
from vault_graph.interface.cli.main import app
from vault_graph.operation.concepts.concept_dictionary import ConceptEntry

DEPLOY = "wiki/decisions/deploy-day.md"
ONTO = "wiki/decisions/onto-folder.md"
DOCS = (
    doc(DEPLOY, title="배포는 금요일에 하지 않는다", type="decision", status="active", updated=day(3)),
    doc(ONTO, title="onto 저장 폴더", type="decision", status="active", updated=day(1)),
    doc("wiki/decisions/old.md", title="옛 결정", type="decision", status="retired", updated=day(9)),
)
CONCEPTS = {
    "main": (
        ConceptEntry(name="배포 요일", aliases=("금요일 배포",), path=DEPLOY, certified=False),
        ConceptEntry(name="onto 저장 폴더", aliases=(".vg/ontology",), path=ONTO, certified=False),
        ConceptEntry(name="API", aliases=(), path=ONTO, certified=False),
        ConceptEntry(name="옛 결정 이름", aliases=(), path="wiki/decisions/old.md", certified=False),
    )
}
BODIES = {
    f"main:{DEPLOY}": (
        "# 배포는 금요일에 하지 않는다\n\n금요일 배포는 주말 장애로 이어졌다.\n\n## Evidence\n\n- Evidence: x"
    )
}


def run(prompt: str, *, usage: FakeUsage | None = None, session_id: str = "s1") -> tuple[str, FakeUsage]:
    log = usage if usage is not None else FakeUsage()
    result = prompt_recall(
        CWD,
        prompt=prompt,
        session_id=session_id,
        concepts=CONCEPTS,
        ports=ports(DOCS, usage=log, bodies=BODIES),
        now=NOW,
    )
    return result.text, log


def test_prompt_naming_a_concept_gets_its_memory_with_an_excerpt_and_one_injected_event() -> None:
    text, log = run("이번 주 금요일 배포 일정 잡아줘")

    item_id = memory_item_id("main", DEPLOY)
    assert text.startswith(PROMPT_RECALL_TITLE + "\n")
    assert (
        f"- [{item_id}] decision · {day(3)} · 배포는 금요일에 하지 않는다 ({DEPLOY}) · 걸린 개념: 금요일 배포" in text
    )
    assert "  금요일 배포는 주말 장애로 이어졌다." in text
    assert "Evidence" not in text
    assert "`recall`" in text
    assert [(event["event"], event["block"], event["item_id"], event["session_id"]) for event in log.events] == [
        ("injected", "P", item_id, "s1")
    ]


def test_prompt_without_a_dictionary_term_prints_nothing_and_logs_nothing() -> None:
    text, log = run("테스트를 돌리고 결과를 알려줘")

    assert text == "" and log.events == []


def test_one_short_term_is_not_a_strong_match_but_two_terms_of_one_page_are() -> None:
    weak, _ = run("API 응답 형식을 바꾸자")
    strong, _ = run("API 응답을 .vg/ontology 아래에 저장하자")

    assert weak == ""
    assert "걸린 개념: .vg/ontology, API" in strong or "걸린 개념: API, .vg/ontology" in strong


def test_memory_already_put_in_the_session_is_not_shown_again() -> None:
    first, log = run("금요일 배포 해도 돼?")
    second, _ = run("금요일 배포 진짜 안 돼?", usage=log)
    other_session, _ = run("금요일 배포 해도 돼?", usage=log, session_id="s2")

    assert first and second == "" and other_session
    assert len(log.events) == 2


def test_retired_memory_is_never_shown() -> None:
    text, _ = run("옛 결정 이름 대로 하자")

    assert text == ""


def test_term_matching_respects_ascii_word_edges_and_allows_korean_particles() -> None:
    assert matched_terms("RAPID 응답", ["API"]) == ()
    assert matched_terms("the api, please", ["API"]) == ("API",)
    assert matched_terms("길드는 어디에 있나", ["길드"]) == ("길드",)
    assert matched_terms("x", ["x"]) == ()


def test_hook_prompt_exits_zero_and_prints_nothing_without_a_graph_home(tmp_path: Path) -> None:
    payload = json.dumps({"prompt": "금요일 배포", "cwd": str(tmp_path), "session_id": "s"})

    result = CliRunner().invoke(app, ["hook", "prompt", "--graph-home", str(tmp_path / "none")], input=payload)

    assert result.exit_code == 0
    assert result.stdout == ""


@pytest.mark.parametrize("stdin", ["not json", "[]", '{"cwd": "/x"}'])
def test_hook_prompt_ignores_input_it_cannot_read(tmp_path: Path, stdin: str) -> None:
    result = CliRunner().invoke(app, ["hook", "prompt", "--graph-home", str(tmp_path / "none")], input=stdin)

    assert result.exit_code == 0 and result.output == ""
