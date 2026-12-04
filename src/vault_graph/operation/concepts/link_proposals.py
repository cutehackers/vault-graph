"""Proposals that grow the concept links: aliases `onto` found, relations it found, and repeated corrections.

Each one is a frontmatter-only ``patch-page`` draft sent to the Vault's review queue. Nothing changes in the
Vault until a person accepts it with `vg review`.

- ``alias``: `onto` read a document that calls a dictionary concept by another name. The draft adds the name
  to the concept page's ``aliases``, so search and prompt recall treat both names as one concept.
- ``related``: `onto` found a relation between two dictionary concepts. The draft adds the other concept to
  the concept page's ``related``. Prompt recall follows only relations accepted this way.
- ``pin``: two or more current corrections or rules are about one concept and none is pinned. The same thing
  was corrected again, so the draft pins the newest one: session start then always shows it.

A proposal is sent once. ``sent`` holds the keys of earlier runs, whatever a person decided about them.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from vault_graph.operation.concepts.concept_dictionary import ConceptEntry, id_like_phrase, valid_concept
from vault_graph.operation.concepts.concept_drafts import build_alias_patch_draft
from vault_graph.operation.concepts.concept_graph import ConceptGraph
from vault_graph.operation.concepts.concept_links import ConceptLinks
from vault_graph.operation.concepts.concept_view import repeated_corrections
from vault_graph.operation.scope.vault_frontmatter import parse_vault_frontmatter, split_frontmatter

MAX_LINK_PROPOSALS = 20
"""Proposals one run sends at most, so one large extraction does not flood the review queue."""

ProposeDraft = Callable[[dict[str, object], str], str | None]


@dataclass(frozen=True)
class LinkProposal:
    kind: str
    """``alias``, ``related`` or ``pin``."""
    key: str
    path: str
    summary: str
    review_path: str | None
    """None when the Vault refused the draft. The key is then not kept, so the next run tries again."""


def propose_links(
    vault_root: Path,
    dictionary: Sequence[ConceptEntry],
    links: ConceptLinks,
    graph: ConceptGraph,
    extraction: Mapping[str, Any],
    *,
    propose: ProposeDraft,
    sent: Collection[str],
    limit: int = MAX_LINK_PROPOSALS,
) -> list[LinkProposal]:
    """Send the alias, relation and pin proposals not sent before, at most ``limit`` of them."""
    drafts: list[tuple[str, str, dict[str, object], str]] = []
    certified = {entry.name: entry for entry in dictionary if entry.certified}
    known = {term.casefold(): entry for entry in dictionary for term in (entry.name, *entry.aliases)}

    for raw in extraction.get("nodes") or []:
        if not isinstance(raw, Mapping):
            continue
        names = [str(raw.get("name") or "").strip(), *(a for a in raw.get("aliases") or [] if isinstance(a, str))]
        entry = next((known[name.casefold()] for name in names if name.casefold() in known), None)
        if entry is None or not entry.certified:
            continue
        new = [
            name
            for name in dict.fromkeys(names)
            if name.casefold() not in known and valid_concept(name) and not id_like_phrase(name)
        ]
        key = f"alias:{entry.path}:{'|'.join(sorted(name.casefold() for name in new))}"
        current = _frontmatter_list(vault_root, entry.path, "aliases")
        if not new or current is None:
            continue
        summary = f"New aliases for {entry.name} (found in documents): {', '.join(new)}"
        drafts.append(("alias", key, build_alias_patch_draft(entry.path, current, new), summary))

    for edge in graph.edges:
        source, target = certified.get(edge.source), certified.get(edge.target)
        if source is None or target is None or target.name in links.related.get(source.name, ()):
            continue
        key = "related:" + "|".join(sorted((source.path, target.path)))
        current = _frontmatter_list(vault_root, source.path, "related")
        if current is None or any(key == item[1] for item in drafts):
            continue
        summary = (
            f"Relate {source.name} and {target.name}: {edge.source} {edge.predicate} {edge.target} ({edge.document})"
        )
        drafts.append(("related", key, build_related_patch_draft(source.path, current, target.path), summary))

    for name, pages in repeated_corrections(links):
        newest = pages[0]
        key = f"pin:{name.casefold()}:{newest.path}"
        summary = (
            f"Pin {newest.title}: {len(pages)} corrections or rules are about {name} "
            f"({', '.join(page.path for page in pages)})"
        )
        drafts.append(("pin", key, build_pin_patch_draft(newest.path), summary))

    proposals: list[LinkProposal] = []
    for kind, key, draft, summary in drafts:
        if key in sent or len(proposals) >= limit:
            continue
        proposals.append(LinkProposal(kind, key, str(draft["path"]), summary, propose(draft, summary)))
    return proposals


def build_related_patch_draft(path: str, current_related: Sequence[Any], other_path: str) -> dict[str, object]:
    """Frontmatter-only ``patch-page`` draft that adds the other concept page to ``related``."""
    target = path.removeprefix("wiki/").removesuffix(".md")
    other = other_path.removeprefix("wiki/").removesuffix(".md")
    related = [*current_related] if other in current_related else [*current_related, other]
    return {
        "version": 1,
        "operation": "patch-page",
        "path": path,
        "frontmatter": {"related": related},
        "log": {
            "event_type": "manual-note",
            "title": f"Propose relation: {target}",
            "items": [f"Related [[{target}]] to [[{other}]]."],
        },
    }


def build_pin_patch_draft(path: str) -> dict[str, object]:
    """Frontmatter-only ``patch-page`` draft that pins a memory page."""
    target = path.removeprefix("wiki/").removesuffix(".md")
    return {
        "version": 1,
        "operation": "patch-page",
        "path": path,
        "frontmatter": {"pin": True},
        "log": {
            "event_type": "manual-note",
            "title": f"Propose pin: {target}",
            "items": [f"Pinned [[{target}]] after a repeated correction."],
        },
    }


def _frontmatter_list(vault_root: Path, relative: str, key: str) -> list[Any] | None:
    """The list a page has under ``key`` (empty when it has none), or None when the page cannot be read."""
    try:
        text = (vault_root / relative).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    block = split_frontmatter(text)
    if block is None:
        return None
    value = parse_vault_frontmatter(block[0]).get(key)
    return list(value) if isinstance(value, list) else []


__all__ = [
    "MAX_LINK_PROPOSALS",
    "LinkProposal",
    "build_pin_patch_draft",
    "build_related_patch_draft",
    "propose_links",
]
