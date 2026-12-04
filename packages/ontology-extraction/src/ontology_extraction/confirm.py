"""Ask once more, strictly, whether the passage says exactly what an accepted relationship says.

The other checks leave one kind of error: both entities are in the passage and are related,
but the sentence has another actor, another object, or another verb ("the adapter sets the
session id" became `Adapter assigns Session`). This pass shows the model the passage and the
claim and makes it copy the sentence and name who acts and what is acted on before it answers
supported, loose or unsupported. Only "supported" passes.

Measured on 51 documents that played no part in writing the prompt (Qwen3.5-27B, 1424
relationships, 289 of them passed every other check and 39 of those were wrong, 13.5%): 32 were
answered "supported" and none of those was wrong. On 68 further documents run with this pass on,
41 were accepted and 3 of those were wrong. Together: 73 accepted, 3 wrong (4.1%, 95% interval
1.4 to 11.4%). The pass is strict: on the 51 documents it also turned away 218 relationships
that were right. The answer depends on the model and on
the wording. Gemma 4 31B with nearly the same prompt passed 168, 14 of them wrong (8.3%).

Only relationships that pass every other check are asked. One request per relationship. A
request that fails counts as not passed.
"""

from __future__ import annotations

from collections.abc import Mapping
from typing import TYPE_CHECKING, Any, Literal

from pydantic import BaseModel

from .llm import UNTRUSTED_NOTE, JsonCompleter, LlmError, ask_model, wrap_untrusted
from .models import MergedEntity, MergedOntology, MergedRelationship
from .recheck import passage_window
from .reliability import check_relationship

if TYPE_CHECKING:
    from .extract import ExtractionConfig

MAX_TOKENS = 300

CONFIRM_SYSTEM = (
    "You are a strict fact checker. You judge one claim against one passage of a document. "
    "Use only the passage." + UNTRUSTED_NOTE
)

CONFIRM_TASK = """\
Passage:
{passage}

Concepts:
- {source}{source_terms}: {source_description}
- {target}{target_terms}: {target_description}

Claim: {source} {predicate} {target}

Read the claim as a plain sentence with {source} as the one that does "{predicate}" and \
{target} as the thing it is done to.
Find the sentence of the passage the claim rests on. Work out who or what performs the action \
in that sentence and what the action is done to. A concept that is only the place, the \
recipient, the tool, a part, or a neighbour of the thing acted on does not count. A statement \
about what one change, step or version does is not a statement about what the concept does in \
general.
First copy the sentence, then name its actor and what is acted on in the words of the passage. \
Then give the verdict:
- supported: the passage says exactly this, with {source} doing it and {target} being what it \
is done to.
- loose: the two are related in the passage in roughly this way, but the verb, the actor or \
the object is not quite what the passage says.
- unsupported: the passage does not say this."""

CONFIRM_SCHEMA: dict[str, Any] = {
    "title": "ClaimVerdict",
    "type": "object",
    "properties": {
        "sentence": {"type": "string", "maxLength": 200},
        "actor": {"type": "string", "maxLength": 60},
        "acted_on": {"type": "string", "maxLength": 60},
        "verdict": {"type": "string", "enum": ["supported", "loose", "unsupported"]},
    },
    "required": ["sentence", "actor", "acted_on", "verdict"],
}


class ClaimVerdict(BaseModel):
    sentence: str
    actor: str
    acted_on: str
    verdict: Literal["supported", "loose", "unsupported"]


def _terms(entity: MergedEntity) -> str:
    return f" ({', '.join(entity.aliases[:3])})" if entity.aliases else ""


def confirm(
    rel: MergedRelationship,
    entities: Mapping[str, MergedEntity],
    texts: Mapping[str, str],
    client: JsonCompleter,
    config: ExtractionConfig,
) -> bool:
    """True when the model answers that the passage says exactly this relationship.

    Raises `LlmError` when the request fails.
    """
    found = [ev for ev in rel.evidence if ev.verified]
    if not found:
        return False
    evidence = found[0]
    source, target = entities[rel.source], entities[rel.target]
    task = CONFIRM_TASK.format(
        passage=wrap_untrusted(
            passage_window(texts.get(evidence.document, ""), evidence.quote, config.recheck_window)
        ),
        source=rel.source,
        predicate=rel.predicate,
        target=rel.target,
        source_terms=_terms(source),
        target_terms=_terms(target),
        source_description=source.description,
        target_description=target.description,
    )
    answer, _ = ask_model(
        client,
        [{"role": "system", "content": CONFIRM_SYSTEM}, {"role": "user", "content": task}],
        ClaimVerdict,
        CONFIRM_SCHEMA,
        temperature=config.temperature,
        max_tokens=MAX_TOKENS,
        max_retries=config.max_retries,
    )
    return answer.verdict == "supported"


def confirm_relationships(
    onto: MergedOntology,
    texts: Mapping[str, str],
    client: JsonCompleter,
    config: ExtractionConfig,
) -> int:
    """Set `confirmed` on every relationship that passes the other checks, in place.

    Relationships that already fail a check are not asked and keep `confirmed = None`.
    Returns how many requests failed.
    """
    entities = {e.name: e for e in onto.entities}
    failed = 0
    for rel in onto.relationships:
        rel.confirmed = None
        if not all(check_relationship(rel, entities, config.schema).values()):
            continue
        try:
            rel.confirmed = confirm(rel, entities, texts, client, config)
        except LlmError as e:
            rel.confirmed = False
            failed += 1
            onto.warnings.append(
                f"confirm failed for {rel.source} -{rel.predicate}-> {rel.target}: {e}"
            )
    return failed
