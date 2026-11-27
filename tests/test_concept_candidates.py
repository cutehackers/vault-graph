"""Concept candidates by embedding rank (spec 2026-11-27-concept-dictionary-facts D4, I4, A2, A3)."""

from __future__ import annotations

import ast
import json
import math
import shutil
from pathlib import Path

import pytest

from vault_graph.errors import TextEmbeddingsError
from vault_graph.interface.composition.adapters import concept_candidates as module
from vault_graph.interface.composition.adapters.concept_candidates import (
    MAX_QUERY_CHARS,
    ConceptCandidates,
    ConceptCandidatesError,
    ConceptEmbedderLoader,
    concept_embeddings_config,
)
from vault_graph.interface.composition.adapters.text_embeddings import EMBEDDING_PRESETS
from vault_graph.operation.concepts.concept_dictionary import ConceptEntry
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput, EmbeddingModelSpec, EmbeddingVector

_SPEC = EmbeddingModelSpec(model_name="fake", model_version="1", dimensions=2, spec_version="fake-v1")


def _angle_vector(input_id: str, degrees: float) -> EmbeddingVector:
    radians = math.radians(degrees)
    return EmbeddingVector(input_id, (math.cos(radians), math.sin(radians)), _SPEC)


class FakeEmbedder:
    """Maps a term or query to a 2-D unit vector at the angle written after ``@`` in the text."""

    def __init__(self) -> None:
        self.document_calls: list[tuple[str, ...]] = []
        self.queries: list[str] = []

    def embed(self, inputs: tuple[EmbeddingInput, ...]) -> tuple[EmbeddingVector, ...]:
        self.document_calls.append(tuple(item.text for item in inputs))
        return tuple(_angle_vector(item.input_id, _angle(item.text)) for item in inputs)

    def embed_query(self, text: str) -> EmbeddingVector:
        self.queries.append(text)
        return _angle_vector("query", _angle(text))


def _angle(text: str) -> float:
    return float(text.split("@", 1)[1].split()[0]) if "@" in text else 0.0


class CountingFactory:
    def __init__(self) -> None:
        self.calls = 0
        self.embedder = FakeEmbedder()

    def __call__(self) -> FakeEmbedder:
        self.calls += 1
        return self.embedder


def _thirty_concepts() -> tuple[ConceptEntry, ...]:
    # Concept i sits at angle 3*i degrees. Concept 29 also has an alias at 1.5 degrees, so its best score
    # comes from the alias, not the name.
    entries = [
        ConceptEntry(name=f"c{i} @{3 * i}", aliases=(), path=f"wiki/concepts/c{i}.md", certified=True)
        for i in range(29)
    ]
    entries.append(ConceptEntry(name="far @87", aliases=("near @1.5",), path="wiki/concepts/far.md", certified=True))
    return tuple(entries)


def test_a3_twenty_nearest_by_best_of_name_and_alias() -> None:
    factory = CountingFactory()
    candidates = ConceptCandidates(_thirty_concepts(), ConceptEmbedderLoader(factory))

    (result,) = candidates.nearest(["query text @0"])

    assert len(result) == 20
    assert result[0].name == "c0 @0"
    assert result[1].name == "far @87"  # alias at 1.5 degrees beats the name at 87
    assert [entry.name for entry in result[2:]] == [f"c{i} @{3 * i}" for i in range(1, 19)]


def test_nearest_gives_one_tuple_per_text_in_order() -> None:
    candidates = ConceptCandidates(_thirty_concepts(), ConceptEmbedderLoader(CountingFactory()))

    first, second = candidates.nearest(["a @0", "b @85"], limit=3)

    assert [entry.name for entry in first] == ["c0 @0", "far @87", "c1 @3"]
    assert [entry.name for entry in second] == ["c28 @84", "far @87", "c27 @81"]


def test_query_is_first_2000_characters_of_text() -> None:
    factory = CountingFactory()
    candidates = ConceptCandidates(_thirty_concepts(), ConceptEmbedderLoader(factory))
    text = "x @10 " + "가" * 5000

    candidates.nearest([text])

    assert MAX_QUERY_CHARS == 2000
    assert factory.embedder.queries == [text[:2000]]


def test_small_dictionary_gives_every_concept() -> None:
    concepts = _thirty_concepts()[:5]
    candidates = ConceptCandidates(concepts, ConceptEmbedderLoader(CountingFactory()))

    (result,) = candidates.nearest(["q @12"])

    assert sorted(entry.name for entry in result) == sorted(entry.name for entry in concepts)
    assert result[0].name == "c4 @12"


def test_model_loads_once_and_names_embed_once_across_calls() -> None:
    factory = CountingFactory()
    loader = ConceptEmbedderLoader(factory)
    candidates = ConceptCandidates(_thirty_concepts(), loader)

    assert factory.calls == 0
    candidates.nearest(["a @0"])
    candidates.nearest(["b @5"])

    assert factory.calls == 1
    assert len(factory.embedder.document_calls) == 1
    assert set(factory.embedder.document_calls[0]) == {
        term for entry in _thirty_concepts() for term in (entry.name, *entry.aliases)
    }


def test_two_dictionaries_share_one_model_load() -> None:
    factory = CountingFactory()
    loader = ConceptEmbedderLoader(factory)

    ConceptCandidates(_thirty_concepts(), loader).nearest(["a @0"])
    ConceptCandidates(_thirty_concepts()[:3], loader).nearest(["a @0"])

    assert factory.calls == 1


def test_empty_dictionary_or_no_texts_never_loads_model() -> None:
    factory = CountingFactory()
    loader = ConceptEmbedderLoader(factory)

    assert ConceptCandidates((), loader).nearest(["a @0", "b @1"]) == ((), ())
    assert ConceptCandidates(_thirty_concepts(), loader).nearest([]) == ()
    assert factory.calls == 0


def test_load_failure_raises_candidates_error_once_and_is_remembered() -> None:
    calls = 0

    def broken() -> FakeEmbedder:
        nonlocal calls
        calls += 1
        raise TextEmbeddingsError("embedding model unavailable: not downloaded")

    loader = ConceptEmbedderLoader(broken)
    candidates = ConceptCandidates(_thirty_concepts(), loader)

    with pytest.raises(ConceptCandidatesError, match="not downloaded"):
        candidates.nearest(["a @0"])
    with pytest.raises(ConceptCandidatesError):
        candidates.nearest(["a @0"])
    assert calls == 1


def test_embed_failure_raises_candidates_error() -> None:
    class Broken(FakeEmbedder):
        def embed_query(self, text: str) -> EmbeddingVector:
            raise TextEmbeddingsError("onnx failed")

    candidates = ConceptCandidates(_thirty_concepts(), ConceptEmbedderLoader(Broken))

    with pytest.raises(ConceptCandidatesError, match="onnx failed"):
        candidates.nearest(["a @0"])


def test_limit_must_be_positive() -> None:
    candidates = ConceptCandidates(_thirty_concepts(), ConceptEmbedderLoader(CountingFactory()))
    with pytest.raises(ValueError):
        candidates.nearest(["a"], limit=0)


def test_a2_same_candidates_after_graph_home_is_removed(tmp_path: Path) -> None:
    graph_home = tmp_path / "graph-home"
    (graph_home / "configs").mkdir(parents=True)
    concepts = _thirty_concepts()
    texts = ["a @7", "b @50"]

    first = ConceptCandidates(concepts, ConceptEmbedderLoader(CountingFactory())).nearest(texts)
    shutil.rmtree(graph_home)
    second = ConceptCandidates(concepts, ConceptEmbedderLoader(CountingFactory())).nearest(texts)

    assert first == second
    assert not graph_home.exists()  # nothing was written to Graph Home


def test_config_uses_embedding_json_model_local_only_and_no_arena(tmp_path: Path) -> None:
    path = tmp_path / "embedding.json"
    path.write_text(json.dumps({"version": 1, "model": "e5-small", "models_dir": str(tmp_path / "models")}))

    config = concept_embeddings_config(path)

    assert config.preset == EMBEDDING_PRESETS["e5-small"]
    assert config.cache_dir == tmp_path / "models"
    assert config.local_files_only is True
    assert config.cpu_mem_arena is False


def test_config_defaults_to_arctic_m_without_file(tmp_path: Path) -> None:
    config = concept_embeddings_config(tmp_path / "missing.json")

    assert config.preset == EMBEDDING_PRESETS["arctic-m"]
    assert config.local_files_only is True
    assert config.cpu_mem_arena is False


def test_config_with_unknown_model_raises_candidates_error(tmp_path: Path) -> None:
    path = tmp_path / "embedding.json"
    path.write_text(json.dumps({"version": 1, "model": "nope", "models_dir": str(tmp_path)}))

    with pytest.raises(ConceptCandidatesError, match="nope"):
        concept_embeddings_config(path)


def test_loader_from_config_path_does_not_read_or_build_until_first_use(tmp_path: Path) -> None:
    path = tmp_path / "embedding.json"
    path.write_text(json.dumps({"version": 1, "model": "nope", "models_dir": str(tmp_path)}))

    loader = ConceptEmbedderLoader.from_config_path(path)  # bad file is not read yet

    with pytest.raises(ConceptCandidatesError, match="nope"):
        loader.get()


def test_a3_i4_module_imports_no_extractor_or_llm_module() -> None:
    source = Path(module.__file__).read_text(encoding="utf-8")
    imported: set[str] = set()
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.ImportFrom) and node.module:
            imported.add(node.module)
        elif isinstance(node, ast.Import):
            imported.update(alias.name for alias in node.names)
    leaf_names = {name.rsplit(".", 1)[-1] for name in imported}
    assert not any(leaf.startswith(("fact_", "llama_", "claude")) for leaf in leaf_names), imported
    assert not any("extract" in name for name in imported), imported
