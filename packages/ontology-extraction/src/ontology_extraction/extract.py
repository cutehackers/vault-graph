"""Three-stage extraction per chunk, with schema-constrained output, retries, and a cache.

For each chunk the model is asked three times, always after the same prefix (system prompt and
document) so llama-server reuses its prompt cache:

1. entities: concepts with their wording in the text, definition, properties and a quote;
2. gleaning: concepts the first answer missed, given that answer (`glean_passes` times, at
   most `glean_limit` new entities each, enforced by the schema's `maxItems`);
3. relationships: `source` and `target` are constrained by a JSON Schema `enum` of the names
   from stages 1 and 2, so the model cannot invent or misspell an end.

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
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from pydantic import BaseModel, ValidationError

from .chunking import Chunk, SourceDocument, split_document
from .llm import JsonCompleter, LlmError, LlmTruncated
from .merge import DanglingPolicy, EndpointCheck, merge, name_key
from .models import (
    ChunkFailure,
    DomainOntology,
    Entity,
    EntityList,
    ExtractionReport,
    RelationshipList,
)

PROMPT_VERSION = "2"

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
- properties: attributes the text names or clearly implies, with lowerCamelCase English names.

Relationships:
- Extract only relationships the text states directly.
- source and target are two different entities. Never relate an entity to itself.
- An attribute such as a date, status, amount, count or flag is a property, not a relationship.
- Do not use generic predicates such as has, contains or relatedTo unless the text itself \
states ownership or containment. Prefer the verb the text uses, in lowerCamelCase.

Evidence:
- evidence is a short quote copied exactly from the text, without markdown symbols.
- A relationship's evidence must be a sentence that mentions both of its entities.
- If the text contains no domain knowledge, return an empty list.
"""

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

RELATIONSHIP_TASK = """\
Step 3 - relationships. The entities are:
{known}

List the relationships between these entities that the {scope} states. Use the entity names \
exactly as listed."""

ProgressFn = Callable[[str], None]


@dataclass(frozen=True)
class ExtractionConfig:
    max_chars: int = 30000
    context_chars: int = 80000
    glean_passes: int = 1
    glean_limit: int = 10
    temperature: float = 0.0
    max_tokens: int = 4096
    max_retries: int = 2
    concurrency: int = 1
    known_entities_limit: int = 80
    dangling: DanglingPolicy = "create"
    endpoint_check: EndpointCheck = "warn"


def relationship_schema(names: Sequence[str]) -> dict[str, Any]:
    """RelationshipList schema whose `source` and `target` must be one of `names`."""
    schema = RelationshipList.model_json_schema()
    props = schema["$defs"]["Relationship"]["properties"]
    for end in ("source", "target"):
        props[end] = {**props[end], "enum": list(names)}
    return schema


def _schemas_hash() -> str:
    schemas = [EntityList.model_json_schema(), RelationshipList.model_json_schema()]
    return hashlib.sha256(json.dumps(schemas, sort_keys=True).encode()).hexdigest()[:12]


def _context(chunk: Chunk, document: str | None) -> tuple[str, str]:
    """The shared user-message prefix and the name of what to extract from."""
    if document is None or document == chunk.text:
        return f"Document: {chunk.doc_id}\n\n<<<\n{chunk.text}\n>>>", "document"
    heading = f" (section: {chunk.heading})" if chunk.heading else ""
    prefix = (
        f"Document: {chunk.doc_id}\n\n<<<\n{document}\n>>>\n\n"
        f"Focus excerpt{heading}:\n<<<\n{chunk.text}\n>>>"
    )
    return prefix, "focus excerpt (use the rest of the document only to understand it)"


def _ask[M: BaseModel](
    client: JsonCompleter,
    prefix: str,
    task: str,
    model: type[M],
    schema: dict[str, Any],
    config: ExtractionConfig,
) -> M:
    """One stage request; on invalid JSON, show the model the error and retry."""
    messages = [
        {"role": "system", "content": SYSTEM_PROMPT},
        {"role": "user", "content": f"{prefix}\n\n{task}"},
    ]
    last_error = ""
    for _ in range(config.max_retries + 1):
        raw = client.complete_json(
            messages, schema, temperature=config.temperature, max_tokens=config.max_tokens
        )
        try:
            return model.model_validate_json(raw)
        except ValidationError as e:
            last_error = str(e)[:800]
            messages = [
                *messages[:2],
                {"role": "assistant", "content": raw},
                {
                    "role": "user",
                    "content": f"That output failed validation:\n{last_error}\n"
                    "Return the corrected JSON only.",
                },
            ]
    raise LlmError(f"invalid output after {config.max_retries + 1} attempts: {last_error}")


def _entity_lines(entities: Sequence[Entity]) -> str:
    return "\n".join(
        f"- {e.name}" + (f" ({e.label})" if e.label and e.label != e.name else "")
        for e in entities
    )


def extract_chunk(
    client: JsonCompleter,
    chunk: Chunk,
    config: ExtractionConfig,
    known_entities: Sequence[str] = (),
    document: str | None = None,
) -> DomainOntology:
    """Run the entity, gleaning and relationship stages for one chunk.

    `known_entities` are names found in earlier chunks, offered so the same concept keeps its
    name. `document` is the whole document text when the chunk is one section of it.
    """
    prefix, scope = _context(chunk, document)
    task = ENTITY_TASK.format(scope=scope)
    if known_entities:
        task += (
            "\nEntities already found in other parts of the document (reuse these exact names "
            "when they refer to the same concept): " + ", ".join(known_entities)
        )
    entity_schema = EntityList.model_json_schema()
    entities = list(_ask(client, prefix, task, EntityList, entity_schema, config).entities)
    if not entities:
        return DomainOntology(entities=[], relationships=[])

    glean_schema = copy.deepcopy(entity_schema)
    glean_schema["properties"]["entities"]["maxItems"] = config.glean_limit
    for _ in range(config.glean_passes):
        task = GLEAN_TASK.format(
            scope=scope, known=_entity_lines(entities), limit=config.glean_limit
        )
        found = _ask(client, prefix, task, EntityList, glean_schema, config).entities
        seen = {name_key(t) for e in entities for t in (e.name, e.label) if t}
        new = [e for e in found if name_key(e.name) not in seen and name_key(e.label) not in seen]
        if not new:
            break
        entities += new

    names = list(dict.fromkeys(e.name for e in entities if e.name.strip()))
    task = RELATIONSHIP_TASK.format(scope=scope, known=_entity_lines(entities))
    relationships = []
    if len(names) > 1:
        schema = relationship_schema(names)
        relationships = _ask(client, prefix, task, RelationshipList, schema, config).relationships
    return DomainOntology(entities=entities, relationships=relationships)


class ChunkCache:
    """Stores each chunk's validated result as JSON, keyed by everything that shapes it."""

    def __init__(self, directory: Path, model: str, config: ExtractionConfig | None = None) -> None:
        self.directory = directory
        self.model = model
        cfg = config or ExtractionConfig()
        self._settings = json.dumps(
            [_schemas_hash(), cfg.glean_passes, cfg.glean_limit], sort_keys=True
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


def _stderr(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


def run_pipeline(
    documents: Sequence[SourceDocument],
    client: JsonCompleter,
    config: ExtractionConfig = ExtractionConfig(),
    cache: ChunkCache | None = None,
    progress: ProgressFn = _stderr,
) -> ExtractionReport:
    chunks: list[tuple[Chunk, str | None]] = []
    for doc in documents:
        parts = split_document(doc, config.max_chars)
        whole = doc.text if len(parts) > 1 and len(doc.text) <= config.context_chars else None
        chunks += [(c, whole) for c in parts]
    results: dict[int, DomainOntology] = {}
    failures: list[ChunkFailure] = []
    known: dict[str, None] = {}  # insertion-ordered set of entity names seen so far
    lock = threading.Lock()
    cached = 0
    total = len(chunks)

    def record(i: int, onto: DomainOntology) -> None:
        with lock:
            results[i] = onto
            for ent in onto.entities:
                known.setdefault(ent.name, None)

    def work(i: int, chunk: Chunk, document: str | None, hint: list[str]) -> None:
        label = f"[{i + 1}/{total}] {chunk.doc_id}#{chunk.index}"
        try:
            onto = extract_chunk(client, chunk, config, hint, document)
        except LlmTruncated as e:
            failures.append(ChunkFailure(document=chunk.doc_id, chunk=chunk.index, error=str(e)))
            progress(f"{label} truncated; lower --max-chars or raise --max-tokens")
            return
        except LlmError as e:
            failures.append(ChunkFailure(document=chunk.doc_id, chunk=chunk.index, error=str(e)))
            progress(f"{label} failed: {e}")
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
                hint = list(known)[: config.known_entities_limit]
            if config.concurrency <= 1:
                work(i, chunk, document, hint)
            else:
                futures.append(pool.submit(work, i, chunk, document, hint))
        for f in futures:
            f.result()

    ordered = [(chunks[i][0], results[i]) for i in sorted(results)]
    return ExtractionReport(
        model=client.model,
        prompt_version=PROMPT_VERSION,
        documents=len(documents),
        chunks_total=total,
        chunks_cached=cached,
        failures=sorted(failures, key=lambda f: (f.document, f.chunk)),
        ontology=merge(ordered, config.dangling, config.endpoint_check),
    )

