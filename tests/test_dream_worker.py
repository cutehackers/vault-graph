"""The dream run (spec 2026-11-19 D2, C1 to C7).

The judge and the candidate source are fakes. The memory write service is the real one over a recording
`VaultWriter`, so the tests see the drafts a Vault would receive and no Vault file is ever written.
"""

from __future__ import annotations

import json
import socket
from collections.abc import Collection, Sequence
from dataclasses import replace
from datetime import UTC, date, datetime, timedelta
from pathlib import Path
from typing import Any

import pytest

from tests.test_memory_write_service import REVIEW_PATH, DiskPageReader, FakeVaultMap, RecordingWriter, make_vault
from tests.test_read_only_boundary import file_bytes
from vault_graph.context.memory.memory_candidates import ComparisonPage, MemoryCandidate
from vault_graph.errors import CatalogError
from vault_graph.interface.composition.adapters import llama_dream_judge
from vault_graph.interface.composition.adapters.claude_dream_judge import ClaudeDreamJudge
from vault_graph.interface.composition.adapters.dream_judge import (
    PROMPT_VERSION,
    DreamAnswer,
    DreamItem,
    DreamJudgeUnavailable,
    DreamJudgment,
    DreamOutputInvalid,
    DreamPage,
)
from vault_graph.interface.composition.adapters.dream_worker import (
    BATCH_SIZE,
    DREAM_WORKER_LOCK,
    NO_ANSWER_LIMIT,
    WORKER_SCRIPT,
    DreamPorts,
    log_locked_run,
    open_dream_ports,
    read_dream_runs,
    read_exchange_lines,
    read_judged_keys,
    run_dream,
    run_dream_locked,
    select_dream_judge,
)
from vault_graph.interface.composition.adapters.llama_dream_judge import LlamaDreamJudge
from vault_graph.interface.composition.adapters.temporary_draft_files import TemporaryDraftFiles
from vault_graph.interface.composition.memory_candidate_sources import MemoryCandidatePackage
from vault_graph.operation.memory.evidence_quote import quote_in_text
from vault_graph.operation.memory.memory_ports import WriteOutcome
from vault_graph.operation.memory.memory_write_service import MemoryWriteService
from vault_graph.operation.scope.dream_settings import DreamSettings, dream_judged_path, dream_runs_path
from vault_graph.project.context.project_binding_reader import MappedVault
from vault_graph.storage.local.reviewed_log import JsonlReviewedLog

NOW = datetime(2026, 11, 19, 12, 0, tzinfo=UTC)
ON = DreamSettings(enabled=True)
QUOTE = "임베딩 모델은 arctic-m으로 정했어"
HUMAN = f"아니야, 그 방법 말고\n{QUOTE}. 다음부터 그렇게 해."
PAGE_PATH = "wiki/decisions/embedding-model.md"

MEMORY_PAGE = """---
title: Embedding model
type: decision
status: active
created: 2026-10-01
updated: 2026-10-01
owner: agent
summary: Embedding model
source_count: 1
tags: []
related: []
confidence: medium
---

# Embedding model

The default embedding model is e5-small.

## Evidence

Status: stated

- Evidence: raw/sessions/2026-10-01-s0.md L4-L9
"""

CLAIM_PAGE = """---
title: Search defaults
type: decision
status: active
---

# Search defaults

| Claim | Status | Evidence |
|---|---|---|
| The default embedding model is e5-small | stated | raw/sessions/2026-10-01-s0.md L4-L9 |
"""


def candidate(number: int, *, human: str = HUMAN, pages: Sequence[str] = (), age_days: float = 1.0) -> MemoryCandidate:
    return MemoryCandidate(
        key=f"session:s{number}",
        kind="session_exchange",
        location=f"raw/sessions/2026-11-10-s{number}.md L10-L20",
        comparison=tuple(
            ComparisonPage(
                vault_id="main",
                path=path,
                title=path.rsplit("/", 1)[-1],
                status="active",
                superseded_by=None,
                retired_reason=None,
                evidence_date=None,
            )
            for path in pages
        ),
        signal="decision",
        started_at=NOW - timedelta(days=age_days),
        human_text=human,
    )


def remember(number: int, **overrides: str) -> DreamJudgment:
    fields = {
        "key": f"session:s{number}",
        "action": "remember",
        "quote": QUOTE,
        "title": f"임베딩 모델 결정 {number}",
        "kind": "decision",
        "summary": "기본 임베딩 모델을 arctic-m으로 정했다.",
        "body": "기본 임베딩 모델은 arctic-m이다.",
    }
    fields.update(overrides)
    return DreamJudgment(**fields)


def none(number: int) -> DreamJudgment:
    return DreamJudgment(key=f"session:s{number}", action="none")


class FakeJudge:
    model = "fake-model"

    def __init__(self, judgments: Sequence[DreamJudgment] = (), *, cost_usd: float | None = None) -> None:
        self.judgments = {judgment.key: judgment for judgment in judgments}
        self.cost_usd = cost_usd
        self.error: Exception | None = None
        self.calls: list[tuple[list[DreamItem], list[DreamPage]]] = []

    def judge(self, items: Sequence[DreamItem], pages: Sequence[DreamPage]) -> DreamAnswer:
        self.calls.append((list(items), list(pages)))
        if self.error is not None:
            raise self.error
        found = tuple(self.judgments[item.key] for item in items if item.key in self.judgments)
        return DreamAnswer(judgments=found, cost_usd=self.cost_usd)

    @property
    def judged_keys(self) -> list[str]:
        return [item.key for items, _ in self.calls for item in items]


class World:
    def __init__(self, tmp_path: Path, candidates: Sequence[MemoryCandidate], judge: FakeJudge) -> None:
        tmp_path.mkdir(exist_ok=True)
        self.graph_home = tmp_path / "graph-home"
        self.graph_home.mkdir()
        self.cwd = tmp_path / "project"
        self.vault = make_vault(tmp_path, "main")
        self.other = make_vault(tmp_path, "other")
        self.candidates = list(candidates)
        self.checks: list[MemoryCandidate] = []
        self.judge = judge
        self.writer = RecordingWriter()
        self.pending: dict[Path, int] = {}
        self.source_calls: list[tuple[frozenset[str], int | None, bool]] = []
        self.now = NOW
        temp_root = tmp_path / "os-temp"
        temp_root.mkdir()
        self.vault_map = FakeVaultMap(
            (self.vault, self.other), {str(self.cwd): (self.vault, self.other)}, default=self.vault
        )
        self.page_reader = DiskPageReader()
        self.ports = DreamPorts(
            vault_map=self.vault_map,
            candidates=self.source,
            verify_candidates=self.verify_source,
            exchange_text=lambda item: f"### user\n{item.human_text}\n### assistant\n네.",
            page_reader=self.page_reader,
            memory=MemoryWriteService(
                vault_map=self.vault_map,
                writer=self.writer,
                page_reader=self.page_reader,
                today=lambda: date(2026, 11, 19),
                drafts=TemporaryDraftFiles(temp_root=temp_root),
            ),
            pending_count=lambda root: self.pending.get(root, 0),
            reviewed_log=JsonlReviewedLog(self.graph_home),
            reviewed_keys=lambda: JsonlReviewedLog(self.graph_home).reviewed_keys(),
            judge=judge,
        )

    def source(self, skip_keys: Collection[str], limit: int | None, with_comparison: bool) -> MemoryCandidatePackage:
        self.source_calls.append((frozenset(skip_keys), limit, with_comparison))
        left = [item for item in self.candidates if item.key not in skip_keys]
        return MemoryCandidatePackage("project", tuple(left if limit is None else left[:limit]))

    def verify_source(self, skip_keys: Collection[str], limit: int) -> MemoryCandidatePackage:
        left = [item for item in self.checks if item.key not in skip_keys]
        return MemoryCandidatePackage("project", tuple(left[:limit]))

    def run(self, settings: DreamSettings = ON, **options: Any) -> Any:
        options.setdefault("trigger", "manual")
        return run_dream(self.graph_home, self.cwd, settings, self.ports, now=lambda: self.now, **options)

    def add_page(self, path: str = PAGE_PATH, text: str = MEMORY_PAGE, vault: MappedVault | None = None) -> None:
        target = (vault or self.vault).path / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def jsonl(self, path: Path) -> list[dict[str, Any]]:
        if not path.is_file():
            return []
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]

    @property
    def run_lines(self) -> list[dict[str, Any]]:
        return [dict(line) for line in read_dream_runs(self.graph_home) if line["record"] == "run"]

    @property
    def proposal_lines(self) -> list[dict[str, Any]]:
        return [dict(line) for line in read_dream_runs(self.graph_home) if line["record"] == "proposal"]

    @property
    def judged(self) -> list[dict[str, Any]]:
        return self.jsonl(dream_judged_path(self.graph_home))

    @property
    def reviewed(self) -> list[dict[str, Any]]:
        return self.jsonl(self.graph_home / "memory" / "reviewed.jsonl")


# A proposal


def test_a_quoted_judgment_becomes_an_inferred_proposal(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([remember(1, memory_kind="decision")], cost_usd=0.4))
    before = file_bytes(world.vault.path)

    run = world.run()

    assert (run.status, run.reason, run.judged, run.outcomes) == ("ran", None, 1, {"proposed": 1})
    assert run.cost_usd == 0.4
    assert world.writer.calls == []  # nothing is published
    vault_root, _, summary, _ = world.writer.proposals[0]
    assert vault_root == world.vault.path
    assert summary == "Add memory: 임베딩 모델 결정 1"
    draft = world.writer.drafts[0]
    assert draft["path"] == "wiki/decisions/임베딩-모델-결정-1.md"
    body = str(draft["body"])
    assert "Status: inferred" in body
    assert f'- Evidence: raw/sessions/2026-11-10-s1.md L10-L20 "{QUOTE}"' in body
    frontmatter = draft["frontmatter"]
    assert isinstance(frontmatter, dict)
    assert frontmatter["project"] == "project"
    assert frontmatter["memory_kind"] == "decision"
    assert "pin" not in frontmatter
    assert frontmatter["summary"] == "기본 임베딩 모델을 arctic-m으로 정했다."
    assert file_bytes(world.vault.path) == before  # vault-graph wrote no Vault file

    proposal = run.proposals[0]
    assert (proposal.candidate_key, proposal.action, proposal.vault) == ("session:s1", "remember", "main")
    assert proposal.review_path == REVIEW_PATH
    assert [(item["candidate_key"], item["outcome"]) for item in world.reviewed] == [("session:s1", "dream_proposed")]
    assert world.judged == []
    (logged,) = world.run_lines
    assert (logged["project"], logged["status"], logged["proposals"]) == ("project", "ran", 1)
    assert (logged["model"], logged["prompt_version"]) == ("fake-model", PROMPT_VERSION)
    assert logged["vault_root"] == str(world.vault.path)
    (sent,) = world.proposal_lines
    assert (sent["candidate_key"], sent["review_path"]) == ("session:s1", REVIEW_PATH)
    assert (sent["project"], sent["vault"], sent["vault_root"]) == ("project", "main", str(world.vault.path))


def test_the_judge_sees_the_user_text_the_exchange_and_only_found_pages(tmp_path: Path) -> None:
    item = candidate(1, pages=(PAGE_PATH, "wiki/decisions/gone.md", "wiki/a.md", "wiki/b.md"))
    world = World(tmp_path, [item], FakeJudge([none(1)]))
    world.add_page()

    world.run()

    items, pages = world.judge.calls[0]
    assert items[0].user_text == HUMAN
    assert items[0].exchange_text.startswith("### user")
    assert items[0].date == "2026-11-18"
    assert items[0].pages == (PAGE_PATH,)  # only the first three are looked at, and only pages that exist
    assert [(page.path, page.changeable) for page in pages] == [(PAGE_PATH, True)]
    assert "The default embedding model is e5-small." in pages[0].text


# The quote check (C1)


def test_a_quote_that_the_person_did_not_type_sends_nothing(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([remember(1, quote="임베딩 모델은 e5-small로 정했어")]))

    run = world.run()

    assert run.outcomes == {"quote_rejected": 1}
    assert run.proposals == ()
    assert world.writer.proposals == []
    assert world.reviewed == []
    assert [(item["candidate_key"], item["outcome"]) for item in world.judged] == [("session:s1", "quote_rejected")]


def test_a_quote_from_the_assistant_side_of_the_exchange_is_refused(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, human="그건 나중에 다시 얘기하자 지금은 넘어가")], FakeJudge())
    world.judge.judgments["session:s1"] = remember(1, quote="### assistant")

    assert world.run().outcomes == {"quote_rejected": 1}
    assert world.writer.proposals == []


# Skips never hide a candidate from manual cleanup (C2)


def test_none_is_recorded_only_in_the_dream_record(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1), candidate(2)], FakeJudge([none(1), none(2)]))

    run = world.run()

    assert run.outcomes == {"none": 2}
    assert not (world.graph_home / "memory" / "reviewed.jsonl").exists()
    assert {item["candidate_key"] for item in world.judged} == {"session:s1", "session:s2"}
    assert all(item["prompt_version"] == PROMPT_VERSION and item["model"] == "fake-model" for item in world.judged)
    assert read_judged_keys(world.graph_home, model="fake-model") == {"session:s1", "session:s2"}


def test_judged_candidates_are_left_out_before_the_bundle_is_cut(tmp_path: Path) -> None:
    items = [candidate(number) for number in range(1, 6)]
    world = World(tmp_path, items, FakeJudge([none(number) for number in range(1, 6)]))
    settings = replace(ON, bundle_limit=2)

    world.run(settings)
    world.run(settings)
    world.run(settings)

    assert world.judge.judged_keys == [f"session:s{number}" for number in range(1, 6)]
    assert world.source_calls[-1] == (frozenset({"session:s1", "session:s2", "session:s3", "session:s4"}), 2, True)


def test_a_record_from_another_prompt_version_or_model_is_judged_again(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1), candidate(2), candidate(3)], FakeJudge([none(1), none(2), none(3)]))
    path = dream_judged_path(world.graph_home)
    path.parent.mkdir(parents=True)
    records = [
        {"candidate_key": "session:s1", "outcome": "none", "prompt_version": "dream-0", "model": "fake-model"},
        {"candidate_key": "session:s2", "outcome": "none", "prompt_version": PROMPT_VERSION, "model": "old-model"},
        {"candidate_key": "session:s3", "outcome": "none", "prompt_version": PROMPT_VERSION, "model": "fake-model"},
    ]
    path.write_text("".join(json.dumps(record) + "\n" for record in records) + "broken line\n", encoding="utf-8")

    world.run()

    assert world.judge.judged_keys == ["session:s1", "session:s2"]


def test_an_item_the_judge_leaves_out_is_recorded_so_it_is_not_paid_for_again(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1), candidate(2)], FakeJudge([none(1)]))

    run = world.run()

    assert run.judged == 1
    assert run.outcomes == {"none": 1, "no_answer": 1}
    assert [(item["candidate_key"], item["outcome"]) for item in world.judged] == [
        ("session:s1", "none"),
        ("session:s2", "no_answer"),
    ]
    assert world.reviewed == []  # a manual cleanup still offers both


def test_an_item_left_out_once_is_judged_again_and_left_out_after_the_second_time(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1), candidate(2)], FakeJudge([none(1)]))

    world.run()
    assert read_judged_keys(world.graph_home, model="fake-model") == {"session:s1"}
    world.run()

    assert NO_ANSWER_LIMIT == 2
    assert world.judge.judged_keys == ["session:s1", "session:s2", "session:s2"]
    assert read_judged_keys(world.graph_home, model="fake-model") == {"session:s1", "session:s2"}


# Limits (C3, C4)


def test_a_full_review_queue_stops_the_run_before_the_judge(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([remember(1)]))
    world.pending[world.vault.path] = 10

    run = world.run()

    assert (run.status, run.reason) == ("skipped", "pending_cap")
    assert world.judge.calls == []
    # Logged once, so `vg dream status` can show the stop before any dream proposal exists.
    world.run()
    world.run(trigger="hook")
    assert [(line["status"], line["reason"]) for line in world.run_lines] == [("skipped", "pending_cap")]
    assert world.run_lines[0]["vault_root"] == str(world.vault.path)

    world.pending[world.vault.path] = 0
    assert world.run(trigger="hook").reason == "not_due"  # the pending cap line does not start the interval


def test_a_run_sends_only_what_fits_under_the_pending_cap(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in (1, 2, 3)], FakeJudge([remember(n) for n in (1, 2, 3)]))
    world.pending[world.vault.path] = 8

    run = world.run()

    assert run.outcomes == {"proposed": 2, "deferred": 1}
    assert len(world.writer.proposals) == 2
    assert world.judged == []  # the deferred candidate is judged again in a later run
    assert [item["candidate_key"] for item in world.reviewed] == ["session:s1", "session:s2"]


def test_a_run_sends_at_most_proposals_per_run_and_stops_judging(tmp_path: Path) -> None:
    count = BATCH_SIZE * 2
    world = World(tmp_path, [candidate(n) for n in range(count)], FakeJudge([remember(n) for n in range(count)]))

    run = world.run(replace(ON, proposals_per_run=3))

    assert run.outcomes == {"proposed": 3, "deferred": BATCH_SIZE - 3}
    assert len(world.judge.calls) == 1  # the second batch is not paid for


def test_the_hook_run_needs_dreaming_on(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge())

    run = world.run(DreamSettings(enabled=False), trigger="hook")

    assert (run.status, run.reason) == ("skipped", "off")
    assert world.judge.calls == []


def test_the_hook_run_waits_until_enough_exchanges_wait_or_they_are_old(tmp_path: Path) -> None:
    few = World(tmp_path / "few", [candidate(n) for n in range(19)], FakeJudge())
    assert few.run(trigger="hook").reason == "not_due"
    assert few.judge.calls == []

    many = World(tmp_path / "many", [candidate(n) for n in range(20)], FakeJudge())
    assert many.run(trigger="hook").status == "ran"

    old = World(tmp_path / "old", [candidate(n, age_days=8.0) for n in range(3)], FakeJudge())
    assert old.run(trigger="hook").status == "ran"

    manual = World(tmp_path / "manual", [candidate(1)], FakeJudge())
    assert manual.run(trigger="manual").status == "ran"


def test_the_hook_run_runs_once_per_interval_for_a_project(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge([none(n) for n in range(30)]))
    settings = replace(ON, bundle_limit=5)

    assert world.run(settings, trigger="hook").status == "ran"
    world.now = NOW + timedelta(hours=23)
    assert world.run(settings, trigger="hook").reason == "interval"
    assert world.run(settings, trigger="manual").status == "ran"  # a manual run does not wait
    world.now = NOW + timedelta(hours=48)
    assert world.run(settings, trigger="hook").status == "ran"


def test_a_failed_run_is_tried_again_after_an_hour(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge())
    world.judge.error = DreamJudgeUnavailable("claude cannot run")

    failed = world.run(trigger="hook")

    assert (failed.status, failed.reason, failed.message) == ("failed", "judge_unavailable", "claude cannot run")
    assert world.run_lines[0]["status"] == "failed"
    assert world.judged == []
    world.judge.error = None
    world.now = NOW + timedelta(minutes=30)
    assert world.run(trigger="hook").reason == "interval"
    world.now = NOW + timedelta(minutes=61)
    assert world.run(trigger="hook").status == "ran"


def test_the_scheduled_run_skips_only_the_interval(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge([none(n) for n in range(30)]))
    settings = replace(ON, bundle_limit=5)
    assert world.run(settings, trigger="hook").status == "ran"
    world.now = NOW + timedelta(hours=1)

    assert world.run(settings, trigger="hook").reason == "interval"
    assert world.run(settings, trigger="schedule").status == "ran"
    assert [line["trigger"] for line in world.run_lines] == ["hook", "schedule"]


def test_the_scheduled_run_keeps_off_the_pending_cap_and_the_due_check(tmp_path: Path) -> None:
    off = World(tmp_path / "off", [candidate(n) for n in range(30)], FakeJudge())
    assert off.run(DreamSettings(enabled=False), trigger="schedule").reason == "off"

    full = World(tmp_path / "full", [candidate(n) for n in range(30)], FakeJudge())
    full.pending[full.vault.path] = 10
    assert full.run(trigger="schedule").reason == "pending_cap"

    few = World(tmp_path / "few", [candidate(n) for n in range(19)], FakeJudge())
    assert few.run(trigger="schedule").reason == "not_due"
    for world in (off, full, few):
        assert world.judge.calls == []
    assert [(line["reason"], line["trigger"]) for line in full.run_lines + few.run_lines] == [
        ("pending_cap", "schedule"),
        ("not_due", "schedule"),
    ]


def test_a_hook_run_waits_out_the_interval_after_a_scheduled_run(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge([none(n) for n in range(30)]))
    settings = replace(ON, bundle_limit=5)
    assert world.run(settings, trigger="schedule").status == "ran"
    world.now = NOW + timedelta(hours=1)

    assert world.run(settings, trigger="hook").reason == "interval"
    world.now = NOW + timedelta(hours=25)
    assert world.run(settings, trigger="hook").status == "ran"
    assert world.run(settings, trigger="manual").status == "ran"
    assert [line["trigger"] for line in world.run_lines] == ["schedule", "hook", "manual"]


def test_an_old_run_line_without_a_trigger_still_counts_for_the_interval(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge())
    path = dream_runs_path(world.graph_home)
    path.parent.mkdir(parents=True)
    old_line = {"record": "run", "at": "2026-11-19T11:00:00Z", "project": "project", "status": "ran"}
    path.write_text(json.dumps(old_line) + "\n", encoding="utf-8")

    assert world.run(trigger="hook").reason == "interval"


def test_a_locked_line_does_not_start_the_interval(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(n) for n in range(30)], FakeJudge([none(n) for n in range(30)]))
    settings = replace(ON, bundle_limit=5)

    log_locked_run(world.graph_home, "project", world.cwd, vault=world.vault, now=NOW - timedelta(minutes=5))
    log_locked_run(world.graph_home, "project", world.cwd, now=NOW - timedelta(minutes=1))

    locked = world.run_lines
    assert [(line["status"], line["reason"], line["trigger"]) for line in locked] == [
        ("skipped", "locked", "schedule"),
        ("skipped", "locked", "schedule"),
    ]
    assert (locked[0]["vault"], locked[0]["vault_root"], locked[0]["cwd"]) == (
        "main",
        str(world.vault.path),
        str(world.cwd),
    )
    assert (locked[1]["vault"], locked[1]["vault_root"], locked[1]["at"]) == (None, None, "2026-11-19T11:59:00Z")
    assert world.run(settings, trigger="hook").status == "ran"

    # A locked line after a real run does not hide that run either.
    world.now = NOW + timedelta(hours=1)
    log_locked_run(world.graph_home, "project", world.cwd, now=world.now)
    assert world.run(settings, trigger="hook").reason == "interval"


def test_the_judge_runs_in_judge_cwd_only_when_it_is_given(tmp_path: Path) -> None:
    vault = tmp_path / "vault"
    vault.mkdir()
    vault_map = tmp_path / "vault-map.json"
    vault_map.write_text(
        json.dumps({"version": 2, "vaults": {"main": {"path": str(vault), "role": "personal"}}, "projects": {}}),
        encoding="utf-8",
    )
    root = tmp_path / "project"

    claude = replace(ON, judge="claude", model="claude-sonnet-5-5")

    hook = open_dream_ports(tmp_path, root, claude, vault_map_file=vault_map)
    scheduled = open_dream_ports(tmp_path, root, claude, vault_map_file=vault_map, judge_cwd=root)

    assert isinstance(hook, DreamPorts) and isinstance(scheduled, DreamPorts)
    assert isinstance(hook.judge, ClaudeDreamJudge) and isinstance(scheduled.judge, ClaudeDreamJudge)
    assert hook.judge.model == "claude-sonnet-5-5"
    assert hook.judge.cwd is None
    assert scheduled.judge.cwd == root


def test_the_ports_hold_the_local_judge_unless_the_settings_name_claude(tmp_path: Path) -> None:
    vault = tmp_path / "vault"
    vault.mkdir()
    vault_map = tmp_path / "vault-map.json"
    vault_map.write_text(
        json.dumps({"version": 2, "vaults": {"main": {"path": str(vault), "role": "personal"}}, "projects": {}}),
        encoding="utf-8",
    )
    local = replace(ON, endpoint="http://127.0.0.1:9000", model="/m.gguf")

    default = open_dream_ports(tmp_path, tmp_path, ON, vault_map_file=vault_map, judge_cwd=tmp_path)
    chosen = open_dream_ports(tmp_path, tmp_path, local, vault_map_file=vault_map)

    assert isinstance(default, DreamPorts) and isinstance(chosen, DreamPorts)
    assert isinstance(default.judge, LlamaDreamJudge) and not isinstance(default.judge, ClaudeDreamJudge)
    assert (default.judge.endpoint, default.judge.model) == (ON.endpoint, ON.model)
    assert isinstance(chosen.judge, LlamaDreamJudge)
    assert (chosen.judge.endpoint, chosen.judge.model) == ("http://127.0.0.1:9000", "/m.gguf")


def test_conftest_keeps_both_real_judges_from_running() -> None:
    item = DreamItem(key="session:a", date="2026-11-19", user_text="x", exchange_text="x")

    with pytest.raises(pytest.fail.Exception, match="dream judge request"):
        select_dream_judge(DreamSettings()).judge([item], [])
    with pytest.raises(pytest.fail.Exception, match="real `claude` dream judge"):
        select_dream_judge(DreamSettings(judge="claude", model="claude-sonnet-5-5")).judge([item], [])


def test_selecting_a_judge_follows_the_settings_and_refuses_other_names() -> None:
    assert isinstance(select_dream_judge(DreamSettings()), LlamaDreamJudge)
    assert isinstance(select_dream_judge(DreamSettings(judge="claude", model="claude-sonnet-5-5")), ClaudeDreamJudge)
    with pytest.raises(CatalogError, match="unknown dream judge 'auto'"):
        select_dream_judge(DreamSettings(judge="auto"))


def test_a_local_server_that_does_not_answer_fails_the_run_with_the_reason(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with socket.socket() as closed:
        closed.bind(("127.0.0.1", 0))
        endpoint = f"http://127.0.0.1:{closed.getsockname()[1]}"
    monkeypatch.setattr(llama_dream_judge, "_post", llama_dream_judge.post_chat_completion)
    world = World(tmp_path, [candidate(1)], FakeJudge())
    world.ports = replace(world.ports, judge=LlamaDreamJudge(endpoint=endpoint, model="/m.gguf", timeout_seconds=2.0))

    run = world.run()

    assert (run.status, run.reason, run.judged, run.proposals) == ("failed", "judge_unavailable", 0, ())
    assert run.message is not None
    assert f"llama-server at {endpoint}/v1/chat/completions did not answer" in run.message
    assert "`vg dream on --judge claude`" in run.message
    [line] = [record for record in read_dream_runs(world.graph_home) if record.get("record") == "run"]
    assert (line["status"], line["reason"], line["message"], line["model"]) == (
        "failed",
        "judge_unavailable",
        run.message,
        "/m.gguf",
    )
    # The fake judge stands for any other judge: nothing else was asked.
    assert world.judge.calls == []
    assert world.writer.proposals == []


def test_the_worker_script_has_a_public_name() -> None:
    assert WORKER_SCRIPT == "from vault_graph.interface.cli.main import app; app()"


def test_an_answer_off_the_schema_fails_the_run(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge())
    world.judge.error = DreamOutputInvalid("not JSON")

    run = world.run()

    assert (run.status, run.reason) == ("failed", "judge_output_invalid")
    assert world.writer.proposals == []


def test_a_folder_outside_a_project_or_without_one_write_vault_is_skipped(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([remember(1)]))

    outside = run_dream(world.graph_home, tmp_path / "elsewhere", ON, world.ports, trigger="manual")
    assert (outside.status, outside.reason) == ("skipped", "no_project")

    no_default = FakeVaultMap((world.vault, world.other), {str(world.cwd): (world.vault, world.other)})
    run = run_dream(world.graph_home, world.cwd, ON, replace(world.ports, vault_map=no_default), trigger="manual")
    assert (run.status, run.reason) == ("skipped", "no_write_vault")
    assert world.judge.calls == []


# The always-injected layer (C6) and page changes


def test_a_brief_or_an_unknown_kind_is_an_invalid_answer(tmp_path: Path) -> None:
    world = World(
        tmp_path, [candidate(1), candidate(2)], FakeJudge([remember(1, kind="project"), remember(2, title="")])
    )

    run = world.run()

    assert run.outcomes == {"invalid_answer": 2}
    assert world.writer.proposals == []
    assert {item["outcome"] for item in world.judged} == {"invalid_answer"}


def update(number: int, path: str = PAGE_PATH) -> DreamJudgment:
    return DreamJudgment(
        key=f"session:s{number}",
        action="update_memory",
        quote=QUOTE,
        path=path,
        addition="2026-11-18부터 기본 임베딩 모델은 arctic-m이다.",
    )


def test_update_adds_to_the_page_and_keeps_its_evidence(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,))], FakeJudge([update(1)]))
    world.add_page()

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    assert run.proposals[0].target == PAGE_PATH
    draft = world.writer.drafts[0]
    assert draft["path"] == PAGE_PATH
    body = str(draft["body"])
    assert "The default embedding model is e5-small.\n\n2026-11-18부터 기본 임베딩 모델은 arctic-m이다." in body
    assert "- Evidence: raw/sessions/2026-10-01-s0.md L4-L9\n" in body
    assert f'- Evidence: raw/sessions/2026-11-10-s1.md L10-L20 "{QUOTE}"' in body
    assert "Status: inferred" in body
    frontmatter = draft["frontmatter"]
    assert isinstance(frontmatter, dict)
    assert "pin" not in frontmatter


@pytest.mark.parametrize(
    ("path", "text"),
    [
        (PAGE_PATH, MEMORY_PAGE.replace("status: active", "status: active\npin: true")),
        (PAGE_PATH, MEMORY_PAGE.replace("status: active", "status: retired")),
        (PAGE_PATH, MEMORY_PAGE.replace("type: decision", "type: project")),
        ("wiki/projects/project.md", MEMORY_PAGE),
        (PAGE_PATH, MEMORY_PAGE + "\n## Notes\n\nA person added this section.\n"),
        (PAGE_PATH, CLAIM_PAGE),
    ],
)
def test_update_refuses_pinned_brief_retired_and_other_shaped_pages(tmp_path: Path, path: str, text: str) -> None:
    world = World(tmp_path, [candidate(1, pages=(path,))], FakeJudge([update(1, path)]))
    world.add_page(path, text)

    run = world.run()

    assert run.outcomes == {"target_refused": 1}
    assert world.writer.proposals == []
    assert [item["outcome"] for item in world.judged] == ["target_refused"]


def test_pinned_pages_are_shown_as_not_changeable(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,))], FakeJudge([none(1)]))
    world.add_page(text=MEMORY_PAGE.replace("status: active", "status: active\npin: true"))

    world.run()

    assert world.judge.calls[0][1][0].changeable is False


def test_a_page_that_was_not_shown_for_the_item_cannot_be_named(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([update(1)]))
    world.add_page()

    assert world.run().outcomes == {"invalid_answer": 1}
    assert world.writer.proposals == []


def supersede(claim: str) -> DreamJudgment:
    return DreamJudgment(
        key="session:s1",
        action="supersede_claim",
        quote=QUOTE,
        path=PAGE_PATH,
        claim=claim,
        new_claim="The default embedding model is arctic-m",
    )


def test_supersede_replaces_a_claim_that_is_in_the_page(tmp_path: Path) -> None:
    judge = FakeJudge([supersede("The default embedding model is e5-small")])
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,))], judge)
    world.add_page(text=CLAIM_PAGE)

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    edit = world.writer.drafts[0]["edits"]
    assert isinstance(edit, list)
    assert edit[0] == {
        "op": "supersede-claim",
        "claim": "The default embedding model is e5-small",
        "by": "The default embedding model is arctic-m",
        "status": "inferred",
        "evidence": f'raw/sessions/2026-11-10-s1.md L10-L20 "{QUOTE}"',
    }


def test_supersede_refuses_a_claim_that_is_not_in_the_page(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,))], FakeJudge([supersede("The model is bge-large")]))
    world.add_page(text=CLAIM_PAGE)

    assert world.run().outcomes == {"target_refused": 1}
    assert world.writer.proposals == []


def test_a_page_in_another_linked_vault_is_proposed_there_under_its_own_cap(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,)), candidate(2, pages=(PAGE_PATH,))], FakeJudge())
    world.judge.judgments = {"session:s1": update(1), "session:s2": update(2)}
    world.add_page(vault=world.other)
    world.pending[world.other.path] = 9

    run = world.run()

    assert run.outcomes == {"proposed": 1, "deferred": 1}
    assert world.writer.proposals[0][0] == world.other.path
    assert run.proposals[0].vault == "other"


# Vault answers


def test_a_draft_the_vault_rejects_is_recorded_and_an_error_is_tried_again(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([remember(1)]))
    world.writer.propose_outcome = WriteOutcome(status="rejected", messages=("bad draft",))
    assert world.run().outcomes == {"vault_rejected": 1}
    assert [item["outcome"] for item in world.judged] == ["vault_rejected"]
    assert world.reviewed == []

    again = World(tmp_path / "again", [candidate(1)], FakeJudge([remember(1)]))
    again.writer.propose_outcome = WriteOutcome(status="error", messages=("timed out",))
    run = again.run()
    assert run.outcomes == {"vault_error": 1}
    assert run.proposals == ()
    assert again.judged == []


# Dry run and the lock


def test_a_dry_run_judges_and_writes_nothing(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1), candidate(2)], FakeJudge([remember(1), none(2)]))

    run = world.run(dry_run=True)

    assert run.dry_run is True
    assert run.outcomes == {"would_propose": 1, "none": 1}
    assert run.proposals[0].review_path is None
    assert world.writer.proposals == []
    assert not dream_judged_path(world.graph_home).exists()
    assert not dream_runs_path(world.graph_home).exists()
    assert not (world.graph_home / "memory").exists()


def test_only_one_dream_run_holds_the_lock(tmp_path: Path) -> None:
    import fcntl
    import os

    world = World(tmp_path, [candidate(1)], FakeJudge([none(1)]))
    lock = world.graph_home / DREAM_WORKER_LOCK
    lock.parent.mkdir(parents=True)
    descriptor = os.open(lock, os.O_RDWR | os.O_CREAT, 0o644)
    fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    try:
        assert run_dream_locked(world.graph_home, world.cwd, ON, world.ports, trigger="manual") is None
        assert world.judge.calls == []
    finally:
        os.close(descriptor)

    run = run_dream_locked(world.graph_home, world.cwd, ON, world.ports, trigger="manual")
    assert run is not None and run.status == "ran"


# Reading the cited lines


def test_exchange_lines_come_from_the_first_vault_that_has_the_file(tmp_path: Path) -> None:
    first, second = tmp_path / "a", tmp_path / "b"
    (second / "raw" / "sessions").mkdir(parents=True)
    first.mkdir()
    (second / "raw" / "sessions" / "s1.md").write_text("one\ntwo\nthree\nfour\n", encoding="utf-8")
    (tmp_path / "secret.md").write_text("secret\n", encoding="utf-8")

    assert read_exchange_lines("raw/sessions/s1.md L2-L3", [first, second]) == "two\nthree"
    assert read_exchange_lines("raw/sessions/none.md L1-L2", [first, second]) == ""
    assert read_exchange_lines("../secret.md L1-L1", [first]) == ""
    assert read_exchange_lines("raw/sessions/s1.md", [second]) == ""


# Checking a page against a later exchange (D3)


def check(number: int, path: str = PAGE_PATH) -> MemoryCandidate:
    target = candidate(number, pages=(path,)).comparison
    return replace(
        candidate(number), key=f"verify:main:{path}:pk{number}", kind="verify", comparison=(), targets=target
    )


def test_a_later_exchange_can_replace_a_claim_with_dated_evidence(tmp_path: Path) -> None:
    item = check(1)
    judge = FakeJudge([replace(supersede("The default embedding model is e5-small"), key=item.key)])
    world = World(tmp_path, [], judge)
    world.checks = [item]
    world.add_page(text=CLAIM_PAGE)

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    items, pages = judge.calls[0]
    assert items[0].actions == ("none", "supersede_claim", "update_memory", "retire_memory")
    assert items[0].pages == (PAGE_PATH,)
    assert [shown.path for shown in pages] == [PAGE_PATH]
    edit = world.writer.drafts[0]["edits"]
    assert isinstance(edit, list)
    assert edit[0]["status"] == "inferred"
    assert edit[0]["evidence"] == f'raw/sessions/2026-11-10-s1.md L10-L20 (2026-11-18) "{QUOTE}"'
    # The exchange is recorded under its session key too, so its words are not proposed a second time.
    assert [(entry["candidate_key"], entry["outcome"]) for entry in world.reviewed] == [
        (item.key, "dream_proposed"),
        ("session:pk1", "dream_proposed"),
    ]


def test_a_later_exchange_can_propose_retiring_a_page(tmp_path: Path) -> None:
    item = check(1)
    retire = DreamJudgment(key=item.key, action="retire_memory", quote=QUOTE, path=PAGE_PATH, reason="모델을 바꿨다")
    world = World(tmp_path, [], FakeJudge([retire]))
    world.checks = [item]
    world.add_page()

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    assert world.writer.calls == []
    draft = world.writer.drafts[0]
    assert draft["operation"] == "patch-page"
    frontmatter = draft["frontmatter"]
    assert isinstance(frontmatter, dict)
    assert frontmatter["status"] == "retired"
    assert frontmatter["retired_reason"] == (
        f'모델을 바꿨다 (raw/sessions/2026-11-10-s1.md L10-L20 (2026-11-18) "{QUOTE}")'
    )


def test_a_check_cannot_add_a_page_and_a_page_that_still_holds_is_recorded_as_none(tmp_path: Path) -> None:
    first, second = check(1), check(2)
    world = World(tmp_path, [], FakeJudge([replace(remember(1), key=first.key), replace(none(2), key=second.key)]))
    world.checks = [first, second]
    world.add_page()

    run = world.run()

    assert run.outcomes == {"invalid_answer": 1, "none": 1}
    assert world.writer.proposals == []
    assert {entry["candidate_key"] for entry in world.judged} == {first.key, second.key}


def test_checks_run_after_the_exchanges_and_only_while_the_run_has_room(tmp_path: Path) -> None:
    item = check(9)
    judge = FakeJudge([remember(1), replace(supersede("The default embedding model is e5-small"), key=item.key)])
    world = World(tmp_path, [candidate(1)], judge)
    world.checks = [item]
    world.add_page(text=CLAIM_PAGE)

    full = world.run(replace(ON, proposals_per_run=1))
    assert full.outcomes == {"proposed": 1}
    assert len(judge.calls) == 1  # no room left, so the check batch is not paid for

    (tmp_path / "roomy").mkdir()
    roomy = World(tmp_path / "roomy", [candidate(1)], judge)
    roomy.checks = [item]
    roomy.add_page(text=CLAIM_PAGE)
    judge.calls.clear()
    assert roomy.run().outcomes == {"proposed": 2}
    assert [items[0].key for items, _ in judge.calls] == ["session:s1", item.key]


def test_a_run_with_nothing_to_judge_is_skipped_and_starts_the_interval(tmp_path: Path) -> None:
    world = World(tmp_path, [], FakeJudge())

    run = world.run(trigger="hook")

    assert (run.status, run.reason) == ("skipped", "nothing_to_judge")
    # Logged, so the next hook run waits one interval before it looks for page checks again.
    assert [(line["status"], line["reason"]) for line in world.run_lines] == [("skipped", "nothing_to_judge")]
    assert world.run(trigger="hook").reason == "interval"
    assert world.judged == [] and world.reviewed == []


def test_a_check_can_add_a_dated_correction_to_a_page_without_a_claim_table(tmp_path: Path) -> None:
    item = check(1)
    world = World(tmp_path, [], FakeJudge([replace(update(1), key=item.key)]))
    world.checks = [item]
    world.add_page()

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    body = str(world.writer.drafts[0]["body"])
    assert f'- Evidence: raw/sessions/2026-11-10-s1.md L10-L20 (2026-11-18) "{QUOTE}"' in body


def test_checks_run_in_a_hook_run_even_when_the_exchange_backlog_is_not_due(tmp_path: Path) -> None:
    item = check(9)
    judge = FakeJudge([replace(supersede("The default embedding model is e5-small"), key=item.key)])
    world = World(tmp_path, [candidate(1)], judge)  # one new exchange: the backlog is not due
    world.checks = [item]
    world.add_page(text=CLAIM_PAGE)

    run = world.run(trigger="hook")

    assert (run.status, run.outcomes) == ("ran", {"proposed": 1})
    assert judge.judged_keys == [item.key]  # the exchange itself waits until the backlog is due


def test_an_exchange_judged_none_on_its_own_is_still_checked_against_a_page_later(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge([none(1)]))
    world.run()
    world.checks = [check(1), check(2)]
    world.judge.judgments = {world.checks[0].key: DreamJudgment(key=world.checks[0].key, action="none")}
    seen: list[frozenset[str]] = []
    inner = world.ports.verify_candidates

    def source(keys: Collection[str], limit: int) -> MemoryCandidatePackage:
        seen.append(frozenset(keys))
        return inner(keys, limit)

    world.ports = replace(world.ports, verify_candidates=source)

    world.run()
    world.run()

    # The page-check source never gets the session key of a judged exchange, only judged page checks.
    assert seen[0] == frozenset()
    assert world.checks[0].key in seen[1] and not any(key.startswith("session:") for key in seen[1])


def test_an_exchange_proposed_in_this_run_is_not_checked_against_a_page_again(tmp_path: Path) -> None:
    exchange = candidate(1, pages=(PAGE_PATH,))
    same_exchange = replace(check(1), location=exchange.location)
    judge = FakeJudge([update(1), replace(update(1), key=same_exchange.key)])
    world = World(tmp_path, [exchange], judge)
    world.checks = [same_exchange]
    world.add_page()

    run = world.run()

    assert run.outcomes == {"proposed": 1}
    assert len(judge.calls) == 1
    assert len(world.writer.proposals) == 1


@pytest.mark.parametrize("action", ["supersede_claim", "retire_memory"])
def test_a_pinned_page_is_never_superseded_or_retired(tmp_path: Path, action: str) -> None:
    item = check(1)
    judgment = DreamJudgment(
        key=item.key,
        action=action,
        quote=QUOTE,
        path=PAGE_PATH,
        claim="The default embedding model is e5-small",
        new_claim="The default embedding model is arctic-m",
        reason="모델을 바꿨다",
    )
    world = World(tmp_path, [], FakeJudge([judgment]))
    world.checks = [item]
    world.add_page(text=CLAIM_PAGE.replace("status: active", "status: active\npin: true"))

    run = world.run()

    assert run.outcomes == {"target_refused": 1}
    assert world.writer.proposals == []


# A run that is interrupted, or races with a person


class ActingJudge(FakeJudge):
    """Runs ``act`` while it judges, like something that happens during the minutes a real judge takes."""

    def __init__(self, judgments: Sequence[DreamJudgment], act: Any) -> None:
        super().__init__(judgments)
        self.act = act

    def judge(self, items: Sequence[DreamItem], pages: Sequence[DreamPage]) -> DreamAnswer:
        answer = super().judge(items, pages)
        self.act(len(self.calls))
        return answer


def test_a_run_that_dies_midway_keeps_the_records_of_what_it_sent(tmp_path: Path) -> None:
    count = BATCH_SIZE + 1

    def die_in_the_second_batch(call: int) -> None:
        if call == 2:
            raise RuntimeError("killed")

    judge = ActingJudge([remember(0), *[none(n) for n in range(1, count)]], die_in_the_second_batch)
    world = World(tmp_path, [candidate(n) for n in range(count)], judge)

    with pytest.raises(RuntimeError, match="killed"):
        world.run()

    assert [(item["candidate_key"], item["outcome"]) for item in world.reviewed] == [("session:s0", "dream_proposed")]
    assert [line["review_path"] for line in world.proposal_lines] == [REVIEW_PATH]
    assert len(world.judged) == BATCH_SIZE - 1  # the first batch is not paid for again
    assert world.run_lines == []


def test_a_candidate_a_person_handled_while_the_judge_ran_is_not_proposed(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1)], FakeJudge())

    def person_publishes_it(call: int) -> None:
        JsonlReviewedLog(world.graph_home).append(["session:s1"], outcome="published")

    world.ports = replace(world.ports, judge=ActingJudge([remember(1)], person_publishes_it))

    run = world.run()

    assert run.outcomes == {"deferred": 1}
    assert world.writer.proposals == []


def test_a_page_that_changed_after_the_judge_read_it_is_not_changed(tmp_path: Path) -> None:
    world = World(tmp_path, [candidate(1, pages=(PAGE_PATH,))], FakeJudge())
    world.add_page()

    def person_edits_the_page(call: int) -> None:
        world.add_page(text=MEMORY_PAGE.replace("e5-small", "bge-m3"))

    world.ports = replace(world.ports, judge=ActingJudge([update(1)], person_edits_the_page))

    run = world.run()

    assert run.outcomes == {"deferred": 1}
    assert world.writer.proposals == []
    assert world.judged == []  # judged again in a later run, against the new text


def test_one_run_proposes_one_change_per_page(tmp_path: Path) -> None:
    items = [candidate(1, pages=(PAGE_PATH,)), candidate(2, pages=(PAGE_PATH,))]
    world = World(tmp_path, items, FakeJudge([update(1), update(2)]))
    world.add_page()

    run = world.run()

    assert run.outcomes == {"proposed": 1, "deferred": 1}
    assert len(world.writer.proposals) == 1


def test_a_quote_with_a_table_bar_keeps_its_words_in_the_claim_evidence(tmp_path: Path) -> None:
    barred = "옵션은 a|b 둘 중에 arctic-m으로 정했어"
    judge = FakeJudge([replace(supersede("The default embedding model is e5-small"), quote=barred)])
    world = World(tmp_path, [candidate(1, human=f"{barred}. 그렇게 해.", pages=(PAGE_PATH,))], judge)
    world.add_page(text=CLAIM_PAGE)

    assert world.run().outcomes == {"proposed": 1}

    edits = world.writer.drafts[0]["edits"]
    assert isinstance(edits, list)
    evidence = edits[0]["evidence"]
    assert "|" not in evidence
    assert quote_in_text(barred, evidence)  # NFKC turns the full-width bar back into "|"
