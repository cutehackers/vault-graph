"""Find dictionary terms in a text. Shared by prompt recall and the concept links."""

from __future__ import annotations

import re
from collections.abc import Sequence

MIN_TERM_CHARS = 2
MAX_SEARCHED_CHARS = 20_000
"""Only the start of a very long text (a pasted log or file) is searched for terms."""

_WORD_CHAR = re.compile(r"[0-9A-Za-z_]")


def matched_terms(text: str, terms: Sequence[str]) -> tuple[str, ...]:
    """The terms the text contains, without regard to case.

    A term that starts or ends with a letter, digit or underscore must not continue into another
    one there, so ``API`` does not match inside ``RAPID``. Korean particles after a term still match
    (``길드는`` contains ``길드``).
    """
    searched = text[:MAX_SEARCHED_CHARS].casefold()
    found: list[str] = []
    for term in terms:
        key = term.casefold()
        if len(key) < MIN_TERM_CHARS or term in found:
            continue
        start = searched.find(key)
        while start >= 0:
            end = start + len(key)
            before_ok = not (_ascii_word(key[0]) and start > 0 and _ascii_word(searched[start - 1]))
            after_ok = not (_ascii_word(key[-1]) and end < len(searched) and _ascii_word(searched[end]))
            if before_ok and after_ok:
                found.append(term)
                break
            start = searched.find(key, start + 1)
    return tuple(found)


def _ascii_word(character: str) -> bool:
    return bool(_WORD_CHAR.match(character))


__all__ = ["MAX_SEARCHED_CHARS", "MIN_TERM_CHARS", "matched_terms"]
