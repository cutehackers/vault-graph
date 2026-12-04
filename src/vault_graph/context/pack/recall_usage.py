"""Whether memories put into a session at its start were used in it.

Session-start recall appends one ``injected`` event per listed memory. Opening a page through MCP
appends ``fetched``. Both miss the common case: Claude reads the injected line and acts on it without
opening the page. ``used_events`` covers that case from the session transcript. A memory counts as used
when Claude's own output (assistant text or a tool call input) names its item id, its page path or the
file name of its page. Text that entered the session from outside (the recall block itself, user
messages, tool results) never counts.

``recall_usage_summary`` turns the usage log into the product's main number: the share of injected
memories that a session opened or used.
"""

from __future__ import annotations

import json
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path, PurePosixPath

# A shorter file name is too likely to appear by chance (``index``, ``readme``).
_MIN_STEM_CHARS = 8


@dataclass(frozen=True)
class RecallUsageSummary:
    sessions: int
    injected: int
    fetched: int
    used: int
    opened_or_used: int

    @property
    def used_share(self) -> float:
        return self.opened_or_used / self.injected if self.injected else 0.0

    def to_dict(self) -> dict[str, object]:
        return {
            "sessions": self.sessions,
            "injected": self.injected,
            "fetched": self.fetched,
            "used": self.used,
            "opened_or_used": self.opened_or_used,
            "used_share": round(self.used_share, 4),
        }


def assistant_text(transcript_lines: Iterable[str]) -> str:
    """Text Claude itself wrote in a Claude Code transcript: assistant text, thinking and tool call inputs."""
    parts: list[str] = []
    for line in transcript_lines:
        try:
            record = json.loads(line)
        except ValueError:
            continue
        if not isinstance(record, dict) or record.get("type") != "assistant":
            continue
        message = record.get("message")
        content = message.get("content") if isinstance(message, dict) else None
        if isinstance(content, str):
            parts.append(content)
            continue
        if not isinstance(content, list):
            continue
        for block in content:
            if not isinstance(block, dict):
                continue
            if block.get("type") == "text" and isinstance(block.get("text"), str):
                parts.append(block["text"])
            elif block.get("type") == "thinking" and isinstance(block.get("thinking"), str):
                parts.append(block["thinking"])
            elif block.get("type") == "tool_use":
                parts.append(json.dumps(block.get("input"), ensure_ascii=False))
    return "\n".join(parts)


def read_assistant_text(transcript_path: Path) -> str:
    """``assistant_text`` of a transcript file. Raises ``OSError`` when the file cannot be read."""
    with transcript_path.open(encoding="utf-8", errors="replace") as handle:
        return assistant_text(handle)


def used_events(
    events: Sequence[Mapping[str, object]],
    *,
    session_id: str,
    text: str,
    at: datetime,
) -> list[dict[str, object]]:
    """One ``used`` event per memory injected into ``session_id`` that ``text`` names and that has none yet."""
    if not session_id or not text:
        return []
    injected: dict[str, Mapping[str, object]] = {}
    recorded: set[str] = set()
    for event in events:
        if event.get("session_id") != session_id:
            continue
        item_id = event.get("item_id")
        if not isinstance(item_id, str):
            continue
        if event.get("event") == "injected":
            injected.setdefault(item_id, event)
        elif event.get("event") == "used":
            recorded.add(item_id)
    found: list[dict[str, object]] = []
    for item_id, event in injected.items():
        if item_id in recorded:
            continue
        path = event.get("path")
        signal = _signal(item_id, path if isinstance(path, str) else "", text)
        if signal is None:
            continue
        found.append(
            {
                "event": "used",
                "item_id": item_id,
                "vault_id": event.get("vault_id"),
                "path": path,
                "session_id": session_id,
                "project": event.get("project"),
                "signal": signal,
                "at": at.isoformat(),
            }
        )
    return found


def recall_usage_summary(events: Iterable[Mapping[str, object]]) -> RecallUsageSummary:
    """Counts over distinct (session, memory) pairs, so a memory injected twice into one session counts once."""
    injected: set[tuple[str, str]] = set()
    used: set[tuple[str, str]] = set()
    fetched_items: dict[str, int] = {}
    injected_items: set[str] = set()
    for event in events:
        item_id = event.get("item_id")
        if not isinstance(item_id, str):
            continue
        session_id = event.get("session_id")
        key = (session_id if isinstance(session_id, str) else "", item_id)
        kind = event.get("event")
        if kind == "injected":
            injected.add(key)
            injected_items.add(item_id)
        elif kind == "used":
            used.add(key)
        elif kind == "fetched":
            fetched_items[item_id] = fetched_items.get(item_id, 0) + 1
    # ``fetched`` events carry no session id (the MCP server does not know it), so they count per memory.
    fetched = sum(count for item_id, count in fetched_items.items() if item_id in injected_items)
    used_pairs = used & injected
    fetched_only = sum(
        1
        for item_id in fetched_items
        if item_id in injected_items and not any(pair[1] == item_id for pair in used_pairs)
    )
    return RecallUsageSummary(
        sessions=len({session for session, _ in injected}),
        injected=len(injected),
        fetched=fetched,
        used=len(used_pairs),
        opened_or_used=len(used_pairs) + fetched_only,
    )


def _signal(item_id: str, path: str, text: str) -> str | None:
    if item_id in text:
        return "item_id"
    if path and path in text:
        return "path"
    stem = PurePosixPath(path).stem if path else ""
    if len(stem) >= _MIN_STEM_CHARS and stem in text:
        return "page_name"
    return None


__all__ = [
    "RecallUsageSummary",
    "assistant_text",
    "read_assistant_text",
    "recall_usage_summary",
    "used_events",
]
