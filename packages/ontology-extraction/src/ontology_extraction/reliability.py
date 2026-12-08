"""Decide, item by item, what can be used without a person checking it.

The extractor's model makes mistakes that the same model cannot catch by re-reading its own
answer. So every kept item gets checks that run in code, and a decision:

- "accepted": all checks passed;
- "review": the item is kept with its quote, but a check failed.

Items the pipeline dropped are not in the ontology; they are listed in its `warnings`.

Entity checks
- quote_found: a quote was found in the document text.
- quote_names_entity: a found quote contains the entity's name or one of its terms.
- mentioned_enough: a document mentions the name or a term at least as often as
  `mention_threshold` asks for a text of its length.

Relationship checks
- quote_found: a quote was found in the document text.
- stated: the model's check said a sentence states the relationship.
- rederived: the quoted passage with its neighbours mentions both ends, and the model, shown only
  that passage and the predicate, picked the same two ends in the same direction (`recheck.py`).
- predicate_rederived, domain_range: only with a relation schema (`schema.py`). The model,
  not shown predicate or direction, picked the same relation type and subject; and the kinds
  of both ends are allowed for that relation type.
- confirmed: asked only when every check above passed, and not at all with `--no-confirm`
  (`confirm.py`).
  The model, made to copy the sentence and name its actor and object, said the passage states
  exactly this relationship.
- names_both_ends: used in place of `rederived` when that pass is turned off. One found quote
  contains a name or term of the source and of the target, in full (the last word of a longer
  term does not count).

An accepted entity means: the document has this concept under this term. Its `description` is
the model's own sentence and is not covered by any check.

The policy was chosen on the evaluation set by the share of accepted items a fact-checker
found wrong, not by any score the model gives itself, and then tried on documents that played
no part in choosing it. See the README and eval/REPORT.md for the numbers.
"""

from __future__ import annotations

from collections.abc import Mapping

from .merge import loose
from .models import MergedEntity, MergedOntology, MergedRelationship
from .schema import RelationSchema, fits_domain_range


def full_terms(entity: MergedEntity) -> set[str]:
    """The entity's name and terms as `loose` strings; forms of one letter are left out."""
    return {t for t in (loose(x) for x in [entity.name, *entity.aliases]) if len(t) >= 2}


def _names(quote: str, entity: MergedEntity) -> bool:
    text = loose(quote)
    return any(term in text for term in full_terms(entity))


def check_entity(
    entity: MergedEntity, texts: Mapping[str, str], min_mentions: int
) -> dict[str, bool]:
    from .extract import mention_threshold  # local import: extract imports this module

    found = [ev for ev in entity.evidence if ev.verified]
    terms = full_terms(entity)
    enough = False
    for doc_id in {ev.document for ev in entity.evidence}:
        text = texts.get(doc_id, "")
        loose_text = loose(text)
        count = max((loose_text.count(t) for t in terms), default=0)
        if count >= max(1, mention_threshold(text, min_mentions)):
            enough = True
    return {
        "quote_found": bool(found),
        "quote_names_entity": any(_names(ev.quote, entity) for ev in found),
        "mentioned_enough": enough,
    }


def check_relationship(
    rel: MergedRelationship,
    entities: Mapping[str, MergedEntity],
    schema: RelationSchema | None = None,
) -> dict[str, bool]:
    found = [ev for ev in rel.evidence if ev.verified]
    ends = [entities[rel.source], entities[rel.target]]
    checks = {"quote_found": bool(found), "stated": rel.support == "stated"}
    if rel.rederived is None:
        checks["names_both_ends"] = any(all(_names(ev.quote, end) for end in ends) for ev in found)
    else:
        checks["rederived"] = rel.rederived
    if rel.predicate_rederived is not None:
        checks["predicate_rederived"] = rel.predicate_rederived
    if schema is not None:
        fits = fits_domain_range(rel, entities, schema)
        checks["domain_range"] = bool(fits)
    if rel.confirmed is not None:
        checks["confirmed"] = rel.confirmed
    return checks


def decide(
    onto: MergedOntology,
    texts: Mapping[str, str],
    min_mentions: int = 3,
    schema: RelationSchema | None = None,
) -> None:
    """Fill `checks` and `decision` of every entity and relationship, in place.

    `texts` maps document ids to document text.
    """
    by_name = {e.name: e for e in onto.entities}
    for entity in onto.entities:
        entity.checks = check_entity(entity, texts, min_mentions)
        entity.decision = "accepted" if all(entity.checks.values()) else "review"
    for rel in onto.relationships:
        rel.checks = check_relationship(rel, by_name, schema)
        rel.decision = "accepted" if all(rel.checks.values()) else "review"


def accepted_only(onto: MergedOntology, keep_descriptions: bool = False) -> MergedOntology:
    """The accepted relationships and every entity that is accepted or is an end of one.

    An entity under review that an accepted relationship needs is kept and stays marked
    "review". Descriptions are left out unless `keep_descriptions` is set: they are the
    model's own sentences and no check covers them, so they do not belong in output that is
    meant to be used without review. Each entity keeps its quotes from the document.
    """
    relationships = [r for r in onto.relationships if r.decision == "accepted"]
    needed = {n for r in relationships for n in (r.source, r.target)}
    entities = [
        e if keep_descriptions else e.model_copy(update={"description": ""})
        for e in onto.entities
        if e.decision == "accepted" or e.name in needed
    ]
    return MergedOntology(entities=entities, relationships=relationships, warnings=onto.warnings)
