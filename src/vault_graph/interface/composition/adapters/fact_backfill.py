"""Facts backfill over every Vault in ``vault-map.json`` (spec 2026-11-30-facts-backfill).

Target finding (D2, D3, F10): every ``vault-session/v2`` part with a ``session_id`` under
``raw/sessions/`` whose ``.facts.md`` attachment is missing (``none``) or ``vault-session-facts/v1``
(``v1``). Vaults go by name. Inside a Vault the ``none`` parts come first, then the ``v1`` parts, each
by path. This module only reads Vault files.

The run loop (D4, D5, D6, D8, D17, I1, I2, I3, F1, F2, F3, F9): each target goes through the worker's
`extract_part_facts` with the llama-server settings of `backfill_facts_settings` and is sent once as `/2`. The only
way it changes a Vault is the Vault command `sessions attach-facts`, with `--replace-v1` for v1 parts only. Parts
whose result would come back the same (`no_facts`, `unreadable`, `rejected` other than `bad_input`) are recorded in
`<graph-home>/facts/backfill-state.json` with the part's sha256 and left out of later runs until the part changes or
`retry_skipped` is set. The loop leaves the lock, time window, deadline and llama-server lifetime to its caller.

One run (D7, D10, D11, I4, I5, F5 to F8): `run_fact_backfill` checks the window of a scheduled run, holds the facts
worker lock `logs/facts-worker.lock` for the whole run, checks or starts llama-server only when there is a target,
runs the loop with the deadline as its stop question, stops the server it started, and counts what is left.
"""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import tempfile
import time
from collections import Counter
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, field, replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any, Literal, Protocol

from vault_graph.indexing.ingestion.session_facts_chunker import SESSION_FACTS_SCHEMA_V1, SESSION_FACTS_SCHEMA_V2
from vault_graph.interface.composition.adapters.fact_cache import FactCache, fact_cache_dir
from vault_graph.interface.composition.adapters.fact_extractor import FactExtractor
from vault_graph.interface.composition.adapters.fact_extractor_selection import select_fact_extractor
from vault_graph.interface.composition.adapters.fact_worker import (
    FACTS_WORKER_LOCK,
    FactConcepts,
    extract_part_facts,
    fact_concepts,
)
from vault_graph.interface.composition.adapters.llama_server_process import (
    LlamaServerProcess,
    ServerReadiness,
    ServerReadinessStatus,
)
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import (
    AttachFactsOutcome,
    run_attach_facts,
    supports_replace_v1,
)
from vault_graph.operation.integration.vault_map import VaultMap, VaultMapError, load_vault_map, vault_map_path
from vault_graph.operation.scope.backfill_settings import BackfillSettings, backfill_window
from vault_graph.operation.scope.facts_settings import (
    LOCAL_FACTS_ENDPOINT,
    FactsSettings,
    facts_settings_path,
    local_facts_model,
    read_facts_settings,
)
from vault_graph.operation.scope.vault_frontmatter import parse_vault_frontmatter, split_frontmatter
from vault_graph.operation.sessions.v1_coverage import V2_SCHEMA

SESSIONS_DIR = Path("raw") / "sessions"
FACTS_SUFFIX = ".facts.md"

Attachment = Literal["none", "v1"]
ATTACHMENT_ORDER: tuple[Attachment, ...] = ("none", "v1")

VAULT_MISSING = "vault_missing"
FACTS_SCHEMA_UNKNOWN = "facts_schema_unknown"
FACTS_UNREADABLE = "facts_unreadable"


@dataclass(frozen=True)
class BackfillVault:
    name: str
    root: Path


@dataclass(frozen=True)
class BackfillTarget:
    """One v2 part to extract facts for. ``path`` is relative to the Vault root, in POSIX form."""

    vault: str
    root: Path
    path: str
    session_id: str
    attachment: Attachment

    @property
    def part_file(self) -> Path:
        return self.root / self.path

    @property
    def facts_file(self) -> Path:
        return _facts_file(self.part_file)


@dataclass(frozen=True)
class VaultTargets:
    """The targets of one Vault in D3 order, and the lines reported while finding them."""

    vault: BackfillVault
    targets: tuple[BackfillTarget, ...]
    missing: bool = False
    notices: tuple[str, ...] = ()


def backfill_vaults(vault_map: VaultMap) -> tuple[BackfillVault, ...]:
    """Every Vault of ``vault-map.json``, sorted by name (D2, D3)."""
    return tuple(
        BackfillVault(name=vault.name, root=Path(vault.path))
        for vault in sorted(vault_map.vaults, key=lambda item: item.name)
    )


def find_backfill_targets(
    vaults: Iterable[BackfillVault],
    *,
    on_line: Callable[[str], None] = lambda line: None,
) -> list[VaultTargets]:
    """Find the targets of each Vault in the given order. Each notice line goes to ``on_line`` as found."""
    return [find_vault_targets(vault, on_line=on_line) for vault in vaults]


def find_vault_targets(
    vault: BackfillVault,
    *,
    on_line: Callable[[str], None] = lambda line: None,
) -> VaultTargets:
    """Targets of one Vault. A missing root gives one ``failed vault_missing`` line (F10).

    A Vault without ``raw/sessions/`` has no targets. An attachment with another schema or one that
    cannot be read is left out with one ``skipped`` line (D2).
    """
    notices: list[str] = []

    def notice(line: str) -> None:
        notices.append(line)
        on_line(line)

    if not vault.root.is_dir():
        notice(_line(vault.name, "-", "-", "failed", VAULT_MISSING))
        return VaultTargets(vault=vault, targets=(), missing=True, notices=tuple(notices))
    folder = vault.root / SESSIONS_DIR
    if not folder.is_dir():
        return VaultTargets(vault=vault, targets=())

    found: list[BackfillTarget] = []
    for relative, part in _part_files(vault.root, folder):
        session_id = _v2_session_id(part)
        if session_id is None:
            continue
        schema = _facts_schema(_facts_file(part))
        if schema is _NO_FILE:
            attachment: Attachment = "none"
        elif schema == SESSION_FACTS_SCHEMA_V1:
            attachment = "v1"
        elif schema == SESSION_FACTS_SCHEMA_V2:
            continue
        elif schema is None:
            notice(_line(vault.name, relative, "-", "skipped", FACTS_UNREADABLE))
            continue
        else:
            notice(_line(vault.name, relative, "-", "skipped", f"{FACTS_SCHEMA_UNKNOWN} {schema}"))
            continue
        found.append(
            BackfillTarget(
                vault=vault.name, root=vault.root, path=relative, session_id=session_id, attachment=attachment
            )
        )
    ordered = sorted(found, key=lambda target: (ATTACHMENT_ORDER.index(target.attachment), target.path))
    return VaultTargets(vault=vault, targets=tuple(ordered), notices=tuple(notices))


_NO_FILE = object()
"""``_facts_schema`` result when the part has no attachment."""


def _part_files(root: Path, folder: Path) -> Sequence[tuple[str, Path]]:
    """Session part files under ``folder``, recursively, as ``(relative POSIX path, file)``."""
    files = []
    for path in folder.rglob("*.md"):
        if path.name.endswith(FACTS_SUFFIX) or path.is_symlink() or not path.is_file():
            continue
        files.append((path.relative_to(root).as_posix(), path))
    return sorted(files)


def _facts_file(part: Path) -> Path:
    return part.with_name(part.name[: -len(".md")] + FACTS_SUFFIX)


def _v2_session_id(part: Path) -> str | None:
    """The ``session_id`` of a ``vault-session/v2`` part, else None."""
    front = _frontmatter(part)
    if front is None or front.get("schema") != V2_SCHEMA:
        return None
    session_id = front.get("session_id")
    return session_id if isinstance(session_id, str) and session_id else None


def _facts_schema(facts: Path) -> str | object | None:
    """``_NO_FILE`` without an attachment, the schema text, or None when it cannot be read."""
    if not facts.exists() and not facts.is_symlink():
        return _NO_FILE
    front = _frontmatter(facts)
    if front is None:
        return None
    schema = front.get("schema")
    return schema if isinstance(schema, str) and schema else None


def _frontmatter(path: Path) -> dict[str, object] | None:
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    split = split_frontmatter(text)
    if split is None:
        return None
    return parse_vault_frontmatter(split[0])


def _line(vault: str, path: str, attachment: str, status: str, reason: str) -> str:
    """One line in the run format ``<vault> <part path> <none|v1> <status> [reason]``. ``-`` fills an unknown field."""
    return f"{vault} {path} {attachment} {status} {reason}"


# The run loop.

BLOCKED_INPUT_2 = "input/2"
"""The Vault rejected a `/2` input as `bad_input`: its tool is older than contract v2 (D5, F1)."""
BLOCKED_REPLACE_V1 = "replace-v1"
"""The Vault's `attach-facts --help` does not list `--replace-v1` (D6, F2)."""

PartStatus = Literal["written", "replaced", "exists", "no_facts", "rejected", "skipped", "failed"]
LoopStop = Literal["done", "stopped", "server_lost"]
RecordedResult = Literal["no_facts", "unreadable", "rejected"]

STATE_VERSION = 1


class BackfillAttach(Protocol):
    """`run_attach_facts` as the loop calls it: `replace_v1` is true for v1 parts only."""

    def __call__(
        self, vault_root: Path, part_path: Path, input_path: Path, *, replace_v1: bool = False
    ) -> AttachFactsOutcome: ...


@dataclass(frozen=True)
class PartRun:
    """What the loop did with one target, as reported in its line."""

    target: BackfillTarget
    status: PartStatus
    reason: str | None = None


@dataclass(frozen=True)
class BackfillLoopResult:
    parts: list[PartRun]
    stop: LoopStop
    """`done` when every target was handled, `stopped` when `should_stop` answered true, `server_lost` when an
    extractor call failed and `server_lost` answered true. The parts after a stop were not touched."""
    blocked: tuple[tuple[str, str], ...] = ()
    """`(vault, BLOCKED_INPUT_2 | BLOCKED_REPLACE_V1)` in the order found."""
    message: str | None = None
    """The extractor's error for `server_lost`."""

    @property
    def counts(self) -> dict[str, int]:
        return dict(Counter(part.status for part in self.parts))

    @property
    def blocked_parts(self) -> int:
        """Parts held back by a Vault tool (`skipped blocked: ...`), which D13 does not count as remaining."""
        return sum(1 for part in self.parts if (part.reason or "").startswith("blocked: "))


@dataclass(frozen=True)
class StateEntry:
    result: RecordedResult
    reason: str | None
    source_sha256: str
    at: str


@dataclass
class BackfillState:
    """`facts/backfill-state.json`: per Vault root, per part path, the result that would come back the same (D8)."""

    path: Path
    vaults: dict[str, dict[str, StateEntry]] = field(default_factory=dict)
    broken: bool = False

    def entry(self, target: BackfillTarget) -> StateEntry | None:
        return self.vaults.get(str(target.root), {}).get(target.path)

    def record(self, target: BackfillTarget, result: RecordedResult, reason: str | None, at: datetime) -> None:
        sha = _sha256(target.part_file)
        if sha is None:
            return
        stamp = at.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
        self.vaults.setdefault(str(target.root), {})[target.path] = StateEntry(result, reason, sha, stamp)
        self.save()

    def forget(self, target: BackfillTarget) -> None:
        parts = self.vaults.get(str(target.root))
        if parts is None or target.path not in parts:
            return
        del parts[target.path]
        if not parts:
            del self.vaults[str(target.root)]
        self.save()

    def save(self) -> None:
        payload: dict[str, Any] = {
            "version": STATE_VERSION,
            "vaults": {
                root: {
                    path: {
                        "result": entry.result,
                        "reason": entry.reason,
                        "source_sha256": entry.source_sha256,
                        "at": entry.at,
                    }
                    for path, entry in sorted(parts.items())
                }
                for root, parts in sorted(self.vaults.items())
            },
        }
        _write_json(self.path, payload)
        self.broken = False


def backfill_state_path(graph_home: Path) -> Path:
    return graph_home / "facts" / "backfill-state.json"


def load_backfill_state(graph_home: Path, *, on_line: Callable[[str], None] = lambda line: None) -> BackfillState:
    """Read the state file. A missing file is an empty record. A broken one is an empty record with one warning
    line and ``broken`` set, so the loop writes it again (D8). Reading never writes."""
    path = backfill_state_path(graph_home)
    try:
        raw = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return BackfillState(path=path)
    except (OSError, UnicodeDecodeError):
        raw = None
    vaults = _state_vaults(raw) if raw is not None else None
    if vaults is None:
        on_line(f"warning: backfill state file {path} is broken; starting from an empty record")
        return BackfillState(path=path, broken=True)
    return BackfillState(path=path, vaults=vaults)


def pending_targets(
    vault_targets: Sequence[VaultTargets], state: BackfillState, *, retry_skipped: bool = False
) -> list[VaultTargets]:
    """The targets without a state entry of the same path and sha256 (D8). ``retry_skipped`` keeps them all."""
    if retry_skipped:
        return list(vault_targets)
    return [
        replace(item, targets=tuple(target for target in item.targets if not _recorded(state, target)))
        for item in vault_targets
    ]


def backfill_facts_settings(graph_home: Path) -> FactsSettings:
    """The llama-server settings of a backfill run (D4, D17).

    `facts.json` gives the endpoint and model when its extractor is `llama-server` or `auto`. With `claude`, no file
    or a broken file the default llama-server endpoint and model are used. `enabled` is not read.
    """
    reading = read_facts_settings(facts_settings_path(graph_home))
    settings = reading.settings
    if reading.source == "file" and settings.extractor in ("llama-server", "auto"):
        endpoint, model = settings.endpoint or LOCAL_FACTS_ENDPOINT, settings.model
    else:
        endpoint, model = LOCAL_FACTS_ENDPOINT, local_facts_model()
    return FactsSettings(enabled=True, extractor="llama-server", endpoint=endpoint, model=model)


def run_backfill_loop(
    graph_home: Path,
    vault_targets: Sequence[VaultTargets],
    *,
    settings: FactsSettings,
    extractor: FactExtractor | None = None,
    attach: BackfillAttach = run_attach_facts,
    help_check: Callable[[Path], bool] = supports_replace_v1,
    should_stop: Callable[[], bool] = lambda: False,
    server_lost: Callable[[], bool] = lambda: True,
    on_line: Callable[[str], None] = lambda line: None,
    clock: Callable[[], datetime] = lambda: datetime.now(UTC),
    retry_skipped: bool = False,
    cache: FactCache | None = None,
    concepts: FactConcepts | None = None,
) -> BackfillLoopResult:
    """Extract and send each target in order, one line per part to ``on_line`` (D14 line shape).

    ``settings`` should come from `backfill_facts_settings`. Without ``extractor`` the loop builds the extractor of
    ``settings`` once, at the first part to extract. ``should_stop`` is asked before each part and before each
    extractor call. ``help_check`` runs once per Vault, before its first v1 part. When an extractor call cannot
    reach the server, ``server_lost`` decides: true ends the run as ``server_lost`` with the part left as it is,
    false reports that part ``failed`` and goes on. The state file is read here; a broken one is written again.
    """
    state = load_backfill_state(graph_home, on_line=on_line)
    if state.broken:
        state.save()
    cache = cache or FactCache(fact_cache_dir(graph_home))
    concepts = concepts or fact_concepts(graph_home)
    built: list[FactExtractor] = [extractor] if extractor is not None else []
    parts: list[PartRun] = []
    blocked: list[tuple[str, str]] = []

    def report(target: BackfillTarget, status: PartStatus, reason: str | None = None) -> None:
        parts.append(PartRun(target=target, status=status, reason=reason))
        on_line(_part_line(target, status, reason))

    def block(vault: str, reason: str) -> None:
        if (vault, reason) not in blocked:
            blocked.append((vault, reason))

    for item in pending_targets(vault_targets, state, retry_skipped=retry_skipped):
        input_2_blocked = False
        replace_v1: bool | None = None
        for target in item.targets:
            if input_2_blocked:
                report(target, "skipped", f"blocked: {BLOCKED_INPUT_2}")
                continue
            if should_stop():
                return BackfillLoopResult(parts=parts, stop="stopped", blocked=tuple(blocked))
            is_v1 = target.attachment == "v1"
            if is_v1:
                if replace_v1 is None:
                    replace_v1 = help_check(target.root)
                if not replace_v1:
                    block(target.vault, BLOCKED_REPLACE_V1)
                    report(target, "skipped", f"blocked: {BLOCKED_REPLACE_V1}")
                    continue
            if not built:
                built.append(select_fact_extractor(settings))

            def send(vault_root: Path, part_path: Path, input_path: Path, *, v1: bool = is_v1) -> AttachFactsOutcome:
                return attach(vault_root, part_path, input_path, replace_v1=v1)

            result = extract_part_facts(
                graph_home,
                target.root,
                target.path,
                settings=settings,
                extractor=built[0],
                cache=cache,
                attach=send,
                concepts=concepts,
                should_stop=should_stop,
            )
            if result.status == "stopped":
                return BackfillLoopResult(parts=parts, stop="stopped", blocked=tuple(blocked))
            if result.status == "extractor_unavailable":
                if server_lost():
                    return BackfillLoopResult(
                        parts=parts, stop="server_lost", blocked=tuple(blocked), message=result.message
                    )
                report(target, "failed", _reason(result.status, result.message))
                continue
            if result.status == "extractor_output_invalid":
                report(target, "failed", _reason(result.status, result.message))
                continue
            if result.status == "no_facts":
                state.record(target, "no_facts", None, clock())
                report(target, "no_facts")
                continue
            if result.status == "unreadable":
                state.record(target, "unreadable", result.message, clock())
                report(target, "skipped", "unreadable")
                continue
            outcome = result.outcome
            assert outcome is not None
            if outcome.status == "rejected" and outcome.reason == "bad_input":
                # D5, I3: never `/1`; the part stays for a later run, whose cache already holds its facts.
                input_2_blocked = True
                block(target.vault, BLOCKED_INPUT_2)
                report(target, "skipped", f"blocked: {BLOCKED_INPUT_2}")
            elif outcome.status == "rejected":
                state.record(target, "rejected", outcome.reason, clock())
                report(target, "rejected", outcome.reason)
            elif outcome.status in ("written", "replaced", "exists"):
                state.forget(target)
                report(target, outcome.status)
            else:
                report(target, "failed", _reason(outcome.status, outcome.message))
    return BackfillLoopResult(parts=parts, stop="done", blocked=tuple(blocked))


def _recorded(state: BackfillState, target: BackfillTarget) -> bool:
    entry = state.entry(target)
    return entry is not None and entry.source_sha256 == _sha256(target.part_file)


def _sha256(path: Path) -> str | None:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError:
        return None


def _state_vaults(raw: str) -> dict[str, dict[str, StateEntry]] | None:
    try:
        payload = json.loads(raw)
    except ValueError:
        return None
    if not isinstance(payload, dict) or payload.get("version") != STATE_VERSION:
        return None
    vaults = payload.get("vaults")
    if not isinstance(vaults, dict):
        return None
    read: dict[str, dict[str, StateEntry]] = {}
    for root, parts in vaults.items():
        if not isinstance(parts, dict):
            return None
        for path, item in parts.items():
            entry = _state_entry(item)
            if entry is None:
                return None
            read.setdefault(root, {})[path] = entry
    return read


def _state_entry(item: Any) -> StateEntry | None:
    if not isinstance(item, dict):
        return None
    result, reason, sha, at = item.get("result"), item.get("reason"), item.get("source_sha256"), item.get("at")
    if result not in ("no_facts", "unreadable", "rejected") or not isinstance(sha, str) or not isinstance(at, str):
        return None
    if reason is not None and not isinstance(reason, str):
        return None
    return StateEntry(result=result, reason=reason, source_sha256=sha, at=at)


def _write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, prefix=".backfill-state-", suffix=".tmp", delete=False
        ) as stream:
            temporary = stream.name
            json.dump(payload, stream, ensure_ascii=False, indent=2)
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None and os.path.exists(temporary):
            os.unlink(temporary)


def _reason(code: str, message: str | None) -> str:
    """A code and the first line of its message, for one report line."""
    if not message:
        return code
    first = message.strip().splitlines()[0] if message.strip() else ""
    return f"{code} {first[:300]}" if first else code


def _part_line(target: BackfillTarget, status: str, reason: str | None) -> str:
    line = f"{target.vault} {target.path} {target.attachment} {status}"
    return f"{line} {reason}" if reason else line


# One run: window, lock, server, loop and cleanup (D7, D10, D11, I4, I5, F5 to F8).

LOCK_WAIT = timedelta(minutes=30)
"""How long a run waits for `logs/facts-worker.lock` before it ends as `locked` (D7)."""
LOCK_POLL_SECONDS = 5.0
DEADLINE_MARGIN = timedelta(minutes=16)
"""No new part or extractor call from this long before the window's stop (D10)."""

RunStop = Literal["done", "deadline", "server_not_ready", "server_lost", "locked", "outside_window"]


class BackfillServer(Protocol):
    """What a run needs of the llama-server: `LlamaServerProcess` in production."""

    def ensure_ready(self) -> ServerReadiness: ...

    def answers(self) -> bool: ...

    def stop(self) -> None: ...


ServerFactory = Callable[[FactsSettings], BackfillServer]
WorkerLock = Callable[[Path], int | None]


def try_worker_lock(graph_home: Path) -> int | None:
    """A descriptor holding `logs/facts-worker.lock` without waiting, or None when another process holds it."""
    path = graph_home / FACTS_WORKER_LOCK
    path.parent.mkdir(parents=True, exist_ok=True)
    descriptor = os.open(path, os.O_RDWR | os.O_CREAT, 0o644)
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(descriptor)
        return None
    except BaseException:
        os.close(descriptor)
        raise
    return descriptor


@dataclass(frozen=True)
class BackfillRun:
    """What one `run_fact_backfill` did, for the command's lines, summary, run log and schedule removal."""

    stop: RunStop
    started_at: datetime
    ended_at: datetime
    parts: list[PartRun] = field(default_factory=list)
    targets: list[VaultTargets] = field(default_factory=list)
    """The targets found at the start, without recorded parts. Empty when the run ended before finding them."""
    remaining: int | None = None
    """Targets left at cleanup, without recorded parts and without the parts a Vault tool blocked in this run (D13).
    None when the run ended before looking at targets (`outside_window`, `locked`)."""
    blocked: tuple[tuple[str, str], ...] = ()
    """`(vault, BLOCKED_INPUT_2 | BLOCKED_REPLACE_V1)` in the order found."""
    blocked_parts: int = 0
    reason: str | None = None
    """Why the server was not ready, or the extractor's error for `server_lost`."""
    server: ServerReadinessStatus | None = None
    """The server check's answer. None when no server was needed."""
    window: tuple[datetime, datetime] | None = None
    """The window of a run with a deadline."""
    dry_run: bool = False

    @property
    def counts(self) -> dict[str, int]:
        return dict(Counter(part.status for part in self.parts))

    @property
    def missing_vaults(self) -> tuple[str, ...]:
        return tuple(item.vault.name for item in self.targets if item.missing)

    @property
    def exit_code(self) -> int:
        """1 for a server problem, a `failed` part or a missing Vault root (D14). `deadline`, `locked` and
        `outside_window` are 0."""
        if self.stop in ("server_not_ready", "server_lost"):
            return 1
        return 1 if self.counts.get("failed") or self.missing_vaults else 0


def run_fact_backfill(
    graph_home: Path,
    settings: BackfillSettings,
    *,
    vault: str | None = None,
    dry_run: bool = False,
    deadline: bool = False,
    attach: BackfillAttach = run_attach_facts,
    server: ServerFactory | None = None,
    vault_map: VaultMap | None = None,
    lock: WorkerLock = try_worker_lock,
    clock: Callable[[], datetime] = lambda: datetime.now().astimezone(),
    sleep: Callable[[float], None] = time.sleep,
    help_check: Callable[[Path], bool] = supports_replace_v1,
    retry_skipped: bool = False,
    on_line: Callable[[str], None] = lambda line: None,
    extractor: FactExtractor | None = None,
    cache: FactCache | None = None,
    concepts: FactConcepts | None = None,
) -> BackfillRun:
    """Run one backfill over the Vaults of ``vault_map`` (or only ``vault``).

    ``deadline`` is the `scheduled` run: it starts only inside the window of ``settings`` (else `outside_window`,
    touching neither lock nor server) and makes no new part or extractor call from window stop minus 16 minutes on
    (`deadline`). `run` passes false and has no deadline. The run holds `logs/facts-worker.lock` throughout,
    waiting up to 30 minutes in 5-second steps (else `locked`), and checks the deadline again once it holds it.
    The server is checked only when there is a target; ``server`` builds it from the llama-server facts settings
    and it is stopped at the end, also on an exception, which stops only a process it started (I4). ``dry_run``
    finds the targets and touches no lock, server, cache, state file or Vault. ``clock`` is the local wall clock.
    ``vault_map`` defaults to the `vault-map.json` that `vault_map_path` names; a ``vault`` it does not list raises
    `VaultMapError`.
    """
    started_at = clock()
    window: tuple[datetime, datetime] | None = None
    if deadline:
        window = backfill_window(settings, started_at)
        if window is None:
            return BackfillRun(stop="outside_window", started_at=started_at, ended_at=clock())
    cutoff = window[1] - DEADLINE_MARGIN if window is not None else None

    def past_cutoff() -> bool:
        return cutoff is not None and clock() >= cutoff

    vaults = _selected_vaults(vault_map if vault_map is not None else load_vault_map(vault_map_path()), vault)
    if dry_run:
        found = pending_targets(find_backfill_targets(vaults, on_line=on_line), load_backfill_state(graph_home))
        return BackfillRun(
            stop="done",
            started_at=started_at,
            ended_at=clock(),
            targets=found,
            remaining=sum(len(item.targets) for item in found),
            window=window,
            dry_run=True,
        )

    descriptor = _wait_for_worker_lock(graph_home, lock, clock, sleep)
    if descriptor is None:
        return BackfillRun(stop="locked", started_at=started_at, ended_at=clock(), window=window)
    try:
        return _run_locked(
            graph_home,
            settings,
            vaults,
            started_at=started_at,
            window=window,
            past_cutoff=past_cutoff,
            attach=attach,
            server=server,
            clock=clock,
            help_check=help_check,
            retry_skipped=retry_skipped,
            on_line=on_line,
            extractor=extractor,
            cache=cache,
            concepts=concepts,
        )
    finally:
        os.close(descriptor)


def _run_locked(
    graph_home: Path,
    settings: BackfillSettings,
    vaults: Sequence[BackfillVault],
    *,
    started_at: datetime,
    window: tuple[datetime, datetime] | None,
    past_cutoff: Callable[[], bool],
    attach: BackfillAttach,
    server: ServerFactory | None,
    clock: Callable[[], datetime],
    help_check: Callable[[Path], bool],
    retry_skipped: bool,
    on_line: Callable[[str], None],
    extractor: FactExtractor | None,
    cache: FactCache | None,
    concepts: FactConcepts | None,
) -> BackfillRun:
    def finish(stop: RunStop, **values: Any) -> BackfillRun:
        loop: BackfillLoopResult | None = values.pop("loop", None)
        blocked_keys = (
            {(part.target.root, part.target.path) for part in loop.parts if _blocked(part)} if loop else set()
        )
        return BackfillRun(
            stop=stop,
            started_at=started_at,
            ended_at=clock(),
            parts=loop.parts if loop else [],
            remaining=_remaining(graph_home, vaults, blocked_keys),
            blocked=loop.blocked if loop else (),
            blocked_parts=loop.blocked_parts if loop else 0,
            window=window,
            **values,
        )

    if past_cutoff():
        return finish("deadline")
    found = find_backfill_targets(vaults, on_line=on_line)
    pending = pending_targets(found, load_backfill_state(graph_home), retry_skipped=retry_skipped)
    if not any(item.targets for item in pending):
        # D11: no target, no `/health`.
        return finish("done", targets=pending)

    facts = backfill_facts_settings(graph_home)
    llama = (server or _llama_server_factory(graph_home, settings))(facts)
    try:
        readiness = llama.ensure_ready()
        if not readiness.ready:
            return finish("server_not_ready", targets=pending, reason=readiness.reason, server=readiness.status)
        loop = run_backfill_loop(
            graph_home,
            found,
            settings=facts,
            extractor=extractor,
            attach=attach,
            help_check=help_check,
            should_stop=past_cutoff,
            server_lost=lambda: not llama.answers(),
            on_line=on_line,
            clock=clock,
            retry_skipped=retry_skipped,
            cache=cache,
            concepts=concepts,
        )
    finally:
        llama.stop()
    stop: RunStop = "deadline" if loop.stop == "stopped" else loop.stop
    return finish(stop, loop=loop, targets=pending, reason=loop.message, server=readiness.status)


def _llama_server_factory(graph_home: Path, settings: BackfillSettings) -> ServerFactory:
    def build(facts: FactsSettings) -> BackfillServer:
        return LlamaServerProcess(
            graph_home=graph_home,
            server_binary=settings.server_binary,
            model=facts.model,
            endpoint=facts.endpoint or LOCAL_FACTS_ENDPOINT,
            server_ready_s=settings.server_ready_s,
            server_args=settings.server_args,
        )

    return build


def _selected_vaults(vault_map: VaultMap, name: str | None) -> tuple[BackfillVault, ...]:
    vaults = backfill_vaults(vault_map)
    if name is None:
        return vaults
    chosen = tuple(item for item in vaults if item.name == name)
    if not chosen:
        raise VaultMapError(f"Vault {name} is not in {vault_map.path}.")
    return chosen


def _wait_for_worker_lock(
    graph_home: Path, lock: WorkerLock, clock: Callable[[], datetime], sleep: Callable[[float], None]
) -> int | None:
    """The locked descriptor, polling every 5 seconds for up to 30 minutes (D7). None when it stayed taken."""
    give_up = clock() + LOCK_WAIT
    while True:
        descriptor = lock(graph_home)
        if descriptor is not None:
            return descriptor
        if clock() >= give_up:
            return None
        sleep(LOCK_POLL_SECONDS)


def _blocked(part: PartRun) -> bool:
    return (part.reason or "").startswith("blocked: ")


def _remaining(graph_home: Path, vaults: Sequence[BackfillVault], blocked: set[tuple[Path, str]]) -> int:
    """Targets found again now, without recorded parts and without ``blocked`` parts (D13)."""
    found = pending_targets(find_backfill_targets(vaults), load_backfill_state(graph_home))
    return sum(1 for item in found for target in item.targets if (target.root, target.path) not in blocked)


__all__ = [
    "BLOCKED_INPUT_2",
    "BLOCKED_REPLACE_V1",
    "DEADLINE_MARGIN",
    "LOCK_POLL_SECONDS",
    "LOCK_WAIT",
    "BackfillAttach",
    "BackfillLoopResult",
    "BackfillRun",
    "BackfillServer",
    "BackfillState",
    "BackfillTarget",
    "BackfillVault",
    "PartRun",
    "VaultTargets",
    "backfill_facts_settings",
    "backfill_state_path",
    "backfill_vaults",
    "find_backfill_targets",
    "find_vault_targets",
    "load_backfill_state",
    "pending_targets",
    "run_backfill_loop",
    "run_fact_backfill",
    "try_worker_lock",
]
