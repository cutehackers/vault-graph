"""Vault drafts for concept proposals (spec 2026-11-27-concept-dictionary-facts D10, X13, X14, X16, X17).

A new concept is an ``upsert-page`` draft for ``wiki/concepts/<slug>.md``. An alias addition is a frontmatter-only
``patch-page`` draft. The Vault replaces ``aliases`` as a whole (X14), so the patch carries every current alias of
the page followed by the new ones. ``review propose`` takes one page per draft (X16).

The formats follow ``operation/memory/memory_drafts.py`` (``build_remember_draft``, ``build_retire_draft``), which
follow Vault ``tools/wiki``. Every function here is pure: no file, no clock.
"""

from __future__ import annotations

import hashlib
import re
import unicodedata
from collections.abc import Sequence
from datetime import date
from typing import Any

CONCEPT_FOLDER = "concepts"
CONCEPT_INDEX_SECTION = "Concepts"
_MAX_SLUG_CHARS = 80


def concept_slug(title: str) -> str:
    """File name for a title, the same as ``page_slug`` in ``operation/memory/memory_drafts.py``.

    The concepts package may not import the memory package, so this copies it. A test keeps the two equal.
    """
    text = unicodedata.normalize("NFC", title).lower()
    slug = re.sub(r"[\W_]+", "-", text).strip("-")[:_MAX_SLUG_CHARS].strip("-")
    if slug:
        return slug
    return "memory-" + hashlib.sha256(title.encode("utf-8")).hexdigest()[:12]


def build_new_concept_draft(
    title: str, aliases: Sequence[str], parts: Sequence[str], example_facts: Sequence[str], *, today: date
) -> dict[str, object]:
    """``upsert-page`` draft for a seed concept page named ``title`` with the other phrases as ``aliases``.

    ``parts`` are the session part paths the phrases came from and become the page evidence. ``example_facts`` are
    fact texts that used the phrases, shown in the body so a reviewer sees how the phrase was used.
    """
    target = f"{CONCEPT_FOLDER}/{concept_slug(title)}"
    day = today.isoformat()
    evidence = list(dict.fromkeys(parts))
    frontmatter: dict[str, Any] = {
        "title": title,
        "type": "concept",
        "status": "seed",
        "created": day,
        "updated": day,
        "owner": "agent",
        "summary": title,
        "source_count": len(evidence),
        "tags": [],
        "related": [],
        "confidence": "low",
        "quality": {
            "provenance": "section",
            "links": "unchecked",
            "contradictions": "unchecked",
            "review_required": False,
        },
    }
    if aliases:
        frontmatter["aliases"] = list(aliases)
    return {
        "version": 1,
        "operation": "upsert-page",
        "path": f"wiki/{target}.md",
        "frontmatter": frontmatter,
        "body": _body(title, example_facts, evidence),
        "index": {"section": CONCEPT_INDEX_SECTION, "target": target, "summary": title},
        "log": {
            "event_type": "manual-note",
            "title": f"Propose concept: {title}",
            "items": [f"Added [[{target}]]."],
        },
    }


def build_alias_patch_draft(path: str, current_aliases: Sequence[Any], new_aliases: Sequence[str]) -> dict[str, object]:
    """Frontmatter-only ``patch-page`` draft that sets ``aliases`` to the current ones followed by ``new_aliases``.

    Current aliases stay as the page has them, even ones the dictionary skips. A new alias already on the page,
    ignoring case, is not added again.
    """
    present = {alias.casefold() for alias in current_aliases if isinstance(alias, str)}
    added: list[str] = []
    for alias in new_aliases:
        if alias.casefold() not in present:
            present.add(alias.casefold())
            added.append(alias)
    target = path.removeprefix("wiki/").removesuffix(".md")
    return {
        "version": 1,
        "operation": "patch-page",
        "path": path,
        "frontmatter": {"aliases": [*current_aliases, *added]},
        "log": {
            "event_type": "manual-note",
            "title": f"Propose aliases: {target}",
            "items": [f"Added aliases to [[{target}]]: {', '.join(added)}"],
        },
    }


def _body(title: str, example_facts: Sequence[str], evidence: Sequence[str]) -> str:
    facts = "".join(f"- {fact.strip()}\n" for fact in dict.fromkeys(example_facts) if fact.strip())
    usage = f"Session facts that used this phrase:\n\n{facts}" if facts else "Proposed from session facts.\n"
    evidence_lines = "".join(f"- Evidence: {item}\n" for item in evidence)
    return f"# {title}\n\n{usage}\n## Evidence\n\nStatus: inferred\n\n{evidence_lines}"


__all__ = [
    "CONCEPT_FOLDER",
    "CONCEPT_INDEX_SECTION",
    "build_alias_patch_draft",
    "build_new_concept_draft",
    "concept_slug",
]
