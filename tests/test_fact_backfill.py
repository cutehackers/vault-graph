"""Facts backfill (spec 2026-11-30-facts-backfill)."""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import shutil
import signal
from collections.abc import Callable, Iterator, Sequence
from datetime import UTC, datetime, timedelta, timezone
from pathlib import Path
from typing import Any

import pytest

from tests.conftest import FakeFactExtractor
from tests.test_fact_worker import EX1, EX2, fact, part_text
from tests.test_fact_worker_part import LONG_A, LONG_B
from tests.test_llama_server_process import FakeClock, FakeHealth, FakeSignals, FakeStarter
from vault_graph.interface.composition.adapters import fact_extractor_selection
from vault_graph.interface.composition.adapters.fact_backfill import (
    BackfillLoopResult,
    BackfillRun,
    BackfillServer,
    BackfillTarget,
    BackfillVault,
    VaultTargets,
    backfill_facts_settings,
    backfill_state_path,
    backfill_vaults,
    find_backfill_targets,
    load_backfill_state,
    pending_targets,
    run_backfill_loop,
    run_fact_backfill,
)
from vault_graph.interface.composition.adapters.fact_cache import (
    FactCache,
    candidates_hash,
    exchange_content_hash,
    fact_cache_dir,
)
from vault_graph.interface.composition.adapters.fact_extractor import FactExtractorUnavailable
from vault_graph.interface.composition.adapters.fact_worker import FACTS_WORKER_LOCK
from vault_graph.interface.composition.adapters.llama_server_process import LlamaServerProcess, ServerReadiness
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import (
    ATTACH_FACTS_INPUT_SCHEMA_V2,
    AttachFactsOutcome,
)
from vault_graph.operation.integration.vault_map import VaultMap, VaultMapError, load_vault_map
from vault_graph.operation.scope.backfill_settings import BackfillSettings
from vault_graph.operation.scope.facts_settings import (
    LOCAL_FACTS_ENDPOINT,
    FactsSettings,
    facts_settings_path,
    local_facts_model,
)


def _part(root: Path, relative: str, *, schema: str = "vault-session/v2", session_id: str | None = "s1") -> Path:
    path = root / "raw" / "sessions" / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["---", f"schema: {schema}"]
    if session_id is not None:
        lines.append(f"session_id: {session_id}")
    lines += ["---", "", "body", ""]
    path.write_text("\n".join(lines), encoding="utf-8")
    return path


def _facts(part: Path, schema: str) -> None:
    part.with_name(part.name[: -len(".md")] + ".facts.md").write_text(
        f"---\nschema: {schema}\nsession_id: s1\n---\n\nfacts\n", encoding="utf-8"
    )


def _map(tmp_path: Path, vaults: dict[str, Path]) -> Path:
    path = tmp_path / "vault-map.json"
    data = {
        "version": 2,
        "vaults": {name: {"path": str(root), "role": "project"} for name, root in vaults.items()},
        "projects": {},
    }
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def test_targets_are_parts_without_or_with_v1_facts_in_order(tmp_path: Path) -> None:
    # A1: two Vaults, one missing root, one without raw/sessions.
    beta = tmp_path / "beta"
    _part(beta, "claude-code/b-none.md")
    _facts(_part(beta, "claude-code/a-v1.md"), "vault-session-facts/v1")
    _facts(_part(beta, "claude-code/c-v2.md"), "vault-session-facts/v2")
    _facts(_part(beta, "claude-code/d-unknown.md"), "vault-session-facts/v9")
    _part(beta, "claude-code/e-no-id.md", session_id=None)
    _part(beta, "claude-code/f-v1-session.md", schema="vault-session/v1")
    _part(beta, "claude-code/nested/a-none.md")
    _facts(_part(beta, "codex/z-v1.md"), "vault-session-facts/v1")
    alpha = tmp_path / "alpha"
    _part(alpha, "claude-code/only.md")
    gone = tmp_path / "gone"
    personal = tmp_path / "personal"
    personal.mkdir()
    vault_map = load_vault_map(_map(tmp_path, {"beta": beta, "personal": personal, "gone": gone, "alpha": alpha}))

    vaults = backfill_vaults(vault_map)
    assert [vault.name for vault in vaults] == ["alpha", "beta", "gone", "personal"]

    lines: list[str] = []
    found = find_backfill_targets(vaults, on_line=lines.append)

    assert [item.vault.name for item in found] == ["alpha", "beta", "gone", "personal"]
    by_name = {item.vault.name: item for item in found}
    assert [(t.path, t.attachment) for t in by_name["alpha"].targets] == [("raw/sessions/claude-code/only.md", "none")]
    assert [(t.path, t.attachment) for t in by_name["beta"].targets] == [
        ("raw/sessions/claude-code/b-none.md", "none"),
        ("raw/sessions/claude-code/nested/a-none.md", "none"),
        ("raw/sessions/claude-code/a-v1.md", "v1"),
        ("raw/sessions/codex/z-v1.md", "v1"),
    ]
    first = by_name["beta"].targets[0]
    assert first.vault == "beta"
    assert first.session_id == "s1"
    assert first.part_file == beta / "raw/sessions/claude-code/b-none.md"
    assert first.facts_file == beta / "raw/sessions/claude-code/b-none.facts.md"

    assert by_name["gone"].missing
    assert by_name["gone"].targets == ()
    assert not by_name["personal"].missing
    assert by_name["personal"].targets == ()

    assert lines == [
        "beta raw/sessions/claude-code/d-unknown.md - skipped facts_schema_unknown vault-session-facts/v9",
        "gone - - failed vault_missing",
    ]
    assert by_name["beta"].notices == (lines[0],)


def test_unreadable_attachment_is_reported_and_skipped(tmp_path: Path) -> None:
    root = tmp_path / "vault"
    part = _part(root, "claude-code/p.md")
    part.with_name("p.facts.md").write_bytes(b"\xff\xfe not utf-8")
    _part(root, "claude-code/q.md").with_name("q.facts.md").write_text("no frontmatter\n", encoding="utf-8")

    lines: list[str] = []
    [found] = find_backfill_targets([BackfillVault(name="v", root=root)], on_line=lines.append)

    assert found.targets == ()
    assert lines == [
        "v raw/sessions/claude-code/p.md - skipped facts_unreadable",
        "v raw/sessions/claude-code/q.md - skipped facts_unreadable",
    ]


# The run loop (D4, D5, D6, D8, D17, I1, I2, I3, F1, F2, F3, F9; A2, A3, A4, A6).


SESSIONS = "raw/sessions/claude-code"


class FakeBackfillAttach:
    """Records each send and answers per part file name with `answers` (default `written`)."""

    def __init__(self) -> None:
        self.answers: dict[str, AttachFactsOutcome] = {}
        self.calls: list[tuple[str, bool, str]] = []
        self.on_call: Callable[[Path], None] | None = None

    def __call__(
        self, vault_root: Path, part_path: Path, input_path: Path, *, replace_v1: bool = False
    ) -> AttachFactsOutcome:
        schema = json.loads(input_path.read_text(encoding="utf-8"))["schema"]
        self.calls.append((part_path.relative_to(vault_root).as_posix(), replace_v1, schema))
        if self.on_call is not None:
            self.on_call(part_path)
        return self.answers.get(part_path.name, AttachFactsOutcome("written", path="x.facts.md"))


class FakeHelp:
    def __init__(self, answer: bool = True) -> None:
        self.answer = answer
        self.calls: list[Path] = []

    def __call__(self, vault_root: Path) -> bool:
        self.calls.append(vault_root)
        return self.answer


def _session_part(root: Path, name: str, *exchanges: str) -> Path:
    path = root / SESSIONS / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(part_text(1, *(exchanges or (EX1,))), encoding="utf-8")
    return path


def _files(root: Path) -> dict[str, bytes]:
    return {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file()}


@pytest.fixture
def home(tmp_path: Path) -> Path:
    made = tmp_path / "graph-home"
    made.mkdir()
    return made


def _loop(
    home: Path,
    roots: dict[str, Path],
    extractor: FakeFactExtractor | None,
    attach: FakeBackfillAttach,
    *,
    help_check: Callable[[Path], bool] | None = None,
    retry_skipped: bool = False,
    should_stop: Callable[[], bool] = lambda: False,
    server_lost: Callable[[], bool] = lambda: True,
    lines: list[str] | None = None,
) -> BackfillLoopResult:
    found = find_backfill_targets([BackfillVault(name=name, root=root) for name, root in sorted(roots.items())])
    return run_backfill_loop(
        home,
        found,
        settings=backfill_facts_settings(home),
        extractor=extractor,
        attach=attach,
        help_check=help_check or FakeHelp(),
        retry_skipped=retry_skipped,
        should_stop=should_stop,
        server_lost=server_lost,
        on_line=(lines if lines is not None else []).append,
        clock=lambda: NOW,
    )


NOW = datetime(2026, 12, 1, 2, 30, tzinfo=UTC)


def _facts_json(home: Path, payload: dict[str, Any] | str) -> None:
    path = facts_settings_path(home)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(payload if isinstance(payload, str) else json.dumps(payload), encoding="utf-8")


def test_settings_are_llama_server_whatever_facts_json_says(home: Path) -> None:
    # A2, D4, D17: the claude extractor and `enabled` do not matter, a broken file gives the default.
    default = (LOCAL_FACTS_ENDPOINT, local_facts_model())
    assert _llama(backfill_facts_settings(home)) == default
    _facts_json(home, {"version": 1, "enabled": False, "extractor": "claude", "endpoint": None, "model": "sonnet"})
    assert _llama(backfill_facts_settings(home)) == default
    custom = {"version": 1, "enabled": False, "extractor": "llama-server", "endpoint": "http://h:9", "model": "/m.gguf"}
    _facts_json(home, custom)
    assert _llama(backfill_facts_settings(home)) == ("http://h:9", "/m.gguf")
    # A file written while the `auto` extractor existed reads as llama-server.
    _facts_json(home, {**custom, "extractor": "auto", "endpoint": "http://a:1"})
    assert _llama(backfill_facts_settings(home)) == ("http://a:1", "/m.gguf")
    _facts_json(home, "{broken")
    assert _llama(backfill_facts_settings(home)) == default


def _llama(settings: FactsSettings) -> tuple[str | None, str]:
    assert (settings.extractor, settings.enabled) == ("llama-server", True)
    return settings.endpoint, settings.model


def test_extraction_uses_the_worker_cache_and_never_builds_claude(
    tmp_path: Path, home: Path, monkeypatch: pytest.MonkeyPatch, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A2: facts.json says claude and off; the built extractor is llama-server and the second run hits the cache.
    _facts_json(home, {"version": 1, "enabled": False, "extractor": "claude", "endpoint": None, "model": "sonnet"})
    built: list[FactsSettings] = []

    def construct(settings: FactsSettings) -> FakeFactExtractor:
        if settings.extractor == "claude":
            raise RuntimeError("claude must not be built")
        built.append(settings)
        return fake_fact_extractor

    monkeypatch.setattr(fact_extractor_selection, "_construct", construct)
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    attach = FakeBackfillAttach()

    first = _loop(home, {"v": root}, None, attach)
    second = _loop(home, {"v": root}, None, attach)

    assert [(s.extractor, s.endpoint, s.model) for s in built] == [
        ("llama-server", LOCAL_FACTS_ENDPOINT, local_facts_model())
    ] * 2
    assert len(fake_fact_extractor.calls) == 1
    assert [part.status for part in first.parts + second.parts] == ["written", "written"]
    assert first.stop == second.stop == "done"
    assert attach.calls == [(f"{SESSIONS}/a.md", False, ATTACH_FACTS_INPUT_SCHEMA_V2)] * 2


def test_bad_input_blocks_only_that_vault_and_never_sends_input_1(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A3, D5, I3, F1.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a1.md")
    _session_part(alpha, "a2.md", EX2)
    _facts_v1(_session_part(alpha, "a3.md"))
    _session_part(beta, "b1.md")
    attach = FakeBackfillAttach()
    attach.answers["a1.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_input")
    lines: list[str] = []

    result = _loop(home, {"alpha": alpha, "beta": beta}, fake_fact_extractor, attach, lines=lines)

    assert lines == [
        f"alpha {SESSIONS}/a1.md none skipped blocked: input/2",
        f"alpha {SESSIONS}/a2.md none skipped blocked: input/2",
        f"alpha {SESSIONS}/a3.md v1 skipped blocked: input/2",
        f"beta {SESSIONS}/b1.md none written",
    ]
    assert [call[0] for call in attach.calls] == [f"{SESSIONS}/a1.md", f"{SESSIONS}/b1.md"]
    assert {call[2] for call in attach.calls} == {ATTACH_FACTS_INPUT_SCHEMA_V2}
    assert len(fake_fact_extractor.calls) == 1  # beta's part hits the cache of alpha's first part
    assert result.blocked == (("alpha", "input/2"),)
    assert result.blocked_parts == 3
    assert result.counts == {"skipped": 3, "written": 1}
    assert _state(home) == {}

    # The Vault tool was updated: the blocked part goes from the cache without calling the extractor.
    attach.answers.clear()
    fake_fact_extractor.calls.clear()
    fake_fact_extractor.facts = [fact("Asked about Busan.", "x0002")]
    again = _loop(home, {"alpha": alpha}, fake_fact_extractor, attach)
    assert [part.status for part in again.parts] == ["written", "written", "written"]
    assert [[exchange.exchange_id for exchange in call] for call in fake_fact_extractor.calls] == [["x0002"]]


def test_other_rejections_and_parts_without_facts_are_recorded(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A3, F9, D8: bad_concept and no facts go to the state file; the Vault keeps going.
    root = tmp_path / "vault"
    _session_part(root, "a.md", EX1)
    _session_part(root, "b.md", EX2)
    _session_part(root, "c.md", EX1)
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    attach = FakeBackfillAttach()
    attach.answers["a.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_concept")
    lines: list[str] = []

    result = _loop(home, {"v": root}, fake_fact_extractor, attach, lines=lines)

    assert lines == [
        f"v {SESSIONS}/a.md none rejected bad_concept",
        f"v {SESSIONS}/b.md none no_facts",
        f"v {SESSIONS}/c.md none written",
    ]
    assert result.blocked == ()
    state = _state(home)[str(root)]
    assert set(state) == {f"{SESSIONS}/a.md", f"{SESSIONS}/b.md"}
    assert state[f"{SESSIONS}/a.md"] == {
        "result": "rejected",
        "reason": "bad_concept",
        "source_sha256": hashlib.sha256((root / SESSIONS / "a.md").read_bytes()).hexdigest(),
        "at": "2026-12-01T02:30:00Z",
    }
    assert state[f"{SESSIONS}/b.md"]["result"] == "no_facts"
    assert state[f"{SESSIONS}/b.md"]["reason"] is None


def test_v1_parts_go_with_replace_v1_after_one_help_check(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A4, D6, I2: the option goes only with v1 parts; exists counts as done; nothing is written in the Vault.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    _facts_v1(_session_part(root, "b.md"))
    _facts_v1(_session_part(root, "c.md"))
    attach = FakeBackfillAttach()
    attach.answers["b.md"] = AttachFactsOutcome("replaced", path="x")
    attach.answers["c.md"] = AttachFactsOutcome("exists", path="x")
    help_check = FakeHelp(True)
    before = _files(root)
    lines: list[str] = []

    result = _loop(home, {"v": root}, fake_fact_extractor, attach, help_check=help_check, lines=lines)

    assert help_check.calls == [root]
    assert [(call[0], call[1]) for call in attach.calls] == [
        (f"{SESSIONS}/a.md", False),
        (f"{SESSIONS}/b.md", True),
        (f"{SESSIONS}/c.md", True),
    ]
    assert lines == [
        f"v {SESSIONS}/a.md none written",
        f"v {SESSIONS}/b.md v1 replaced",
        f"v {SESSIONS}/c.md v1 exists",
    ]
    assert result.counts == {"written": 1, "replaced": 1, "exists": 1}
    assert result.stop == "done"
    assert _files(root) == before


def test_a_vault_without_the_option_skips_only_its_v1_parts(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A4, F2: v1 parts are not extracted; parts without an attachment still go, without the option.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    _facts_v1(_session_part(root, "b.md", EX2))
    attach = FakeBackfillAttach()
    help_check = FakeHelp(False)
    lines: list[str] = []

    result = _loop(home, {"v": root}, fake_fact_extractor, attach, help_check=help_check, lines=lines)

    assert lines == [f"v {SESSIONS}/a.md none written", f"v {SESSIONS}/b.md v1 skipped blocked: replace-v1"]
    assert [(call[0], call[1]) for call in attach.calls] == [(f"{SESSIONS}/a.md", False)]
    assert all(exchange.exchange_id == "x0001" for call in fake_fact_extractor.calls for exchange in call)
    assert result.blocked == (("v", "replace-v1"),)
    assert help_check.calls == [root]


def test_no_help_check_without_v1_parts(tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor) -> None:
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    help_check = FakeHelp(False)
    _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach(), help_check=help_check)
    assert help_check.calls == []


def test_an_attachment_made_before_sending_is_found_as_v1_next_time(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # F3: someone attached v1 between finding and sending; exists is done now and the part is a v1 target later.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    part = _session_part(root, "a.md")
    attach = FakeBackfillAttach()
    attach.answers["a.md"] = AttachFactsOutcome("exists", path="x")
    attach.on_call = lambda path: _facts_v1(path)

    result = _loop(home, {"v": root}, fake_fact_extractor, attach)

    assert [p.status for p in result.parts] == ["exists"]
    assert _state(home) == {}
    [found] = find_backfill_targets([BackfillVault(name="v", root=root)])
    assert [(t.path, t.attachment) for t in found.targets] == [(part.relative_to(root).as_posix(), "v1")]


def test_recorded_parts_leave_the_targets_until_changed_or_retried(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A6, D8, F9: a part without facts and an unreadable part.
    root = tmp_path / "vault"
    empty = _session_part(root, "empty.md")
    broken = root / SESSIONS / "broken.md"
    broken.write_text("no frontmatter\n", encoding="utf-8")
    vault = BackfillVault(name="v", root=root)
    targets = [
        VaultTargets(
            vault=vault,
            targets=(
                BackfillTarget("v", root, f"{SESSIONS}/broken.md", "s", "none"),
                BackfillTarget("v", root, f"{SESSIONS}/empty.md", "s", "none"),
            ),
        )
    ]
    lines: list[str] = []
    settings = backfill_facts_settings(home)

    first = run_backfill_loop(
        home,
        targets,
        settings=settings,
        extractor=fake_fact_extractor,
        attach=FakeBackfillAttach(),
        help_check=FakeHelp(),
        on_line=lines.append,
        clock=lambda: NOW,
    )

    assert lines == [f"v {SESSIONS}/broken.md none skipped unreadable", f"v {SESSIONS}/empty.md none no_facts"]
    assert first.counts == {"skipped": 1, "no_facts": 1}
    state = load_backfill_state(home)
    assert [t.path for t in pending_targets(targets, state)[0].targets] == []
    assert len(pending_targets(targets, state, retry_skipped=True)[0].targets) == 2

    empty.write_text(empty.read_text(encoding="utf-8") + "\n", encoding="utf-8")
    assert [t.path for t in pending_targets(targets, load_backfill_state(home))[0].targets] == [f"{SESSIONS}/empty.md"]

    # Inside the loop: recorded parts are left out unless retried.
    fake_fact_extractor.calls.clear()
    second = run_backfill_loop(
        home,
        targets,
        settings=settings,
        extractor=fake_fact_extractor,
        attach=FakeBackfillAttach(),
        help_check=FakeHelp(),
        clock=lambda: NOW,
    )
    assert [p.target.path for p in second.parts] == [f"{SESSIONS}/empty.md"]
    third = run_backfill_loop(
        home,
        targets,
        settings=settings,
        extractor=fake_fact_extractor,
        attach=FakeBackfillAttach(),
        help_check=FakeHelp(),
        clock=lambda: NOW,
        retry_skipped=True,
    )
    assert [p.target.path for p in third.parts] == [f"{SESSIONS}/broken.md", f"{SESSIONS}/empty.md"]


def test_a_written_part_leaves_the_state_file(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach())
    assert set(_state(home)[str(root)]) == {f"{SESSIONS}/a.md"}
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    # The cache holds "no facts" for x0001, so a retried part still has none; drop the cache to send.
    shutil.rmtree(fact_cache_dir(home))
    _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach(), retry_skipped=True)
    assert _state(home) == {}


def test_server_failure_and_stop_are_not_recorded(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A6, D8, I1: a lost server ends the run with the part left; a stop leaves the rest; neither is recorded.
    root = tmp_path / "vault"
    _session_part(root, "a.md", EX1)
    _session_part(root, "b.md", EX2)
    fake_fact_extractor.error = FactExtractorUnavailable("no answer")
    lines: list[str] = []

    lost = _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach(), lines=lines)

    assert (lost.stop, lost.parts, lines) == ("server_lost", [], [])
    assert len(fake_fact_extractor.calls) == 1
    assert not backfill_state_path(home).exists()

    alive = _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach(), server_lost=lambda: False)
    assert alive.stop == "done"
    assert [(p.status, p.reason) for p in alive.parts] == [
        ("failed", "extractor_unavailable no answer"),
        ("failed", "extractor_unavailable no answer"),
    ]

    fake_fact_extractor.error = None
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    attach = FakeBackfillAttach()

    stopped = _loop(home, {"v": root}, fake_fact_extractor, attach, should_stop=lambda: len(attach.calls) >= 1)
    assert stopped.stop == "stopped"
    assert [(p.target.path, p.status) for p in stopped.parts] == [(f"{SESSIONS}/a.md", "written")]
    assert not backfill_state_path(home).exists()


def test_a_broken_state_file_is_reported_and_written_again(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A6, D8.
    path = backfill_state_path(home)
    path.parent.mkdir(parents=True)
    path.write_text("{broken", encoding="utf-8")
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    lines: list[str] = []

    _loop(home, {"v": root}, fake_fact_extractor, FakeBackfillAttach(), lines=lines)

    assert lines[0] == f"warning: backfill state file {path} is broken; starting from an empty record"
    assert len(lines) == 2
    assert set(_state(home)[str(root)]) == {f"{SESSIONS}/a.md"}


def test_a_broken_state_file_is_written_again_with_nothing_to_record(tmp_path: Path, home: Path) -> None:
    path = backfill_state_path(home)
    path.parent.mkdir(parents=True)
    path.write_text("[]", encoding="utf-8")
    lines: list[str] = []
    _loop(home, {}, None, FakeBackfillAttach(), lines=lines)
    assert len(lines) == 1
    assert json.loads(path.read_text(encoding="utf-8")) == {"version": 1, "vaults": {}}


def _facts_v1(part: Path) -> None:
    part.with_name(part.name[: -len(".md")] + ".facts.md").write_text(
        "---\nschema: vault-session-facts/v1\nsession_id: s1\n---\n\nfacts\n", encoding="utf-8"
    )


def _state(home: Path) -> dict[str, Any]:
    if not backfill_state_path(home).exists():
        return {}
    payload = json.loads(backfill_state_path(home).read_text(encoding="utf-8"))
    assert payload["version"] == 1
    vaults: dict[str, Any] = payload["vaults"]
    return vaults


# One run: lock, window and deadline, llama-server (D7, D10, D11, I4, I5, F5 to F8; A5, A7, A8).


KST = timezone(timedelta(hours=9))


class WallClock:
    """The run's local wall clock. It moves only when the run sleeps or a test moves it."""

    def __init__(self, hour: int, minute: int = 0) -> None:
        self.now = datetime(2026, 12, 1, hour, minute, tzinfo=KST)
        self.sleeps: list[float] = []
        self.on_sleep: Callable[[int], None] = lambda count: None

    def __call__(self) -> datetime:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.sleeps.append(seconds)
        self.now += timedelta(seconds=seconds)
        self.on_sleep(len(self.sleeps))

    def at(self, hour: int, minute: int) -> None:
        self.now = self.now.replace(hour=hour, minute=minute)


class FakeServer:
    """A llama-server that answers `readiness` and `alive`, and records what the run asked of it."""

    def __init__(self, readiness: ServerReadiness | None = None, *, alive: bool = True) -> None:
        self.readiness = readiness or ServerReadiness("already_running")
        self.alive = alive
        self.built: list[FactsSettings] = []
        self.calls: list[str] = []

    def build(self, settings: FactsSettings) -> BackfillServer:
        self.built.append(settings)
        return self

    def ensure_ready(self) -> ServerReadiness:
        self.calls.append("ensure_ready")
        return self.readiness

    def answers(self) -> bool:
        self.calls.append("answers")
        return self.alive

    def stop(self) -> None:
        self.calls.append("stop")


class WritingAttach(FakeBackfillAttach):
    """Like the Vault tool: `written` and `replaced` leave a v2 attachment, so the part is no longer a target."""

    def __call__(
        self, vault_root: Path, part_path: Path, input_path: Path, *, replace_v1: bool = False
    ) -> AttachFactsOutcome:
        outcome = super().__call__(vault_root, part_path, input_path, replace_v1=replace_v1)
        if outcome.status in ("written", "replaced"):
            _facts(part_path, "vault-session-facts/v2")
        return outcome


def _hold_lock(home: Path) -> int:
    path = home / FACTS_WORKER_LOCK
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor = os.open(path, os.O_RDWR | os.O_CREAT, 0o644)
    fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    return descriptor


def _lock_free(home: Path) -> bool:
    """True when a non-blocking flock on the worker lock succeeds now (it is released at once)."""
    try:
        descriptor = _hold_lock(home)
    except BlockingIOError:
        return False
    os.close(descriptor)
    return True


@pytest.fixture
def held(home: Path) -> Iterator[list[int]]:
    """The worker lock held by the test. Close it with `_release`."""
    descriptors = [_hold_lock(home)]
    yield descriptors
    _release(descriptors)


def _release(descriptors: list[int]) -> None:
    while descriptors:
        os.close(descriptors.pop())


def _backfill(
    home: Path,
    roots: dict[str, Path],
    clock: WallClock,
    *,
    server: Callable[[FactsSettings], BackfillServer] | None = None,
    attach: FakeBackfillAttach | None = None,
    settings: BackfillSettings | None = None,
    deadline: bool = False,
    dry_run: bool = False,
    vault: str | None = None,
    lock: Callable[[Path], int | None] | None = None,
) -> BackfillRun:
    vault_map: VaultMap = load_vault_map(_map(home.parent, roots))
    extra: dict[str, Any] = {} if lock is None else {"lock": lock}
    return run_fact_backfill(
        home,
        settings or BackfillSettings(),
        vault=vault,
        dry_run=dry_run,
        deadline=deadline,
        attach=attach or WritingAttach(),
        server=server or FakeServer().build,
        vault_map=vault_map,
        clock=clock,
        sleep=clock.sleep,
        help_check=FakeHelp(),
        **extra,
    )


def test_the_run_holds_the_worker_lock_throughout(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A5, I5: a non-blocking flock fails while the run sends; the lock is free again after it.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    attach = WritingAttach()
    probes: list[bool] = []
    attach.on_call = lambda path: probes.append(_lock_free(home))

    run = _backfill(home, {"v": root}, WallClock(10), attach=attach)

    assert (run.stop, run.exit_code, run.counts) == ("done", 0, {"written": 1})
    assert probes == [False]
    assert _lock_free(home)


def test_a_lock_held_past_30_minutes_ends_locked_without_a_server(
    tmp_path: Path, home: Path, held: list[int], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A5, D7, F8.
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    clock, server, attach = WallClock(2), FakeServer(), WritingAttach()

    run = _backfill(home, {"v": root}, clock, server=server.build, attach=attach, deadline=True)

    assert (run.stop, run.exit_code, run.remaining) == ("locked", 0, None)
    assert clock.sleeps == [5.0] * 360
    assert server.built == []
    assert attach.calls == []
    assert fake_fact_extractor.calls == []


def test_a_lock_released_while_waiting_runs_from_then(
    tmp_path: Path, home: Path, held: list[int], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A5: the hook worker ends after three polls.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    clock = WallClock(2)
    clock.on_sleep = lambda count: _release(held) if count == 3 else None

    run = _backfill(home, {"v": root}, clock, deadline=True)

    assert clock.sleeps == [5.0] * 3
    assert (run.stop, run.exit_code, run.counts, run.remaining) == ("done", 0, {"written": 1}, 0)


def test_the_deadline_is_checked_again_once_the_lock_is_held(
    tmp_path: Path, home: Path, held: list[int], fake_fact_extractor: FakeFactExtractor
) -> None:
    # D7: the wait ran past 06:44, so nothing starts.
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    clock, server = WallClock(6, 30), FakeServer()
    clock.on_sleep = lambda count: _release(held) if clock.now >= clock.now.replace(hour=6, minute=44) else None

    run = _backfill(home, {"v": root}, clock, server=server.build, deadline=True)

    assert (run.stop, run.exit_code, run.remaining) == ("deadline", 0, 1)
    assert server.built == []
    assert fake_fact_extractor.calls == []


def test_a_scheduled_run_outside_the_window_touches_neither_lock_nor_server(tmp_path: Path, home: Path) -> None:
    # A7, D10, F7: launchd ran the missed 02:00 job at 09:00 after waking.
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    clock, server = WallClock(9), FakeServer()
    tried: list[Path] = []

    def lock(graph_home: Path) -> int | None:
        tried.append(graph_home)
        return None

    run = _backfill(home, {"v": root}, clock, server=server.build, deadline=True, lock=lock)

    assert (run.stop, run.exit_code, run.remaining) == ("outside_window", 0, None)
    assert tried == []
    assert clock.sleeps == []
    assert server.built == []
    assert not (home / FACTS_WORKER_LOCK).exists()


def test_a_window_past_midnight_holds_00_30_and_run_has_no_window(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A7, D10.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    night = BackfillSettings(start="23:00", stop="05:00")

    scheduled = _backfill(home, {"v": root}, WallClock(0, 30), settings=night, deadline=True)
    assert (scheduled.stop, scheduled.counts) == ("done", {"written": 1})
    assert scheduled.window == (datetime(2026, 11, 30, 23, 0, tzinfo=KST), datetime(2026, 12, 1, 5, 0, tzinfo=KST))

    _session_part(root, "b.md", EX2)
    manual = _backfill(home, {"v": root}, WallClock(9))
    assert manual.stop == "done"
    assert manual.window is None
    assert [part.target.path for part in manual.parts] == [f"{SESSIONS}/b.md"]


def test_the_deadline_before_the_second_call_leaves_the_part_with_the_first_call_cached(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # A7, D10, F6: the first call ends after 06:44, so the second call of the part never happens.
    root = tmp_path / "vault"
    part = root / SESSIONS / "long.md"
    part.parent.mkdir(parents=True)
    part.write_text(part_text(1, LONG_A, LONG_B), encoding="utf-8")
    fake_fact_extractor.facts = [fact("Long A.", "x0101"), fact("Long B.", "x0102")]
    clock, server, attach = WallClock(2), FakeServer(), WritingAttach()
    original = FakeFactExtractor.extract

    def slow_call(exchanges: Any) -> Any:
        clock.at(6, 44)
        return original(fake_fact_extractor, exchanges)

    fake_fact_extractor.extract = slow_call  # type: ignore[method-assign]

    run = _backfill(home, {"v": root}, clock, server=server.build, attach=attach, deadline=True)

    assert (run.stop, run.exit_code, run.remaining, run.parts) == ("deadline", 0, 1, [])
    assert [[item.exchange_id for item in call] for call in fake_fact_extractor.calls] == [["x0101"]]
    assert attach.calls == []
    assert server.calls == ["ensure_ready", "stop"]
    body = LONG_A.split("-->\n", 1)[1].strip()
    model = backfill_facts_settings(home).model
    cache = FactCache(fact_cache_dir(home))
    assert cache.get("llama-server", model, exchange_content_hash(body), candidates_hash(())) is not None


def test_no_targets_means_no_server_check(tmp_path: Path, home: Path) -> None:
    # A8, D11.
    root = tmp_path / "vault"
    (root / SESSIONS).mkdir(parents=True)
    server = FakeServer()

    run = _backfill(home, {"v": root}, WallClock(10), server=server.build)

    assert (run.stop, run.exit_code, run.remaining, run.server) == ("done", 0, 0, None)
    assert server.built == []
    assert server.calls == []


@pytest.fixture
def server_files(tmp_path: Path) -> tuple[Path, Path]:
    binary = tmp_path / "bin" / "llama-server"
    binary.parent.mkdir()
    binary.write_text("#!/bin/sh\nexit 0\n")
    binary.chmod(0o755)
    model = tmp_path / "models" / "model.gguf"
    model.parent.mkdir()
    model.write_bytes(b"gguf")
    return binary, model


class LlamaFakes:
    """`LlamaServerProcess` with a fake starter, `/health`, monotonic clock and signals (I6)."""

    def __init__(self, home: Path, binary: Path, health: Sequence[bool], *, ready_s: float = 600.0) -> None:
        self.home = home
        self.binary = binary
        self.starter = FakeStarter()
        self.health = FakeHealth(health)
        self.monotonic = FakeClock()
        self.signals = FakeSignals([self.starter.process])
        self.ready_s = ready_s

    def build(self, facts: FactsSettings) -> BackfillServer:
        settings = BackfillSettings()
        return LlamaServerProcess(
            graph_home=self.home,
            server_binary=str(self.binary),
            model=facts.model,
            endpoint=facts.endpoint or LOCAL_FACTS_ENDPOINT,
            server_ready_s=self.ready_s,
            server_args=settings.server_args,
            start=self.starter,
            health=self.health,
            clock=self.monotonic,
            sleep=self.monotonic.sleep,
            send_signal=self.signals,
        )


def _llama_facts_json(home: Path, model: Path) -> None:
    _facts_json(
        home,
        {
            "version": 1,
            "enabled": False,
            "extractor": "llama-server",
            "endpoint": LOCAL_FACTS_ENDPOINT,
            "model": str(model),
        },
    )


def test_a_server_that_does_not_answer_is_started_and_only_it_is_stopped(
    tmp_path: Path, home: Path, server_files: tuple[Path, Path], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A8, D11, D12, I4: down, then 503 while loading, then 200; extraction starts after the 200.
    binary, model = server_files
    _llama_facts_json(home, model)
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    llama = LlamaFakes(home, binary, [False, False, True])
    attach = WritingAttach()
    health_calls_at_send: list[int] = []
    attach.on_call = lambda path: health_calls_at_send.append(len(llama.health.calls))

    run = _backfill(home, {"v": root}, WallClock(10), server=llama.build, attach=attach)

    assert (run.stop, run.exit_code, run.server, run.counts) == ("done", 0, "started", {"written": 1})
    assert [argv for argv, _ in llama.starter.calls] == [
        [str(binary), "-m", str(model), "--host", "127.0.0.1", "--port", "8080", "--ctx-size", "131072"]
    ]
    assert health_calls_at_send == [3]
    assert llama.signals.sent == [(4242, signal.SIGTERM)]
    assert {settings.extractor for settings in fake_fact_extractor.settings} == {"llama-server"}


def test_a_server_already_answering_is_used_and_kept(
    tmp_path: Path, home: Path, server_files: tuple[Path, Path], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A8, I4.
    binary, model = server_files
    _llama_facts_json(home, model)
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    llama = LlamaFakes(home, binary, [True])

    run = _backfill(home, {"v": root}, WallClock(10), server=llama.build)

    assert (run.stop, run.server) == ("done", "already_running")
    assert llama.starter.calls == []
    assert llama.signals.sent == []


def test_a_server_not_ready_in_time_or_without_binary_ends_with_1(
    tmp_path: Path, home: Path, server_files: tuple[Path, Path], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A8, F4.
    binary, model = server_files
    _llama_facts_json(home, model)
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    slow = LlamaFakes(home, binary, [False], ready_s=10.0)
    attach = WritingAttach()

    run = _backfill(home, {"v": root}, WallClock(10), server=slow.build, attach=attach)

    assert (run.stop, run.exit_code, run.server, run.remaining) == ("server_not_ready", 1, "server_not_ready", 1)
    assert run.reason is not None and "timed out" in run.reason
    assert slow.signals.sent == [(4242, signal.SIGTERM)]
    assert attach.calls == []
    assert fake_fact_extractor.calls == []
    assert _lock_free(home)

    missing = LlamaFakes(home, tmp_path / "bin" / "no-such-server", [False])
    run = _backfill(home, {"v": root}, WallClock(10), server=missing.build)
    assert (run.stop, run.exit_code) == ("server_not_ready", 1)
    assert run.reason is not None and "not found" in run.reason
    assert missing.starter.calls == []


def test_a_lost_server_ends_the_run_and_stops_the_started_server(
    tmp_path: Path, home: Path, server_files: tuple[Path, Path], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A8, D11, I1, F5: the call fails and `/health` is down too; nothing goes to claude.
    binary, model = server_files
    _llama_facts_json(home, model)
    root = tmp_path / "vault"
    _session_part(root, "a.md", EX1)
    _session_part(root, "b.md", EX2)
    fake_fact_extractor.error = FactExtractorUnavailable("no answer")
    llama = LlamaFakes(home, binary, [False, True, False])
    attach = WritingAttach()

    run = _backfill(home, {"v": root}, WallClock(10), server=llama.build, attach=attach)

    assert (run.stop, run.exit_code, run.reason, run.remaining) == ("server_lost", 1, "no answer", 2)
    assert len(fake_fact_extractor.calls) == 1
    assert {settings.extractor for settings in fake_fact_extractor.settings} == {"llama-server"}
    assert attach.calls == []
    assert llama.signals.sent == [(4242, signal.SIGTERM)]


def test_an_exception_still_stops_the_started_server_and_frees_the_lock(
    tmp_path: Path, home: Path, server_files: tuple[Path, Path], fake_fact_extractor: FakeFactExtractor
) -> None:
    # A8, D11.
    binary, model = server_files
    _llama_facts_json(home, model)
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    fake_fact_extractor.error = RuntimeError("boom")
    llama = LlamaFakes(home, binary, [False, True])

    with pytest.raises(RuntimeError, match="boom"):
        _backfill(home, {"v": root}, WallClock(10), server=llama.build)

    assert llama.signals.sent == [(4242, signal.SIGTERM)]
    assert _lock_free(home)


def test_remaining_leaves_out_recorded_and_blocked_parts(
    tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor
) -> None:
    # D13: alpha's tool rejects `/2`; beta has a part without facts and a part whose send failed.
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a1.md")
    _session_part(alpha, "a2.md", EX2)
    _session_part(beta, "b1.md", EX2)
    _session_part(beta, "b2.md", EX1)
    attach = WritingAttach()
    attach.answers["a1.md"] = AttachFactsOutcome("rejected", path="x", reason="bad_input")
    attach.answers["b2.md"] = AttachFactsOutcome("failed", message="timed out")

    run = _backfill(home, {"alpha": alpha, "beta": beta}, WallClock(10), attach=attach)

    assert run.stop == "done"
    assert run.counts == {"skipped": 2, "no_facts": 1, "failed": 1}
    assert run.blocked == (("alpha", "input/2"),)
    assert run.blocked_parts == 2
    assert run.remaining == 1
    assert run.exit_code == 1


def test_dry_run_finds_targets_and_touches_nothing(
    tmp_path: Path, home: Path, held: list[int], fake_fact_extractor: FakeFactExtractor
) -> None:
    root = tmp_path / "vault"
    _session_part(root, "a.md")
    clock, server, attach = WallClock(10), FakeServer(), WritingAttach()

    run = _backfill(home, {"v": root}, clock, server=server.build, attach=attach, dry_run=True)

    assert (run.stop, run.dry_run, run.remaining, run.exit_code) == ("done", True, 1, 0)
    assert [target.path for item in run.targets for target in item.targets] == [f"{SESSIONS}/a.md"]
    assert clock.sleeps == []
    assert server.built == []
    assert attach.calls == []
    assert not fact_cache_dir(home).exists()
    assert not backfill_state_path(home).exists()


def test_one_vault_by_name(tmp_path: Path, home: Path, fake_fact_extractor: FakeFactExtractor) -> None:
    fake_fact_extractor.facts = [fact("Inherited jewelry.", "x0001")]
    alpha, beta = tmp_path / "alpha", tmp_path / "beta"
    _session_part(alpha, "a.md")
    _session_part(beta, "b.md")
    roots = {"alpha": alpha, "beta": beta}

    run = _backfill(home, roots, WallClock(10), vault="beta")

    assert [part.target.vault for part in run.parts] == ["beta"]
    assert run.remaining == 0
    with pytest.raises(VaultMapError):
        _backfill(home, roots, WallClock(10), vault="gamma")
