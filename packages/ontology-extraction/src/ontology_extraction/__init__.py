"""Extract a domain ontology from unstructured documents with a local llama-server."""

from .canonicalize import merge_same_concepts
from .chunking import Chunk, SourceDocument, load_documents, split_document
from .extract import (
    PROMPT_VERSION,
    ChunkCache,
    ExtractionConfig,
    PartialExtraction,
    extract_chunk,
    run_pipeline,
)
from .llm import LlamaServerClient, LlmContextOverflow, LlmError, LlmTruncated
from .merge import merge
from .models import DomainOntology, Entity, ExtractionReport, MergedOntology, Relationship
from .reliability import accepted_only, decide
from .turtle import to_turtle
from .typed import PassageCache, TypedConfig, extract_passage, run_typed
from .viewer import to_html

__all__ = [
    "PROMPT_VERSION",
    "Chunk",
    "ChunkCache",
    "DomainOntology",
    "Entity",
    "ExtractionConfig",
    "ExtractionReport",
    "LlamaServerClient",
    "LlmContextOverflow",
    "LlmError",
    "LlmTruncated",
    "MergedOntology",
    "PartialExtraction",
    "PassageCache",
    "Relationship",
    "SourceDocument",
    "TypedConfig",
    "accepted_only",
    "decide",
    "extract_chunk",
    "extract_passage",
    "load_documents",
    "merge",
    "merge_same_concepts",
    "run_pipeline",
    "run_typed",
    "split_document",
    "to_html",
    "to_turtle",
]
