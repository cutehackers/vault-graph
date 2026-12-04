"""Recall block L3: the brief start and the L3 list (spec 2026-11-05 §4.4.6, §4.4.7, A-25, A-27 S9)."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from datetime import timedelta

from tests.test_session_recall import CWD, NOW, FakeDocuments, FakeProposals, FakeScope, FakeUsage, day, doc, ports, run
from tests.test_session_recall import section as block_lines
from vault_graph.context.memory.project_memory import project_l3_list
from vault_graph.context.pack.recall import (
    DEFAULT_RECALL_MAX_CHARS,
    L3_BLOCK_TITLE,
    RecallPorts,
    RecallScope,
    memory_item_id,
    recall,
)
from vault_graph.indexing.ingestion.document_normalizer import DocumentSnapshot

DECISION_BODY = """## Claim Evidence

| Claim | Status | Evidence |
|---|---|---|
| Releases ship every Friday. | superseded | [[sources/a]] Superseded by: Releases ship every Tuesday. |
| Releases ship every Tuesday. | stated | [[sources/b]] |
"""

RELEASE = doc("wiki/decisions/release.md", title="Release cadence", type="decision", updated=day(1))
BUDGET = doc("wiki/issues/budget.md", title="Budget question", type="issue", status="open", updated=day(2))
RUFF = doc("wiki/notes/run-ruff.md", title="Run ruff", tags=["rule"], updated=day(3))
NOTE = doc("wiki/notes/plain.md", title="Plain note", type="concept", updated=day(4))
DOCS = (RELEASE, BUDGET, RUFF, NOTE)
BODIES = {RELEASE.document_id: DECISION_BODY}


def item(document: DocumentSnapshot) -> str:
    """The id a summary or list line starts with, in brackets."""
    return f"[{memory_item_id(document.vault_id, document.path)}]"


def headings(text: str) -> list[str]:
    return [line for line in text.splitlines() if line.startswith("## ")]


def test_pinned_page_is_shown_in_block_a_and_not_repeated_in_block_l3() -> None:
    pinned_rule = doc("wiki/notes/run-ruff.md", title="Run ruff", tags=["rule"], pin=True, updated=day(3))

    bundle = run(ports((RELEASE, pinned_rule), bodies=BODIES))

    assert "Run ruff" in "\n".join(block_lines(bundle.text, "## 고정 기억"))
    assert block_lines(bundle.text, L3_BLOCK_TITLE) == [
        "### 현재 결정",
        f"- {item(RELEASE)} Release cadence (wiki/decisions/release.md, {day(1)})",
        "  - Releases ship every Tuesday.",
    ]


def test_block_l3_comes_after_block_a_and_before_block_b_with_its_three_lists() -> None:
    pin = doc("wiki/rules/use-uv.md", title="Use uv", type="rule", pin=True, summary="Run uv", updated=day(0))

    bundle = run(ports((*DOCS, pin), bodies=BODIES))

    assert headings(bundle.text) == ["## 고정 기억", L3_BLOCK_TITLE, "## 기억 목록", "## 가져오는 방법"]
    assert block_lines(bundle.text, L3_BLOCK_TITLE) == [
        "### 열린 일",
        f"- {item(BUDGET)} Budget question (wiki/issues/budget.md, {day(2)})",
        "### 현재 결정",
        f"- {item(RELEASE)} Release cadence (wiki/decisions/release.md, {day(1)})",
        "  - Releases ship every Tuesday.",
        "### 교정·규칙",
        f"- {item(RUFF)} Run ruff (wiki/notes/run-ruff.md, {day(3)})",
    ]


def test_superseded_claim_row_is_left_out_of_block_l3_and_of_the_pinned_excerpt() -> None:
    """A-25: the superseded row's sentence is nowhere in the recall output, the current row is."""
    pinned_rule = doc("wiki/rules/release.md", title="Release rule", type="rule", pin=True, updated=day(1))

    bundle = run(ports((pinned_rule, RELEASE), bodies={**BODIES, pinned_rule.document_id: DECISION_BODY}))

    assert "Releases ship every Friday." not in bundle.text
    assert "Releases ship every Tuesday." in "\n".join(block_lines(bundle.text, "## 고정 기억"))
    assert "Releases ship every Tuesday." in "\n".join(block_lines(bundle.text, L3_BLOCK_TITLE))


def test_block_l3_shows_the_same_list_as_project_l3_list() -> None:
    """A-27 S9: recall and ``summarize_project_memory`` build the list with the same function."""
    other = doc("wiki/decisions/beta.md", title="Beta only", type="decision", project="beta", updated=day(0))
    documents = (*DOCS, other)

    lines = block_lines(run(ports(documents, bodies=BODIES)).text, L3_BLOCK_TITLE)
    expected = project_l3_list(
        {"main": documents},
        project_id="alpha",
        vault_scopes={},
        body_reader=lambda vault_id, document_id: BODIES.get(document_id, ""),
    )

    listed = [re.sub(r"^- \[m:[0-9a-f]{8}\] ", "", line).split(" (")[0] for line in lines if line.startswith("- ")]
    assert listed == [
        entry.title
        for entries in (expected.open_work, expected.decisions, expected.corrections_and_rules)
        for entry in entries
    ]
    assert "Beta only" not in listed


def test_brief_start_comes_first_in_block_l3() -> None:
    brief = doc("wiki/projects/alpha.md", title="Alpha", type="project", project="alpha", updated=day(5))
    body = "# Alpha\n\nAlpha indexes Vault pages for recall.\n\n## Evidence\n\n- [[sources/x]]\n"

    lines = block_lines(run(ports((*DOCS, brief), bodies={**BODIES, brief.document_id: body})).text, L3_BLOCK_TITLE)

    assert lines[0] == "Alpha indexes Vault pages for recall. (wiki/projects/alpha.md)"
    assert lines[1] == "### 열린 일"


def test_brief_of_another_project_is_not_shown() -> None:
    brief = doc("wiki/projects/beta.md", title="Beta", type="project", project="beta", updated=day(5))

    lines = block_lines(
        run(ports((*DOCS, brief), bodies={**BODIES, brief.document_id: "Beta brief."})).text, L3_BLOCK_TITLE
    )

    assert "Beta brief." not in "\n".join(lines)


def test_brief_alone_still_makes_block_l3() -> None:
    brief = doc("wiki/projects/alpha.md", title="Alpha", type="project", project="alpha", updated=day(5))

    bundle = run(ports((brief, NOTE), bodies={brief.document_id: "Alpha in one line."}))

    assert block_lines(bundle.text, L3_BLOCK_TITLE) == ["Alpha in one line. (wiki/projects/alpha.md)"]


def test_no_brief_and_no_list_leaves_block_l3_out() -> None:
    bundle = run(ports((NOTE,)))

    assert L3_BLOCK_TITLE not in bundle.text
    assert bundle.warnings == ()


@dataclass
class FailingL3Documents(FakeDocuments):
    """Reading the body of a listed page fails, so block L3 cannot be built."""

    failing: set[str] = field(default_factory=set)

    def body_text(self, vault_id: str, document_id: str) -> str:
        if document_id in self.failing:
            raise OSError("chunk table locked")
        return super().body_text(vault_id, document_id)


def failing_ports(documents: tuple[DocumentSnapshot, ...], failing: set[str] | None = None) -> RecallPorts:
    return RecallPorts(
        scope=FakeScope(RecallScope(project_id="alpha", vault_ids=("main",))),
        documents=FailingL3Documents({"main": documents}, failing=failing or {RELEASE.document_id}),
        usage=FakeUsage(),
        proposals=FakeProposals({}),
    )


def test_block_l3_error_leaves_only_block_l3_out_with_one_warning() -> None:
    bundle = recall(
        CWD, source="startup", session_id="s-1", ports=failing_ports(DOCS), now=NOW, max_chars=DEFAULT_RECALL_MAX_CHARS
    )

    assert bundle.exit_code == 0
    assert headings(bundle.text) == ["## 기억 목록", "## 가져오는 방법"]
    assert len(bundle.warnings) == 1
    assert "chunk table locked" in bundle.warnings[0]
    assert "\n" not in bundle.warnings[0]


def test_resume_prints_no_block_l3() -> None:
    assert run(ports(DOCS, bodies=BODIES), source="resume").text == ""


def test_block_l3_pages_are_logged_as_injected_items_of_block_s() -> None:
    usage = FakeUsage()

    bundle = run(ports(DOCS, usage=usage, bodies=BODIES))

    assert [(event["block"], f"[{event['item_id']}]") for event in usage.events] == [
        ("S", item(BUDGET)),
        ("S", item(RELEASE)),
        ("S", item(RUFF)),
        ("B", item(NOTE)),
    ]
    assert bundle.injected_count == 4


def test_block_b_does_not_repeat_the_pages_block_l3_shows() -> None:
    bundle = run(ports(DOCS, bodies=BODIES))

    assert block_lines(bundle.text, "## 기억 목록") == [
        f"- {item(NOTE)} concept · {day(4)} · - · Plain note (wiki/notes/plain.md, ~42t)"
    ]
    for document in DOCS:
        assert bundle.text.count(item(document)) == 1


def test_only_summarized_pages_print_no_block_b() -> None:
    bundle = run(ports((RELEASE, BUDGET, RUFF), bodies=BODIES))

    assert headings(bundle.text) == [L3_BLOCK_TITLE, "## 가져오는 방법"]


def test_page_in_two_l3_lists_is_printed_once_in_the_earlier_list() -> None:
    both = doc("wiki/decisions/lint.md", title="Lint first", type="decision", tags=["rule"], updated=day(0))
    usage = FakeUsage()

    bundle = run(ports((both, RUFF), usage=usage))

    assert block_lines(bundle.text, L3_BLOCK_TITLE) == [
        "### 현재 결정",
        f"- {item(both)} Lint first (wiki/decisions/lint.md, {day(0)})",
        "### 교정·규칙",
        f"- {item(RUFF)} Run ruff (wiki/notes/run-ruff.md, {day(3)})",
    ]
    assert [f"[{event['item_id']}]" for event in usage.events] == [item(both), item(RUFF)]


def test_page_block_l3_drops_for_its_budget_is_listed_in_block_b() -> None:
    long_title = " ".join(f"word{index}" for index in range(40))
    decisions = tuple(
        doc(f"wiki/decisions/d{index}.md", title=f"D{index} {long_title}", type="decision", updated=day(index))
        for index in range(10)
    )

    bundle = run(ports(decisions))

    summarized = [line for line in block_lines(bundle.text, L3_BLOCK_TITLE) if line.startswith("- [m:")]
    listed = block_lines(bundle.text, "## 기억 목록")
    assert 0 < len(summarized) < 10
    assert listed and listed[0].startswith(f"- {item(decisions[len(summarized)])} decision · ")
    for document in decisions:
        assert bundle.text.count(item(document)) <= 1


def test_page_shown_only_in_block_l3_gets_a_change_notice_after_it_is_superseded() -> None:
    usage = FakeUsage()
    first = run(ports(DOCS, usage=usage, bodies=BODIES), now=NOW - timedelta(hours=2))
    assert item(RELEASE) not in "\n".join(block_lines(first.text, "## 기억 목록"))
    assert [event["block"] for event in usage.events if f"[{event['item_id']}]" == item(RELEASE)] == ["S"]
    replaced = doc(
        RELEASE.path,
        title="Release cadence",
        type="decision",
        status="superseded",
        superseded_by=["decisions/release-v2"],
        updated=day(0),
        content_hash="h2",
    )
    replacement = doc("wiki/decisions/release-v2.md", title="Release cadence v2", type="decision", updated=day(0))

    second = run(ports((replaced, replacement, BUDGET, RUFF, NOTE), usage=usage))
    third = run(ports((replaced, replacement, BUDGET, RUFF, NOTE), usage=usage), now=NOW + timedelta(hours=1))

    assert block_lines(second.text, "## 변경 알림") == [
        f"- {item(RELEASE)} Release cadence → Release cadence v2 ({day(0)})"
    ]
    assert "## 변경 알림" not in third.text
