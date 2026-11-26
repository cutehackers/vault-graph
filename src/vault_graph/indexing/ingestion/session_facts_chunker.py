"""`session-facts-v2`: `derived` chunks from `vault-session-facts/v1` and `/v2` fact attachments.

Contracts: docs/contracts/vault-session-facts-v1.md §3 and §5 (spec 2026-11-16 D28) and
docs/contracts/vault-session-facts-v2.md §3 and §5 (spec 2026-11-26-session-facts-v2-index).

A fact attachment sits next to a session part file as `<part name>.facts.md`. Each body line
`- <YYYY-MM-DD> <fact> (exchange <id>)` becomes one chunk. Its `parent_key` is `<session_id>:<exchange_id>`,
the key of the original exchange's windows, and its time columns are that date as a whole UTC day.
These chunks are the `derived` chunks of SPEC §9.2 B-2: search uses them only as keys that lead to the
original exchange. A chunk is `derived` when its `chunker_version` is `SESSION_FACTS_VERSION`.

In a v2 attachment, `  - <key>: <value>` lines right under a fact line belong to that fact (keys `kind`,
`concepts`, `files`, `commits`). Their values go only into the chunk's `keyword_metadata`, so keyword search
finds the fact by tag, path, repository id or commit while its text, ids, locator and embedding input stay as
for a v1 line (spec D1 to D3). `parse_session_facts` is the one parser for both versions (spec D4).

The attachment is not a session file: it has no session group key and no exchange windows, so the part
file's windows, chunk ids, `source_locators` and embedding inputs do not change when it is added.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from datetime import date

from vault_graph.indexing.ingestion.document_chunking import ChunkDraft, DocumentChunkPlan
from vault_graph.indexing.ingestion.document_models import ExtractedDocument
from vault_graph.indexing.ingestion.session_exchange_v2_chunker import SourceLine, line_range_locator, source_lines

SESSION_FACTS_SCHEMA_PREFIX = "vault-session-facts/"
SESSION_FACTS_SCHEMA_V1 = "vault-session-facts/v1"
SESSION_FACTS_SCHEMA_V2 = "vault-session-facts/v2"
SESSION_FACTS_VERSION = "session-facts-v2"

FACT_KINDS = frozenset({"decision", "change", "problem", "preference", "question"})
"""The five `kind` values of contract v2 §2."""

_FACT_LINE_RE = re.compile(r"^- (?P<date>\d{4}-\d{2}-\d{2}) (?P<text>\S.*?) \(exchange (?P<exchange>[^\s()]+)\)$")
_SUB_LINE_RE = re.compile(r"^  - (?P<key>[^\s:]+): (?P<value>.*)$")
_LOOKS_LIKE_SUB_LINE_RE = re.compile(r"^\s+- ")
_COMMIT_RE = re.compile(r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$")


@dataclass(frozen=True)
class SessionFact:
    """One fact line of an attachment and, for v2, the sub-lines under it (contract v2 §3, §5)."""

    line: SourceLine
    day: str
    text: str
    exchange_id: str
    kind: str | None = None
    concepts: tuple[str, ...] = ()
    files: tuple[tuple[str, str], ...] = ()
    """(repository id, path relative to that repository's root) pairs."""
    commits: tuple[tuple[str, str], ...] = ()
    """(repository id, commit) pairs."""

    def keyword_metadata(self) -> str | None:
        """`kind: ... concepts: ... files: ... commits: ...` with only the values present, or None."""
        values = (
            ("kind", self.kind or ""),
            ("concepts", ", ".join(self.concepts)),
            ("files", " ".join(f"{repo}:{path}" for repo, path in self.files)),
            ("commits", " ".join(f"{repo}:{sha}" for repo, sha in self.commits)),
        )
        text = " ".join(f"{key}: {value}" for key, value in values if value)
        return text or None


@dataclass(frozen=True)
class ParsedSessionFacts:
    """What `parse_session_facts` read from one attachment body."""

    schema: str
    facts: tuple[SessionFact, ...]
    invalid_fact_lines: tuple[int, ...]
    """Line numbers that are neither blank, a fact line, nor (in v2) a sub-line."""
    invalid_sub_lines: tuple[int, ...]
    """v2 sub-lines skipped: unknown key, bad value, repeated key, or no fact line right above."""


def parse_session_facts(document: ExtractedDocument) -> ParsedSessionFacts | None:
    """Read the facts of a v1 or v2 attachment. None for another schema. Reads nothing outside the document."""
    schema = document.frontmatter.data.get("schema")
    if schema not in (SESSION_FACTS_SCHEMA_V1, SESSION_FACTS_SCHEMA_V2):
        return None
    reads_sub_lines = schema == SESSION_FACTS_SCHEMA_V2
    facts: list[SessionFact] = []
    invalid_facts: list[int] = []
    invalid_subs: list[int] = []
    current: _FactBuilder | None = None
    for line in source_lines(document):
        if not line.text.strip():
            _close(current, facts)
            current = None
            continue
        if reads_sub_lines and _LOOKS_LIKE_SUB_LINE_RE.match(line.text):
            if current is None or not current.add(line.text):
                invalid_subs.append(line.number)
            continue
        _close(current, facts)
        current = None
        match = _FACT_LINE_RE.match(line.text)
        if match is None or not _is_date(match.group("date")):
            invalid_facts.append(line.number)
            continue
        current = _FactBuilder(line, match.group("date"), match.group("text"), match.group("exchange"))
    _close(current, facts)
    return ParsedSessionFacts(
        schema=str(schema),
        facts=tuple(facts),
        invalid_fact_lines=tuple(invalid_facts),
        invalid_sub_lines=tuple(invalid_subs),
    )


class _FactBuilder:
    """A fact line and the valid sub-lines read under it so far."""

    def __init__(self, line: SourceLine, day: str, text: str, exchange_id: str) -> None:
        self.line = line
        self.day = day
        self.text = text
        self.exchange_id = exchange_id
        self.values: dict[str, object] = {}
        self.seen: set[str] = set()
        """Every key met under this fact, valid or not, so a repeated key is skipped even after a bad first one."""

    def add(self, text: str) -> bool:
        """Take one sub-line. False when it is not a valid, first sub-line of its key (spec D5)."""
        match = _SUB_LINE_RE.match(text)
        if match is None:
            return False
        key, raw = match.group("key"), match.group("value")
        repeated = key in self.seen
        self.seen.add(key)
        if repeated or not raw.strip():
            return False
        value = _sub_line_value(key, raw)
        if value is None:
            return False
        self.values[key] = value
        return True

    def build(self) -> SessionFact:
        return SessionFact(
            line=self.line,
            day=self.day,
            text=self.text,
            exchange_id=self.exchange_id,
            kind=self.values.get("kind"),  # type: ignore[arg-type]
            concepts=self.values.get("concepts", ()),  # type: ignore[arg-type]
            files=self.values.get("files", ()),  # type: ignore[arg-type]
            commits=self.values.get("commits", ()),  # type: ignore[arg-type]
        )


def _close(current: _FactBuilder | None, facts: list[SessionFact]) -> None:
    if current is not None:
        facts.append(current.build())


def _sub_line_value(key: str, raw: str) -> object | None:
    """The parsed value of a known key, or None when the key is unknown or a value breaks contract v2 §3."""
    if key == "kind":
        return raw if raw in FACT_KINDS else None
    items = raw.split(", ")
    if any(not item.strip() or item != item.strip() for item in items):
        return None
    if key == "concepts":
        return tuple(items)
    if key not in ("files", "commits"):
        return None
    pairs: list[tuple[str, str]] = []
    for item in items:
        repo, colon, rest = item.partition(":")
        if not colon or not repo or not rest:
            return None
        if key == "commits" and _COMMIT_RE.match(rest) is None:
            return None
        pairs.append((repo, rest))
    return tuple(pairs)


@dataclass(frozen=True)
class SessionFactsChunker:
    """One `derived` chunk per fact line of a `vault-session-facts/v1` or `/v2` attachment.

    Chunker selection gives it every `vault-session-facts/*` file. Another version gets no chunks and one warning.
    """

    version: str = SESSION_FACTS_VERSION

    def __post_init__(self) -> None:
        if self.version != SESSION_FACTS_VERSION:
            raise ValueError(f"unsupported chunker version: {self.version}")

    def chunk(self, document: ExtractedDocument) -> tuple[ChunkDraft, ...]:
        return self.plan(document).drafts

    def embedding_input(self, section_path: tuple[str, ...], text: str) -> str:
        """`Session: <date>` like a session window, then the fact sentence."""
        session = section_path[0].removeprefix("Session ") if section_path else ""
        return f"Session: {session}\n\n{text}" if session else text

    def plan(self, document: ExtractedDocument) -> DocumentChunkPlan:
        path = document.source.path
        schema = document.frontmatter.data.get("schema")
        parsed = parse_session_facts(document)
        if parsed is None:
            # Another `vault-session-facts/*` version: its line format is unknown, so nothing is indexed.
            return DocumentChunkPlan(
                drafts=(),
                warnings=(f"unknown_session_facts_schema: {path} has schema {schema}; not indexed",),
            )
        session_id = _text(document.frontmatter.data.get("session_id"))
        if not session_id:
            return DocumentChunkPlan(
                drafts=(),
                warnings=(f"session_facts_invalid: {path}: frontmatter has no session_id; not indexed",),
            )
        drafts: list[ChunkDraft] = []
        for fact in parsed.facts:
            section_path = (f"Session {fact.day}",)
            drafts.append(
                ChunkDraft(
                    text=fact.text,
                    token_count=len(fact.text.split()),
                    section=section_path[0],
                    anchor=None,
                    section_path=section_path,
                    source_locators=(line_range_locator(fact.line, fact.line),),
                    document_order=len(drafts),
                    boundary_key=f"fact:{fact.line.number}",
                    parent_key=f"{session_id}:{fact.exchange_id}",
                    keyword_metadata=fact.keyword_metadata(),
                    started_at=f"{fact.day}T00:00:00Z",
                    ended_at=f"{fact.day}T23:59:59Z",
                )
            )
        warnings: list[str] = []
        if parsed.invalid_fact_lines:
            lines = ", ".join(str(number) for number in parsed.invalid_fact_lines)
            warnings.append(
                f"session_facts_line_invalid: {path}: {len(parsed.invalid_fact_lines)} lines are not "
                f"`- <YYYY-MM-DD> <fact> (exchange <id>)` (lines {lines}); skipped them"
            )
        if parsed.invalid_sub_lines:
            lines = ", ".join(str(number) for number in parsed.invalid_sub_lines)
            warnings.append(
                f"session_facts_subline_invalid: {path}: {len(parsed.invalid_sub_lines)} sub-lines are not "
                f"`  - <kind|concepts|files|commits>: <value>` under a fact line (lines {lines}); skipped them"
            )
        return DocumentChunkPlan(drafts=tuple(drafts), warnings=tuple(warnings))


def _is_date(value: str) -> bool:
    try:
        date.fromisoformat(value)
    except ValueError:
        return False
    return True


def _text(value: object) -> str:
    if value is None or isinstance(value, bool):
        return ""
    return str(value).strip()
