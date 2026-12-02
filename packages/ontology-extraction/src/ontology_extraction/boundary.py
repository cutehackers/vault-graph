"""Trim Korean particles and endings from the end of an entity surface with Kiwi.

"삼성전자는" -> "삼성전자", "평택에서" -> "평택". Only the tail is cut, so the result is
still text copied from the passage. Needs the `kiwi` extra (kiwipiepy), loaded on first use.
"""

from __future__ import annotations

from functools import cache
from typing import Any

# 조사(J*), 어미(E*), 서술격 조사 "이다"(VCP)
TAIL_TAGS = ("J", "E", "VCP")


@cache
def _kiwi() -> Any:
    try:
        from kiwipiepy import Kiwi
    except ImportError as e:  # pragma: no cover - depends on the environment
        raise RuntimeError(
            "trimming with Kiwi needs kiwipiepy: pip install 'nolemy-ontology-extraction[kiwi]'"
        ) from e
    return Kiwi()


def trim(surface: str) -> str:
    """Cut trailing particles and endings. Unchanged when nothing would be left."""
    tokens = _kiwi().tokenize(surface)
    end = len(surface)
    while tokens and tokens[-1].tag.startswith(TAIL_TAGS):
        end = tokens.pop().start
    trimmed = surface[:end].rstrip()
    return trimmed or surface


def trim_span(text: str, start: int, end: int) -> tuple[int, int]:
    """Cut trailing particles and endings from text[start:end], reading the whole text.

    Kiwi reads "수거함" alone as "수거" plus an ending, but as a noun inside its sentence.
    """
    tokens = [t for t in _kiwi().tokenize(text) if start <= t.start and t.start + t.len <= end]
    while tokens and tokens[-1].tag.startswith(TAIL_TAGS):
        end = tokens.pop().start
    while end > start and text[end - 1].isspace():
        end -= 1
    return start, end
