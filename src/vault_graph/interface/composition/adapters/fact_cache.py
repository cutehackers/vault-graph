"""Cache of extracted facts by exchange content and concept candidates (spec 2026-11-16 D20, F8, F9).

The key is (extractor, model, schema version, sha256 of the exchange text, sha256 of the exchange's concept
candidates). An exchange that comes back in a new part with the same text and the same candidates is not extracted
again, and a job whose attachment could not be written is written later from the cache without calling the
extractor. An entry with no facts records "no facts" for that exchange. When the concept dictionary changes the
candidates of an exchange, its entry misses and the exchange is extracted again (spec 2026-11-27-concept-dictionary-
facts D8, I5, F8).

Entries live in `<cache dir>/<key[:2]>/<key>.json`, `{"schema": "vault-graph-facts-cache/1", "extractor", "model",
"schema_version", "exchange_sha256", "candidates_sha256", "facts": [{"text", "date", "kind", "concepts"}]}`.
`kind` is null when the extractor answered `other`. `concepts` is a list of `{"concept", "new"}`: the model's
phrase with any `new:` prefix removed, and whether it had the prefix, so an answer read back from the cache counts
its new phrases again. The default cache dir is `<graph-home>/facts/cache`. LongMemEval passes one folder for all
its Graph Homes. Exchange ids are not cached: the same text may carry another id in another part.

Candidate lists are cached too, in `<cache dir>/candidates/<key[:2]>/<key>.json`, `{"schema":
"vault-graph-concept-candidates/1", "candidates": [<name>, ...]}`. The key is the sha256 of the dictionary
fingerprint (the embedded terms and the embedding settings) and the query text. With it a run whose exchanges are
all cached finds their candidates, and so their fact entries, without loading the embedding model (spec 2026-11-27
D4). Deleting the folder only costs one model load: the same dictionary gives the same candidates again.
"""

from __future__ import annotations

import hashlib
import json
import os
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from vault_graph.interface.composition.adapters.fact_extractor import NAMED_FACT_KINDS, NEW_CONCEPT_PREFIX
from vault_graph.operation.concepts.concept_dictionary import valid_concept

FACT_SCHEMA_VERSION = 3
"""Version of the fact schema and prompt. Raising it makes every cached entry a miss."""

_CACHE_FORMAT = "vault-graph-facts-cache/1"
_CANDIDATES_FORMAT = "vault-graph-concept-candidates/1"
_CANDIDATES_DIR = "candidates"


@dataclass(frozen=True)
class CachedFact:
    text: str
    date: str
    kind: str | None = None
    """One of `NAMED_FACT_KINDS`, or None for no kind."""
    concepts: tuple[str, ...] = ()
    """The model's concepts as `ExtractedFact.concepts` holds them: a new phrase keeps its `new:` prefix."""


def fact_cache_dir(graph_home: Path) -> Path:
    return graph_home / "facts" / "cache"


def exchange_content_hash(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def candidates_hash(candidates: Sequence[str]) -> str:
    """sha256 of the candidate names joined by `\\n` in order. No candidates hash the empty string (D8)."""
    return hashlib.sha256("\n".join(candidates).encode("utf-8")).hexdigest()


class FactCache:
    def __init__(self, root: Path) -> None:
        self.root = root

    def get(self, extractor: str, model: str, content_hash: str, candidates_sha256: str) -> list[CachedFact] | None:
        """The cached facts, `[]` for "no facts", or None when there is no usable entry."""
        path = self._path(extractor, model, content_hash, candidates_sha256)
        payload = _read_json(path)
        if not isinstance(payload, dict) or payload.get("schema") != _CACHE_FORMAT:
            return None
        if (
            payload.get("extractor"),
            payload.get("model"),
            payload.get("schema_version"),
            payload.get("exchange_sha256"),
            payload.get("candidates_sha256"),
        ) != (extractor, model, FACT_SCHEMA_VERSION, content_hash, candidates_sha256):
            return None
        facts = payload.get("facts")
        if not isinstance(facts, list):
            return None
        cached: list[CachedFact] = []
        for item in facts:
            fact = _cached_fact(item)
            if fact is None:
                return None
            cached.append(fact)
        return cached

    def put(
        self, extractor: str, model: str, content_hash: str, candidates_sha256: str, facts: list[CachedFact]
    ) -> None:
        payload = {
            "schema": _CACHE_FORMAT,
            "extractor": extractor,
            "model": model,
            "schema_version": FACT_SCHEMA_VERSION,
            "exchange_sha256": content_hash,
            "candidates_sha256": candidates_sha256,
            "facts": [
                {
                    "text": fact.text,
                    "date": fact.date,
                    "kind": fact.kind,
                    "concepts": [
                        {
                            "concept": concept.removeprefix(NEW_CONCEPT_PREFIX),
                            "new": concept.startswith(NEW_CONCEPT_PREFIX),
                        }
                        for concept in fact.concepts
                    ],
                }
                for fact in facts
            ],
        }
        _write_json(self._path(extractor, model, content_hash, candidates_sha256), payload, ".entry-")

    def get_candidates(self, key: str) -> tuple[str, ...] | None:
        """Candidate names cached under `key`, or None when there is no usable entry."""
        payload = _read_json(self._candidates_path(key))
        if not isinstance(payload, dict) or payload.get("schema") != _CANDIDATES_FORMAT:
            return None
        names = payload.get("candidates")
        if not isinstance(names, list) or not all(isinstance(name, str) and valid_concept(name) for name in names):
            return None
        return tuple(names)

    def put_candidates(self, key: str, candidates: Sequence[str]) -> None:
        payload = {"schema": _CANDIDATES_FORMAT, "candidates": list(candidates)}
        _write_json(self._candidates_path(key), payload, ".candidates-")

    def _path(self, extractor: str, model: str, content_hash: str, candidates_sha256: str) -> Path:
        key = hashlib.sha256(
            "\0".join((extractor, model, str(FACT_SCHEMA_VERSION), content_hash, candidates_sha256)).encode("utf-8")
        ).hexdigest()
        return self.root / key[:2] / f"{key}.json"

    def _candidates_path(self, key: str) -> Path:
        return self.root / _CANDIDATES_DIR / key[:2] / f"{key}.json"


def _cached_fact(item: Any) -> CachedFact | None:
    if not isinstance(item, dict):
        return None
    if not isinstance(item.get("text"), str) or not isinstance(item.get("date"), str):
        return None
    kind = item.get("kind")
    if kind is not None and kind not in NAMED_FACT_KINDS:
        return None
    concepts = item.get("concepts")
    if not isinstance(concepts, list):
        return None
    kept: list[str] = []
    for concept in concepts:
        if not isinstance(concept, dict):
            return None
        name, new = concept.get("concept"), concept.get("new")
        if not isinstance(name, str) or not isinstance(new, bool) or not valid_concept(name):
            return None
        kept.append(NEW_CONCEPT_PREFIX + name if new else name)
    return CachedFact(text=item["text"], date=item["date"], kind=kind, concepts=tuple(kept))


def _read_json(path: Path) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return None


def _write_json(path: Path, payload: dict[str, Any], prefix: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, prefix=prefix, suffix=".tmp", delete=False
        ) as stream:
            temporary = stream.name
            json.dump(payload, stream, ensure_ascii=False)
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None and os.path.exists(temporary):
            os.unlink(temporary)
