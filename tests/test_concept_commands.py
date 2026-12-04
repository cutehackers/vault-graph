"""`vg concepts propose` (spec 2026-11-27-concept-dictionary-facts D9, D10, I3).

The Vault command is a fake `tools/wiki/cli.py`: `review propose` writes a review item. The embedding model is a
fake loader. Nothing reaches a real model, a real Vault tool or the network.
"""

from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import pytest
from typer.testing import CliRunner

from vault_graph.interface.cli import concept_commands
from vault_graph.interface.cli.main import app
from vault_graph.interface.composition.adapters.concept_candidates import ConceptEmbedderLoader
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput, EmbeddingModelSpec, EmbeddingVector

runner = CliRunner()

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


def phrase_rows(home: Path, vault: Vault) -> dict[str, Any]:
    rows, warning = ConceptPhrases(concept_phrases_path(home)).read(vault.root)
    assert warning is None
    return {row.phrase: row for row in rows}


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
