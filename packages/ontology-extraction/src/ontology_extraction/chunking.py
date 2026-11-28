"""Read source documents and split them into chunks that fit the model context."""

from __future__ import annotations

import re
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

_HEADING = re.compile(r"^#{1,6}\s+(.*)$")


@dataclass(frozen=True)
class SourceDocument:
    doc_id: str
    text: str


@dataclass(frozen=True)
class Chunk:
    doc_id: str
    index: int
    heading: str
    text: str


def load_documents(paths: Iterable[str | Path], pattern: str = "**/*.md") -> list[SourceDocument]:
    """Load files; a directory is expanded with `pattern`. `doc_id` is relative to the argument."""
    docs: list[SourceDocument] = []
    for raw in paths:
        root = Path(raw)
        if root.is_dir():
            files = sorted(p for p in root.glob(pattern) if p.is_file())
            for f in files:
                doc_id = f"{root.name}/{f.relative_to(root).as_posix()}"
                docs.append(SourceDocument(doc_id, f.read_text(encoding="utf-8")))
        elif root.is_file():
            docs.append(SourceDocument(root.name, root.read_text(encoding="utf-8")))
        else:
            raise FileNotFoundError(str(raw))
    return docs


def _sections(text: str) -> list[tuple[str, str]]:
    """Split markdown into (heading, body) sections. Text before the first heading has ''."""
    sections: list[tuple[str, list[str]]] = [("", [])]
    for line in text.splitlines():
        m = _HEADING.match(line)
        if m:
            sections.append((m.group(1).strip(), [line]))
        else:
            sections[-1][1].append(line)
    return [(h, "\n".join(lines).strip()) for h, lines in sections if "\n".join(lines).strip()]


def _hard_split(text: str, max_chars: int) -> list[str]:
    """Split a long section by blank lines, then by size, never exceeding max_chars."""
    pieces: list[str] = []
    current = ""
    for para in re.split(r"\n\s*\n", text):
        while len(para) > max_chars:
            if current:
                pieces.append(current)
                current = ""
            pieces.append(para[:max_chars])
            para = para[max_chars:]
        candidate = f"{current}\n\n{para}" if current else para
        if len(candidate) > max_chars:
            pieces.append(current)
            current = para
        else:
            current = candidate
    if current:
        pieces.append(current)
    return pieces


def split_document(doc: SourceDocument, max_chars: int = 6000) -> list[Chunk]:
    """Pack whole sections into chunks; split a section only when it alone is too long."""
    if max_chars < 200:
        raise ValueError("max_chars must be at least 200")
    chunks: list[Chunk] = []
    buf: list[str] = []
    buf_heading = ""
    buf_len = 0

    def flush() -> None:
        nonlocal buf, buf_len, buf_heading
        if buf:
            chunks.append(Chunk(doc.doc_id, len(chunks), buf_heading, "\n\n".join(buf)))
        buf, buf_len, buf_heading = [], 0, ""

    for heading, body in _sections(doc.text):
        if len(body) > max_chars:
            flush()
            for piece in _hard_split(body, max_chars):
                chunks.append(Chunk(doc.doc_id, len(chunks), heading, piece))
            continue
        if buf_len + len(body) + 2 > max_chars:
            flush()
        if not buf:
            buf_heading = heading
        buf.append(body)
        buf_len += len(body) + 2
    flush()
    return chunks


_SENTENCE_END = re.compile(r"(?<=[.!?。])\s+")
_TABLE_RULE = re.compile(r"^[\s|:\-]+$")


def split_passages(text: str) -> list[str]:
    """Split text into the units one relationship can be read from.

    A passage is one sentence of a paragraph or list item, or one whole table row. Blank lines
    and table rule lines are skipped. Each passage is an exact substring of one line of `text`.
    """
    passages: list[str] = []
    fenced = False
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("```"):
            fenced = not fenced
            continue
        if not line or _TABLE_RULE.match(line):
            continue
        if fenced or line.startswith("|"):
            passages.append(line)
        else:
            passages += [part for part in _SENTENCE_END.split(line) if part.strip()]
    return passages
