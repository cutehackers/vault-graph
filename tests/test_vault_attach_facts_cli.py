"""The Vault command adapter `run_attach_facts` with `--replace-v1` (spec 2026-11-30-facts-backfill D6, D15, A4).

The Vault is a fake `tools/wiki/cli.py` that follows the planned vault-builder shape in
docs/contracts/vault-session-facts-v2.md: with `--replace-v1` and a `/2` input it replaces only a v1 attachment.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from tests.conftest import FakeFactExtractor
from tests.test_fact_worker import EX1, EX2, fact, part_text
from vault_graph.interface.composition.adapters.fact_backfill import (
    BackfillVault,
    backfill_facts_settings,
    find_backfill_targets,
    run_backfill_loop,
)
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import (
    run_attach_facts,
    supports_replace_v1,
)

PART = "raw/sessions/claude-code/2026-11-30-s-part1.md"

FAKE_CLI = r"""
import argparse, json, pathlib, sys
LOG = pathlib.Path(__LOG__)
parser = argparse.ArgumentParser()
sub = parser.add_subparsers(dest="group", required=True)
sessions = sub.add_parser("sessions").add_subparsers(dest="command", required=True)
attach = sessions.add_parser("attach-facts")
attach.add_argument("--session", required=True)
attach.add_argument("--facts", required=True)
attach.add_argument("--json", action="store_true")
if __REPLACE__:
    attach.add_argument("--replace-v1", action="store_true", help="replace a v1 attachment")
args = parser.parse_args()
with LOG.open("a", encoding="utf-8") as log:
    log.write(json.dumps({"argv": sys.argv[1:]}) + "\n")
forced = LOG.parent / "answer"
if forced.exists():
    status, code = forced.read_text().split()
    print(json.dumps({"status": status, "path": "x.facts.md"}))
    sys.exit(int(code))
part = pathlib.Path(args.session)
payload = json.loads(pathlib.Path(args.facts).read_text(encoding="utf-8"))
target = part.with_name(part.name[:-3] + ".facts.md")
relative = str(target.relative_to(pathlib.Path.cwd()))
replace = getattr(args, "replace_v1", False)
def answer(status, code, reason=None):
    print(json.dumps({"status": status, "path": relative, "reason": reason}))
    sys.exit(code)
if replace and payload["schema"] != "vault-session-facts-input/2":
    answer("rejected", 1, "bad_input")
version = "v2" if payload["schema"].endswith("/2") else "v1"
body = "---\nschema: vault-session-facts/" + version + "\n---\n"
if target.exists():
    if replace and "schema: vault-session-facts/v1\n" in target.read_text(encoding="utf-8"):
        target.write_text(body, encoding="utf-8")
        answer("replaced", 0)
    answer("exists", 0)
target.write_text(body, encoding="utf-8")
answer("written", 0)
"""


class Vault:
    def __init__(self, root: Path, log: Path) -> None:
        self.root = root
        self.log = log
        self.part = root / PART
        self.part.parent.mkdir(parents=True)
        self.part.write_text("part\n", encoding="utf-8")
        self.attachment = self.part.with_name(self.part.name[:-3] + ".facts.md")

    def install(self, *, replace: bool = True, source: str = FAKE_CLI) -> None:
        cli = self.root / "tools" / "wiki" / "cli.py"
        cli.parent.mkdir(parents=True, exist_ok=True)
        text = source.replace("__LOG__", repr(str(self.log))).replace("__REPLACE__", repr(replace))
        cli.write_text(text, encoding="utf-8")

    def calls(self) -> list[list[str]]:
        if not self.log.exists():
            return []
        return [json.loads(line)["argv"] for line in self.log.read_text(encoding="utf-8").splitlines()]

    def attach_v1(self) -> None:
        self.attachment.write_text("---\nschema: vault-session-facts/v1\n---\n", encoding="utf-8")


@pytest.fixture
def vault(tmp_path: Path) -> Vault:
    made = Vault(tmp_path / "vault", tmp_path / "attach.log")
    made.install()
    return made


def _input(tmp_path: Path, schema: str = "vault-session-facts-input/2") -> Path:
    path = tmp_path / "input.json"
    payload: dict[str, Any] = {"schema": schema, "facts": []}
    path.write_text(json.dumps(payload), encoding="utf-8")
    return path


def test_the_option_is_sent_only_when_asked(vault: Vault, tmp_path: Path) -> None:
    run_attach_facts(vault.root, vault.part, _input(tmp_path))
    vault.attachment.unlink()
    run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=False)
    vault.attachment.unlink()
    run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    calls = vault.calls()
    assert ["--replace-v1" in argv for argv in calls] == [False, False, True]


def test_a_v1_attachment_is_replaced(vault: Vault, tmp_path: Path) -> None:
    vault.attach_v1()
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    assert outcome.status == "replaced"
    assert outcome.path == PART[:-3] + ".facts.md"
    assert "schema: vault-session-facts/v2" in vault.attachment.read_text(encoding="utf-8")


def test_a_v2_attachment_stays_exists(vault: Vault, tmp_path: Path) -> None:
    vault.attachment.write_text("---\nschema: vault-session-facts/v2\n---\n", encoding="utf-8")
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    assert outcome.status == "exists"


def test_no_attachment_with_the_option_is_written(vault: Vault, tmp_path: Path) -> None:
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    assert outcome.status == "written"


def test_a_v1_input_with_the_option_is_rejected(vault: Vault, tmp_path: Path) -> None:
    vault.attach_v1()
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path, "vault-session-facts-input/1"), replace_v1=True)
    assert (outcome.status, outcome.reason) == ("rejected", "bad_input")


def test_without_the_option_a_v1_attachment_stays_exists(vault: Vault, tmp_path: Path) -> None:
    vault.attach_v1()
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path))
    assert outcome.status == "exists"
    assert "schema: vault-session-facts/v1" in vault.attachment.read_text(encoding="utf-8")


@pytest.mark.parametrize("code", ["1", "2", "3"])
def test_replaced_with_another_exit_code_is_failed(vault: Vault, tmp_path: Path, code: str) -> None:
    (vault.log.parent / "answer").write_text(f"replaced {code}\n")
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    expected = "writer_missing" if code == "2" else "failed"
    assert outcome.status == expected


def test_an_unknown_option_reads_as_writer_missing(vault: Vault, tmp_path: Path) -> None:
    vault.install(replace=False)
    vault.attach_v1()
    outcome = run_attach_facts(vault.root, vault.part, _input(tmp_path), replace_v1=True)
    assert outcome.status == "writer_missing"


def test_help_shows_the_option(vault: Vault) -> None:
    assert supports_replace_v1(vault.root) is True
    assert vault.calls() == []


def test_help_without_the_option_is_no(vault: Vault) -> None:
    vault.install(replace=False)
    assert supports_replace_v1(vault.root) is False


def test_help_without_the_command_is_no(vault: Vault) -> None:
    (vault.root / "tools" / "wiki" / "cli.py").unlink()
    assert supports_replace_v1(vault.root) is False


def test_a_failing_help_command_is_no(vault: Vault) -> None:
    vault.install(source="import sys\nprint('--replace-v1')\nsys.exit(3)\n")
    assert supports_replace_v1(vault.root) is False


def test_an_old_vault_without_attach_facts_is_no(vault: Vault) -> None:
    old = (
        "import argparse\nparser = argparse.ArgumentParser()\n"
        "sub = parser.add_subparsers(dest='group', required=True)\n"
        "sub.add_parser('sessions').add_subparsers(dest='command', required=True).add_parser('capture')\n"
        "parser.parse_args()\n"
    )
    vault.install(source=old)
    assert supports_replace_v1(vault.root) is False


# The backfill loop through this adapter and a fake Vault `cli.py` (A4, D6, I2, F2).

NONE_PART = "raw/sessions/claude-code/2026-11-30-a-part1.md"
V1_PART = "raw/sessions/claude-code/2026-11-30-b-part1.md"


def _backfill_vault(vault: Vault) -> None:
    vault.part.unlink()
    for relative, text in ((NONE_PART, part_text(1, EX1)), (V1_PART, part_text(1, EX2))):
        (vault.root / relative).write_text(text, encoding="utf-8")
    (vault.root / V1_PART).with_name(Path(V1_PART).name[:-3] + ".facts.md").write_text(
        "---\nschema: vault-session-facts/v1\n---\n", encoding="utf-8"
    )


def _files(root: Path) -> dict[str, bytes]:
    return {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file()}


def _backfill(vault: Vault, home: Path) -> list[str]:
    lines: list[str] = []
    found = find_backfill_targets([BackfillVault(name="v", root=vault.root)])
    run_backfill_loop(home, found, settings=backfill_facts_settings(home), on_line=lines.append)
    return lines


def test_backfill_sends_the_option_with_v1_parts_only(
    vault: Vault, tmp_path: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    _backfill_vault(vault)
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001"), fact("Asked about Busan.", "x0002")]
    before = _files(vault.root)

    lines = _backfill(vault, tmp_path / "home")

    assert lines == [f"v {NONE_PART} none written", f"v {V1_PART} v1 replaced"]
    calls = vault.calls()
    assert [argv[argv.index("--session") + 1] for argv in calls] == [
        str(vault.root / NONE_PART),
        str(vault.root / V1_PART),
    ]
    assert ["--replace-v1" in argv for argv in calls] == [False, True]
    after = _files(vault.root)
    changed = {path for path in after if before.get(path) != after[path]} | (set(before) - set(after))
    # Only the Vault command wrote: the two attachments.
    assert changed == {NONE_PART[:-3] + ".facts.md", V1_PART[:-3] + ".facts.md"}
    assert all("schema: vault-session-facts/v2" in after[path].decode() for path in changed)


def test_backfill_skips_only_v1_parts_when_the_vault_lacks_the_option(
    vault: Vault, tmp_path: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    vault.install(replace=False)
    _backfill_vault(vault)
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001"), fact("Asked about Busan.", "x0002")]
    before = _files(vault.root)

    lines = _backfill(vault, tmp_path / "home")

    assert lines == [f"v {NONE_PART} none written", f"v {V1_PART} v1 skipped blocked: replace-v1"]
    assert [[item.exchange_id for item in call] for call in fake_fact_extractor.calls] == [["x0001"]]
    assert ["--replace-v1" in argv for argv in vault.calls()] == [False]
    after = _files(vault.root)
    assert {path for path in after if before.get(path) != after[path]} == {NONE_PART[:-3] + ".facts.md"}
