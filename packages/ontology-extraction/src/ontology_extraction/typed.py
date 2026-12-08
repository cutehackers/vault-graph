"""The typed pipeline: entities with a kind, relations from a fixed list, each with a factuality.

It reads a document passage by passage. A passage is a chunk of at most `max_chars`, cut into
numbered sentences. Each passage goes through four stages, and every stage can be swapped
through `TypedConfig`:

1. find entities          `entity_finder`: "llm" (default) or "gliner"
2. trim the surfaces      `trim`: "none" (default) or "kiwi" (cuts Korean particles and endings)
3. find related pairs     `relation_passes`: 2 (default) asks for pairs first
4. name each relation     ... then names one pair at a time; 1 asks for everything at once

A surface is text copied from the passage. Surfaces that are not in the passage are dropped in
code. A relation cites the number of the sentence that states it, so its evidence is that
sentence as it stands in the document.

The relation list, the kinds, and the prompts follow `eval/gold/guideline.md`. The measurements
that led to the defaults are in `eval/results/history.jsonl`.
"""

from __future__ import annotations

import hashlib
import json
import os
import sys
import time
from collections import Counter
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Literal

from pydantic import BaseModel, ValidationError

from .boundary import trim_span
from .chunking import Chunk, SourceDocument, split_document, split_passages
from .llm import (
    UNTRUSTED_NOTE,
    JsonCompleter,
    LlmError,
    LlmTruncated,
    ask_model,
    wrap_untrusted,
)
from .merge import loose, name_key
from .models import (
    ChunkFailure,
    Evidence,
    ExtractionReport,
    MergedEntity,
    MergedOntology,
    MergedRelationship,
)

KINDS = ["사람", "조직", "장소", "사물", "활동", "규범", "개념", "모름"]


def is_typed(onto: MergedOntology) -> bool:
    """Whether an ontology came from this pipeline: its relationships carry a factuality, or
    (when it has none) its entities carry one of the kinds."""
    return any(r.factuality for r in onto.relationships) or any(
        e.kind in KINDS for e in onto.entities
    )
UNKNOWN_KIND = "모름"
NOT_IN_LIST = "notInList"
NONE = "none"
Factuality = Literal["asserted", "negated", "conditional", "planned", "reported"]
FACTUALITY: tuple[Factuality, ...] = ("asserted", "negated", "conditional", "planned", "reported")

RELATIONS = {
    "isA": "A is a kind or an instance of B (A is the narrower one)",
    "partOf": "A is a component, stage, or sub-area of B, or A is held inside B",
    "memberOf": "person or organisation A is a member of organisation B",
    "alsoKnownAs": "the passage says A and B are two names of the same thing",
    "similarTo": "the passage says A resembles B",
    "contrastsWith": "A and B are opposed or set against each other",
    "hasAttribute": "B is a named attribute, setting, or feature of A",
    "familyOf": "A is a family member of B",
    "locatedIn": "A is physically at place B",
    "occursIn": "activity or event A happens within period, event, or setting B",
    "connectsTo": "A is linked to B by a network, line, passage, or interface",
    "interactsWith": "A and B act on each other or communicate",
    "creates": "A makes, invents, founds, publishes, or outputs B",
    "uses": "A uses B as a means, material, or tool",
    "carriesOut": "person or organisation A performs or runs activity B",
    "participatesIn": "person or organisation A takes part in activity B",
    "provides": "A gives, supplies, or grants B (A is the giver, B is what is given)",
    "targets": "policy, service, activity, organisation, or attack A is aimed at, benefits, or helps B",
    "aimsTo": "A is designed or done to reach state or outcome B",
    "regulates": "A manages, controls, limits, or governs B",
    "compliesWith": "A follows or satisfies rule, standard, or condition B",
    "violates": "A breaks or infringes rule, right, or constraint B",
    "removes": "A abolishes, deletes, dissolves, or ends B",
    "owns": "A is the owner of B",
    "hasRightTo": "person or organisation A legally holds or enjoys right or benefit B",
    "defines": "rule, concept, or document A fixes the meaning and scope of B",
    "describes": "document or work A covers, depicts, or shows B",
    "causes": "A is the cause and B is the result",
    "affects": "A increases, decreases, promotes, or weakens B",
    "prevents": "A stops B from happening or forbids it",
    "requires": "A cannot hold without B",
    "indicates": "A is a signal, indicator, or measure of B",
    "exceeds": "A goes beyond number, standard, or limit B",
    "basedOn": "A comes from B or takes B as its basis",
    "replaces": "A took over the place of B",
    "precedes": "A comes before B in a procedure or in time",
}

_PEOPLE = frozenset({"사람", "조직"})
_CONTENT = frozenset({"규범", "개념", "사물"})
# Kinds each end of a relation may have. A relation missing here accepts every kind.
# None accepts every kind for that end. 모름 fits everywhere.
KIND_LIMITS: dict[str, tuple[frozenset[str] | None, frozenset[str] | None]] = {
    "memberOf": (_PEOPLE, frozenset({"조직"})),
    "familyOf": (frozenset({"사람"}), frozenset({"사람"})),
    "locatedIn": (None, frozenset({"장소"})),
    "carriesOut": (_PEOPLE, frozenset({"활동"})),
    "participatesIn": (_PEOPLE, frozenset({"활동"})),
    "owns": (_PEOPLE, None),
    "hasRightTo": (_PEOPLE, None),
    "violates": (None, frozenset({"규범", "개념"})),
    "defines": (_CONTENT, None),
    "describes": (_CONTENT, None),
}

ENTITY_SYSTEM = """You extract entities from one passage of a Korean, English, or mixed document.

An entity is something the passage says something about: a named individual thing or a general concept.
Not entities: pronouns and demonstratives, quantities and dates, a whole situation referred to by a sentence, phrases that only modify.

Surface rules:
- Copy the surface exactly as written in the passage. Do not translate or normalise it.
- Remove Korean particles and endings (길드는 -> 길드, API를 -> API).
- Remove honorifics and titles attached to a name (Owner Fuad -> Fuad). A title that alone refers to a person is an entity.
- Keep modifiers that are part of the name (AI 기반 자동검사시스템). Drop evaluative words.
- Give only the longest name. Do not also list a shorter name inside it unless the passage talks about it separately.
- Names written side by side with parentheses, like 하베스트(Harvest), are one entity. List each name as a separate surface of that entity.
- One entity per referent. If the passage uses several names for it, list all of them as surfaces.
- An English name followed by a Korean noun for its type (rect 요소) is one surface.
- Each item of an enumeration is its own entity.
- Skip code blocks. A code name mentioned in a sentence can be an entity.

Kinds (choose one, use the Korean label):
- 사람: a person by name or title, or an unorganised group of people
- 조직: company, agency, association, ministry, team
- 장소: region, city, country, building, landform
- 사물: something people made: product, system, software component, work, document
- 활동: something that happens: event, process, procedure, project
- 규범: law, clause, institution, policy, standard, right
- 개념: any other abstract thing: theory, category, state, property, indicator, substance, natural object
- 모름: the passage does not let you decide

List every entity in the passage. Do not add anything that is not in the passage.""" + UNTRUSTED_NOTE

_FACTUALITY_NOTE = (
    "factuality: asserted (stated as fact), negated (the passage says it is not so; write the "
    "relation in positive form), conditional (holds only under a condition), planned (future, "
    "possible, or guessed), reported (someone else's claim)"
)

RELATION_SYSTEM = (
    """You extract relations between the listed entities of one passage of a Korean, English, or mixed document.

Write each relation as A, relation, B. A is the subject and B is the object. Keep the direction of the definition even when the sentence is passive.

Relations:
"""
    + "\n".join(f"- {name}: {meaning}" for name, meaning in RELATIONS.items())
    + f"""
- {NOT_IN_LIST}: the passage states a relation between A and B but none of the above fits

Rules:
- Use only what the passage says. Do not add relations from general knowledge.
- Use only the listed entities, by their number. Skip a relation if one of its ends is not listed.
- Before writing a relation, read its definition with A and B filled in. If it reads wrong, swap A and B or choose another relation.
- A word in the sentence that looks like a relation name is not enough. The verb must link A and B.
- If no definition fits, use {NOT_IN_LIST}. Do not force the nearest relation.
- When two relations seem to fit, choose the narrower one.
- If the passage states no relation between two entities, write nothing for them.

For each relation also give:
- sentence: the number of the sentence that states it (1 for S1)
- {_FACTUALITY_NOTE}"""
    + UNTRUSTED_NOTE
)

PAIRS_SYSTEM = """You read one passage of a Korean, English, or mixed document and a numbered list of its entities.

List every pair of listed entities that the passage directly relates to each other: one is a kind, part, member, name, attribute, place, cause, basis, means, target, or rule of the other, or one acts on the other.

Rules:
- Use only what the passage says. Two entities that only appear in the same sentence are not a pair.
- Give each pair once. The order of the two numbers does not matter.
- sentence is the number of the sentence that states the relation (1 for S1).""" + UNTRUSTED_NOTE

NAME_SYSTEM = f"""You name the relation between two entities of one passage of a Korean, English, or mixed document.

Write the relation as A, relation, B. A is the subject and B is the object. Keep the direction of the definition even when the sentence is passive.

Rules:
- Use only what the passage says. Do not add relations from general knowledge.
- Read the definition with A and B filled in. If it reads wrong, swap A and B or choose another relation.
- A word in the sentence that looks like a relation name is not enough. The verb must link A and B.
- When two relations seem to fit, choose the narrower one.
- If the passage states a relation but no definition fits, use {NOT_IN_LIST}. Do not force the nearest relation.
- If the passage states no relation between the two, use {NONE}.

{_FACTUALITY_NOTE}{UNTRUSTED_NOTE}"""

# GLiNER takes label names in English. Each maps to one kind.
GLINER_LABELS = {
    "person": "사람",
    "organization": "조직",
    "location": "장소",
    "product, system, software component or document": "사물",
    "event, activity, process or project": "활동",
    "law, policy, standard or right": "규범",
    "concept, term, property or substance": "개념",
}


@dataclass(frozen=True)
class TypedConfig:
    # A passage is a chunk of at most this many characters. The defaults were measured on
    # passages of three to five sentences.
    max_chars: int = 1500
    entity_finder: Literal["llm", "gliner"] = "llm"
    gliner_model: str = "urchade/gliner_multi-v2.1"
    gliner_threshold: float = 0.1
    trim: Literal["none", "kiwi"] = "none"
    relation_passes: Literal[1, 2] = 2
    # Most pairs named per passage with two passes.
    pair_limit: int = 60
    temperature: float = 0.0
    entity_max_tokens: int = 2000
    relation_max_tokens: int = 2500
    max_retries: int = 2
    verbose: bool = False

    def fingerprint(self) -> str:
        """Short hash of everything that shapes a passage result: prompts, lists, and settings."""
        parts = [
            ENTITY_SYSTEM, RELATION_SYSTEM, PAIRS_SYSTEM, NAME_SYSTEM,
            json.dumps({k: [sorted(x) if x else None for x in v] for k, v in KIND_LIMITS.items()}),
            self.entity_finder, self.gliner_model, str(self.gliner_threshold), self.trim,
            str(self.relation_passes), str(self.pair_limit), str(self.temperature),
            str(self.entity_max_tokens), str(self.relation_max_tokens),
        ]
        return hashlib.sha256("\0".join(parts).encode("utf-8")).hexdigest()[:10]


# --- What the model returns ----------------------------------------------------------------


class FoundEntity(BaseModel):
    surfaces: list[str]
    kind: str


class FoundEntityList(BaseModel):
    entities: list[FoundEntity]


class FoundRelation(BaseModel):
    a: str
    relation: str
    b: str
    sentence: int
    factuality: Factuality


class FoundRelationList(BaseModel):
    relations: list[FoundRelation]


class FoundPair(BaseModel):
    a: str
    b: str
    sentence: int


class FoundPairList(BaseModel):
    pairs: list[FoundPair]


class NamedRelation(BaseModel):
    a: str
    relation: str
    b: str
    factuality: Factuality


class PassageResult(BaseModel):
    """One passage's result. This is the cached unit."""

    sentences: list[str]
    entities: list[FoundEntity]
    relations: list[FoundRelation]
    warnings: list[str] = []


_ENTITY_SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "entities": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "surfaces": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                    "kind": {"type": "string", "enum": KINDS},
                },
                "required": ["surfaces", "kind"],
                "additionalProperties": False,
            },
        }
    },
    "required": ["entities"],
    "additionalProperties": False,
}


def _list_schema(key: str, properties: dict[str, Any]) -> dict[str, Any]:
    return {
        "type": "object",
        "properties": {
            key: {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": properties,
                    "required": list(properties),
                    "additionalProperties": False,
                },
            }
        },
        "required": [key],
        "additionalProperties": False,
    }


def relation_schema(ids: Sequence[str]) -> dict[str, Any]:
    return _list_schema(
        "relations",
        {
            "a": {"type": "string", "enum": list(ids)},
            "relation": {"type": "string", "enum": [*RELATIONS, NOT_IN_LIST]},
            "b": {"type": "string", "enum": list(ids)},
            "sentence": {"type": "integer"},
            "factuality": {"type": "string", "enum": list(FACTUALITY)},
        },
    )


def pairs_schema(ids: Sequence[str]) -> dict[str, Any]:
    return _list_schema(
        "pairs",
        {
            "a": {"type": "string", "enum": list(ids)},
            "b": {"type": "string", "enum": list(ids)},
            "sentence": {"type": "integer"},
        },
    )


def name_schema(x: str, y: str, names: Sequence[str]) -> dict[str, Any]:
    properties = {
        "a": {"type": "string", "enum": [x, y]},
        "relation": {"type": "string", "enum": [*names, NOT_IN_LIST, NONE]},
        "b": {"type": "string", "enum": [x, y]},
        "factuality": {"type": "string", "enum": list(FACTUALITY)},
    }
    return {
        "type": "object",
        "properties": properties,
        "required": list(properties),
        "additionalProperties": False,
    }


# --- Kind limits ---------------------------------------------------------------------------


def _fits(kind: str | None, allowed: frozenset[str] | None) -> bool:
    return allowed is None or kind is None or kind == UNKNOWN_KIND or kind in allowed


def kinds_fit(relation: str, kind_a: str | None, kind_b: str | None) -> bool:
    """Whether the kinds of A and B are among those the relation allows, in this direction."""
    a, b = KIND_LIMITS.get(relation, (None, None))
    return _fits(kind_a, a) and _fits(kind_b, b)


def candidates(kind_x: str, kind_y: str) -> list[str]:
    """Relation names whose kind limits accept the pair in at least one direction."""
    return [
        name for name in RELATIONS
        if kinds_fit(name, kind_x, kind_y) or kinds_fit(name, kind_y, kind_x)
    ]


# --- Stage 1 and 2: entities ---------------------------------------------------------------

# Where downloaded model files are kept, next to the GGUF files llama-server reads.
MODELS_DIR = Path(os.environ.get("ONTO_MODELS_DIR", "~/llm/models")).expanduser()

_gliner_models: dict[str, Any] = {}


def _gliner(name: str) -> Any:
    if name not in _gliner_models:
        # GLiNER also fetches the model it is built on, through the same library. The folder
        # has to be named before that library is first loaded, or it uses its own default.
        os.environ.setdefault("HF_HUB_CACHE", str(MODELS_DIR))
        try:
            from gliner import GLiNER
        except ImportError as e:  # pragma: no cover - depends on the environment
            raise RuntimeError(
                "the gliner entity finder needs GLiNER: "
                "pip install 'nolemy-ontology-extraction[gliner]'"
            ) from e
        _gliner_models[name] = GLiNER.from_pretrained(name, cache_dir=MODELS_DIR)
    return _gliner_models[name]


def _spans(text: str, surface: str) -> list[tuple[int, int]]:
    """Every place `surface` stands in `text`, ignoring case."""
    found, low, needle = [], text.casefold(), surface.casefold()
    if len(low) != len(text) or not needle:
        return []
    start = low.find(needle)
    while start >= 0:
        found.append((start, start + len(needle)))
        start = low.find(needle, start + 1)
    return found


def _trimmed(text: str, surface: str) -> str:
    """The surface with Korean particles and endings cut, read in the context of the passage."""
    spans = _spans(text, surface)
    if not spans:
        return surface
    start, end = trim_span(text, *spans[0])
    return text[start:end] or surface


def _ask[Answer: BaseModel](
    client: JsonCompleter,
    system: str,
    user: str,
    model: type[Answer],
    schema: dict[str, Any],
    config: TypedConfig,
    max_tokens: int,
) -> tuple[Answer, bool]:
    """One model call with the run's settings. Returns the answer and whether it was cut off."""
    return ask_model(
        client,
        [{"role": "system", "content": system}, {"role": "user", "content": user}],
        model,
        schema,
        temperature=config.temperature,
        max_tokens=max_tokens,
        max_retries=config.max_retries,
    )


def _entities_from_gliner(text: str, config: TypedConfig) -> list[FoundEntity]:
    spans = _gliner(config.gliner_model).predict_entities(
        text, list(GLINER_LABELS), threshold=config.gliner_threshold
    )
    return [FoundEntity(surfaces=[s["text"]], kind=GLINER_LABELS[s["label"]]) for s in spans]


OnCut = Literal["keep", "raise"]  # keep the complete items, or raise LlmTruncated


def _entities_from_llm(
    client: JsonCompleter | None, text: str, config: TypedConfig, on_cut: OnCut
) -> list[FoundEntity]:
    if client is None:
        raise ValueError("the llm entity finder needs a client")
    answer, cut = _ask(
        client, ENTITY_SYSTEM, wrap_untrusted(text), FoundEntityList, _ENTITY_SCHEMA, config,
        config.entity_max_tokens,
    )
    if cut and on_cut == "raise":
        raise LlmTruncated("entity answer was cut off")
    return answer.entities


def _surfaces_in_text(
    found: Sequence[FoundEntity], text: str, config: TypedConfig
) -> list[FoundEntity]:
    """Trim the surfaces if asked, then keep each surface once and only if the text has it."""
    text_key = loose(text)
    kept: list[FoundEntity] = []
    seen: set[str] = set()
    for entity in found:
        surfaces: list[str] = []
        for raw in entity.surfaces:
            surface = _trimmed(text, raw.strip()) if config.trim == "kiwi" else raw.strip()
            key = loose(surface)
            if key and key in text_key and key not in seen:
                seen.add(key)
                surfaces.append(surface)
        if surfaces:
            kept.append(FoundEntity(surfaces=surfaces, kind=entity.kind))
    return kept


def find_entities(
    client: JsonCompleter | None,
    text: str,
    config: TypedConfig = TypedConfig(),
    *,
    on_cut: OnCut = "keep",
) -> list[FoundEntity]:
    """Entities of one passage. Surfaces that are not in the passage are dropped.

    `client` may be None when `entity_finder` is "gliner". With `on_cut="raise"` an answer
    that hit the token limit raises `LlmTruncated` instead of keeping its complete items.
    """
    if config.entity_finder == "gliner":
        found = _entities_from_gliner(text, config)
    else:
        found = _entities_from_llm(client, text, config, on_cut)
    return _surfaces_in_text(found, text, config)


# --- Stage 3 and 4: relations --------------------------------------------------------------


def numbered(sentences: Sequence[str]) -> str:
    return "\n".join(f"S{i}. {s}" for i, s in enumerate(sentences, 1))


def entity_listing(entities: Mapping[str, FoundEntity]) -> str:
    return "\n".join(
        f"{number}: {' / '.join(e.surfaces)} ({e.kind})" for number, e in entities.items()
    )


_NAME_MAX_TOKENS = 200  # one relation line


def _relations_in_one_call(
    client: JsonCompleter,
    user: str,
    ids: Sequence[str],
    config: TypedConfig,
    warnings: list[str],
    on_cut: OnCut,
) -> list[FoundRelation]:
    answer, cut = _ask(
        client, RELATION_SYSTEM, user, FoundRelationList, relation_schema(ids), config,
        config.relation_max_tokens,
    )
    if cut:
        if on_cut == "raise":
            raise LlmTruncated("relation answer was cut off")
        warnings.append("relation answer was cut off; kept the complete lines")
    return answer.relations


def _pairs_to_name(
    pairs: Sequence[FoundPair], config: TypedConfig, warnings: list[str]
) -> list[FoundPair]:
    """Each unordered pair once, up to `pair_limit`."""
    kept: list[FoundPair] = []
    asked: set[frozenset[str]] = set()
    for pair in pairs:
        key = frozenset((pair.a, pair.b))
        if len(key) < 2 or key in asked:
            continue
        if len(kept) >= config.pair_limit:
            warnings.append(f"more than {config.pair_limit} pairs; the rest were not named")
            break
        asked.add(key)
        kept.append(pair)
    return kept


def _name_pair(
    client: JsonCompleter,
    passage: str,
    pair: FoundPair,
    entities: Mapping[str, FoundEntity],
    config: TypedConfig,
) -> FoundRelation | None:
    """Ask which relation holds for one pair. None when the model says there is none."""
    names = candidates(entities[pair.a].kind, entities[pair.b].kind)
    two = entity_listing({n: entities[n] for n in (pair.a, pair.b)})
    definitions = "\n".join(f"- {n}: {RELATIONS[n]}" for n in names)
    user = (
        f"Passage:\n{wrap_untrusted(passage)}\n\nThe two entities:\n{two}\n\n"
        f"Relations:\n{definitions}"
    )
    named, _ = _ask(
        client, NAME_SYSTEM, user, NamedRelation, name_schema(pair.a, pair.b, names), config,
        _NAME_MAX_TOKENS,
    )
    if named.relation == NONE:
        return None
    return FoundRelation(**named.model_dump(), sentence=pair.sentence)


def _relations_in_two_passes(
    client: JsonCompleter,
    passage: str,
    user: str,
    entities: Mapping[str, FoundEntity],
    config: TypedConfig,
    warnings: list[str],
    on_cut: OnCut,
) -> list[FoundRelation]:
    """Find the related pairs first, then name each pair with its own call."""
    answer, cut = _ask(
        client, PAIRS_SYSTEM, user, FoundPairList, pairs_schema(list(entities)), config,
        config.relation_max_tokens,
    )
    if cut:
        if on_cut == "raise":
            raise LlmTruncated("pair answer was cut off")
        warnings.append("pair answer was cut off; kept the complete pairs")
    relations: list[FoundRelation] = []
    for pair in _pairs_to_name(answer.pairs, config, warnings):
        try:
            relation = _name_pair(client, passage, pair, entities, config)
        except LlmError as e:
            warnings.append(f"pair {pair.a}-{pair.b} was not named: {e}")
            continue
        if relation is not None:
            relations.append(relation)
    return relations


def _valid_once(
    relations: Sequence[FoundRelation], entities: Mapping[str, FoundEntity]
) -> list[FoundRelation]:
    """Drop self-relations, unknown entity numbers, and repeated triples."""
    kept: list[FoundRelation] = []
    seen: set[tuple[str, str, str]] = set()
    for r in relations:
        triple = (r.a, r.relation, r.b)
        if r.a != r.b and r.a in entities and r.b in entities and triple not in seen:
            seen.add(triple)
            kept.append(r)
    return kept


def find_relations(
    client: JsonCompleter,
    passage: str,
    entities: Mapping[str, FoundEntity],
    config: TypedConfig = TypedConfig(),
    *,
    on_cut: OnCut = "keep",
) -> tuple[list[FoundRelation], list[str]]:
    """Relations between the numbered entities of one passage, and warnings.

    `passage` is the numbered sentences (`numbered`). The keys of `entities` are their numbers.
    With `on_cut="raise"` a list answer that hit the token limit raises `LlmTruncated`.
    """
    if len(entities) < 2:
        return [], []
    warnings: list[str] = []
    user = f"Passage:\n{wrap_untrusted(passage)}\n\nEntities:\n{entity_listing(entities)}"
    if config.relation_passes == 1:
        relations = _relations_in_one_call(
            client, user, list(entities), config, warnings, on_cut
        )
    else:
        relations = _relations_in_two_passes(
            client, passage, user, entities, config, warnings, on_cut
        )
    return _valid_once(relations, entities), warnings


# --- One passage ---------------------------------------------------------------------------


_RELATIONS_FAILED = "relations failed"  # run_typed reads this warning to report the passage


def entity_ids(entities: Sequence[FoundEntity]) -> dict[str, FoundEntity]:
    return {f"E{i}": e for i, e in enumerate(entities, 1)}


_SPLIT_WARNING = "an answer was cut off; the passage was split in half and each half extracted"


def _joined(first: PassageResult, second: PassageResult) -> PassageResult:
    """Two halves as one passage result. The second half's numbers move past the first's."""
    entity_shift, sentence_shift = len(first.entities), len(first.sentences)

    def moved(number: str) -> str:
        return f"E{int(number[1:]) + entity_shift}"

    relations = [
        r.model_copy(
            update={"a": moved(r.a), "b": moved(r.b), "sentence": r.sentence + sentence_shift}
        )
        for r in second.relations
    ]
    warnings = list(dict.fromkeys([_SPLIT_WARNING, *first.warnings, *second.warnings]))
    return PassageResult(
        sentences=[*first.sentences, *second.sentences],
        entities=[*first.entities, *second.entities],
        relations=[*first.relations, *relations],
        warnings=warnings,
    )


def _extract_sentences(
    client: JsonCompleter, sentences: Sequence[str], config: TypedConfig
) -> PassageResult:
    """The four stages on some sentences. A cut-off answer halves the sentences and tries again.

    A single sentence cannot be halved, so there the complete items of a cut-off answer are kept.
    Relations between an entity of one half and an entity of the other are not found.
    """
    on_cut: OnCut = "raise" if len(sentences) > 1 else "keep"
    try:
        entities = find_entities(client, " ".join(sentences), config, on_cut=on_cut)
        try:
            relations, warnings = find_relations(
                client, numbered(sentences), entity_ids(entities), config, on_cut=on_cut
            )
        except LlmTruncated:
            if on_cut == "raise":
                raise
            relations, warnings = [], [f"{_RELATIONS_FAILED}: relation answer was cut off"]
        except LlmError as e:
            relations, warnings = [], [f"{_RELATIONS_FAILED}: {e}"]
    except LlmTruncated:
        if on_cut == "keep":
            raise
        middle = len(sentences) // 2
        return _joined(
            _extract_sentences(client, sentences[:middle], config),
            _extract_sentences(client, sentences[middle:], config),
        )
    return PassageResult(
        sentences=list(sentences), entities=entities, relations=relations, warnings=warnings
    )


def extract_passage(
    client: JsonCompleter, text: str, config: TypedConfig = TypedConfig()
) -> PassageResult:
    """Run the four stages on one passage. A failed relation stage keeps the entities.

    When an answer hits the token limit, the passage is split in half and each half is
    extracted on its own (`_extract_sentences`).
    """
    sentences = split_passages(text)
    if not sentences:
        return PassageResult(sentences=[], entities=[], relations=[])
    return _extract_sentences(client, sentences, config)


# --- Merge ---------------------------------------------------------------------------------


def _mentions(sentence: str, entity: FoundEntity) -> bool:
    key = loose(sentence)
    return any(loose(s) in key for s in entity.surfaces if loose(s))


def _evidence(chunk: Chunk, quote: str) -> Evidence:
    return Evidence(document=chunk.doc_id, chunk=chunk.index, quote=quote, verified=True)


class _Merger:
    """Collects passage results into one ontology. See `merge_passages`."""

    def __init__(self) -> None:
        self.entities: list[MergedEntity] = []
        self.kind_votes: list[Counter[str]] = []  # parallel to `entities`
        self.by_surface: dict[str, int] = {}  # name key of a surface -> position in `entities`
        self.relations: dict[tuple[str, str, str, str], MergedRelationship] = {}
        self.warnings: list[str] = []

    def add(self, chunk: Chunk, result: PassageResult) -> None:
        where = f"{chunk.doc_id}#{chunk.index}"
        self.warnings += [f"{where}: {w}" for w in result.warnings]
        found = entity_ids(result.entities)
        merged = {number: self._add_entity(chunk, result, e) for number, e in found.items()}
        for relation in result.relations:
            self._add_relation(chunk, result, relation, found, merged)

    def _add_entity(self, chunk: Chunk, result: PassageResult, found: FoundEntity) -> MergedEntity:
        keys = [name_key(s) for s in found.surfaces]
        at = next((self.by_surface[k] for k in keys if k in self.by_surface), None)
        if at is None:
            at = len(self.entities)
            self.entities.append(
                MergedEntity(name=found.surfaces[0], checks={"surface_found": True})
            )
            self.kind_votes.append(Counter())
        entity = self.entities[at]
        for surface, key in zip(found.surfaces, keys, strict=True):
            self.by_surface.setdefault(key, at)
            if surface != entity.name and surface not in entity.aliases:
                entity.aliases.append(surface)
        self.kind_votes[at][found.kind] += 1
        quote = next((s for s in result.sentences if _mentions(s, found)), None)
        if quote is not None:
            entity.evidence.append(_evidence(chunk, quote))
        return entity

    def _add_relation(
        self,
        chunk: Chunk,
        result: PassageResult,
        r: FoundRelation,
        found: Mapping[str, FoundEntity],
        merged: Mapping[str, MergedEntity],
    ) -> None:
        a, b = merged[r.a], merged[r.b]
        if a is b:
            return
        inside = 1 <= r.sentence <= len(result.sentences)
        quote = result.sentences[r.sentence - 1] if inside else ""
        checks = {
            "named": r.relation != NOT_IN_LIST,
            "asserted": r.factuality == "asserted",
            "sentence_names_both_ends": bool(quote)
            and _mentions(quote, found[r.a])
            and _mentions(quote, found[r.b]),
            "kinds_fit": kinds_fit(r.relation, found[r.a].kind, found[r.b].kind),
        }
        key = (a.name, r.relation, b.name, r.factuality)
        relation = self.relations.get(key)
        if relation is None:
            relation = self.relations[key] = MergedRelationship(
                source=a.name, predicate=r.relation, target=b.name,
                factuality=r.factuality, checks=checks,
            )
        else:
            # One occurrence that passes a check is enough.
            relation.checks = {k: relation.checks[k] or v for k, v in checks.items()}
        if quote:
            relation.evidence.append(_evidence(chunk, quote))

    def finish(self) -> MergedOntology:
        for entity, votes in zip(self.entities, self.kind_votes, strict=True):
            entity.kind = votes.most_common(1)[0][0]
            entity.decision = "accepted"
        relations = list(self.relations.values())
        for relation in relations:
            relation.decision = "accepted" if all(relation.checks.values()) else "review"
        return MergedOntology(
            entities=self.entities, relationships=relations, warnings=self.warnings
        )


def merge_passages(results: Sequence[tuple[Chunk, PassageResult]]) -> MergedOntology:
    """Combine passage results. Entities that share a surface become one entity.

    The first surface seen is the name and the others are aliases. The kind is the one most
    passages gave. A relation is kept once per (source, relation, target, factuality) and
    collects the sentences that state it.
    """
    merger = _Merger()
    for chunk, result in results:
        merger.add(chunk, result)
    return merger.finish()


# --- Whole run -----------------------------------------------------------------------------


class PassageCache:
    """Stores each passage result as JSON, keyed by the text, the model, and the settings."""

    def __init__(self, directory: Path, model: str, config: TypedConfig) -> None:
        self.directory = directory
        self._prefix = f"{model}\0{config.fingerprint()}\0"
        directory.mkdir(parents=True, exist_ok=True)

    def _path(self, text: str) -> Path:
        digest = hashlib.sha256((self._prefix + text).encode("utf-8")).hexdigest()
        return self.directory / f"{digest}.json"

    def get(self, text: str) -> PassageResult | None:
        path = self._path(text)
        if not path.exists():
            return None
        try:
            return PassageResult.model_validate_json(path.read_text(encoding="utf-8"))
        except ValidationError:
            return None

    def put(self, text: str, result: PassageResult) -> None:
        self._path(text).write_text(result.model_dump_json(indent=2), encoding="utf-8")


def _stderr(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


def _usage(client: JsonCompleter) -> tuple[int, int, int]:
    """Calls, prompt tokens, and completion tokens so far. Zeros if the client does not count."""
    usage = getattr(client, "usage", None)
    if usage is None:
        return 0, 0, 0
    return usage.calls, usage.prompt_tokens, usage.completion_tokens


def run_typed(
    documents: Sequence[SourceDocument],
    client: JsonCompleter,
    config: TypedConfig = TypedConfig(),
    cache: PassageCache | None = None,
    progress: Callable[[str], None] = _stderr,
) -> ExtractionReport:
    """Extract every passage of the documents and merge the results.

    A passage whose relation stage failed keeps its entities, is reported as a partial
    failure, and is not cached, so the next run tries it again.
    """
    started = time.monotonic()
    before = _usage(client)
    chunks = [c for doc in documents for c in split_document(doc, config.max_chars)]
    results: list[tuple[Chunk, PassageResult]] = []
    failures: list[ChunkFailure] = []
    cached = 0
    for i, chunk in enumerate(chunks, 1):
        label = f"[{i}/{len(chunks)}] {chunk.doc_id}#{chunk.index}"
        result = cache.get(chunk.text) if cache is not None else None
        if result is not None:
            cached += 1
            progress(f"{label} cached")
            results.append((chunk, result))
            continue
        try:
            result = extract_passage(client, chunk.text, config)
        except LlmError as e:
            failures.append(ChunkFailure(document=chunk.doc_id, chunk=chunk.index, error=str(e)))
            progress(f"{label} failed: {e}")
            continue
        failed = next((w for w in result.warnings if w.startswith(_RELATIONS_FAILED)), None)
        if failed is not None:
            failures.append(
                ChunkFailure(
                    document=chunk.doc_id, chunk=chunk.index, error=failed,
                    stage="relations", partial=True,
                )
            )
        elif cache is not None:
            cache.put(chunk.text, result)
        progress(f"{label} {len(result.entities)} entities, {len(result.relations)} relations")
        results.append((chunk, result))
    onto = merge_passages(results)
    calls, prompt_tokens, completion_tokens = (
        now - then for now, then in zip(_usage(client), before, strict=True)
    )
    return ExtractionReport(
        model=client.model,
        prompt_version=f"typed-{config.fingerprint()}",
        documents=len(documents),
        chunks_total=len(chunks),
        chunks_cached=cached,
        failures=failures,
        seconds=round(time.monotonic() - started, 1),
        llm_calls=calls,
        prompt_tokens=prompt_tokens,
        completion_tokens=completion_tokens,
        entities_accepted=sum(e.decision == "accepted" for e in onto.entities),
        relationships_accepted=sum(r.decision == "accepted" for r in onto.relationships),
        ontology=onto,
    )
