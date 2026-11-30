"""One part through the fact worker's extraction path, outside the worker (spec 2026-11-30-facts-backfill D4).

`extract_part_facts` reads the part, finds concept candidates, reads and fills the cache in calls of at most 24,000
characters, and sends `/2` once through the injected attach runner. The extractor is injected too.
"""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from tests.conftest import FakeFactExtractor
from tests.test_fact_worker import EX1, EX2, PART1, exchange, fact, part_text
from vault_graph.interface.composition.adapters.concept_phrases import concept_phrases_path
from vault_graph.interface.composition.adapters.fact_cache import (
    FactCache,
    candidates_hash,
    exchange_content_hash,
)
from vault_graph.interface.composition.adapters.fact_extractor import ExtractedFact, FactExtractorUnavailable
from vault_graph.interface.composition.adapters.fact_worker import (
    PartFactsResult,
    extract_part_facts,
    fact_concepts,
)
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import (
    ATTACH_FACTS_INPUT_SCHEMA_V2,
    AttachFactsOutcome,
)
from vault_graph.operation.scope.facts_settings import default_facts_settings

LLAMA = default_facts_settings("llama-server")
LONG_A = exchange("x0101", "2023-05-20T10:00:00.000Z", "a" * 20_000, "ok")
LONG_B = exchange("x0102", "2023-05-21T10:00:00.000Z", "b" * 20_000, "ok")


class FakeAttach:
    """Records each call and the input it was given, and answers with `outcome`."""

    def __init__(self, outcome: AttachFactsOutcome | None = None) -> None:
        self.outcome = outcome or AttachFactsOutcome(status="written", path="x.facts.md")
        self.calls: list[tuple[Path, Path, dict[str, Any]]] = []

    def __call__(self, vault_root: Path, part_path: Path, input_path: Path) -> AttachFactsOutcome:
        self.calls.append((vault_root, part_path, json.loads(input_path.read_text(encoding="utf-8"))))
        return self.outcome


@pytest.fixture
def vault_root(tmp_path: Path) -> Path:
    root = tmp_path / "vault"
    root.mkdir()
    return root


@pytest.fixture
def graph_home(tmp_path: Path) -> Path:
    home = tmp_path / "graph-home"
    home.mkdir()
    return home


@pytest.fixture
def cache(tmp_path: Path) -> FactCache:
    return FactCache(tmp_path / "cache")


def add_part(vault_root: Path, text: str, relative: str = PART1) -> str:
    path = vault_root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return relative


def run(
    graph_home: Path,
    vault_root: Path,
    cache: FactCache,
    extractor: FakeFactExtractor,
    attach: FakeAttach,
    should_stop: Callable[[], bool] = lambda: False,
) -> PartFactsResult:
    return extract_part_facts(
        graph_home,
        vault_root,
        PART1,
        settings=LLAMA,
        extractor=extractor,
        cache=cache,
        attach=attach,
        should_stop=should_stop,
    )


def test_extracts_with_the_given_extractor_and_sends_input_2_once(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1, EX2))
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001"), fact("Appraiser in Haeundae.", "x0002")]
    attach = FakeAttach()

    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach)

    assert result.status == "sent"
    assert result.outcome == attach.outcome
    assert fake_fact_extractor.settings == []  # nothing built through the worker's extractor selection
    assert [item.exchange_id for item in fake_fact_extractor.calls[0]] == ["x0001", "x0002"]
    [(root, part_path, payload)] = attach.calls
    assert (root, part_path) == (vault_root, vault_root / PART1)
    assert payload["schema"] == ATTACH_FACTS_INPUT_SCHEMA_V2
    assert (payload["extractor"], payload["model"]) == ("llama-server", LLAMA.model)
    assert [item["exchange_id"] for item in payload["facts"]] == ["x0001", "x0002"]
    assert list((graph_home / "facts" / "inputs").iterdir()) == []


def test_uses_the_worker_cache_key_and_a_second_run_calls_no_extractor(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    body = EX1.split("-->\n", 1)[1].strip()

    run(graph_home, vault_root, cache, fake_fact_extractor, FakeAttach())
    second = FakeAttach()
    result = run(graph_home, vault_root, cache, fake_fact_extractor, second)

    assert len(fake_fact_extractor.calls) == 1
    assert cache.get("llama-server", LLAMA.model, exchange_content_hash(body), candidates_hash(())) is not None
    assert result.status == "sent"
    assert second.calls[0][2]["facts"][0]["text"] == "Inherited jewelry."


def test_no_facts_attaches_nothing(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))
    attach = FakeAttach()

    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach)

    assert result.status == "no_facts"
    assert result.outcome is None
    assert attach.calls == []


@pytest.mark.parametrize("text", [None, "---\nschema: vault-session/v1\n---\n\nhello\n"])
def test_a_part_that_cannot_be_read_is_unreadable(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor, text: str | None
) -> None:
    if text is not None:
        add_part(vault_root, text)
    attach = FakeAttach()

    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach)

    assert result.status == "unreadable"
    assert result.message
    assert fake_fact_extractor.calls == []
    assert attach.calls == []


def test_stop_before_a_call_keeps_finished_calls_in_the_cache(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, LONG_A, LONG_B))
    fake_fact_extractor.facts = [fact("Long A.", "x0101"), fact("Long B.", "x0102")]
    asked: list[int] = []

    def stop_after_first_call() -> bool:
        asked.append(len(fake_fact_extractor.calls))
        return len(fake_fact_extractor.calls) >= 1

    attach = FakeAttach()
    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach, should_stop=stop_after_first_call)

    assert result.status == "stopped"
    assert asked == [0, 1]
    assert [[item.exchange_id for item in call] for call in fake_fact_extractor.calls] == [["x0101"]]
    assert attach.calls == []

    again = FakeAttach()
    result = run(graph_home, vault_root, cache, fake_fact_extractor, again, should_stop=lambda: False)

    assert result.status == "sent"
    assert [[item.exchange_id for item in call] for call in fake_fact_extractor.calls] == [["x0101"], ["x0102"]]
    assert [item["exchange_id"] for item in again.calls[0][2]["facts"]] == ["x0101", "x0102"]


def test_stop_from_the_start_makes_no_call(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))

    result = run(graph_home, vault_root, cache, fake_fact_extractor, FakeAttach(), should_stop=lambda: True)

    assert result.status == "stopped"
    assert fake_fact_extractor.calls == []


def test_stop_is_not_asked_when_every_exchange_is_cached(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    run(graph_home, vault_root, cache, fake_fact_extractor, FakeAttach())

    result = run(graph_home, vault_root, cache, fake_fact_extractor, FakeAttach(), should_stop=lambda: True)

    assert result.status == "sent"


def test_extractor_failure_is_a_result_and_keeps_earlier_calls(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, LONG_A, LONG_B))
    fake_fact_extractor.facts = [fact("Long A.", "x0101")]
    original = FakeFactExtractor.extract

    def fail_second_call(exchanges: Any) -> Any:
        if fake_fact_extractor.calls:
            fake_fact_extractor.calls.append(list(exchanges))
            raise FactExtractorUnavailable("server went away")
        return original(fake_fact_extractor, exchanges)

    fake_fact_extractor.extract = fail_second_call  # type: ignore[method-assign]
    attach = FakeAttach()

    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach)

    assert (result.status, result.message) == ("extractor_unavailable", "server went away")
    assert attach.calls == []
    body = LONG_A.split("-->\n", 1)[1].strip()
    assert cache.get("llama-server", LLAMA.model, exchange_content_hash(body), candidates_hash(())) is not None


def test_a_rejected_input_2_is_returned_and_not_sent_again_as_input_1(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    attach = FakeAttach(AttachFactsOutcome(status="rejected", reason="bad_input"))

    result = run(graph_home, vault_root, cache, fake_fact_extractor, attach)

    assert result.status == "sent"
    assert result.outcome is not None and result.outcome.reason == "bad_input"
    assert len(attach.calls) == 1


def test_concepts_count_new_phrases_and_send_them_without_the_prefix(
    graph_home: Path, vault_root: Path, cache: FactCache, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_part(vault_root, part_text(1, EX1))
    fake_fact_extractor.facts = [
        ExtractedFact(text="Inherited jewelry.", date="2023-05-20", exchange_id="x0001", concepts=("new:보석 감정",))
    ]
    attach = FakeAttach()

    result = extract_part_facts(
        graph_home,
        vault_root,
        PART1,
        settings=LLAMA,
        extractor=fake_fact_extractor,
        cache=cache,
        attach=attach,
        concepts=fact_concepts(graph_home),
    )

    assert result.status == "sent"
    assert fake_fact_extractor.calls[0][0].candidates == ()
    assert attach.calls[0][2]["facts"][0]["concepts"] == ["보석 감정"]
    assert "보석 감정" in concept_phrases_path(graph_home).read_text(encoding="utf-8")
