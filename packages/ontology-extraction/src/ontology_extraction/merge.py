"""Merge per-chunk extractions into one ontology."""

from __future__ import annotations

import re
from collections.abc import Iterable
from difflib import SequenceMatcher
from typing import Literal

from .chunking import Chunk
from .models import (
    ChunkRelationship,
    DomainOntology,
    Evidence,
    MergedEntity,
    MergedOntology,
    MergedProperty,
    MergedRelationship,
)

DanglingPolicy = Literal["create", "drop"]
EndpointCheck = Literal["off", "warn", "drop"]
UnverifiedPolicy = Literal["keep", "drop"]

SUPPORT_RANK = {"unchecked": 0, "implied": 1, "stated": 2}

_SEPARATORS = re.compile(r"[\s_\-·./]+")
_NON_WORD = re.compile(r"[\W_]+")

# A quote counts as found when this share of it, and at least this many letters, is one
# unbroken passage of the text.
MIN_QUOTE_SHARE = 0.6
MIN_QUOTE_CHARS = 12


def name_key(name: str) -> str:
    """Comparison key: `Purchase Order`, `purchase_order`, `PurchaseOrder` all match."""
    return _SEPARATORS.sub("", name).casefold()


def normalize_predicate(predicate: str) -> str:
    """`has refund` -> `hasRefund`. Non-ASCII predicates keep their words joined by `_`."""
    words = [w for w in _SEPARATORS.split(predicate.strip()) if w]
    if not words:
        return predicate.strip()
    if all(w.isascii() for w in words):
        head, *rest = words
        return head[:1].lower() + head[1:] + "".join(w[:1].upper() + w[1:] for w in rest)
    return "_".join(words)


def loose(text: str) -> str:
    """Letters and digits only, casefolded: markdown symbols, spacing and punctuation drop out."""
    return _NON_WORD.sub("", text).casefold()


def _loose_index(text: str) -> tuple[str, list[int]]:
    """`loose(text)` and, for each of its characters, the position it came from in `text`."""
    chars: list[str] = []
    origin: list[int] = []
    for i, ch in enumerate(text):
        if _NON_WORD.fullmatch(ch):
            continue
        for folded in ch.casefold():
            chars.append(folded)
            origin.append(i)
    return "".join(chars), origin


def locate(text: str, quote: str) -> str | None:
    """The passage of `text` that `quote` copies, ignoring spacing and punctuation.

    A model sometimes alters the start or end of a quote, for example by replacing the subject.
    When at least `MIN_QUOTE_SHARE` of the quote (and `MIN_QUOTE_CHARS` letters) is one
    unbroken passage of the text, that passage is returned. Otherwise None.
    """
    loose_text, origin = _loose_index(text)
    loose_quote = loose(quote)
    if not loose_quote or not loose_text:
        return None
    start = loose_text.find(loose_quote)
    size = len(loose_quote)
    if start < 0:
        matcher = SequenceMatcher(None, loose_text, loose_quote, autojunk=False)
        match = matcher.find_longest_match(0, len(loose_text), 0, len(loose_quote))
        if match.size < max(MIN_QUOTE_CHARS, MIN_QUOTE_SHARE * len(loose_quote)):
            return None
        start, size = match.a, match.size
    return text[origin[start] : origin[start + size - 1] + 1]


def _evidence(chunk: Chunk, quote: str) -> Evidence:
    """Evidence whose quote is the passage found in the chunk, or the model's unverified one."""
    found = locate(chunk.text, quote)
    return Evidence(
        document=chunk.doc_id, chunk=chunk.index,
        quote=found if found is not None else quote.strip(), verified=found is not None,
    )


def names_entity(quote: str, entity: MergedEntity) -> bool:
    """True when the quote contains the entity's name, one of its terms, or the last word of a
    term of several words (`기억 페이지` is often written `페이지` afterwards)."""
    text = loose(quote)
    terms = {loose(entity.name)}
    for alias in entity.aliases:
        terms.add(loose(alias))
        words = alias.split()
        if len(words) > 1:
            terms.add(loose(words[-1]))
    return any(term in text for term in terms - {""})


def is_grounded(rel: MergedRelationship, entities: dict[str, MergedEntity]) -> bool:
    """True when one verified quote of the relationship names both of its ends.

    `entities` maps entity names to entities.
    """
    ends = [entities[rel.source], entities[rel.target]]
    return any(
        ev.verified and all(names_entity(ev.quote, end) for end in ends) for ev in rel.evidence
    )


def merge(
    results: Iterable[tuple[Chunk, DomainOntology]],
    dangling: DanglingPolicy = "create",
    endpoint_check: EndpointCheck = "off",
    unverified: UnverifiedPolicy = "keep",
) -> MergedOntology:
    """Merge chunk results by name.

    Each entity's `label` (its wording in the text) is kept as an alias. A relationship from an
    entity to itself is dropped. With `endpoint_check` "warn" or "drop", a relationship whose
    quote names neither form of one of its ends is reported or dropped. With `unverified`
    "drop", an entity or relationship whose quote is not in the chunk text is dropped.
    """
    entities: dict[str, MergedEntity] = {}
    relationships: dict[tuple[str, str, str], MergedRelationship] = {}
    warnings: list[str] = []
    pending: list[tuple[Chunk, ChunkRelationship]] = []

    for chunk, onto in results:
        warnings += [f"{chunk.doc_id}#{chunk.index}: {w}" for w in onto.warnings]
        for ent in onto.entities:
            name = ent.name.strip()
            if not name:
                continue
            evidence = _evidence(chunk, ent.evidence)
            if unverified == "drop" and not evidence.verified:
                warnings.append(
                    f"dropped entity {name!r} from {chunk.doc_id}#{chunk.index}: "
                    "quote not found in the text"
                )
                continue
            key = name_key(name)
            merged = entities.get(key)
            if merged is None:
                merged = MergedEntity(name=name, description=ent.description.strip())
                entities[key] = merged
            for alias in (name, ent.label.strip()):
                if alias and alias != merged.name and alias not in merged.aliases:
                    merged.aliases.append(alias)
            if not merged.description and ent.description.strip():
                merged.description = ent.description.strip()
            known = {name_key(p.name): p for p in merged.properties}
            for prop in ent.properties:
                pkey = name_key(prop.name)
                if not pkey:
                    continue
                existing = known.get(pkey)
                if existing is None:
                    new = MergedProperty(name=prop.name.strip(), datatype=prop.datatype)
                    merged.properties.append(new)
                    known[pkey] = new
                elif existing.datatype != prop.datatype:
                    warnings.append(
                        f"{merged.name}.{existing.name}: datatype {existing.datatype} kept, "
                        f"{prop.datatype} seen in {chunk.doc_id}#{chunk.index}"
                    )
            merged.evidence.append(evidence)
        pending += [(chunk, rel) for rel in onto.relationships]

    # Relationships are resolved after all entities are known, so order of chunks does not matter.
    for chunk, rel in pending:
        source, predicate, target, quote = rel.source, rel.predicate, rel.target, rel.evidence
        raw_ends = (source.strip(), target.strip())
        keys = [name_key(end) for end in raw_ends]
        pred = normalize_predicate(predicate)
        resolvable = all(k in entities or (dangling == "create" and k) for k in keys)
        where = f"{source!r} -{predicate}-> {target!r} from {chunk.doc_id}#{chunk.index}"
        if not resolvable or not pred:
            warnings.append(f"dropped relationship {where}")
            continue
        if keys[0] == keys[1]:
            warnings.append(f"dropped self-relationship {where}")
            continue
        evidence = _evidence(chunk, quote)
        if unverified == "drop" and not evidence.verified:
            warnings.append(f"dropped relationship {where}: quote not found in the text")
            continue
        for key, end in zip(keys, raw_ends, strict=True):
            if key not in entities:
                entities[key] = MergedEntity(name=end, inferred=True)
        unnamed = [entities[k].name for k in keys if not names_entity(quote, entities[k])]
        if unnamed and endpoint_check != "off":
            action = "dropped" if endpoint_check == "drop" else "kept"
            warnings.append(f"{action} relationship {where}: quote does not name {unnamed}")
            if endpoint_check == "drop":
                continue
        ends = [entities[k].name for k in keys]
        rkey = (keys[0], pred, keys[1])
        merged_rel = relationships.get(rkey)
        if merged_rel is None:
            merged_rel = MergedRelationship(source=ends[0], predicate=pred, target=ends[1])
            relationships[rkey] = merged_rel
        if SUPPORT_RANK[rel.support] > SUPPORT_RANK[merged_rel.support]:
            merged_rel.support = rel.support
        merged_rel.evidence.append(evidence)

    by_name = {e.name: e for e in entities.values()}
    for merged_rel in relationships.values():
        merged_rel.grounded = is_grounded(merged_rel, by_name)

    all_evidence = [ev for e in entities.values() for ev in e.evidence]
    all_evidence += [ev for r in relationships.values() for ev in r.evidence]
    missing = sum(1 for ev in all_evidence if not ev.verified)
    if missing:
        warnings.append(f"{missing} evidence quotes were not found in their chunk text")

    return MergedOntology(
        entities=sorted(entities.values(), key=lambda e: name_key(e.name)),
        relationships=sorted(relationships.values(), key=lambda r: (r.source, r.predicate, r.target)),
        warnings=warnings,
    )
