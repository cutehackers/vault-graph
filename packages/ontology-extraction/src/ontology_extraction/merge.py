"""Merge per-chunk extractions into one ontology."""

from __future__ import annotations

import re
from collections.abc import Iterable
from typing import Literal

from .chunking import Chunk
from .models import (
    DomainOntology,
    Evidence,
    MergedEntity,
    MergedOntology,
    MergedProperty,
    MergedRelationship,
)

DanglingPolicy = Literal["create", "drop"]
EndpointCheck = Literal["warn", "drop"]

_SEPARATORS = re.compile(r"[\s_\-·./]+")
_NON_WORD = re.compile(r"[\W_]+")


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


def _evidence(chunk: Chunk, quote: str) -> Evidence:
    quote = quote.strip()
    verified = bool(loose(quote)) and loose(quote) in loose(chunk.text)
    return Evidence(document=chunk.doc_id, chunk=chunk.index, quote=quote, verified=verified)


def _mentions(quote: str, entity: MergedEntity) -> bool:
    text = loose(quote)
    return any(loose(term) and loose(term) in text for term in [entity.name, *entity.aliases])


def merge(
    results: Iterable[tuple[Chunk, DomainOntology]],
    dangling: DanglingPolicy = "create",
    endpoint_check: EndpointCheck = "warn",
) -> MergedOntology:
    """Merge chunk results by name.

    Each entity's `label` (its wording in the text) is kept as an alias. A relationship from an
    entity to itself is dropped. A relationship whose quote names neither form of one of its
    ends is reported, or dropped when `endpoint_check` is "drop".
    """
    entities: dict[str, MergedEntity] = {}
    relationships: dict[tuple[str, str, str], MergedRelationship] = {}
    warnings: list[str] = []
    pending: list[tuple[Chunk, str, str, str, str]] = []

    for chunk, onto in results:
        for ent in onto.entities:
            name = ent.name.strip()
            if not name:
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
            merged.evidence.append(_evidence(chunk, ent.evidence))
        for rel in onto.relationships:
            pending.append((chunk, rel.source, rel.predicate, rel.target, rel.evidence))

    # Relationships are resolved after all entities are known, so order of chunks does not matter.
    for chunk, source, predicate, target, quote in pending:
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
        for key, end in zip(keys, raw_ends, strict=True):
            if key not in entities:
                entities[key] = MergedEntity(name=end, inferred=True)
        unnamed = [entities[k].name for k in keys if not _mentions(quote, entities[k])]
        if unnamed:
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
        merged_rel.evidence.append(_evidence(chunk, quote))

    all_evidence = [ev for e in entities.values() for ev in e.evidence]
    all_evidence += [ev for r in relationships.values() for ev in r.evidence]
    unverified = sum(1 for ev in all_evidence if not ev.verified)
    if unverified:
        warnings.append(f"{unverified} evidence quotes were not found in their chunk text")

    return MergedOntology(
        entities=sorted(entities.values(), key=lambda e: name_key(e.name)),
        relationships=sorted(relationships.values(), key=lambda r: (r.source, r.predicate, r.target)),
        warnings=warnings,
    )
