"""Staged extraction per chunk, with schema-constrained output, retries, and a cache.

For each chunk the model is asked several times, always after the same prefix (system prompt
and document) so llama-server reuses its prompt cache:

1. entities: concepts with their wording in the text, definition, properties and a quote;
2. gleaning: concepts the first answer missed, given that answer (`glean_passes` times, at
   most `glean_limit` new entities each, enforced by the schema's `maxItems`). Entities whose
   term the document mentions fewer than `min_mentions` times are then dropped without a
   model call;
3. entity review: each entity is classified; only domain concepts are kept;
4. relationships: asked for `relation_batch` source entities at a time. `source` and `target`
   are constrained by a JSON Schema `enum`, so the model cannot invent or misspell an end, and
   `maxItems` bounds each answer so one entity cannot fill the response. With
   `relation_glean_passes` further requests ask for relationships the batches missed (off by
   default: measured, it traded 14 points of precision for 5 of recall);
5. relationship check: the model says whether the text states each relationship. Unsupported
   ones are dropped; the verdict of the others is saved as `support`;
6. evidence search: for a relationship whose quote does not name both ends, passages that do
   are found in code and the model picks the one that states it, if any.

After merging, `reliability.decide` marks every item "accepted" or "review" from checks that
run in code.

A response cut off by `max_tokens` is not thrown away: its complete items are used and the
cut is reported as a warning. A failure after stage 1 keeps what was extracted so far and is
reported as a partial failure.

A document no longer than `max_chars` is one chunk. A longer one is split by headings; when it
still fits in `context_chars`, every request carries the whole document and asks the model to
extract only from one section.
"""

from __future__ import annotations

import copy
import hashlib
import json
import sys
import threading
import time
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, Literal

from pydantic import BaseModel, ValidationError

from .canonicalize import merge_same_concepts
from .chunking import Chunk, SourceDocument, split_document, split_in_half, split_passages
from .confirm import confirm_relationships
from .llm import (
    UNTRUSTED_NOTE,
    JsonCompleter,
    LlmError,
    LlmTruncated,
    ask_model,
    wrap_untrusted,
)
from .merge import DanglingPolicy, EndpointCheck, UnverifiedPolicy, loose, merge, name_key
from .models import (
    ChunkFailure,
    ChunkRelationship,
    DomainOntology,
    Entity,
    EntityList,
    EntityReviewList,
    ExtractionReport,
    PairRelationshipList,
    PassageChoice,
    RelationshipList,
    VerdictList,
)
from .recheck import recheck_relationships
from .reliability import decide
from .schema import RelationSchema, classify_kinds, recheck_predicates

PROMPT_VERSION = "4"

SYSTEM_PROMPT = """\
You are a domain ontology engineer. You read company documentation (PRD, wiki, meeting notes, \
technical specs) and extract the business ontology it describes. The work happens in steps; \
each request says which step to do.

Entities:
- An entity is a domain concept at class level: a thing, role, record, process, component or \
queue the domain talks about, such as Order, Customer, RefundRequest, ReviewQueue.
- Do not extract individual records, people's names, dates, rooms, UI elements, file paths, \
commands, ticket keys or metric names.
- name: keep the language of the document; do not translate. Use PascalCase for English names.
- label: the term exactly as the text writes it.
- description: one sentence that defines the concept, in the language of the document.
- properties: attributes the text names or clearly implies, with lowerCamelCase English names.
- One concept is one entity. Do not list the same concept under two names.

Relationships:
- Extract only relationships the text states directly.
- source and target are two different entities. Never relate an entity to itself.
- An attribute such as a date, status, amount, count or flag is a property, not a relationship.
- Do not use generic predicates such as has, contains, displays or relatedTo unless the text \
itself states that. Prefer the verb the text uses, in lowerCamelCase.

Evidence:
- evidence is a short quote copied exactly from the text, without markdown symbols. Do not \
reword it and do not replace its subject.
- An entity's evidence is the sentence or clause that best shows what the concept is, never \
the bare term on its own.
- A relationship's evidence must be a sentence that mentions both of its entities.
- If the text contains no domain knowledge, return an empty list.
""" + UNTRUSTED_NOTE

ENTITY_TASK = """\
Step 1 - entities. List every domain entity in the {scope}. For each, give evidence, name, \
label, description and properties. Do not list relationships yet."""

GLEAN_TASK = """\
Step 2 - missed entities. These entities were already extracted from the {scope}:
{known}

Read the {scope} again. List at most {limit} domain entities that are missing from that list: \
roles, components, queues, records or processes that the text treats as things in their own \
right and that take part in what the domain does. The rules for entities still apply: no file \
paths, commands, flags, configuration keys, function or tool names, metrics, or values. Do not \
repeat or rename an entity above. Return an empty list if none are missing."""

REVIEW_TASK = """\
Step 3 - review entities. Classify each entity below by what it is in the {scope}:
- concept: a domain concept at class level that the domain works with: a thing, role, record, \
process, component, queue or stored state. A lock, log, schedule, adapter, tool, record or \
settings object is a concept even when the text names the file, command or class that \
implements it.
- instance: one specific individual, a person's name, or a single named example of a concept.
- artifact: nothing more than a file name, path, command line, flag, configuration key or code \
identifier, mentioned in passing and playing no part of its own in the domain.
- attribute: a single value that belongs to another entity: a status, reason, date, amount, \
count or metric. A check, rule or step the domain performs is a concept, not an attribute.
- meta: about the document or how it was written, not about the domain: an author, a reviewer \
or discussion participant, a section, a decision or requirement number.

{known}

Return exactly one review per entity, using the names exactly as listed. Say what the entity \
is and does in the domain (role) before you classify it."""

RELATIONSHIP_TASK = """\
Step 4 - relationships. The entities are:
{known}

List the relationships that the {scope} states whose source is one of: {sources}.
The target can be any entity in the list. Use the entity names exactly as listed. List a pair \
of entities at most once and at most {limit} relationships in total. Return an empty list if \
the text states none."""

RELATION_GLEAN_TASK = """\
Step 4b - missed relationships. The entities are:
{known}

These relationships were already extracted from the {scope}:
{found}

Read the {scope} again. List at most {limit} relationships between the entities that the text \
states and that are missing from that list: who creates, reads, writes, starts, blocks, \
contains or decides what. Do not repeat a pair of entities already listed, in either \
direction. Return an empty list if none are missing."""

PAIR_TASK = """\
Step 4 - relationships. Each numbered item below is a pair of entities with the passages of \
the {scope} that mention both. Decide for each pair whether one of its passages states a \
relationship between the two.

- If one does, give the number of that passage and write the relationship as source, \
predicate, target: source is the entity that acts, owns, contains, creates or decides; target \
is the entity it does that to. predicate is the verb the passage uses, in lowerCamelCase, read \
from source to target.
- If none does, give passage 0. That is the answer when the passages only mention both, when \
the relationship is really between other entities, or when one of the two is only an \
attribute or a location in that sentence.
- Use the rest of the document only to understand who or what a passage is talking about.

{items}

Return exactly one answer per pair number. source and target are the two entities of that \
pair, written exactly as listed."""

VERIFY_TASK = """\
Step 5 - check relationships. The entities are:
{known}

For each numbered relationship, decide what the {scope} says:
- stated: a sentence says this relationship between these two entities, in this direction.
- implied: no single sentence says it, but it clearly follows from what the text says.
- unsupported: the text does not say it, says it in the other direction, or the two entities \
only appear near each other. Also unsupported: the sentence is really about another entity of \
the list with a similar name or term. Read the definitions before you decide.

{items}

Return exactly one verdict per number."""

ANCHOR_SYSTEM = """\
You check one claim at a time against numbered sentences copied from a document. You are \
strict.
""" + UNTRUSTED_NOTE

ANCHOR_TASK = """\
Entities:
- {source}: {source_definition}
- {target}: {target_definition}

Claim: {source} {predicate} {target}

Sentences that mention both:
{items}

Which sentence, read by itself, states the claim (the first entity does that to the second)? \
Answer its number, or 0 when none does: when they only mention both, say it the other way \
round, or say it about something else."""

ProgressFn = Callable[[str], None]
RelationMode = Literal["sentence", "document"]

# Longest evidence passage kept; a table row can be far longer than a sentence.
MAX_EVIDENCE_CHARS = 300

# Tokens kept free in the context window for the system prompt, the task text and the lists of
# entities and relationships that later stages add after the document.
PROMPT_OVERHEAD_TOKENS = 4000
# Lower bound of characters per token. Korean text measured about 2.2, English about 4.
MIN_CHARS_PER_TOKEN = 1.5


@dataclass(frozen=True)
class ExtractionConfig:
    max_chars: int = 30000
    context_chars: int = 80000
    glean_passes: int = 2
    glean_limit: int = 10
    # An entity is kept when its name or its term occurs this often in the document. Short
    # documents need fewer: see `mention_threshold`. 0 turns the filter off.
    min_mentions: int = 3
    review_entities: bool = True
    review_batch: int = 30
    # "document": the model lists relationships from the whole text, `relation_batch` source
    # entities at a time. "sentence": relationships are asked only for entity pairs that occur
    # together in one passage, and that passage is the evidence. Measured on the evaluation
    # set, "sentence" removed direction errors but was not more precise and found fewer.
    relation_mode: RelationMode = "document"
    pair_batch: int = 10
    pair_passages: int = 3
    pair_limit: int = 200
    relation_batch: int = 8
    relation_limit: int = 20
    # Extra requests asking for relationships the batches missed.
    relation_glean_passes: int = 0
    verify_relationships: bool = True
    verify_batch: int = 20
    # For a relationship whose quote does not name both ends in full, look for a passage that
    # does and ask whether it states the relationship; if so that passage becomes the quote.
    reanchor: bool = True
    anchor_passages: int = 4
    drop_implied: bool = False
    canonicalize: bool = True
    recheck: bool = True
    recheck_window: int = 1
    # Ask strictly, once more, about every relationship that passed the other checks.
    confirm: bool = True
    # Fixed relation vocabulary. None: the predicate is the verb the model writes.
    schema: RelationSchema | None = None
    temperature: float = 0.0
    max_tokens: int = 4096
    max_retries: int = 2
    concurrency: int = 1
    known_entities_limit: int = 80
    dangling: DanglingPolicy = "create"
    endpoint_check: EndpointCheck = "off"
    unverified: UnverifiedPolicy = "keep"
    # Report every finished stage of a chunk, not only the chunk.
    verbose: bool = False
    # Context window of the server in tokens. When set, chunk sizes are lowered to fit it.
    context_tokens: int | None = None

    def char_budget(self) -> int | None:
        """Most document characters one request can carry, or None when the window is unknown."""
        if self.context_tokens is None:
            return None
        room = self.context_tokens - self.max_tokens - PROMPT_OVERHEAD_TOKENS
        if room < 500:
            raise ValueError(
                f"context window of {self.context_tokens} tokens is too small for "
                f"max_tokens={self.max_tokens}; start llama-server with a larger -c"
            )
        return int(room * MIN_CHARS_PER_TOKEN)


@dataclass(frozen=True)
class KnownEntity:
    """An entity found in an earlier chunk or document, offered so its name is reused."""

    name: str
    label: str = ""
    description: str = ""

    def line(self) -> str:
        term = f" ({self.label})" if self.label and self.label != self.name else ""
        return f"{self.name}{term}: {self.description}".rstrip(": ")


# A document needs this many characters per required mention above the first.
MENTION_STEP_CHARS = 4000


def mention_threshold(text: str, min_mentions: int) -> int:
    """Mentions an entity needs in `text`: 1 in a short text, rising to `min_mentions`."""
    return min(min_mentions, 1 + len(text) // MENTION_STEP_CHARS)


def count_mentions(loose_text: str, entity: Entity) -> int:
    """How often the document refers to the entity, ignoring spacing and case.

    Counts the name or the term, whichever occurs more. A document often writes a term of
    several words in full once and by its last word afterwards (`기억 페이지`, then `페이지`), so
    when such a term occurs at all, the occurrences of its last word count as well.
    """
    terms = {loose(entity.name), loose(entity.label)} - {""}
    count = max((loose_text.count(t) for t in terms), default=0)
    words = entity.label.split()
    if count and len(words) > 1 and loose(words[-1]):
        count = max(count, loose_text.count(loose(words[-1])))
    return count


class PartialExtraction(LlmError):
    """A stage after the entity stage failed; `partial` holds what was extracted before it."""

    def __init__(self, stage: str, partial: DomainOntology, message: str) -> None:
        super().__init__(message)
        self.stage = stage
        self.partial = partial


VOCABULARY_NOTE = """

predicate must be one of these relation types, read as (source, predicate, target). Pick the \
type whose definition says what the text says, even when the text uses another verb. Leave a \
relationship out when no type fits it.
{relations}"""


def _vocabulary(config: ExtractionConfig) -> str:
    if config.schema is None:
        return ""
    return VOCABULARY_NOTE.format(relations=config.schema.lines())


def relationship_schema(
    targets: Sequence[str],
    sources: Sequence[str] | None = None,
    limit: int | None = None,
    predicates: Sequence[str] | None = None,
) -> dict[str, Any]:
    """RelationshipList schema whose ends must be listed names.

    `source` must be one of `sources` (default: `targets`), `target` one of `targets`, and
    `predicate` one of `predicates` when given.
    """
    schema = RelationshipList.model_json_schema()
    props = schema["$defs"]["Relationship"]["properties"]
    props["source"] = {**props["source"], "enum": list(sources or targets)}
    props["target"] = {**props["target"], "enum": list(targets)}
    if predicates is not None:
        props["predicate"] = {**props["predicate"], "enum": list(predicates)}
    if limit is not None:
        schema["properties"]["relationships"]["maxItems"] = limit
    return schema


def _review_schema(names: Sequence[str]) -> dict[str, Any]:
    schema = EntityReviewList.model_json_schema()
    props = schema["$defs"]["EntityReview"]["properties"]
    props["name"] = {**props["name"], "enum": list(names)}
    schema["properties"]["reviews"].update(minItems=len(names), maxItems=len(names))
    return schema


def _verdict_schema(count: int) -> dict[str, Any]:
    schema = VerdictList.model_json_schema()
    props = schema["$defs"]["RelationshipVerdict"]["properties"]
    props["id"] = {**props["id"], "enum": list(range(1, count + 1))}
    schema["properties"]["verdicts"].update(minItems=count, maxItems=count)
    return schema


def _schemas_hash() -> str:
    schemas = [
        m.model_json_schema()
        for m in (
            EntityList, RelationshipList, EntityReviewList, VerdictList, PairRelationshipList
        )
    ]
    return hashlib.sha256(json.dumps(schemas, sort_keys=True).encode()).hexdigest()[:12]


def _context(chunk: Chunk, document: str | None) -> tuple[str, str]:
    """The shared user-message prefix and the name of what to extract from."""
    if document is None or document == chunk.text:
        return f"Document: {chunk.doc_id}\n\n{wrap_untrusted(chunk.text)}", "document"
    heading = f" (section: {chunk.heading})" if chunk.heading else ""
    prefix = (
        f"Document: {chunk.doc_id}\n\n{wrap_untrusted(document)}\n\n"
        f"Focus excerpt{heading}:\n{wrap_untrusted(chunk.text)}"
    )
    return prefix, "focus excerpt (use the rest of the document only to understand it)"


def _entity_lines(entities: Sequence[Entity]) -> str:
    return "\n".join(
        f"- {e.name}" + (f" ({e.label})" if e.label and e.label != e.name else "")
        for e in entities
    )


def _batches[T](items: Sequence[T], size: int) -> list[Sequence[T]]:
    size = max(1, size)
    return [items[i : i + size] for i in range(0, len(items), size)]


@dataclass
class _Run:
    """State shared by the stages of one chunk."""

    client: JsonCompleter
    prefix: str
    scope: str
    config: ExtractionConfig
    warnings: list[str] = field(default_factory=list)
    # First later-stage failure as (stage, message).
    failed: tuple[str, str] | None = None
    note: ProgressFn = field(default=lambda _: None)

    def ask[M: BaseModel](
        self,
        stage: str,
        task: str,
        model: type[M],
        schema: dict[str, Any],
        *,
        raise_on_cut: bool = False,
    ) -> M:
        messages = [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": f"{self.prefix}\n\n{task}"},
        ]
        answer, cut = ask_model(
            self.client, messages, model, schema, temperature=self.config.temperature,
            max_tokens=self.config.max_tokens, max_retries=self.config.max_retries,
        )
        if cut and raise_on_cut:
            raise LlmTruncated(f"{stage}: response was cut off")
        if cut:
            self.warnings.append(
                f"{stage}: response was cut off at max_tokens={self.config.max_tokens}; "
                "kept its complete items"
            )
        return answer

    def fail(self, stage: str, error: LlmError) -> None:
        self.warnings.append(f"{stage} failed: {error}")
        if self.failed is None:
            self.failed = (stage, str(error))


def _add_new(entities: list[Entity], found: Sequence[Entity]) -> int:
    """Append entities whose name and label are both new. Returns how many were added."""
    seen = {name_key(t) for e in entities for t in (e.name, e.label) if t.strip()}
    added = 0
    for ent in found:
        keys = {name_key(t) for t in (ent.name, ent.label) if t.strip()}
        if not name_key(ent.name) or keys & seen:
            continue
        entities.append(ent)
        seen |= keys
        added += 1
    return added


def _extract_entities(
    run: _Run, known_entities: Sequence[KnownEntity], *, raise_on_cut: bool = False
) -> list[Entity]:
    config = run.config
    task = ENTITY_TASK.format(scope=run.scope)
    if known_entities:
        task += (
            "\n\nThese entities were already extracted from other documents or sections. When "
            "the text talks about one of these concepts, even under another term, use that "
            "exact name; label is still the term this text uses. Do not list them unless this "
            "text mentions them.\n" + "\n".join(f"- {k.line()}" for k in known_entities)
        )
    schema = EntityList.model_json_schema()
    entities: list[Entity] = []
    first = run.ask("entities", task, EntityList, schema, raise_on_cut=raise_on_cut)
    _add_new(entities, first.entities)
    if not entities:
        return entities

    glean_schema = copy.deepcopy(schema)
    glean_schema["properties"]["entities"]["maxItems"] = config.glean_limit
    for _ in range(config.glean_passes):
        task = GLEAN_TASK.format(
            scope=run.scope, known=_entity_lines(entities), limit=config.glean_limit
        )
        try:
            found = run.ask("gleaning", task, EntityList, glean_schema).entities
        except LlmError as e:
            run.fail("gleaning", e)
            break
        if not _add_new(entities, found):
            break
    return entities


def _drop_rare(
    run: _Run, entities: list[Entity], text: str, known_names: set[str]
) -> list[Entity]:
    """Drop entities the document mentions too rarely to be a concept it deals with.

    An entity whose term does not occur in the text at all is the model's own wording, not the
    document's. An entity known from an earlier chunk or document needs one mention only.
    """
    needed = mention_threshold(text, run.config.min_mentions)
    if needed <= 0:
        return entities
    loose_text = loose(text)
    kept = []
    for ent in entities:
        count = count_mentions(loose_text, ent)
        if count >= (1 if name_key(ent.name) in known_names else needed):
            kept.append(ent)
        else:
            run.warnings.append(
                f"dropped entity {ent.name!r} ({ent.label}): mentioned {count} time(s) in the "
                f"document, fewer than {needed}"
            )
    return kept


def _review_entities(run: _Run, entities: list[Entity]) -> list[Entity]:
    """Keep the entities the model classifies as domain concepts. Unreviewed ones stay."""
    kinds: dict[str, str] = {}
    for batch in _batches(entities, run.config.review_batch):
        names = [e.name for e in batch]
        task = REVIEW_TASK.format(scope=run.scope, known=_entity_lines(batch))
        try:
            reviews = run.ask("entity review", task, EntityReviewList, _review_schema(names))
        except LlmError as e:
            run.fail("entity review", e)
            continue
        for review in reviews.reviews:
            kinds.setdefault(review.name, review.kind)
    kept = []
    for ent in entities:
        kind = kinds.get(ent.name, "concept")
        if kind == "concept":
            kept.append(ent)
        else:
            run.warnings.append(f"dropped entity {ent.name!r} ({ent.label}): classified as {kind}")
    return kept


def _extract_relationships(run: _Run, entities: Sequence[Entity]) -> list[ChunkRelationship]:
    config = run.config
    names = [e.name for e in entities]
    if len(names) < 2:
        return []
    known = _entity_lines(entities)
    predicates = config.schema.names if config.schema else None
    found: dict[tuple[str, str], ChunkRelationship] = {}
    for sources in _batches(names, config.relation_batch):
        task = RELATIONSHIP_TASK.format(
            scope=run.scope, known=known, sources=", ".join(sources),
            limit=config.relation_limit,
        ) + _vocabulary(config)
        schema = relationship_schema(names, sources, config.relation_limit, predicates)
        try:
            answer = run.ask("relationships", task, RelationshipList, schema)
        except LlmError as e:
            run.fail("relationships", e)
            continue
        for rel in answer.relationships:
            pair = (rel.source, rel.target)
            if rel.source != rel.target and pair not in found:
                found[pair] = ChunkRelationship(**rel.model_dump())

    schema = relationship_schema(names, limit=config.relation_limit, predicates=predicates)
    for _ in range(config.relation_glean_passes):
        if not found:
            break
        listed = "\n".join(f"- {r.source} -{r.predicate}-> {r.target}" for r in found.values())
        task = RELATION_GLEAN_TASK.format(
            scope=run.scope, known=known, found=listed, limit=config.relation_limit
        ) + _vocabulary(config)
        try:
            answer = run.ask("relationship gleaning", task, RelationshipList, schema)
        except LlmError as e:
            run.fail("relationship gleaning", e)
            break
        new = [
            rel for rel in answer.relationships
            if rel.source != rel.target
            and (rel.source, rel.target) not in found
            and (rel.target, rel.source) not in found
        ]
        if not new:
            break
        for rel in new:
            found.setdefault((rel.source, rel.target), ChunkRelationship(**rel.model_dump()))
    return list(found.values())


def entity_terms(entity: Entity) -> set[str]:
    """Forms under which a passage may mention the entity, as `loose` strings.

    The name, the term, and the last word of a term of several words. Forms shorter than two
    letters are left out.
    """
    terms = {loose(entity.name), loose(entity.label)}
    words = entity.label.split()
    if len(words) > 1:
        terms.add(loose(words[-1]))
    return {t for t in terms if len(t) >= 2}


def co_occurring_pairs(
    entities: Sequence[Entity], passages: Sequence[str]
) -> dict[tuple[str, str], list[int]]:
    """Entity pairs mentioned together in a passage, with the indexes of those passages.

    Pairs are ordered by how many passages mention both, most first.
    """
    terms = {e.name: entity_terms(e) for e in entities}
    found: dict[tuple[str, str], list[int]] = {}
    for index, passage in enumerate(passages):
        text = loose(passage)
        present = [name for name, forms in terms.items() if any(f in text for f in forms)]
        for i, a in enumerate(present):
            for b in present[i + 1 :]:
                found.setdefault((a, b), []).append(index)
    return dict(sorted(found.items(), key=lambda item: -len(item[1])))


def _pair_schema(
    count: int, passages: int, names: Sequence[str], predicates: Sequence[str] | None = None
) -> dict[str, Any]:
    schema = PairRelationshipList.model_json_schema()
    props = schema["$defs"]["PairRelationship"]["properties"]
    if predicates is not None:
        props["predicate"] = {**props["predicate"], "enum": list(predicates)}
    for end in ("source", "target"):
        props[end] = {**props[end], "enum": list(names)}
    props["id"] = {**props["id"], "enum": list(range(1, count + 1))}
    props["passage"] = {**props["passage"], "enum": list(range(passages + 1))}
    schema["properties"]["relationships"].update(minItems=count, maxItems=count)
    return schema


def _extract_pair_relationships(
    run: _Run, entities: Sequence[Entity], text: str
) -> list[ChunkRelationship]:
    """Ask for a relationship only where a passage mentions both entities.

    The chosen passage is the evidence, so every relationship is tied to one place in the text.
    """
    config = run.config
    passages = split_passages(text)
    pairs = co_occurring_pairs(entities, passages)
    if len(pairs) > config.pair_limit:
        run.warnings.append(
            f"relationships: asked about {config.pair_limit} of {len(pairs)} entity pairs that "
            "share a passage, those sharing the most"
        )
    labels = {e.name: e.label for e in entities}
    relationships: list[ChunkRelationship] = []
    todo = list(pairs.items())[: config.pair_limit]
    for batch in _batches(todo, config.pair_batch):
        shown: list[list[str]] = []
        lines: list[str] = []
        for number, ((a, b), indexes) in enumerate(batch, 1):
            # Shorter passages first: they are more often about just these two.
            chosen = sorted({passages[i] for i in indexes}, key=len)[: config.pair_passages]
            shown.append(chosen)
            lines.append(f"{number}. {a} ({labels[a]}) and {b} ({labels[b]})")
            lines += [f"   passage {k}: {p}" for k, p in enumerate(chosen, 1)]
        task = PAIR_TASK.format(scope=run.scope, items="\n".join(lines)) + _vocabulary(config)
        names = list(dict.fromkeys(n for pair, _ in batch for n in pair))
        schema = _pair_schema(
            len(batch), config.pair_passages, names,
            config.schema.names if config.schema else None,
        )
        try:
            answer = run.ask("relationships", task, PairRelationshipList, schema)
        except LlmError as e:
            run.fail("relationships", e)
            continue
        seen: set[int] = set()
        for item in answer.relationships:
            if item.id in seen or not 1 <= item.id <= len(batch):
                continue
            seen.add(item.id)
            chosen = shown[item.id - 1]
            predicate = item.predicate.strip()
            if not predicate or not 1 <= item.passage <= len(chosen):
                continue
            # An answer about other entities than the pair asked is not used.
            if {item.source, item.target} != set(batch[item.id - 1][0]):
                continue
            relationships.append(
                ChunkRelationship(
                    evidence=chosen[item.passage - 1][:MAX_EVIDENCE_CHARS], source=item.source,
                    predicate=predicate, target=item.target,
                )
            )
    return relationships


def _definition_lines(entities: Sequence[Entity]) -> str:
    return "\n".join(KnownEntity(e.name, e.label, e.description).line() for e in entities)


def _verify_relationships(
    run: _Run, relationships: list[ChunkRelationship], entities: Sequence[Entity]
) -> list[ChunkRelationship]:
    """Drop relationships the model finds unsupported and record the verdict of the rest."""
    kept: list[ChunkRelationship] = []
    known = "\n".join(f"- {line}" for line in _definition_lines(entities).splitlines())
    for batch in _batches(relationships, run.config.verify_batch):
        items = "\n".join(
            f'{i}. {r.source} -{r.predicate}-> {r.target} | quote: "{r.evidence}"'
            for i, r in enumerate(batch, 1)
        )
        task = VERIFY_TASK.format(scope=run.scope, known=known, items=items)
        try:
            answer = run.ask(
                "relationship check", task, VerdictList, _verdict_schema(len(batch))
            )
        except LlmError as e:
            run.fail("relationship check", e)
            kept += batch
            continue
        verdicts: dict[int, str] = {}
        for v in answer.verdicts:
            verdicts.setdefault(v.id, v.verdict)
        for i, rel in enumerate(batch, 1):
            verdict = verdicts.get(i)
            if verdict == "unsupported" or (verdict == "implied" and run.config.drop_implied):
                run.warnings.append(
                    f"dropped relationship {rel.source!r} -{rel.predicate}-> {rel.target!r}: "
                    f"checked as {verdict}"
                )
            elif verdict == "stated":
                kept.append(rel.model_copy(update={"support": "stated"}))
            elif verdict == "implied":
                kept.append(rel.model_copy(update={"support": "implied"}))
            else:
                kept.append(rel)
    return kept


def _full_forms(entity: Entity) -> set[str]:
    return {t for t in (loose(entity.name), loose(entity.label)) if len(t) >= 2}


def _reanchor(
    run: _Run, relationships: list[ChunkRelationship], entities: Sequence[Entity], text: str
) -> list[ChunkRelationship]:
    """Give a relationship a quote that names both of its ends, when the text has one.

    Passages containing the name or term of both ends are found in code. The model only picks
    the one that states the relationship, or none. The request carries no document, so the
    answer rests on the passages alone.
    """
    config = run.config
    by_name = {e.name: e for e in entities}
    forms = {e.name: _full_forms(e) for e in entities}
    passages = split_passages(text)
    loose_passages = [loose(p) for p in passages]
    result: list[ChunkRelationship] = []
    for index, rel in enumerate(relationships):
        ends = (forms.get(rel.source, set()), forms.get(rel.target, set()))
        quote = loose(rel.evidence)
        if all(any(f in quote for f in end) for end in ends) or not all(ends):
            result.append(rel)
            continue
        found = {
            passages[i] for i, p in enumerate(loose_passages)
            if all(any(f in p for f in end) for end in ends)
        }
        candidates = sorted(found, key=lambda c: (len(c), c))[: config.anchor_passages]
        if not candidates:
            result.append(rel)
            continue
        task = ANCHOR_TASK.format(
            source=rel.source, source_definition=by_name[rel.source].description or "-",
            target=rel.target, target_definition=by_name[rel.target].description or "-",
            predicate=rel.predicate,
            items="\n".join(
                f"{k}. {c[:MAX_EVIDENCE_CHARS]}" for k, c in enumerate(candidates, 1)
            ),
        )
        schema = PassageChoice.model_json_schema()
        schema["properties"]["sentence"]["enum"] = list(range(len(candidates) + 1))
        messages = [
            {"role": "system", "content": ANCHOR_SYSTEM},
            {"role": "user", "content": task},
        ]
        try:
            answer, _ = ask_model(
                run.client, messages, PassageChoice, schema, temperature=config.temperature,
                max_tokens=min(config.max_tokens, 200), max_retries=config.max_retries,
            )
        except LlmError as e:
            run.fail("evidence search", e)
            result += relationships[index:]
            break
        if 1 <= answer.sentence <= len(candidates):
            rel = rel.model_copy(
                update={
                    "evidence": candidates[answer.sentence - 1][:MAX_EVIDENCE_CHARS],
                    "reanchored": True,
                }
            )
        result.append(rel)
    return result


SPLIT_WARNING = "entities: response was cut off; the text was split in half and each half extracted"


def _extract_halves(
    client: JsonCompleter,
    chunk: Chunk,
    halves: tuple[str, str],
    config: ExtractionConfig,
    known_entities: Sequence[KnownEntity],
    note: ProgressFn,
    mention_text: str,
) -> DomainOntology:
    """Extract each half as its own chunk and join the results.

    The second half is offered the entities of the first, so one concept keeps one name.
    A half reads only its own text, so a relationship stated across the two halves is not found.
    """
    entities: list[Entity] = []
    relationships: dict[tuple[str, str], ChunkRelationship] = {}
    warnings = [SPLIT_WARNING]
    failed: tuple[str, str] | None = None
    known = list(known_entities)
    for text in halves:
        try:
            part = extract_chunk(
                client, replace(chunk, text=text), config, known, None, note, mention_text
            )
        except PartialExtraction as e:
            part = e.partial
            failed = failed or (e.stage, str(e))
        _add_new(entities, part.entities)
        for rel in part.relationships:
            relationships.setdefault((rel.source, rel.target), rel)
        warnings += [w for w in part.warnings if w not in warnings]
        known += [KnownEntity(e.name, e.label, e.description) for e in part.entities]
    onto = DomainOntology(
        entities=entities, relationships=list(relationships.values()), warnings=warnings
    )
    if failed is not None:
        raise PartialExtraction(failed[0], onto, failed[1])
    return onto


def extract_chunk(
    client: JsonCompleter,
    chunk: Chunk,
    config: ExtractionConfig,
    known_entities: Sequence[KnownEntity] = (),
    document: str | None = None,
    note: ProgressFn = lambda _: None,
    mention_text: str | None = None,
) -> DomainOntology:
    """Run the extraction stages for one chunk. `note` receives one line per finished stage.

    `known_entities` were found in earlier chunks or documents; they are offered with their
    term and definition so the same concept keeps its name. `document` is the whole document text when the chunk is one section of it.

    Raises `LlmError` when the entity stage fails and `PartialExtraction` when a later stage
    fails; the latter carries the result of the stages that worked. When the first entity answer
    hits the token limit and the text can be halved, each half is extracted on its own.
    """
    prefix, scope = _context(chunk, document)
    run = _Run(client, prefix, scope, config, note=note)
    halves = split_in_half(chunk.text)
    try:
        entities = _extract_entities(run, known_entities, raise_on_cut=halves is not None)
    except LlmTruncated:
        if halves is None:
            raise
        note("entities: answer was cut off, extracting each half")
        return _extract_halves(
            client, chunk, halves, config, known_entities, note,
            mention_text or document or chunk.text,
        )
    note(f"entities: {len(entities)}")
    relationships: list[ChunkRelationship] = []
    if entities and config.min_mentions > 0:
        known_names = {name_key(k.name) for k in known_entities}
        entities = _drop_rare(
            run, entities, mention_text or document or chunk.text, known_names
        )
        note(f"mention count: kept {len(entities)}")
    if entities:
        if config.review_entities:
            entities = _review_entities(run, entities)
            note(f"entity review: kept {len(entities)}")
        if config.relation_mode == "sentence":
            relationships = _extract_pair_relationships(run, entities, chunk.text)
        else:
            relationships = _extract_relationships(run, entities)
        note(f"relationships: {len(relationships)}")
        if config.verify_relationships and relationships:
            relationships = _verify_relationships(run, relationships, entities)
            note(f"relationship check: kept {len(relationships)}")
        if config.reanchor and relationships:
            relationships = _reanchor(run, relationships, entities, chunk.text)
            moved = sum(r.reanchored for r in relationships)
            note(f"evidence search: {moved} quotes replaced")
    onto = DomainOntology(entities=entities, relationships=relationships, warnings=run.warnings)
    if run.failed is not None:
        raise PartialExtraction(run.failed[0], onto, run.failed[1])
    return onto


class ChunkCache:
    """Stores each chunk's validated result as JSON, keyed by everything that shapes it."""

    def __init__(self, directory: Path, model: str, config: ExtractionConfig | None = None) -> None:
        self.directory = directory
        self.model = model
        cfg = config or ExtractionConfig()
        self._settings = json.dumps(
            [
                _schemas_hash(), cfg.glean_passes, cfg.glean_limit, cfg.min_mentions,
                cfg.review_entities,
                cfg.review_batch, cfg.relation_batch, cfg.relation_limit,
                cfg.relation_glean_passes, cfg.relation_mode, cfg.pair_batch,
                cfg.pair_passages, cfg.pair_limit, cfg.reanchor, cfg.anchor_passages,
                cfg.verify_relationships, cfg.verify_batch, cfg.drop_implied,
                cfg.temperature, cfg.max_tokens,
                cfg.schema.fingerprint() if cfg.schema else None,
            ]
        )
        directory.mkdir(parents=True, exist_ok=True)

    def _path(self, chunk: Chunk, document: str | None) -> Path:
        key = "\0".join([PROMPT_VERSION, self.model, self._settings, chunk.text, document or ""])
        return self.directory / f"{hashlib.sha256(key.encode()).hexdigest()}.json"

    def get(self, chunk: Chunk, document: str | None = None) -> DomainOntology | None:
        path = self._path(chunk, document)
        if not path.exists():
            return None
        try:
            return DomainOntology.model_validate_json(path.read_text(encoding="utf-8"))
        except ValidationError:
            return None

    def put(self, chunk: Chunk, onto: DomainOntology, document: str | None = None) -> None:
        self._path(chunk, document).write_text(onto.model_dump_json(indent=2), encoding="utf-8")


def _quiet(_: str) -> None:
    pass


def _stderr(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


def plan_chunks(
    documents: Sequence[SourceDocument], config: ExtractionConfig
) -> list[tuple[Chunk, str | None]]:
    """Split documents into chunks, each paired with the whole document when it is sent along.

    When the server's context window is known, sizes are lowered so every request fits.
    """
    budget = config.char_budget()
    max_chars = config.max_chars if budget is None else max(200, min(config.max_chars, budget))
    chunks: list[tuple[Chunk, str | None]] = []
    for doc in documents:
        parts = split_document(doc, max_chars)
        whole = None
        if len(parts) > 1 and len(doc.text) <= config.context_chars:
            longest = max(len(c.text) for c in parts)
            if budget is None or len(doc.text) + longest <= budget:
                whole = doc.text
        chunks += [(c, whole) for c in parts]
    return chunks


def run_pipeline(
    documents: Sequence[SourceDocument],
    client: JsonCompleter,
    config: ExtractionConfig = ExtractionConfig(),
    cache: ChunkCache | None = None,
    progress: ProgressFn = _stderr,
) -> ExtractionReport:
    started = time.monotonic()
    usage = getattr(client, "usage", None)
    before = (
        (usage.calls, usage.prompt_tokens, usage.completion_tokens) if usage else (0, 0, 0)
    )
    chunks = plan_chunks(documents, config)
    texts = {doc.doc_id: doc.text for doc in documents}
    results: dict[int, DomainOntology] = {}
    failures: list[ChunkFailure] = []
    known: dict[str, KnownEntity] = {}  # by entity name, in the order first seen
    lock = threading.Lock()
    cached = 0
    total = len(chunks)

    def record(i: int, onto: DomainOntology) -> None:
        with lock:
            results[i] = onto
            for ent in onto.entities:
                known.setdefault(ent.name, KnownEntity(ent.name, ent.label, ent.description))

    def work(i: int, chunk: Chunk, document: str | None, hint: list[KnownEntity]) -> None:
        label = f"[{i + 1}/{total}] {chunk.doc_id}#{chunk.index}"
        try:
            onto = extract_chunk(
                client, chunk, config, hint, document,
                note=(lambda msg: progress(f"{label}   {msg}")) if config.verbose else _quiet,
                mention_text=texts.get(chunk.doc_id),
            )
        except PartialExtraction as e:
            onto = e.partial
            with lock:
                failures.append(
                    ChunkFailure(
                        document=chunk.doc_id, chunk=chunk.index, error=str(e), stage=e.stage,
                        partial=True,
                    )
                )
            record(i, onto)
            progress(
                f"{label} {e.stage} failed, kept {len(onto.entities)} entities and "
                f"{len(onto.relationships)} relationships: {e}"
            )
            return
        except LlmError as e:
            with lock:
                failures.append(
                    ChunkFailure(document=chunk.doc_id, chunk=chunk.index, error=str(e))
                )
            hint_text = "; lower --max-chars or raise --max-tokens" if isinstance(
                e, LlmTruncated
            ) else ""
            progress(f"{label} failed: {e}{hint_text}")
            return
        if cache is not None:
            cache.put(chunk, onto, document)
        record(i, onto)
        progress(f"{label} {len(onto.entities)} entities, {len(onto.relationships)} relationships")

    with ThreadPoolExecutor(max_workers=max(1, config.concurrency)) as pool:
        futures = []
        for i, (chunk, document) in enumerate(chunks):
            hit = cache.get(chunk, document) if cache is not None else None
            if hit is not None:
                cached += 1
                record(i, hit)
                progress(f"[{i + 1}/{total}] {chunk.doc_id}#{chunk.index} cached")
                continue
            # Hints only include chunks finished before submission, so with concurrency they
            # vary run to run.
            with lock:
                hint = list(known.values())[: config.known_entities_limit]
            if config.concurrency <= 1:
                work(i, chunk, document, hint)
            else:
                futures.append(pool.submit(work, i, chunk, document, hint))
        for f in futures:
            f.result()

    ordered = [(chunks[i][0], results[i]) for i in sorted(results)]
    onto = merge(ordered, config.dangling, config.endpoint_check, config.unverified)
    if config.canonicalize and len(onto.entities) > 1:
        try:
            before_merge = len(onto.entities)
            onto = merge_same_concepts(onto, client, config)
            progress(f"name merge: {before_merge} -> {len(onto.entities)} entities")
        except LlmError as e:
            failures.append(
                ChunkFailure(
                    document="(all documents)", chunk=-1, error=str(e), stage="name merge",
                    partial=True,
                )
            )
            onto.warnings.append(f"name merge failed: {e}")
            progress(f"name merge failed: {e}")
    if config.recheck and onto.relationships:
        failed_checks = recheck_relationships(onto, texts, client, config)
        passed = sum(bool(r.rederived) for r in onto.relationships)
        progress(f"recheck: {passed}/{len(onto.relationships)} relationships named again")
        if failed_checks:
            failures.append(
                ChunkFailure(
                    document="(all documents)", chunk=-1,
                    error=f"{failed_checks} recheck requests failed", stage="recheck",
                    partial=True,
                )
            )
    if config.schema is not None and onto.relationships:
        failed_checks = classify_kinds(onto, config.schema, client, config)
        failed_checks += recheck_predicates(onto, texts, config.schema, client, config)
        passed = sum(bool(r.predicate_rederived) for r in onto.relationships)
        progress(f"predicate check: {passed}/{len(onto.relationships)} relation types named again")
        if failed_checks:
            failures.append(
                ChunkFailure(
                    document="(all documents)", chunk=-1,
                    error=f"{failed_checks} schema requests failed", stage="schema",
                    partial=True,
                )
            )
    if config.confirm and onto.relationships:
        failed_checks = confirm_relationships(onto, texts, client, config)
        asked = sum(r.confirmed is not None for r in onto.relationships)
        passed = sum(bool(r.confirmed) for r in onto.relationships)
        progress(f"confirm: {passed}/{asked} relationships confirmed")
        if failed_checks:
            failures.append(
                ChunkFailure(
                    document="(all documents)", chunk=-1,
                    error=f"{failed_checks} confirm requests failed", stage="confirm",
                    partial=True,
                )
            )
    decide(onto, texts, config.min_mentions, config.schema)
    after = (usage.calls, usage.prompt_tokens, usage.completion_tokens) if usage else before
    return ExtractionReport(
        model=client.model,
        prompt_version=PROMPT_VERSION,
        documents=len(documents),
        chunks_total=total,
        chunks_cached=cached,
        failures=sorted(failures, key=lambda f: (f.document, f.chunk)),
        seconds=round(time.monotonic() - started, 1),
        llm_calls=after[0] - before[0],
        prompt_tokens=after[1] - before[1],
        completion_tokens=after[2] - before[2],
        entities_accepted=sum(e.decision == "accepted" for e in onto.entities),
        relationships_accepted=sum(r.decision == "accepted" for r in onto.relationships),
        ontology=onto,
    )
