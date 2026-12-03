"""Ontology models.

`EntityList`, `RelationshipList`, `EntityReviewList`, `VerdictList` and `PairVerdictList` are what the model returns at each stage; the JSON Schema sent to
llama-server is generated from them. Field order is the order the model writes, so `evidence`
comes first and the name is chosen after the quote. `DomainOntology` is one chunk's combined
result. `Merged*` models are the saved result.
"""

from __future__ import annotations

from typing import Literal

from pydantic import BaseModel, Field

Datatype = Literal["string", "integer", "decimal", "boolean", "date", "datetime"]


# --- What the model returns ----------------------------------------------------------------


class Property(BaseModel):
    name: str = Field(..., description="Attribute name, e.g. orderedAt, totalAmount, 주문일시")
    datatype: Datatype = Field("string", description="Best-guess value type of the attribute")


class Entity(BaseModel):
    evidence: str = Field(
        ..., max_length=300, description="Short verbatim quote from the text that mentions it"
    )
    name: str = Field(..., description="Domain concept name, e.g. Order, Customer, 환불요청")
    label: str = Field(..., description="The term exactly as the text writes it, e.g. 환불 요청")
    description: str = Field(
        ..., max_length=300, description="One sentence definition in the document's language"
    )
    properties: list[Property] = Field(..., description="Attributes of the concept")


class Relationship(BaseModel):
    evidence: str = Field(
        ..., max_length=300,
        description="Short verbatim quote from the text that states it and names both ends",
    )
    source: str = Field(..., description="Name of the source entity")
    predicate: str = Field(..., description="Verb phrase, e.g. hasRefund, issuedTo, 승인한다")
    target: str = Field(..., description="Name of the target entity")


class EntityList(BaseModel):
    entities: list[Entity]


class RelationshipList(BaseModel):
    relationships: list[Relationship]


class PairRelationship(BaseModel):
    id: int = Field(..., description="Number of the pair in the list")
    passage: int = Field(
        ..., description="Number of the passage that states a relationship, 0 if none does"
    )
    source: str = Field(..., description="The entity of the pair that is the subject")
    predicate: str = Field(..., description="Verb the passage uses, lowerCamelCase")
    target: str = Field(..., description="The other entity of the pair")


class PairRelationshipList(BaseModel):
    relationships: list[PairRelationship]


EntityKind = Literal["concept", "instance", "artifact", "attribute", "meta"]


class EntityReview(BaseModel):
    name: str = Field(..., description="Entity name exactly as listed")
    role: str = Field(
        ..., max_length=120, description="What it is and does in the domain, in a few words"
    )
    kind: EntityKind


class EntityReviewList(BaseModel):
    reviews: list[EntityReview]


Verdict = Literal["stated", "implied", "unsupported"]


class RelationshipVerdict(BaseModel):
    id: int = Field(..., description="Number of the relationship in the list")
    verdict: Verdict


class PassageChoice(BaseModel):
    sentence: int = Field(..., description="Number of the sentence that states the claim, or 0")


class VerdictList(BaseModel):
    verdicts: list[RelationshipVerdict]


PairRelation = Literal["same", "broader", "narrower", "different"]


class PairVerdict(BaseModel):
    id: int = Field(..., description="Number of the pair in the list")
    reason: str = Field(..., max_length=160, description="What A and B each cover")
    relation: PairRelation


class PairVerdictList(BaseModel):
    verdicts: list[PairVerdict]


# --- One chunk's combined result (cached) ------------------------------------------------

Support = Literal["stated", "implied", "unchecked"]


class ChunkRelationship(Relationship):
    support: Support = "unchecked"
    # True when the quote was replaced by a passage found to state the relationship.
    reanchored: bool = False


class DomainOntology(BaseModel):
    entities: list[Entity]
    relationships: list[ChunkRelationship]
    warnings: list[str] = []


# --- Saved result ------------------------------------------------------------------------


class Evidence(BaseModel):
    document: str
    chunk: int
    quote: str = Field(
        ..., description="When verified, the passage exactly as it stands in the document"
    )
    verified: bool = Field(
        ..., description="True when the model's quote, or most of it as one unbroken passage, "
        "appears in the chunk text, ignoring spacing and punctuation such as markdown symbols"
    )


# "accepted": every check passed, safe to use without a person looking at it.
# "review": kept, but a check failed; a person should confirm it against the quote.
Decision = Literal["accepted", "review"]
# "confirmed": a person said it is right; "changed": a person edited it; "added": a person
# put it in. What a person rejected is not in the ontology at all.
Corrected = Literal["confirmed", "changed", "added"]


class MergedProperty(BaseModel):
    name: str
    datatype: Datatype


class MergedEntity(BaseModel):
    name: str
    aliases: list[str] = []
    # Written by the model and not checked. `decision` is about the concept, not this text.
    description: str = ""
    properties: list[MergedProperty] = []
    evidence: list[Evidence] = []
    inferred: bool = False  # created only because a relationship named it
    # Kind from the relation schema, when one with kinds was used.
    kind: str | None = None
    # Checks run in code, by name, and the decision they lead to. See `reliability.py`.
    checks: dict[str, bool] = {}
    decision: Decision = "review"
    # What a person did to it in the viewer, if anything. See `corrections.py`.
    corrected: Corrected | None = None


class MergedRelationship(BaseModel):
    source: str
    predicate: str
    target: str
    # "stated": the model confirmed a sentence says it; "implied": it follows from the text;
    # "unchecked": the check did not run or returned no verdict.
    support: Support = "unchecked"
    # True when the model, shown only the passage and the predicate, picked the same two ends.
    # None when that check did not run.
    rederived: bool | None = None
    # With a relation schema: True when the model, shown the passage and the two entities but
    # not the predicate or the direction, picked the same of both. None without a schema.
    predicate_rederived: bool | None = None
    # True when the model, asked strictly, said the passage states exactly this.
    # None when the relationship was not asked (the pass is off or another check already failed).
    confirmed: bool | None = None
    # Typed pipeline only: asserted, negated, conditional, planned or reported. A negated
    # relationship is written in positive form, so read this before using the line as a fact.
    factuality: str | None = None
    checks: dict[str, bool] = {}
    decision: Decision = "review"
    corrected: Corrected | None = None
    evidence: list[Evidence] = []


class MergedOntology(BaseModel):
    entities: list[MergedEntity] = []
    relationships: list[MergedRelationship] = []
    warnings: list[str] = []


class ChunkFailure(BaseModel):
    document: str
    chunk: int
    error: str
    # Stage that failed. A failure after the entity stage keeps what was extracted before it.
    stage: str = "entities"
    partial: bool = False


class ExtractionReport(BaseModel):
    model: str
    prompt_version: str
    documents: int
    chunks_total: int
    chunks_cached: int
    failures: list[ChunkFailure] = []
    seconds: float = 0.0
    llm_calls: int = 0
    prompt_tokens: int = 0
    completion_tokens: int = 0
    entities_accepted: int = 0
    relationships_accepted: int = 0
    ontology: MergedOntology
