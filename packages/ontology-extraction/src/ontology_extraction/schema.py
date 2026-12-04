"""A fixed relation vocabulary, with optional entity kinds and domain/range limits.

Without a schema the predicate of a relationship is whatever verb the model writes, and nothing
can check it: fact-checkers found accepted relationships whose two ends were right and whose
predicate did not say what the sentence says. With a schema the predicate is one of a short list
of relation types, each with a definition. That makes two checks possible:

- predicate_rederived: shown the passage and the two entities, but neither the predicate nor
  the direction, the model picks the same relation type and the same subject (`recheck_predicates`).
- domain_range: the kinds of the two ends are among those the relation type allows. This runs
  in code; the kinds come from one classification request per batch of entities
  (`classify_kinds`). A relation type without domain or range allows every kind.

`CORE` is a general vocabulary for product and engineering documents. A JSON file with the same
fields replaces it (`load_schema`).
"""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import TYPE_CHECKING, Any

from pydantic import BaseModel, ValidationError, model_validator

from .llm import UNTRUSTED_NOTE, JsonCompleter, LlmError, ask_model, wrap_untrusted
from .merge import loose
from .models import MergedEntity, MergedOntology, MergedRelationship
from .recheck import DESCRIPTION_CHARS, NONE, passage_window

if TYPE_CHECKING:
    from .extract import ExtractionConfig

MAX_TOKENS = 200
KIND_BATCH = 12


class EntityKindDef(BaseModel):
    name: str
    definition: str


class RelationType(BaseModel):
    name: str
    definition: str
    # Kinds allowed for the source and for the target. Empty: any kind.
    domain: list[str] = []
    range: list[str] = []


class RelationSchema(BaseModel):
    kinds: list[EntityKindDef] = []
    relations: list[RelationType]

    @model_validator(mode="after")
    def _consistent(self) -> RelationSchema:
        names = [r.name for r in self.relations]
        if not names:
            raise ValueError("a schema needs at least one relation type")
        if len(set(names)) != len(names) or NONE in names:
            raise ValueError(f"relation names must be unique and not {NONE}")
        kinds = {k.name for k in self.kinds}
        if len(kinds) != len(self.kinds):
            raise ValueError("kind names must be unique")
        for rel in self.relations:
            unknown = (set(rel.domain) | set(rel.range)) - kinds
            if unknown:
                raise ValueError(f"relation {rel.name!r} names unknown kinds: {sorted(unknown)}")
        return self

    @property
    def names(self) -> list[str]:
        return [r.name for r in self.relations]

    def relation(self, name: str) -> RelationType | None:
        return next((r for r in self.relations if r.name == name), None)

    def lines(self) -> str:
        return "\n".join(f"- {r.name}: {r.definition}" for r in self.relations)

    def fingerprint(self) -> str:
        return self.model_dump_json()


_ACTIVE = ["actor", "component", "process"]

CORE = RelationSchema(
    kinds=[
        EntityKindDef(name="actor", definition="a person, role, team or outside party that acts"),
        EntityKindDef(
            name="component",
            definition="a part of the system that does work: a service, module, tool, command, "
            "job, model or interface",
        ),
        EntityKindDef(
            name="process",
            definition="something that happens over time: a procedure, step, run, check or event",
        ),
        EntityKindDef(
            name="data",
            definition="something that is stored, passed or read: a record, file, document, "
            "message, list, index, queue, log or result",
        ),
        EntityKindDef(
            name="rule",
            definition="something that constrains behaviour: a setting, option, limit, "
            "condition, policy, criterion, decision or requirement",
        ),
        EntityKindDef(
            name="idea", definition="an abstract notion, property, state or category"
        ),
    ],
    relations=[
        RelationType(
            name="isA", definition="the subject is one kind or special case of the object"
        ),
        RelationType(
            name="partOf",
            definition="the subject is a part, member, field, step or element of the object",
        ),
        RelationType(
            name="performs",
            definition="the subject carries out, runs or is responsible for the object, which "
            "is a process or task",
            domain=_ACTIVE, range=["process"],
        ),
        RelationType(
            name="uses",
            definition="the subject calls, reads, takes as input or depends on the object to "
            "do its own work; the object is not changed by it",
            domain=_ACTIVE,
        ),
        RelationType(
            name="produces",
            definition="the subject creates, writes, emits or returns the object as its output",
            domain=_ACTIVE,
        ),
        RelationType(
            name="modifies",
            definition="the subject changes, updates, moves, removes or deletes the object, "
            "which existed before",
            domain=_ACTIVE,
        ),
        RelationType(
            name="stores",
            definition="the subject holds, keeps or persists the object inside itself",
        ),
        RelationType(
            name="sendsTo",
            definition="the subject passes, delivers, injects or reports something to the "
            "object, which receives it",
            domain=_ACTIVE,
        ),
        RelationType(
            name="triggers",
            definition="the subject starts, schedules, invokes or causes the object to happen",
            range=["process", "component"],
        ),
        RelationType(
            name="controls",
            definition="the subject configures, limits, enables, blocks or decides how the "
            "object behaves",
        ),
        RelationType(
            name="checks",
            definition="the subject validates, verifies, tests, reviews, measures or judges "
            "the object",
            domain=_ACTIVE,
        ),
        RelationType(
            name="implements",
            definition="the subject realises or fulfils the object, which is an interface, "
            "requirement, decision or rule",
        ),
        RelationType(
            name="replaces", definition="the subject takes the place of the object"
        ),
        RelationType(
            name="precedes",
            definition="the subject happens or is done before the object, in a fixed order",
            domain=["process"], range=["process"],
        ),
        RelationType(
            name="describes",
            definition="the subject records, documents, identifies or refers to the object",
            domain=["data", "rule", "idea"],
        ),
    ],
)


def load_schema(source: str) -> RelationSchema:
    """`core` for the built-in vocabulary, otherwise the path of a JSON file.

    Raises `ValueError` when the file is missing or not a valid schema.
    """
    if source == "core":
        return CORE
    path = Path(source)
    try:
        return RelationSchema.model_validate(json.loads(path.read_text(encoding="utf-8")))
    except OSError as e:
        raise ValueError(f"cannot read schema {source}: {e}") from e
    except (json.JSONDecodeError, ValidationError) as e:
        raise ValueError(f"schema {source} is not valid: {e}") from e


# --- Entity kinds --------------------------------------------------------------------------

KIND_SYSTEM = """\
You classify the concepts of a domain ontology by what kind of thing each one is. Use only the \
definition given for each concept.
""" + UNTRUSTED_NOTE

KIND_TASK = """\
Kinds:
{kinds}

Concepts:
{entities}

Return exactly one kind per concept, using the names exactly as listed."""


class KindChoice(BaseModel):
    name: str
    kind: str


class KindList(BaseModel):
    kinds: list[KindChoice]


def _kind_schema(names: Sequence[str], kinds: Sequence[str]) -> dict[str, Any]:
    item = {
        "type": "object",
        "properties": {
            "name": {"type": "string", "enum": list(names)},
            "kind": {"type": "string", "enum": list(kinds)},
        },
        "required": ["name", "kind"],
        "additionalProperties": False,
    }
    return {
        "title": "KindList",
        "type": "object",
        "properties": {
            "kinds": {
                "type": "array", "items": item, "minItems": len(names), "maxItems": len(names)
            }
        },
        "required": ["kinds"],
        "additionalProperties": False,
    }


def _entity_line(entity: MergedEntity) -> str:
    terms = ", ".join(entity.aliases[:2])
    head = f"- {entity.name} ({terms})" if terms else f"- {entity.name}"
    return f"{head}: {entity.description[:DESCRIPTION_CHARS]}"


def classify_kinds(
    onto: MergedOntology, schema: RelationSchema, client: JsonCompleter, config: ExtractionConfig
) -> int:
    """Set `kind` on every entity, in place. Returns how many requests failed.

    Does nothing when the schema defines no kinds. An entity whose request failed keeps
    `kind=None`, and a domain or range limit then counts as not met for it.
    """
    if not schema.kinds:
        return 0
    kind_names = [k.name for k in schema.kinds]
    kind_lines = "\n".join(f"- {k.name}: {k.definition}" for k in schema.kinds)
    failed = 0
    for start in range(0, len(onto.entities), KIND_BATCH):
        batch = onto.entities[start : start + KIND_BATCH]
        names = [e.name for e in batch]
        task = KIND_TASK.format(
            kinds=kind_lines, entities="\n".join(_entity_line(e) for e in batch)
        )
        try:
            answer, _ = ask_model(
                client,
                [{"role": "system", "content": KIND_SYSTEM}, {"role": "user", "content": task}],
                KindList,
                _kind_schema(names, kind_names),
                temperature=config.temperature,
                max_tokens=config.max_tokens,
                max_retries=config.max_retries,
            )
        except LlmError as e:
            failed += 1
            onto.warnings.append(f"kind classification failed for {len(batch)} entities: {e}")
            continue
        chosen = {c.name: c.kind for c in answer.kinds if c.kind in kind_names}
        for entity in batch:
            entity.kind = chosen.get(entity.name)
    return failed


def fits_domain_range(
    rel: MergedRelationship, entities: Mapping[str, MergedEntity], schema: RelationSchema
) -> bool | None:
    """Whether the kinds of both ends are allowed for the predicate.

    None when the predicate is not a relation type of the schema.
    """
    relation = schema.relation(rel.predicate)
    if relation is None:
        return None
    for end, allowed in ((rel.source, relation.domain), (rel.target, relation.range)):
        if allowed and entities[end].kind not in allowed:
            return False
    return True


# --- Predicate check -----------------------------------------------------------------------

PREDICATE_SYSTEM = """\
You read one passage from a document and say how it relates two named concepts. Answer only \
from the passage.
""" + UNTRUSTED_NOTE

PREDICATE_TASK = """\
Passage:
{passage}

Two concepts:
{entities}

Relation types (subject, relation, object):
{relations}

Does the passage state a relation between these two concepts? Pick the one that is the subject \
and the relation type whose definition says what the passage says. The other concept is the \
object.
Answer {none} for both when the passage does not relate the two directly, or when no relation \
type fits."""


class PredicateChoice(BaseModel):
    subject: str
    relation: str


def _predicate_schema(ends: Sequence[str], relations: Sequence[str]) -> dict[str, Any]:
    return {
        "title": "PredicateChoice",
        "type": "object",
        "properties": {
            "subject": {"type": "string", "enum": [*ends, NONE]},
            "relation": {"type": "string", "enum": [*relations, NONE]},
        },
        "required": ["subject", "relation"],
        "additionalProperties": False,
    }


def rederive_predicate(
    rel: MergedRelationship,
    entities: Mapping[str, MergedEntity],
    texts: Mapping[str, str],
    schema: RelationSchema,
    client: JsonCompleter,
    config: ExtractionConfig,
) -> bool:
    """True when the model, not shown predicate or direction, picks the same of both.

    False without a request when the relationship has no quote found in the text or the
    passage does not mention both ends. Raises `LlmError` when the request fails.
    """
    evidence = next((ev for ev in rel.evidence if ev.verified), None)
    if evidence is None or schema.relation(rel.predicate) is None:
        return False
    passage = passage_window(texts.get(evidence.document, ""), evidence.quote, config.recheck_window)
    shown = loose(passage)
    ends = sorted((rel.source, rel.target))
    for end in ends:
        terms = {t for t in (loose(x) for x in [end, *entities[end].aliases]) if len(t) >= 2}
        if not any(term in shown for term in terms):
            return False
    task = PREDICATE_TASK.format(
        passage=wrap_untrusted(passage),
        entities="\n".join(_entity_line(entities[n]) for n in ends),
        relations=schema.lines(),
        none=NONE,
    )
    answer, _ = ask_model(
        client,
        [{"role": "system", "content": PREDICATE_SYSTEM}, {"role": "user", "content": task}],
        PredicateChoice,
        _predicate_schema(ends, schema.names),
        temperature=config.temperature,
        max_tokens=MAX_TOKENS,
        max_retries=config.max_retries,
    )
    return answer.subject == rel.source and answer.relation == rel.predicate


def recheck_predicates(
    onto: MergedOntology,
    texts: Mapping[str, str],
    schema: RelationSchema,
    client: JsonCompleter,
    config: ExtractionConfig,
) -> int:
    """Set `predicate_rederived` on every relationship, in place. Returns failed requests."""
    entities = {e.name: e for e in onto.entities}
    failed = 0
    for rel in onto.relationships:
        try:
            rel.predicate_rederived = rederive_predicate(
                rel, entities, texts, schema, client, config
            )
        except LlmError as e:
            rel.predicate_rederived = False
            failed += 1
            onto.warnings.append(
                f"predicate check failed for {rel.source} -{rel.predicate}-> {rel.target}: {e}"
            )
    return failed
