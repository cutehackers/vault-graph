"""`vg concepts pilot` and `vg concepts propose` (spec 2026-11-27-concept-dictionary-facts D9, D10, D11, I3, F10, A11).

The Vault command is a fake `tools/wiki/cli.py`: `review propose` writes a review item, `sessions attach-facts` only
logs the call. The extractor is the conftest fake, llama-server is the conftest health fake, and the embedding model
is a fake loader. Nothing reaches a real model, a real Vault tool or the network.
"""

from __future__ import annotations

import json
import math
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any

import pytest
from typer.testing import CliRunner

from tests.conftest import FakeFactExtractor, FakeLlamaHealth
from vault_graph.interface.cli import concept_commands
from vault_graph.interface.cli.main import app
from vault_graph.interface.composition.adapters.concept_candidates import ConceptEmbedderLoader
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.interface.composition.adapters.fact_cache import (
    FactCache,
    candidates_hash,
    exchange_content_hash,
    fact_cache_dir,
)
from vault_graph.interface.composition.adapters.fact_extractor import ExtractedFact, FactExtractorUnavailable
from vault_graph.operation.scope.facts_settings import FactsSettings, facts_settings_path, save_facts_settings
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput, EmbeddingModelSpec, EmbeddingVector

runner = CliRunner()
START = datetime(2026, 11, 1, 9, 0, tzinfo=UTC)
PHRASE = "facts contract"

FAKE_VAULT_CLI = r"""
import argparse, hashlib, json, pathlib, sys
LOG = pathlib.Path(__LOG__)
parser = argparse.ArgumentParser()
sub = parser.add_subparsers(dest="group", required=True)
sessions = sub.add_parser("sessions").add_subparsers(dest="command", required=True)
attach = sessions.add_parser("attach-facts")
attach.add_argument("--session", required=True)
attach.add_argument("--facts", required=True)
attach.add_argument("--json", action="store_true")
review = sub.add_parser("review").add_subparsers(dest="command", required=True)
propose = review.add_parser("propose")
propose.add_argument("--draft", required=True)
propose.add_argument("--summary", required=True)
propose.add_argument("--json", action="store_true")
args = parser.parse_args()
with LOG.open("a", encoding="utf-8") as log:
    log.write(json.dumps({"argv": sys.argv[1:]}) + "\n")
if args.group == "sessions":
    print(json.dumps({"status": "rejected", "reason": "not_in_this_test", "path": None, "facts": 0}))
    sys.exit(1)
raw = pathlib.Path(args.draft).read_bytes()
review_id = "2026-11-27-memory-" + hashlib.sha256(raw).hexdigest()[:8]
queue = pathlib.Path("scratch/review")
queue.mkdir(parents=True, exist_ok=True)
(queue / (review_id + ".draft.json")).write_bytes(raw)
(queue / (review_id + ".md")).write_text(
    "---\ntype: memory-proposal\nstatus: pending\nsummary: " + args.summary + "\n---\n", encoding="utf-8"
)
print(json.dumps({"format": "vault-review-result/v1", "status": "proposed",
                  "review_path": "scratch/review/" + review_id + ".md", "messages": []}))
"""


class Vault:
    def __init__(self, root: Path, log: Path) -> None:
        self.root = root
        self.log = log

    def add(self, relative: str, text: str) -> str:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return relative

    def calls(self) -> list[list[str]]:
        if not self.log.exists():
            return []
        return [json.loads(line)["argv"] for line in self.log.read_text(encoding="utf-8").splitlines()]

    def files(self) -> set[str]:
        return {path.relative_to(self.root).as_posix() for path in self.root.rglob("*") if path.is_file()}


@pytest.fixture
def vault(tmp_path: Path) -> Vault:
    (tmp_path / "outside").mkdir()
    created = Vault(tmp_path / "vault", tmp_path / "outside" / "vault-calls.jsonl")
    created.root.mkdir()
    cli = created.root / "tools" / "wiki" / "cli.py"
    cli.parent.mkdir(parents=True)
    cli.write_text(FAKE_VAULT_CLI.replace("__LOG__", repr(str(created.log))), encoding="utf-8")
    return created


@pytest.fixture
def home(tmp_path: Path, vault: Vault) -> Path:
    graph_home = tmp_path / "state"
    result = runner.invoke(app, ["init", "--vault", str(vault.root), "--graph-home", str(graph_home)])
    assert result.exit_code == 0, result.output
    # Fact extraction is off: the pilot still runs (D11).
    save_facts_settings(facts_settings_path(graph_home), FactsSettings(False, "claude", None, "claude-model"))
    return graph_home


_SPEC = EmbeddingModelSpec(model_name="fake", model_version="1", dimensions=2, spec_version="fake-v1")


class FakeEmbedder:
    """Every text gets the same vector, so all phrases fall into one group."""

    def embed(self, inputs: tuple[EmbeddingInput, ...]) -> tuple[EmbeddingVector, ...]:
        return tuple(EmbeddingVector(item.input_id, (1.0, 0.0), _SPEC) for item in inputs)

    def embed_query(self, text: str) -> EmbeddingVector:
        return EmbeddingVector("query", (math.cos(0.1), math.sin(0.1)), _SPEC)


@pytest.fixture(autouse=True)
def fake_loader(monkeypatch: pytest.MonkeyPatch) -> list[int]:
    builds: list[int] = []

    def factory() -> FakeEmbedder:
        builds.append(1)
        return FakeEmbedder()

    monkeypatch.setattr(concept_commands, "_concept_loader", lambda graph_home: ConceptEmbedderLoader(factory))
    return builds


def exchange_id(index: int) -> str:
    return f"x{index:04d}"


def add_parts(vault: Vault, count: int) -> list[str]:
    """`count` v2 parts, part `i` starting `i` hours after START, one exchange each. Returned oldest first."""
    parts: list[str] = []
    for index in range(count):
        started = (START + timedelta(hours=index)).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        session = f"00000000-0000-0000-0000-{index:012d}"
        ex = exchange_id(index)
        text = (
            "---\nschema: vault-session/v2\nagent: claude-code\n"
            f'session_id: "{session}"\npart: 1\nfirst_turn_at: "{started}"\n---\n\n'
            f"## Question {index} {started} · {ex}\n"
            f"<!-- vg:exchange id={ex} scope=main started={started} ended={started} tools= errors=0 "
            "outcome=answered files= -->\n\n"
            f"### user · {started} · {ex}\n\nWhat changed in the facts contract {index}?\n\n"
            f"### assistant · {started} · a-{ex}\n\nIt now carries concepts.\n"
        )
        parts.append(vault.add(f"raw/sessions/claude-code/{started[:10]}-{session}-part1.md", text))
    return parts


def facts_for(count: int) -> list[ExtractedFact]:
    return [
        ExtractedFact(
            text=f"Fact {index}.", date="2026-11-01", exchange_id=exchange_id(index), concepts=(f"new:{PHRASE}",)
        )
        for index in range(count)
    ]


def pilot(home: Path, *extra: str) -> Any:
    return runner.invoke(app, ["concepts", "pilot", "--vault", "default", "--graph-home", str(home), *extra])


def phrase_rows(home: Path, vault: Vault) -> dict[str, Any]:
    rows, warning = ConceptPhrases(concept_phrases_path(home)).read(vault.root)
    assert warning is None
    return {row.phrase: row for row in rows}


def test_pilot_extracts_the_20_most_recent_v2_parts_and_writes_only_a_review_item(
    home: Path, vault: Vault, fake_fact_extractor: FakeFactExtractor
) -> None:
    parts = add_parts(vault, 25)
    vault.add(
        "raw/sessions/claude-code/2026-12-01-old-part1.md",
        '---\nschema: vault-session/v1\nsession_id: "old"\nfirst_turn_at: "2026-12-01T00:00:00Z"\n---\n',
    )
    vault.add("raw/sessions/claude-code/2026-12-01-x.facts.md", "---\nschema: vault-session-facts/v1\n---\n")
    fake_fact_extractor.facts = facts_for(25)
    before = vault.files()

    result = pilot(home, "--extractor", "claude")

    assert result.exit_code == 0, result.output
    sent = {item.exchange_id for call in fake_fact_extractor.calls for item in call}
    assert sent == {exchange_id(index) for index in range(5, 25)}
    assert len(fake_fact_extractor.calls) == 20
    assert all(settings.extractor == "claude" for settings in fake_fact_extractor.settings)
    # I3: no attach, and the only new Vault files are the review item and its draft copy.
    assert all(call[:2] != ["sessions", "attach-facts"] for call in vault.calls())
    added = vault.files() - before
    assert added and all(path.startswith("scratch/review/") for path in added)
    assert [call[:2] for call in vault.calls()] == [["review", "propose"]]
    # The phrase was counted in 20 parts and proposed with --min-parts 1.
    row = phrase_rows(home, vault)[PHRASE]
    assert set(row.parts) == set(parts[5:]) and row.state == "pending"
    assert row.review_path is not None and (vault.root / row.review_path).is_file()
    assert "pilot: parts=20" in result.output and "proposed: new" in result.output


def test_pilot_proposes_a_phrase_seen_in_one_part(
    home: Path, vault: Vault, fake_fact_extractor: FakeFactExtractor
) -> None:
    add_parts(vault, 1)
    fake_fact_extractor.facts = facts_for(1)

    result = pilot(home, "--extractor", "claude", "--parts", "5")

    assert result.exit_code == 0, result.output
    assert phrase_rows(home, vault)[PHRASE].state == "pending"
    assert [call[:2] for call in vault.calls()] == [["review", "propose"]]


def test_pilot_with_llama_server_not_answering_stops_without_calling_claude(
    home: Path, vault: Vault, fake_fact_extractor: FakeFactExtractor, fake_llama_health: FakeLlamaHealth
) -> None:
    add_parts(vault, 3)
    fake_llama_health.up = False

    result = pilot(home, "--extractor", "llama-server")

    assert result.exit_code == 1
    assert "Start llama-server and run again" in result.output
    assert fake_fact_extractor.settings == [] and fake_fact_extractor.calls == []
    assert vault.calls() == []


def test_pilot_stops_when_llama_server_goes_away_and_keeps_finished_parts(
    home: Path,
    vault: Vault,
    fake_fact_extractor: FakeFactExtractor,
    fake_llama_health: FakeLlamaHealth,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    parts = add_parts(vault, 5)
    fake_llama_health.up = True
    fake_fact_extractor.facts = facts_for(5)
    calls: list[int] = []
    original = fake_fact_extractor.extract

    def extract(exchanges: Any) -> list[ExtractedFact]:
        calls.append(1)
        if len(calls) == 3:
            raise FactExtractorUnavailable("connection refused")
        return original(exchanges)

    monkeypatch.setattr(fake_fact_extractor, "extract", extract)

    result = pilot(home, "--extractor", "llama-server")

    assert result.exit_code == 1
    assert "Start llama-server and run again" in result.output
    assert len(calls) == 3
    assert {settings.extractor for settings in fake_fact_extractor.settings} == {"llama-server"}
    # The two newest parts finished: their cache entries and phrases stay. Nothing was proposed.
    finished = parts[3:]
    row = phrase_rows(home, vault)[PHRASE]
    assert set(row.parts) == set(finished) and row.state == "new"
    cache = FactCache(fact_cache_dir(home))
    for part in finished:
        text = (vault.root / part).read_text(encoding="utf-8")
        body = text.split("-->\n", 1)[1].strip()
        settings = fake_fact_extractor.settings[0]
        cached = cache.get(settings.extractor, settings.model, exchange_content_hash(body), candidates_hash(()))
        assert cached is not None
    assert vault.calls() == []


def test_propose_sends_only_phrases_seen_in_two_parts_by_default(home: Path, vault: Vault) -> None:
    phrases = ConceptPhrases(concept_phrases_path(home))
    phrases.record(vault.root, "raw/sessions/a.md", [("session facts", "Fact A."), ("one-off", "Fact B.")])
    phrases.record(vault.root, "raw/sessions/b.md", [("session facts", "Fact C.")])
    before = vault.files()

    result = runner.invoke(app, ["concepts", "propose", "--vault", "default", "--graph-home", str(home)])

    assert result.exit_code == 0, result.output
    rows = phrase_rows(home, vault)
    assert rows["session facts"].state == "pending" and rows["one-off"].state == "new"
    assert [call[:2] for call in vault.calls()] == [["review", "propose"]]
    assert all(path.startswith("scratch/review/") for path in vault.files() - before)

    again = runner.invoke(app, ["concepts", "propose", "--vault", "default", "--graph-home", str(home)])
    assert again.exit_code == 0, again.output
    assert len(vault.calls()) == 1 and "waiting: session facts" in again.output


def test_unknown_vault_exits_1(home: Path) -> None:
    result = runner.invoke(app, ["concepts", "propose", "--vault", "nope", "--graph-home", str(home)])
    assert result.exit_code == 1 and "unknown Vault nope" in result.output
