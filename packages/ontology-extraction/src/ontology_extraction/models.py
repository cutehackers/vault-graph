"""Ontology models.

`EntityList` and `RelationshipList` are what the model returns at each extraction stage; the
JSON Schema sent to llama-server is generated from them. Field order is the order the model
writes, so `evidence` comes first and the name is chosen after the quote. `DomainOntology` is
one chunk's combined result. `Merged*` models are the saved result.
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
    description: str = Field("", max_length=300, description="One sentence definition")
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


class DomainOntology(BaseModel):
    entities: list[Entity]
    relationships: list[Relationship]


# --- Saved result ------------------------------------------------------------------------


class Evidence(BaseModel):
    document: str
    chunk: int
    quote: str
    verified: bool = Field(
        ..., description="True when the quote appears in the chunk text, ignoring spacing and "
        "punctuation such as markdown symbols"
    )


class MergedProperty(BaseModel):
    name: str
    datatype: Datatype


class MergedEntity(BaseModel):
    name: str
    aliases: list[str] = []
    description: str = ""
    properties: list[MergedProperty] = []
    evidence: list[Evidence] = []
    inferred: bool = False  # created only because a relationship named it


class MergedRelationship(BaseModel):
    source: str
    predicate: str
    target: str
    evidence: list[Evidence] = []


class MergedOntology(BaseModel):
    entities: list[MergedEntity] = []
    relationships: list[MergedRelationship] = []
    warnings: list[str] = []


class ChunkFailure(BaseModel):
    document: str
    chunk: int
    error: str


class ExtractionReport(BaseModel):
    model: str
    prompt_version: str
    documents: int
    chunks_total: int
    chunks_cached: int
    failures: list[ChunkFailure] = []
    ontology: MergedOntology
