"""Pick the dictionary concepts nearest to each exchange by embedding rank.

Spec 2026-11-27-concept-dictionary-facts D4, I4. Candidates come from cosine rank alone, with no LLM. Each
concept scores the highest cosine among its name and aliases. The query is the first ``MAX_QUERY_CHARS``
characters of the exchange's extractor text. The model is built from ``embedding.json`` with
``local_files_only=True`` and ``cpu_mem_arena=False``, only on the first call that needs it, and term vectors
live in memory for one run, never in a file.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Protocol

from vault_graph.errors import CatalogError, TextEmbeddingsError
from vault_graph.interface.composition.adapters.text_embeddings import (
    DEFAULT_EMBEDDING_PRESET,
    EMBEDDING_PRESETS,
    FastEmbedTextEmbeddings,
    FastEmbedTextEmbeddingsConfig,
)
from vault_graph.operation.concepts.concept_dictionary import ConceptEntry
from vault_graph.operation.scope.embedding_selection import load_embedding_selection
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput, EmbeddingVector

DEFAULT_CANDIDATE_LIMIT = 20
MAX_QUERY_CHARS = 2000


class ConceptCandidatesError(TextEmbeddingsError):
    """The embedding model could not be built or could not embed. The caller goes on without candidates."""


class ConceptEmbedder(Protocol):
    def embed(self, inputs: tuple[EmbeddingInput, ...]) -> tuple[EmbeddingVector, ...]: ...

    def embed_query(self, text: str) -> EmbeddingVector: ...


def concept_embeddings_config(embedding_config_path: Path) -> FastEmbedTextEmbeddingsConfig:
    """Config for the model named in ``embedding.json`` (default arctic-m), never downloading, arena off."""
    try:
        selection = load_embedding_selection(embedding_config_path)
    except CatalogError as exc:
        raise ConceptCandidatesError(str(exc)) from exc
    name = selection.model or DEFAULT_EMBEDDING_PRESET
    preset = EMBEDDING_PRESETS.get(name)
    if preset is None:
        raise ConceptCandidatesError(
            f"embedding settings file names unknown model {name!r}; available: {', '.join(EMBEDDING_PRESETS)}: "
            f"{embedding_config_path}"
        )
    return FastEmbedTextEmbeddingsConfig(
        preset=preset,
        cache_dir=selection.models_dir.expanduser(),
        local_files_only=True,
        cpu_mem_arena=False,
    )


class ConceptEmbedderLoader:
    """Builds the embedder on the first ``get`` and keeps it, or keeps the failure, for the rest of the run.

    One loader can serve the dictionaries of several Vaults, so a run loads the model at most once.
    """

    def __init__(self, factory: Callable[[], ConceptEmbedder]) -> None:
        self._factory = factory
        self._embedder: ConceptEmbedder | None = None
        self._failure: ConceptCandidatesError | None = None

    @classmethod
    def from_config_path(cls, embedding_config_path: Path) -> ConceptEmbedderLoader:
        """Loader that reads ``embedding.json`` and builds the fastembed model only when first used."""
        return cls(lambda: FastEmbedTextEmbeddings(config=concept_embeddings_config(embedding_config_path)))

    def get(self) -> ConceptEmbedder:
        if self._failure is not None:
            raise self._failure
        if self._embedder is None:
            try:
                self._embedder = self._factory()
            except ConceptCandidatesError as exc:
                self._failure = exc
                raise
            except Exception as exc:
                self._failure = ConceptCandidatesError(f"concept embedding model unavailable: {exc}")
                raise self._failure from exc
        return self._embedder


class ConceptCandidates:
    """Nearest dictionary concepts for exchange texts, for one Vault's dictionary in one run."""

    def __init__(self, concepts: Sequence[ConceptEntry], loader: ConceptEmbedderLoader) -> None:
        self._concepts = tuple(concepts)
        self._loader = loader
        self._term_vectors: tuple[tuple[tuple[float, ...], ...], ...] | None = None

    def nearest(
        self, texts: Sequence[str], limit: int = DEFAULT_CANDIDATE_LIMIT
    ) -> tuple[tuple[ConceptEntry, ...], ...]:
        """One tuple per text, best first. Ties keep dictionary order. An empty dictionary loads no model."""
        if limit <= 0:
            raise ValueError("limit must be positive")
        if not texts:
            return ()
        if not self._concepts:
            return tuple(() for _ in texts)
        embedder = self._loader.get()
        term_vectors = self._concept_term_vectors(embedder)
        results: list[tuple[ConceptEntry, ...]] = []
        for text in texts:
            query = _unit(_embed_query(embedder, text[:MAX_QUERY_CHARS]))
            scores = [max(_dot(query, vector) for vector in vectors) for vectors in term_vectors]
            order = sorted(range(len(self._concepts)), key=lambda index: (-scores[index], index))
            results.append(tuple(self._concepts[index] for index in order[:limit]))
        return tuple(results)

    def _concept_term_vectors(self, embedder: ConceptEmbedder) -> tuple[tuple[tuple[float, ...], ...], ...]:
        if self._term_vectors is None:
            inputs: list[EmbeddingInput] = []
            owners: list[int] = []
            for index, entry in enumerate(self._concepts):
                for term_index, term in enumerate((entry.name, *entry.aliases)):
                    inputs.append(EmbeddingInput(f"{index}:{term_index}", term))
                    owners.append(index)
            try:
                vectors = embedder.embed(tuple(inputs))
            except Exception as exc:
                raise ConceptCandidatesError(f"concept embedding failed: {exc}") from exc
            if len(vectors) != len(inputs):
                raise ConceptCandidatesError(f"concept embedding returned {len(vectors)} vectors for {len(inputs)}")
            grouped: list[list[tuple[float, ...]]] = [[] for _ in self._concepts]
            for owner, vector in zip(owners, vectors, strict=True):
                grouped[owner].append(_unit(vector.values))
            self._term_vectors = tuple(tuple(group) for group in grouped)
        return self._term_vectors


def _embed_query(embedder: ConceptEmbedder, text: str) -> tuple[float, ...]:
    try:
        return embedder.embed_query(text).values
    except Exception as exc:
        raise ConceptCandidatesError(f"concept embedding failed: {exc}") from exc


def _unit(values: Sequence[float]) -> tuple[float, ...]:
    norm = math.sqrt(sum(value * value for value in values))
    if norm == 0.0:
        return tuple(0.0 for _ in values)
    return tuple(value / norm for value in values)


def _dot(left: tuple[float, ...], right: tuple[float, ...]) -> float:
    return sum(a * b for a, b in zip(left, right, strict=True))
