"""Merge entities that name the same concept, across chunks and documents.

Chunks and documents are extracted separately, so one concept can come out under two names
(`Proposal` and `MemoryProposal`). This pass runs on the merged ontology:

1. candidates: pairs that share a term, or where a name or term of one entity starts or ends
   with a name or term of the other (`제안` and `추론 제안`, `Project` and `MappedProject`);
2. check: for each pair the model answers same, broader, narrower or different, seeing both
   definitions and a quote of each. Only "same" merges.

The check is strict on purpose: a wrong merge loses a concept, a missed one only leaves a
duplicate. Asking the model to pick duplicates from the whole list was measured too: it cost
more time than the check and named none. The entity with more evidence keeps its name; the
other name and its terms become aliases. Relationships follow their entities. Every merge is recorded
in `warnings`.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import TYPE_CHECKING, Any

from .llm import JsonCompleter, ask_model
from .merge import SUPPORT_RANK, is_grounded, name_key
from .models import (
    MergedEntity,
    MergedOntology,
    MergedRelationship,
    PairVerdictList,
)

if TYPE_CHECKING:
    from .extract import ExtractionConfig

CANON_SYSTEM = """\
You are a domain ontology engineer. Entities were extracted separately from several documents \
of one company, so one domain concept may appear under two names. You decide which entities \
are the same concept. Two entities are the same only when one ontology class should stand for \
both. A part, a kind, a container, a tool or a neighbour of a concept is a different entity.
"""

CHECK_TASK = """\
For each numbered pair, decide how A relates to B:
- same: A and B are one concept; whatever is an A is a B and whatever is a B is an A. Only the \
wording or the document differs.
- broader: every B is an A, but A also covers things that are not B.
- narrower: every A is a B, but B also covers things that are not A; or A is a part of B.
- different: anything else.

{items}

Return exactly one verdict per number."""

MAX_CANDIDATES = 60
CHECK_BATCH = 10
# Shortest term, in letters after `name_key`, that may count as the start or end of another.
MIN_CONTAINED = 2


def _terms(entity: MergedEntity) -> set[str]:
    return {k for k in (name_key(t) for t in [entity.name, *entity.aliases]) if k}


def _contained(a: set[str], b: set[str]) -> bool:
    for x in a:
        for y in b:
            short, long = sorted((x, y), key=len)
            if len(short) >= MIN_CONTAINED and (long.startswith(short) or long.endswith(short)):
                return True
    return False


def lexical_candidates(entities: Sequence[MergedEntity]) -> list[tuple[str, str]]:
    """Pairs that share a term first, then pairs where one term starts or ends with another."""
    terms = [_terms(e) for e in entities]
    shared: list[tuple[str, str]] = []
    contained: list[tuple[str, str]] = []
    for i, a in enumerate(entities):
        for j in range(i + 1, len(entities)):
            pair = (a.name, entities[j].name)
            if terms[i] & terms[j]:
                shared.append(pair)
            elif _contained(terms[i], terms[j]):
                contained.append(pair)
    return shared + contained


def _line(entity: MergedEntity) -> str:
    terms = ", ".join(entity.aliases) or "-"
    return f"{entity.name} | {terms} | {entity.description or '-'}"


def _quote(entity: MergedEntity) -> str:
    return next((ev.quote for ev in entity.evidence if ev.quote), "")


def _check(
    pairs: Sequence[tuple[MergedEntity, MergedEntity]],
    client: JsonCompleter,
    options: dict[str, Any],
) -> list[str]:
    """One verdict per pair; "different" where the model gave none."""
    schema = PairVerdictList.model_json_schema()
    props = schema["$defs"]["PairVerdict"]["properties"]
    props["id"] = {**props["id"], "enum": list(range(1, len(pairs) + 1))}
    schema["properties"]["verdicts"].update(minItems=len(pairs), maxItems=len(pairs))
    items = "\n".join(
        f'{i}. A: {_line(a)} | quote: "{_quote(a)}"\n   B: {_line(b)} | quote: "{_quote(b)}"'
        for i, (a, b) in enumerate(pairs, 1)
    )
    messages = [
        {"role": "system", "content": CANON_SYSTEM},
        {"role": "user", "content": CHECK_TASK.format(items=items)},
    ]
    answer, _ = ask_model(client, messages, PairVerdictList, schema, **options)
    verdicts: dict[int, str] = {}
    for v in answer.verdicts:
        verdicts.setdefault(v.id, v.relation)
    return [verdicts.get(i, "different") for i in range(1, len(pairs) + 1)]


def apply_merges(onto: MergedOntology, same: Sequence[tuple[str, str]]) -> MergedOntology:
    """Merge each pair of entity names in `same` (transitively) and remap relationships."""
    parent = {e.name: e.name for e in onto.entities}

    def find(name: str) -> str:
        while parent[name] != name:
            parent[name] = parent[parent[name]]
            name = parent[name]
        return name

    by_name = {e.name: e for e in onto.entities}

    def weight(name: str) -> tuple[int, int, str]:
        entity = by_name[name]
        return (entity.inferred, -len(entity.evidence), name)

    for a, b in same:
        if a not in parent or b not in parent:
            continue
        keep, drop = sorted((find(a), find(b)), key=weight)
        if keep != drop:
            parent[drop] = keep

    warnings = list(onto.warnings)
    entities: dict[str, MergedEntity] = {}
    for ent in sorted(onto.entities, key=lambda e: (find(e.name) != e.name, e.name)):
        root = find(ent.name)
        if root == ent.name:
            entities[root] = ent.model_copy(deep=True)
            continue
        target = entities[root]
        warnings.append(f"merged entity {ent.name!r} into {root!r}: same concept")
        for alias in [ent.name, *ent.aliases]:
            if alias != target.name and alias not in target.aliases:
                target.aliases.append(alias)
        target.description = target.description or ent.description
        known = {name_key(p.name) for p in target.properties}
        target.properties += [p for p in ent.properties if name_key(p.name) not in known]
        target.evidence += ent.evidence
        target.inferred = target.inferred and ent.inferred

    relationships: dict[tuple[str, str, str], MergedRelationship] = {}
    for rel in onto.relationships:
        source, target_name = find(rel.source), find(rel.target)
        if source == target_name:
            warnings.append(
                f"dropped relationship {rel.source!r} -{rel.predicate}-> {rel.target!r}: "
                "both ends are the same entity after the merge"
            )
            continue
        key = (source, rel.predicate, target_name)
        merged = relationships.get(key)
        if merged is None:
            relationships[key] = rel.model_copy(
                update={"source": source, "target": target_name}, deep=True
            )
            continue
        merged.evidence += rel.evidence
        if SUPPORT_RANK[rel.support] > SUPPORT_RANK[merged.support]:
            merged.support = rel.support

    for merged in relationships.values():
        merged.grounded = is_grounded(merged, entities)

    return MergedOntology(
        entities=sorted(entities.values(), key=lambda e: name_key(e.name)),
        relationships=sorted(
            relationships.values(), key=lambda r: (r.source, r.predicate, r.target)
        ),
        warnings=warnings,
    )


def merge_same_concepts(
    onto: MergedOntology, client: JsonCompleter, config: ExtractionConfig
) -> MergedOntology:
    """Find entities that name the same concept and merge them.

    Raises `LlmError` when a check request fails; nothing is merged in that case.
    """
    options: dict[str, Any] = {
        "temperature": config.temperature,
        "max_tokens": config.max_tokens,
        "max_retries": config.max_retries,
    }
    by_name = {e.name: e for e in onto.entities}
    found = lexical_candidates(onto.entities)
    candidates = [(by_name[a], by_name[b]) for a, b in found[:MAX_CANDIDATES]]
    same: list[tuple[str, str]] = []
    for start in range(0, len(candidates), CHECK_BATCH):
        batch = candidates[start : start + CHECK_BATCH]
        verdicts = _check(batch, client, options)
        same += [(a.name, b.name) for (a, b), v in zip(batch, verdicts, strict=True) if v == "same"]
    merged = apply_merges(onto, same)
    if len(found) > MAX_CANDIDATES:
        merged.warnings.append(
            f"name merge: checked {MAX_CANDIDATES} of {len(found)} pairs with similar names"
        )
    return merged
