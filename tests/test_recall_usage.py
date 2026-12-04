"""Recall usage: which memories injected at session start Claude then used (``recall_usage``)."""

from __future__ import annotations

import json
from datetime import UTC, datetime
from pathlib import Path

import pytest
from typer.testing import CliRunner

from vault_graph.context.pack.recall_usage import assistant_text, recall_usage_summary, used_events
from vault_graph.interface.cli.main import app

NOW = datetime(2026, 12, 4, 9, 0, tzinfo=UTC)
PATH_A = "wiki/decisions/release-versions-use-git-tags.md"
PATH_B = "wiki/decisions/search-eval-runs-locally.md"


def injected(item_id: str, path: str, session_id: str = "s1") -> dict[str, object]:
    return {
        "event": "injected",
        "item_id": item_id,
        "block": "B",
        "vault_id": "v",
        "path": path,
        "content_hash": "h",
        "session_id": session_id,
        "project": "p",
        "at": "2026-12-04T08:00:00+00:00",
    }


def line(record_type: str, content: object) -> str:
    return json.dumps({"type": record_type, "message": {"content": content}})


def test_assistant_text_keeps_only_what_claude_wrote() -> None:
    lines = [
        line("user", "user says m:aaaaaaaa"),
        line("attachment", [{"type": "text", "text": "hook says m:bbbbbbbb"}]),
        line("assistant", [{"type": "text", "text": "answer"}, {"type": "tool_use", "input": {"uri": PATH_A}}]),
        line("user", [{"type": "tool_result", "content": "result m:cccccccc"}]),
        "not json",
    ]
    text = assistant_text(lines)
    assert "answer" in text and PATH_A in text
    assert "m:aaaaaaaa" not in text and "m:bbbbbbbb" not in text and "m:cccccccc" not in text


@pytest.mark.parametrize(
    ("text", "signal"),
    [
        ("see m:aaaaaaaa", "item_id"),
        (f"opened {PATH_A}", "path"),
        ("per release-versions-use-git-tags we tag", "page_name"),
    ],
)
def test_used_events_names_the_signal(text: str, signal: str) -> None:
    events = [injected("m:aaaaaaaa", PATH_A), injected("m:bbbbbbbb", PATH_B)]
    found = used_events(events, session_id="s1", text=text, at=NOW)
    assert [(event["item_id"], event["signal"]) for event in found] == [("m:aaaaaaaa", signal)]
    assert found[0]["event"] == "used" and found[0]["session_id"] == "s1" and found[0]["project"] == "p"


def test_used_events_skips_other_sessions_and_recorded_items() -> None:
    events = [injected("m:aaaaaaaa", PATH_A, "other"), injected("m:bbbbbbbb", PATH_B)]
    text = "m:aaaaaaaa and m:bbbbbbbb"
    first = used_events(events, session_id="s1", text=text, at=NOW)
    assert [event["item_id"] for event in first] == ["m:bbbbbbbb"]
    assert used_events([*events, *first], session_id="s1", text=text, at=NOW) == []


def test_short_page_names_do_not_count() -> None:
    events = [injected("m:aaaaaaaa", "wiki/index.md")]
    assert used_events(events, session_id="s1", text="the index is here", at=NOW) == []


def test_summary_counts_distinct_session_memory_pairs() -> None:
    events: list[dict[str, object]] = [
        injected("m:aaaaaaaa", PATH_A),
        injected("m:aaaaaaaa", PATH_A),
        injected("m:bbbbbbbb", PATH_B),
        injected("m:aaaaaaaa", PATH_A, "s2"),
        {"event": "used", "item_id": "m:aaaaaaaa", "session_id": "s1"},
        {"event": "fetched", "item_id": "m:bbbbbbbb", "session_id": None},
        {"event": "fetched", "item_id": "m:zzzzzzzz", "session_id": None},
    ]
    summary = recall_usage_summary(events)
    assert (summary.sessions, summary.injected, summary.fetched, summary.used) == (2, 3, 1, 1)
    assert summary.opened_or_used == 2
    assert summary.to_dict()["used_share"] == round(2 / 3, 4)


def test_capture_hook_records_used_memories(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    home = tmp_path / "home"
    usage = home / ".vault-graph" / "usage"
    usage.mkdir(parents=True)
    month = usage / f"{datetime.now(UTC).strftime('%Y-%m')}.jsonl"
    month.write_text(
        "".join(json.dumps(event) + "\n" for event in (injected("m:aaaaaaaa", PATH_A), injected("m:bbbbbbbb", PATH_B))),
        encoding="utf-8",
    )
    transcript = tmp_path / "t.jsonl"
    transcript.write_text(
        line("user", "m:bbbbbbbb") + "\n" + line("assistant", [{"type": "text", "text": "m:aaaaaaaa applies"}]) + "\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(Path, "home", lambda: home)
    hook_json = json.dumps({"session_id": "s1", "transcript_path": str(transcript), "cwd": str(tmp_path)})

    for _ in range(2):  # PreCompact, then SessionEnd: the second run adds nothing.
        CliRunner().invoke(app, ["hook", "capture", "--vault-map", str(tmp_path / "vault-map.json")], input=hook_json)

    events = [json.loads(row) for row in month.read_text(encoding="utf-8").splitlines()]
    used = [event for event in events if event["event"] == "used"]
    assert [(event["item_id"], event["signal"]) for event in used] == [("m:aaaaaaaa", "item_id")]
