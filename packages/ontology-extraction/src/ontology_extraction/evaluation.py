"""Score an extracted ontology against a hand-made gold set.

Matching rules:
- An extracted entity matches a gold entity when its name or one of its aliases equals the gold
  id or a gold alias after `name_key` normalization. A second extracted entity matching the same
  gold entity is a duplicate (a failed merge) and lowers precision.
- An extracted relationship matches a gold relationship when both endpoints map to the gold
  endpoints in order. An endpoint maps through the extracted entity of that name, so any of its
  aliases can match (or in either order when `either_direction` is set). The predicate is not
  part of the match; agreement with the listed predicates is reported separately.
- Recall counts only `required` gold items. Precision counts every extracted item; an item that
  matches no gold item, required or not, is a false positive.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from pydantic import BaseModel

from .merge import name_key
from .models import MergedOntology

_NON_WORD = re.compile(r"[\W_]+")


class GoldEntity(BaseModel):
    id: str
    aliases: list[str] = []
    required: bool = True


class GoldRelationship(BaseModel):
    source: str
    target: str
    predicates: list[str] = []
    required: bool = True
    either_direction: bool = False
    evidence: str = ""


class GoldSet(BaseModel):
    """`document` names one file; `documents` names several extracted together as one corpus."""

    document: str = ""
    documents: list[str] = []
    notes: str = ""
    entities: list[GoldEntity]
    relationships: list[GoldRelationship]


@dataclass
class LoadedGold:
    path: Path
    gold: GoldSet
    document_paths: list[Path]
    texts: list[str]

    @property
    def text(self) -> str:
        return "\n\n".join(self.texts)


def load_gold(path: Path) -> LoadedGold:
    gold = GoldSet.model_validate_json(path.read_text(encoding="utf-8"))
    seen: dict[str, str] = {}
    for ent in gold.entities:
        for label in [ent.id, *ent.aliases]:
            key = name_key(label)
            if key in seen and seen[key] != ent.id:
                raise ValueError(f"{path.name}: {label!r} is used by {seen[key]} and {ent.id}")
            seen[key] = ent.id
    ids = {e.id for e in gold.entities}
    for rel in gold.relationships:
        for end in (rel.source, rel.target):
            if end not in ids:
                raise ValueError(f"{path.name}: relationship endpoint {end!r} is not a gold entity")
    names = gold.documents or [gold.document]
    if not all(names) or (gold.document and gold.documents):
        raise ValueError(f"{path.name}: set exactly one of document or documents")
    doc_paths = [(path.parent / name).resolve() for name in names]
    return LoadedGold(path, gold, doc_paths, [p.read_text(encoding="utf-8") for p in doc_paths])


def _loose(text: str) -> str:
    return _NON_WORD.sub("", text).casefold()


def _ratio(num: int, den: int) -> float:
    return num / den if den else 0.0


@dataclass
class DocScore:
    document: str
    entities_extracted: int = 0
    entities_matched: int = 0
    entities_duplicate: int = 0
    required_entities: int = 0
    required_entities_found: int = 0
    relationships_extracted: int = 0
    relationships_matched: int = 0
    relationships_duplicate: int = 0
    required_relationships: int = 0
    required_relationships_found: int = 0
    predicate_agreement: int = 0
    evidence_total: int = 0
    evidence_in_text: int = 0
    seconds: float = 0.0
    missed_entities: list[str] = field(default_factory=list)
    extra_entities: list[str] = field(default_factory=list)
    missed_relationships: list[str] = field(default_factory=list)
    extra_relationships: list[str] = field(default_factory=list)

    @property
    def entity_precision(self) -> float:
        return _ratio(self.entities_matched, self.entities_extracted)

    @property
    def entity_recall(self) -> float:
        return _ratio(self.required_entities_found, self.required_entities)

    @property
    def relationship_precision(self) -> float:
        return _ratio(self.relationships_matched, self.relationships_extracted)

    @property
    def relationship_recall(self) -> float:
        return _ratio(self.required_relationships_found, self.required_relationships)

    @property
    def evidence_rate(self) -> float:
        return _ratio(self.evidence_in_text, self.evidence_total)

    def metrics(self) -> dict[str, float]:
        return {
            "entity_precision": self.entity_precision,
            "entity_recall": self.entity_recall,
            "relationship_precision": self.relationship_precision,
            "relationship_recall": self.relationship_recall,
            "evidence_rate": self.evidence_rate,
            "seconds": self.seconds,
        }


def score(onto: MergedOntology, loaded: LoadedGold) -> DocScore:
    gold = loaded.gold
    result = DocScore(document=loaded.path.stem)
    lookup = {name_key(label): e.id for e in gold.entities for label in [e.id, *e.aliases]}

    def gold_id(*labels: str) -> str | None:
        for label in labels:
            hit = lookup.get(name_key(label))
            if hit:
                return hit
        return None

    # Entities
    matched_entities: set[str] = set()
    entity_gold: dict[str, str | None] = {}
    for ent in onto.entities:
        result.entities_extracted += 1
        gid = gold_id(ent.name, *ent.aliases)
        entity_gold[name_key(ent.name)] = gid
        if gid is None:
            result.extra_entities.append(ent.name)
        elif gid in matched_entities:
            result.entities_duplicate += 1
            result.extra_entities.append(f"{ent.name} (duplicate of {gid})")
        else:
            matched_entities.add(gid)
            result.entities_matched += 1
    required_ids = [e.id for e in gold.entities if e.required]
    result.required_entities = len(required_ids)
    result.required_entities_found = sum(1 for i in required_ids if i in matched_entities)
    result.missed_entities = [i for i in required_ids if i not in matched_entities]

    # Relationships
    matched_rels: set[int] = set()
    for rel in onto.relationships:
        result.relationships_extracted += 1
        label = f"{rel.source} -{rel.predicate}-> {rel.target}"
        src, tgt = (
            entity_gold.get(name_key(end)) or gold_id(end) for end in (rel.source, rel.target)
        )
        index = None
        if src and tgt:
            for i, g in enumerate(gold.relationships):
                forward = (g.source, g.target) == (src, tgt)
                backward = g.either_direction and (g.target, g.source) == (src, tgt)
                if forward or backward:
                    index = i
                    break
        if index is None:
            result.extra_relationships.append(label)
        elif index in matched_rels:
            result.relationships_duplicate += 1
        else:
            matched_rels.add(index)
            result.relationships_matched += 1
            accepted = {name_key(p) for p in gold.relationships[index].predicates}
            if name_key(rel.predicate) in accepted:
                result.predicate_agreement += 1
    # A duplicate relationship (same pair, another predicate) is neither right nor wrong.
    result.relationships_extracted -= result.relationships_duplicate
    required_rels = [i for i, g in enumerate(gold.relationships) if g.required]
    result.required_relationships = len(required_rels)
    result.required_relationships_found = sum(1 for i in required_rels if i in matched_rels)
    result.missed_relationships = [
        f"{gold.relationships[i].source} - {gold.relationships[i].target}"
        for i in required_rels
        if i not in matched_rels
    ]

    # Evidence quotes, ignoring whitespace and markdown punctuation
    text = _loose(loaded.text)
    quotes = [ev.quote for e in onto.entities for ev in e.evidence]
    quotes += [ev.quote for r in onto.relationships for ev in r.evidence]
    result.evidence_total = len(quotes)
    result.evidence_in_text = sum(1 for q in quotes if _loose(q) and _loose(q) in text)
    return result


def summarize(runs: list[DocScore]) -> dict[str, dict[str, float]]:
    """Mean, min, and max of each metric across runs of one document."""
    out: dict[str, dict[str, float]] = {}
    for key in runs[0].metrics():
        values = [r.metrics()[key] for r in runs]
        out[key] = {"mean": sum(values) / len(values), "min": min(values), "max": max(values)}
    return out


# --- Fact audit: how often an accepted item is wrong -------------------------------------

ENTITY_OK = {"correct"}
RELATIONSHIP_OK = {"true_stated", "true_implied"}


class FactEntity(BaseModel):
    name: str
    verdict: str
    note: str = ""


class FactRelationship(BaseModel):
    source: str
    predicate: str
    target: str
    verdict: str
    note: str = ""


class FactSet(BaseModel):
    """A reviewer's verdict on every item once extracted from one document.

    Unlike a gold set it does not say what should be found, only whether what was found is
    true. An item extracted later that has no verdict here is counted as unjudged.
    """

    document: str
    notes: str = ""
    entities: list[FactEntity]
    relationships: list[FactRelationship]


@dataclass
class Tally:
    """Counts for the accepted items or the review items of one kind."""

    total: int = 0
    wrong: int = 0
    unjudged: int = 0

    @property
    def error_rate(self) -> float:
        return _ratio(self.wrong, self.total - self.unjudged)


@dataclass
class FactAudit:
    document: str
    accepted_entities: Tally = field(default_factory=Tally)
    review_entities: Tally = field(default_factory=Tally)
    accepted_relationships: Tally = field(default_factory=Tally)
    review_relationships: Tally = field(default_factory=Tally)
    wrong_accepted: list[str] = field(default_factory=list)


def load_facts(path: Path) -> tuple[FactSet, Path, str]:
    facts = FactSet.model_validate_json(path.read_text(encoding="utf-8"))
    doc_path = (path.parent / facts.document).resolve()
    return facts, doc_path, doc_path.read_text(encoding="utf-8")


def audit(onto: MergedOntology, facts: FactSet, name: str = "") -> FactAudit:
    """Compare each extracted item's decision with the reviewer's verdict on it.

    The headline number is `accepted_*.error_rate`: of the items the pipeline accepted and a
    reviewer judged, the share that is wrong.
    """
    result = FactAudit(document=name)
    entity_verdicts = {name_key(e.name): e.verdict for e in facts.entities}
    relationship_verdicts = {
        (name_key(r.source), name_key(r.predicate), name_key(r.target)): r.verdict
        for r in facts.relationships
    }

    def count(tally: Tally, verdict: str | None, ok: set[str], label: str, accepted: bool) -> None:
        tally.total += 1
        if verdict is None:
            tally.unjudged += 1
        elif verdict not in ok:
            tally.wrong += 1
            if accepted:
                result.wrong_accepted.append(f"{label} ({verdict})")

    for ent in onto.entities:
        accepted = ent.decision == "accepted"
        tally = result.accepted_entities if accepted else result.review_entities
        count(tally, entity_verdicts.get(name_key(ent.name)), ENTITY_OK, ent.name, accepted)
    for rel in onto.relationships:
        accepted = rel.decision == "accepted"
        tally = result.accepted_relationships if accepted else result.review_relationships
        key = (name_key(rel.source), name_key(rel.predicate), name_key(rel.target))
        label = f"{rel.source} -{rel.predicate}-> {rel.target}"
        count(tally, relationship_verdicts.get(key), RELATIONSHIP_OK, label, accepted)
    return result
