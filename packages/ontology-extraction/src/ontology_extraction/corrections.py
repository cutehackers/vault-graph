"""Corrections a person made to an extracted ontology, and how they are applied.

A correction is one line of `corrections.jsonl`. It names its target by content: an entity by
one of its names, a relationship by its two ends, its name, and its factuality. So the same
file applies to a later extraction of the documents and to another model's output of them.

Applying the corrections to what a model extracted gives the ontology as far as a person has
checked it. How each correction met the model's output also says where the model was right
or wrong (`judge`).
"""

from __future__ import annotations

import uuid
from collections.abc import Sequence
from datetime import datetime
from pathlib import Path
from typing import Literal

from pydantic import BaseModel, Field, model_validator

from . import files
from .merge import name_key
from .models import Evidence, MergedEntity, MergedOntology, MergedRelationship
from .typed import kinds_fit

Action = Literal[
    "set_kind",  # entity, value: the kind it should have
    "rename",  # entity, value: the name it should have
    "merge",  # entity is the same thing as the entity named by value; value's name stays
    "reject_entity",  # entity is not an entity
    "confirm_relation",  # relation is right
    "reject_relation",  # relation is wrong
    "change_relation",  # relation should read as `to`
    "add_relation",  # relation is missing; `quote` is the sentence that states it, if picked
]
_NEEDS: dict[str, tuple[str, ...]] = {
    "set_kind": ("entity", "value"),
    "rename": ("entity", "value"),
    "merge": ("entity", "value"),
    "reject_entity": ("entity",),
    "confirm_relation": ("relation",),
    "reject_relation": ("relation",),
    "change_relation": ("relation", "to"),
    "add_relation": ("relation",),
}

# How a correction met an ontology. "applied": it changed something. "already": the ontology
# already read the way the person wants. "absent": what it names is not there.
Outcome = Literal["applied", "already", "absent"]


class Triple(BaseModel):
    source: str = Field(min_length=1)
    predicate: str = Field(min_length=1)
    target: str = Field(min_length=1)
    factuality: str | None = None


class Correction(BaseModel):
    id: str = ""
    time: str = ""
    action: Action
    entity: str | None = None
    value: str | None = None
    relation: Triple | None = None
    to: Triple | None = None
    quote: Evidence | None = None

    @model_validator(mode="after")
    def _has_what_the_action_needs(self) -> Correction:
        missing = [name for name in _NEEDS[self.action] if not getattr(self, name)]
        if missing:
            raise ValueError(f"{self.action} needs {', '.join(missing)}")
        return self


# --- The file ------------------------------------------------------------------------------


def load(path: Path) -> list[Correction]:
    if not path.exists():
        return []
    lines = path.read_text(encoding="utf-8").splitlines()
    made = [Correction.model_validate_json(line) for line in lines if line.strip()]
    # A line written by hand may have no id. Outcomes are kept by id, so each needs its own.
    return [c if c.id else c.model_copy(update={"id": f"line-{n}"}) for n, c in enumerate(made, 1)]


def _write(path: Path, corrections: Sequence[Correction]) -> None:
    text = "".join(c.model_dump_json(exclude_none=True) + "\n" for c in corrections)
    files.write_text(path, text)


def append(path: Path, correction: Correction) -> Correction:
    """Add a correction to the file. Returns it with its id and time filled in.

    A kind chosen again for the same entity takes the place of the earlier choice. Otherwise a
    person who picked a wrong kind and then the model's own kind would leave two corrections
    that both count against the model.
    """
    saved = correction.model_copy(
        update={
            "id": uuid.uuid4().hex[:12],
            "time": datetime.now().astimezone().isoformat(timespec="seconds"),
        }
    )
    earlier = [c for c in load(path) if not _same_kind_choice(c, saved)]
    _write(path, [*earlier, saved])
    return saved


def _same_kind_choice(a: Correction, b: Correction) -> bool:
    both = a.action == b.action == "set_kind"
    return both and name_key(a.entity or "") == name_key(b.entity or "")


def needed_by(
    onto: MergedOntology, corrections: Sequence[Correction], correction_id: str
) -> list[Correction]:
    """The corrections that find their target only because of the given one: for example a
    relationship confirmed under the name an earlier correction gave its entity. Taking the
    earlier one back would leave these pointing at nothing."""
    _, with_it = apply(onto, corrections)
    _, without_it = apply(onto, [c for c in corrections if c.id != correction_id])
    return [
        c for c in corrections
        if c.id != correction_id and with_it[c.id] != "absent" and without_it[c.id] == "absent"
    ]


def remove(path: Path, correction_id: str) -> bool:
    """Take a correction back. Returns False when the file has no such correction."""
    before = load(path)
    after = [c for c in before if c.id != correction_id]
    if len(after) == len(before):
        return False
    _write(path, after)
    return True


# --- Applying ------------------------------------------------------------------------------


class _Editor:
    """Applies corrections, in order, to a copy of an ontology."""

    def __init__(self, onto: MergedOntology) -> None:
        self.onto = onto.model_copy(deep=True)

    def run(self, c: Correction) -> Outcome:
        outcome: Outcome = getattr(self, f"_{c.action}")(c)
        return outcome

    # Lookups

    def _entity(self, name: str | None) -> MergedEntity | None:
        key = name_key(name or "")
        for entity in self.onto.entities:
            if key in {name_key(n) for n in (entity.name, *entity.aliases)}:
                return entity
        return None

    def _ends(self, triple: Triple) -> tuple[MergedEntity, MergedEntity] | None:
        source, target = self._entity(triple.source), self._entity(triple.target)
        return (source, target) if source and target else None

    def _relation(self, triple: Triple) -> MergedRelationship | None:
        ends = self._ends(triple)
        if ends is None:
            return None
        wanted = (ends[0].name, triple.predicate, ends[1].name, triple.factuality)
        for r in self.onto.relationships:
            if (r.source, r.predicate, r.target, r.factuality) == wanted:
                return r
        return None

    def _relations_of(self, entity: MergedEntity) -> list[MergedRelationship]:
        return [r for r in self.onto.relationships if entity.name in (r.source, r.target)]

    # Entities

    def _set_kind(self, c: Correction) -> Outcome:
        entity = self._entity(c.entity)
        if entity is None:
            return "absent"
        if entity.kind == c.value:
            return "already"
        entity.kind = c.value
        entity.corrected = "changed"
        self._recheck_kinds(entity)
        return "applied"

    def _recheck_kinds(self, entity: MergedEntity) -> None:
        """A relationship that failed only because of the old kind may pass now, and back."""
        kinds = {e.name: e.kind for e in self.onto.entities}
        for r in self._relations_of(entity):
            if "kinds_fit" not in r.checks or r.corrected:
                continue
            r.checks["kinds_fit"] = kinds_fit(r.predicate, kinds.get(r.source), kinds.get(r.target))
            r.decision = "accepted" if all(r.checks.values()) else "review"

    def _rename(self, c: Correction) -> Outcome:
        entity = self._entity(c.entity)
        if entity is None or c.value is None:
            return "absent"
        if entity.name == c.value:
            return "already"
        other = self._entity(c.value)
        if other is not None and other is not entity:
            self._fold(entity, other)
            return "applied"
        old = entity.name
        entity.aliases = [a for a in entity.aliases if a != c.value] + [old]
        entity.name = c.value
        entity.corrected = "changed"
        self._repoint(old, c.value)
        return "applied"

    def _merge(self, c: Correction) -> Outcome:
        entity, into = self._entity(c.entity), self._entity(c.value)
        if entity is None or into is None:
            return "absent"
        if entity is into:
            return "already"
        self._fold(entity, into)
        return "applied"

    def _fold(self, entity: MergedEntity, into: MergedEntity) -> None:
        """Make `entity` part of `into`: its names become aliases and its relationships move."""
        for name in (entity.name, *entity.aliases):
            if name != into.name and name not in into.aliases:
                into.aliases.append(name)
        into.evidence += entity.evidence
        into.corrected = "changed"
        self.onto.entities.remove(entity)
        self._repoint(entity.name, into.name)
        self._recheck_kinds(into)  # the relationships that moved now have an end of its kind

    def _repoint(self, old: str, new: str) -> None:
        """Move relationships from one entity name to another, then tidy what that leaves."""
        kept: dict[tuple[str, str, str, str | None], MergedRelationship] = {}
        for r in self.onto.relationships:
            r.source = new if r.source == old else r.source
            r.target = new if r.target == old else r.target
            if r.source == r.target:
                continue  # both ends became the same entity
            key = (r.source, r.predicate, r.target, r.factuality)
            if key in kept:
                self._absorb(kept[key], r)
            else:
                kept[key] = r
        self.onto.relationships = list(kept.values())

    @staticmethod
    def _absorb(kept: MergedRelationship, same: MergedRelationship) -> None:
        """Two lines that now say the same thing become one."""
        kept.evidence += same.evidence
        kept.corrected = kept.corrected or same.corrected
        if same.decision == "accepted":
            kept.decision = "accepted"

    def _reject_entity(self, c: Correction) -> Outcome:
        entity = self._entity(c.entity)
        if entity is None:
            return "absent"
        gone = self._relations_of(entity)
        self.onto.relationships = [r for r in self.onto.relationships if r not in gone]
        self.onto.entities.remove(entity)
        return "applied"

    # Relationships

    @staticmethod
    def _confirm(relation: MergedRelationship) -> None:
        relation.decision = "accepted"
        relation.corrected = relation.corrected or "confirmed"

    def _confirm_relation(self, c: Correction) -> Outcome:
        relation = self._relation(c.relation) if c.relation else None
        if relation is None:
            return "absent"
        self._confirm(relation)
        return "applied"

    def _reject_relation(self, c: Correction) -> Outcome:
        relation = self._relation(c.relation) if c.relation else None
        if relation is None:
            return "absent"
        self.onto.relationships.remove(relation)
        return "applied"

    def _change_relation(self, c: Correction) -> Outcome:
        ends = self._ends(c.to) if c.to else None
        if c.relation is None or c.to is None or ends is None or ends[0] is ends[1]:
            return "absent"
        wrong, right = self._relation(c.relation), self._relation(c.to)
        if wrong is None:
            if right is None:
                return "absent"
            self._confirm(right)
            return "already"
        if right is not None and right is not wrong:
            self.onto.relationships.remove(wrong)
            self._absorb(right, wrong)
            self._confirm(right)
            return "applied"
        wrong.source, wrong.target = ends[0].name, ends[1].name
        wrong.predicate, wrong.factuality = c.to.predicate, c.to.factuality
        wrong.decision, wrong.corrected = "accepted", "changed"
        return "applied"

    def _add_relation(self, c: Correction) -> Outcome:
        ends = self._ends(c.relation) if c.relation else None
        if c.relation is None or ends is None or ends[0] is ends[1]:
            return "absent"
        there = self._relation(c.relation)
        if there is not None:
            self._confirm(there)
            return "already"
        self.onto.relationships.append(
            MergedRelationship(
                source=ends[0].name,
                predicate=c.relation.predicate,
                target=ends[1].name,
                factuality=c.relation.factuality,
                evidence=[c.quote] if c.quote else [],
                decision="accepted",
                corrected="added",
            )
        )
        return "applied"


def apply(
    onto: MergedOntology, corrections: Sequence[Correction]
) -> tuple[MergedOntology, dict[str, Outcome]]:
    """The ontology with the corrections applied in order, and how each one met it.

    `onto` is left as it is. A later correction sees what the earlier ones did, so one that
    names an entity by its corrected name still finds it.
    """
    editor = _Editor(onto)
    outcomes = {c.id: editor.run(c) for c in corrections}
    return editor.onto, outcomes


# --- What the corrections say about a model ------------------------------------------------

Verdict = Literal["right", "wrong", "missed"]

# (action, outcome) -> what it says about the model whose output the correction was applied to.
# Pairs that are not listed say nothing: for example a rejected line the model never wrote.
_VERDICTS: dict[tuple[str, Outcome], Verdict] = {
    ("set_kind", "applied"): "wrong",
    ("set_kind", "already"): "right",
    ("merge", "applied"): "wrong",
    ("merge", "already"): "right",
    ("reject_entity", "applied"): "wrong",
    ("confirm_relation", "applied"): "right",
    ("confirm_relation", "absent"): "missed",
    ("reject_relation", "applied"): "wrong",
    ("change_relation", "applied"): "wrong",
    ("change_relation", "already"): "right",
    ("change_relation", "absent"): "missed",
    ("add_relation", "applied"): "missed",
    ("add_relation", "already"): "right",
    ("add_relation", "absent"): "missed",
}


def judge(
    corrections: Sequence[Correction], outcomes: dict[str, Outcome]
) -> dict[str, dict[str, int]]:
    """Count where the corrections found a model's output right, wrong, or missing a line.

    Returns {"entities": {...}, "relations": {...}}, each with right, wrong and missed.
    """
    tally = {
        "entities": {"right": 0, "wrong": 0, "missed": 0},
        "relations": {"right": 0, "wrong": 0, "missed": 0},
    }
    for c in corrections:
        verdict = _VERDICTS.get((c.action, outcomes[c.id]))
        if verdict is not None:
            tally["relations" if c.action.endswith("_relation") else "entities"][verdict] += 1
    return tally
