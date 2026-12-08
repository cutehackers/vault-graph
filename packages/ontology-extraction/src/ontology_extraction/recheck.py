"""Ask again for the two ends of each relationship, without showing the first answer.

Showing the model a finished relationship and asking "is this right?" did not separate right
from wrong: it agrees with itself. This pass hides the ends instead. The model gets the quoted
passage with its neighbours, the predicate, and the entities that the passage mentions, and
picks subject and object from that list (or NONE). A relationship passes when it picks the same
two entities in the same direction.

Measured on 296 fact-checked relationships of eight documents (Qwen3.5-27B): 5.3% of the
relationships that passed were wrong, 18.2% of those that did not. Among relationships that
passed every other check, 0 of 42 that passed this one were wrong and 5 of 38 that did not.
A second model family as the one that answers (Gemma 4 31B) gave 3.8% and 19.3%.

On eight further documents the gap was smaller, and it came from one condition: the passage
has to mention both ends. Relationships that are stated, pass this check and have both ends in
the passage: 94 of 472 over sixteen documents, 3 of them wrong.

One request per relationship. A request that fails counts as not passed.
"""

from __future__ import annotations

from collections.abc import Mapping
from typing import TYPE_CHECKING, Any

from pydantic import BaseModel

from .chunking import split_passages
from .llm import UNTRUSTED_NOTE, JsonCompleter, LlmError, ask_model, wrap_untrusted
from .merge import loose
from .models import MergedEntity, MergedOntology, MergedRelationship

if TYPE_CHECKING:
    from .extract import ExtractionConfig

NONE = "NONE"
MAX_TOKENS = 200
DESCRIPTION_CHARS = 160

RECHECK_SYSTEM = """\
You read one passage from a document and identify which listed concepts a stated relationship \
connects. Answer only from the passage.
""" + UNTRUSTED_NOTE

RECHECK_TASK = """\
Concepts that appear in or near the passage:
{entities}

Passage:
{passage}

The passage may state a relationship whose predicate is "{predicate}" (subject {predicate} object).
Pick the subject and the object from the concept ids above. Similar concepts are different \
concepts: pick the one the passage actually talks about.
Answer {none} for a side when the passage does not state such a relationship or no listed \
concept fits."""


class EndsChoice(BaseModel):
    subject: str
    object: str


def _terms(entity: MergedEntity) -> set[str]:
    return {t for t in (loose(x) for x in [entity.name, *entity.aliases]) if len(t) >= 2}


def passage_window(text: str, quote: str, window: int) -> str:
    """The passage that holds `quote` with `window` passages before and after it.

    Returns the quote itself when no passage of `text` holds it.
    """
    passages = split_passages(text)
    target = loose(quote)
    if target:
        for i, passage in enumerate(passages):
            current = loose(passage)
            if current and (target in current or current in target):
                return "\n".join(passages[max(0, i - window) : i + window + 1])
    return quote


def candidates(
    rel: MergedRelationship, passage: str, entities: Mapping[str, MergedEntity]
) -> list[str]:
    """Names of the entities the passage mentions, plus both ends, in name order."""
    text = loose(passage)
    mentioned = {name for name, e in entities.items() if any(t in text for t in _terms(e))}
    return sorted(mentioned | {rel.source, rel.target})


def _schema(names: list[str]) -> dict[str, Any]:
    side = {"type": "string", "enum": [*names, NONE]}
    return {
        "title": "EndsChoice",
        "type": "object",
        "properties": {"subject": side, "object": side},
        "required": ["subject", "object"],
        "additionalProperties": False,
    }


def _entity_line(entity: MergedEntity) -> str:
    terms = ", ".join(entity.aliases[:2])
    head = f"- {entity.name} ({terms})" if terms else f"- {entity.name}"
    return f"{head}: {entity.description[:DESCRIPTION_CHARS]}"


def rederive(
    rel: MergedRelationship,
    entities: Mapping[str, MergedEntity],
    texts: Mapping[str, str],
    client: JsonCompleter,
    config: ExtractionConfig,
) -> bool:
    """True when the model, given only the passage and the predicate, names the same two ends.

    False without a request when the passage does not mention both ends: 15 of 88 such
    relationships were wrong even though the model picked the same ends.

    Raises `LlmError` when the request fails.
    """
    found = [ev for ev in rel.evidence if ev.verified]
    if not found:
        return False
    evidence = found[0]
    passage = passage_window(texts.get(evidence.document, ""), evidence.quote, config.recheck_window)
    shown = loose(passage)
    for end in (rel.source, rel.target):
        if not any(term in shown for term in _terms(entities[end])):
            # The model could only pick this end off the list, which says nothing about the text.
            return False
    names = candidates(rel, passage, entities)
    task = RECHECK_TASK.format(
        entities="\n".join(_entity_line(entities[n]) for n in names),
        passage=wrap_untrusted(passage),
        predicate=rel.predicate,
        none=NONE,
    )
    answer, _ = ask_model(
        client,
        [{"role": "system", "content": RECHECK_SYSTEM}, {"role": "user", "content": task}],
        EndsChoice,
        _schema(names),
        temperature=config.temperature,
        max_tokens=MAX_TOKENS,
        max_retries=config.max_retries,
    )
    return answer.subject == rel.source and answer.object == rel.target


def recheck_relationships(
    onto: MergedOntology,
    texts: Mapping[str, str],
    client: JsonCompleter,
    config: ExtractionConfig,
) -> int:
    """Set `rederived` on every relationship, in place. Returns how many requests failed."""
    entities = {e.name: e for e in onto.entities}
    failed = 0
    for rel in onto.relationships:
        try:
            rel.rederived = rederive(rel, entities, texts, client, config)
        except LlmError as e:
            rel.rederived = False
            failed += 1
            onto.warnings.append(
                f"recheck failed for {rel.source} -{rel.predicate}-> {rel.target}: {e}"
            )
    return failed
