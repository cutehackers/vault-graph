"""The session fact worker (spec 2026-11-16 D16, D20, I2, I7, F7, F8, F9, F10).

One worker at a time drains `<graph-home>/facts/queue/` while it holds an flock on `logs/facts-worker.lock`.
`start_fact_worker` starts it as a detached process the way `start_catch_up_index` starts the session start
catch-up: the starter takes the lock without waiting, passes the locked descriptor to the child and does not wait.
A lock that is taken means a worker runs, so nothing starts. A worker that dies leaves its jobs in the queue for the
next one.

For each job the worker reads the part file, picks the extractor, hands the exchanges that have no cache entry to the
`FactExtractor`, caches what comes back per exchange, and writes the attachment only through the Vault command
`sessions attach-facts` (`vault_attach_facts_cli.py`). It never writes a Vault file itself.

Picking (spec 2026-11-25-facts-extractor-auto D6, I1, I2, I3). With `auto` every job checks whether llama-server
answers (`llama_health.py`) before it reads the cache, and uses `llama-server` or `claude`. The cache key, the
attachment's `extractor` and `model`, and the last job record hold that real choice, never `auto`. Once llama-server
fails as unavailable in a run, the later `auto` jobs of that run use `claude` without checking. A fixed extractor is
never swapped: once it fails as unavailable, the later jobs of the run fail without calling it.

What the worker sends (spec 2026-11-26-session-facts-v2-input-2 D1, D2, D7, D9, D11). Each job sends
`vault-session-facts-input/2`: every fact carries the `kind` the extractor answered (none for `other`) and the file
and commit anchors of its exchange (`fact_anchors.py`), built from the exchange meta `files=`, the exchange text, the
part `cwd` and the git repositories on disk right before sending. Anchors are never cached and never come from the
extractor. A fact with no kind, no concepts and no anchors holds only `date`, `text` and `exchange_id`. When the
Vault rejects `/2` with `bad_input` (a Vault older than contract v2), the same facts go once more as `/1`, and the
later jobs of that run send `/1` to that Vault first. A `/2` rejected with `bad_kind`,
`bad_concept`, `bad_anchor` or `secret` also goes once more as `/1`, but the Vault is not remembered. The result
message says the input was sent again.

Concepts (spec 2026-11-27-concept-dictionary-facts D3, D4, D7, D8, D14, I1, I5, I6). Once per run and Vault root the
worker reads the concept dictionary from the Vault pages (`read_concept_dictionary`). Each exchange gets the 20
dictionary concepts nearest to its extractor text as `FactExchange.candidates` (`concept_candidates.py`). One
embedding loader serves the whole run, and it loads the model only when an exchange needs candidates that are not
cached and the dictionary is not empty. An empty dictionary, a dictionary that cannot be read, or a model that
cannot load or embed logs one line and that Vault goes on without candidates for the run: no failure record, no
retry. The cache key holds the hash of the exchange's candidate list. `/2` sends a fact's concepts after `kind`, in
the model's words: a candidate name as it is, a `new:` phrase without the prefix. The new phrases of each job,
cached answers included, are counted in `<graph-home>/concepts/new-phrases.json` (`concept_phrases.py`), except
those equal to a dictionary name or alias ignoring case. A failed count logs one line and the job goes on. `/1`
carries no concepts.

What the extractor reads (spec 2026-11-25-facts-extractor-auto D1, D2, D3). Tool call lines (`- <tool>` or
`- <tool> <arguments>`, the tool named in the exchange meta `tools=`) outside `### user` turns are left out, and so is
a non-user turn that has nothing else. The cache key stays the hash of the exchange text as written in the part. An
exchange with nothing left goes to the cache as no facts and never to the extractor.

Calls (spec 2026-11-27-concept-dictionary-facts D15, F14). The exchanges that miss the cache go to the extractor in
order, in calls whose extractor text adds up to at most `MAX_CALL_CHARS` (24,000) characters. An exchange longer than
that goes alone with its first 24,000 characters. Each call's exchanges are cached as soon as it answers, so a later
call that fails fails the job but keeps the earlier ones for the next run.

Last job record `logs/facts-last-job.json`, written after each job that picked an extractor:

    {"job": "<job file name>", "status": "<result status>", "extractor": "claude|llama-server",
     "model": "<model>", "finished_at": "<UTC ISO>"}

Failure log `logs/facts-failures.json` is a JSON list with one entry per job that failed last time it ran:

    {"job": "<job file name>", "vault": "<name or null>", "part": "<part path>", "reason": "<code>",
     "message": "<text>", "failed_at": "<UTC ISO>", "retry_after": "<UTC ISO or null>", "closed": false}

Reasons. The job stays in the queue (`closed: false`):
- `extractor_unavailable` (F7) and `extractor_output_invalid` (F8): retried after 30 minutes.
- `facts_writer_failed`: the Vault command ran but gave no usable result. Retried after 30 minutes.
- `facts_writer_missing` (F9): the Vault has no `sessions attach-facts`. Retried at the next run, from the cache.
The job is removed (`closed: true`):
- `attach_rejected`: the Vault command answered `rejected`. `message` holds the Vault reason code.
- `job_invalid`, `part_unreadable`: the job file or the part file cannot be used.
A job that succeeds (`written`, `exists`, or no facts left) removes its entry.
"""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, date, datetime, timedelta
from pathlib import Path, PurePosixPath
from typing import Any
from urllib.parse import unquote

from vault_graph.interface.composition.adapters import llama_health
from vault_graph.interface.composition.adapters.concept_candidates import (
    DEFAULT_CANDIDATE_LIMIT,
    MAX_QUERY_CHARS,
    ConceptCandidates,
    ConceptEmbedderLoader,
)
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.interface.composition.adapters.fact_anchors import FactAnchors, GitProbe, exchange_anchors
from vault_graph.interface.composition.adapters.fact_cache import (
    CachedFact,
    FactCache,
    candidates_hash,
    exchange_content_hash,
    fact_cache_dir,
)
from vault_graph.interface.composition.adapters.fact_extractor import (
    MAX_CONCEPTS,
    NEW_CONCEPT_PREFIX,
    ExtractedFact,
    FactExchange,
    FactExtractor,
    FactExtractorUnavailable,
    FactOutputInvalid,
)
from vault_graph.interface.composition.adapters.fact_extractor_selection import select_fact_extractor
from vault_graph.interface.composition.adapters.fact_queue import (
    FactJob,
    FactJobInvalid,
    list_fact_jobs,
    read_fact_job,
    remove_fact_job,
)
from vault_graph.interface.composition.adapters.vault_attach_facts_cli import (
    ATTACH_FACTS_INPUT_SCHEMA_V1,
    ATTACH_FACTS_INPUT_SCHEMA_V2,
    AttachFactsOutcome,
    run_attach_facts,
)
from vault_graph.operation.concepts.concept_dictionary import (
    ConceptEntry,
    id_like_phrase,
    read_concept_dictionary,
    valid_concept,
)
from vault_graph.operation.scope.facts_settings import (
    FactsSettings,
    facts_failures_path,
    facts_last_job_path,
    resolve_facts_settings,
)

FACTS_WORKER_LOCK = Path("logs") / "facts-worker.lock"
FACTS_WORKER_LOG = Path("logs") / "facts-worker.log"
EMBEDDING_CONFIG = Path("configs") / "embedding.json"
"""The embedding settings file the concept candidates use, as `CatalogService.embedding_config_path`."""
RETRY_INTERVAL = timedelta(minutes=30)
MAX_FACT_CHARS = 400
MAX_CALL_CHARS = 24_000
"""Most extractor text characters in one extractor call (spec 2026-11-27 D15). A longer exchange is cut to this."""
_LOG_MAX_BYTES = 1_000_000
_WORKER_SCRIPT = "from vault_graph.interface.cli.main import app; app()"

_EXCHANGE_HEADING = re.compile(r"^## +\S")
_EXCHANGE_META = re.compile(r"^<!-- vg:exchange (?P<body>.*) -->$")
_META_ID = re.compile(r"(?:^|\s)id=(?P<value>\S+)")
_META_STARTED = re.compile(r"(?:^|\s)started=(?P<value>\S+)")
_FRONT_VALUE = re.compile(r'^(?P<key>[A-Za-z_]+):\s*"?(?P<value>[^"]*?)"?\s*$')
_FILE_DATE = re.compile(r"^(\d{4}-\d{2}-\d{2})-")
_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
_SPACE = re.compile(r"\s+")
_META_TOOLS = re.compile(r"(?:^|\s)tools=(?P<value>\S*)")
_META_FILES = re.compile(r"(?:^|\s)files=(?P<value>\S*)")
_RESEND_REASONS = frozenset({"bad_input", "bad_kind", "bad_concept", "bad_anchor", "secret"})
"""Vault reasons a `/2` input may get only for what `/1` does not carry. The same facts then go once more as `/1`."""
_TURN_HEADING = re.compile(r"^### +(?P<role>\S+)")
_TOOL_LINE = re.compile(r"^- (?P<name>[^\s`]+)(?: .*)?$")

AttachRunner = Callable[[Path, Path, Path], AttachFactsOutcome]
_ExtractorCall = Callable[[list[FactExchange]], list[ExtractedFact]]


@dataclass(frozen=True)
class FactJobResult:
    job: str
    status: str
    """`written`, `exists`, `no_facts`, `waiting` (kept for a retry) or `closed` (removed without attachment)."""
    reason: str | None = None
    message: str | None = None


@dataclass(frozen=True)
class FactWorkerRun:
    results: tuple[FactJobResult, ...]
    held_back: tuple[str, ...]
    """Jobs left alone because their retry time has not come."""


@dataclass(frozen=True)
class FactFailure:
    job: str
    vault: str | None
    part: str | None
    reason: str
    message: str
    failed_at: str
    retry_after: str | None
    closed: bool


@dataclass(frozen=True)
class _Exchange:
    exchange_id: str
    date: str
    text: str
    tools: frozenset[str] = frozenset()
    """Tool names of the exchange meta `tools=`."""
    files: tuple[str, ...] = ()
    """Paths of the exchange meta `files=`, unquoted, in meta order."""


@dataclass(frozen=True)
class _Part:
    session_id: str
    sha256: str
    exchanges: tuple[_Exchange, ...]
    cwd: str | None = None
    """Frontmatter `cwd` of the part."""


class _JobFailed(Exception):
    def __init__(self, reason: str, message: str, *, closed: bool, retry: bool) -> None:
        super().__init__(message)
        self.reason = reason
        self.message = message
        self.closed = closed
        self.retry = retry


class _Stopped(Exception):
    """The caller asked to stop before the next extractor call."""


@dataclass(frozen=True)
class PartFactsResult:
    """What `extract_part_facts` did with one part."""

    status: str
    """`sent` (the Vault command ran, see `outcome`), `no_facts`, `unreadable`, `stopped`,
    `extractor_unavailable` or `extractor_output_invalid`."""
    outcome: AttachFactsOutcome | None = None
    """The Vault command's answer, for `sent` only."""
    message: str | None = None
    """Why, for `unreadable` and the extractor failures."""


@dataclass
class _Extraction:
    """Picks the extractor of each job and builds each extractor once, only when an exchange misses the cache."""

    settings: FactsSettings
    extractors: dict[tuple[str, str], FactExtractor] = field(default_factory=dict)
    down: dict[str, str] = field(default_factory=dict)
    """Why an extractor could not run earlier in this run, by name. Later jobs do not call it again."""
    v1_vaults: set[Path] = field(default_factory=set)
    """Vault roots that rejected `/2` with `bad_input` in this run. Later jobs send them `/1` first (D2)."""
    concepts: _Concepts | None = None

    def choose(self) -> FactsSettings:
        """The settings of the extractor this job uses (D6). Checks llama-server only for `auto`."""
        if self.settings.extractor == "auto" and "llama-server" in self.down:
            return resolve_facts_settings(self.settings, local_answers=lambda endpoint: False)
        return resolve_facts_settings(self.settings, local_answers=_local_answers)

    def extract(self, chosen: FactsSettings, exchanges: list[FactExchange]) -> list[ExtractedFact]:
        if chosen.extractor in self.down:
            raise FactExtractorUnavailable(self.down[chosen.extractor])
        key = (chosen.extractor, chosen.model)
        extractor = self.extractors.get(key)
        if extractor is None:
            extractor = self.extractors[key] = select_fact_extractor(chosen)
        try:
            return extractor.extract(exchanges)
        except FactExtractorUnavailable as exc:
            self.down[chosen.extractor] = str(exc)
            raise


@dataclass
class _VaultConcepts:
    """The concept dictionary of one Vault root for this run, and how to find candidates in it."""

    entries: tuple[ConceptEntry, ...]
    candidates: ConceptCandidates
    fingerprint: str
    """sha256 of what decides the candidates besides the query: the embedded terms and the embedding settings."""
    terms: frozenset[str]
    """Every name and alias, casefolded. A `new:` phrase equal to one of them is not a new phrase (F6)."""
    unavailable: bool = False
    """True once the model failed to load or embed for this Vault in this run (D14)."""


@dataclass
class _Concepts:
    """Dictionaries per Vault root and the one embedding loader of a run (D3, D4, D14)."""

    loader: ConceptEmbedderLoader
    embedding_config_path: Path
    phrases: ConceptPhrases
    vaults: dict[Path, _VaultConcepts] = field(default_factory=dict)

    def for_vault(self, vault_root: Path) -> _VaultConcepts:
        known = self.vaults.get(vault_root)
        if known is not None:
            return known
        try:
            entries = read_concept_dictionary(vault_root)
        except Exception as exc:
            _log(f"concept dictionary of {vault_root} cannot be read ({exc}); extracting without candidates")
            entries = ()
        else:
            if not entries:
                _log(f"concept dictionary of {vault_root} is empty; extracting without candidates")
        known = self.vaults[vault_root] = _VaultConcepts(
            entries=entries,
            candidates=ConceptCandidates(entries, self.loader),
            fingerprint=self._fingerprint(entries),
            terms=frozenset(term.casefold() for entry in entries for term in (entry.name, *entry.aliases)),
        )
        return known

    def _fingerprint(self, entries: tuple[ConceptEntry, ...]) -> str:
        try:
            settings = self.embedding_config_path.read_bytes()
        except OSError:
            settings = b""
        terms = json.dumps([[entry.name, *entry.aliases] for entry in entries], ensure_ascii=False)
        digest = hashlib.sha256()
        for piece in (settings, terms.encode("utf-8"), str(DEFAULT_CANDIDATE_LIMIT).encode()):
            digest.update(hashlib.sha256(piece).digest())
        return digest.hexdigest()


FactConcepts = _Concepts
"""The concept dictionaries of one run, for callers outside the worker. Build it with `fact_concepts`."""


def _local_answers(endpoint: str) -> bool:
    return llama_health.llama_server_answers(endpoint, timeout_seconds=llama_health.WORKER_HEALTH_TIMEOUT_SECONDS)


def _log(message: str) -> None:
    """One line in the worker output, which `start_fact_worker` sends to `logs/facts-worker.log`."""
    print(f"facts worker: {message}", file=sys.stderr, flush=True)


def start_fact_worker(graph_home: Path, *, cache_dir: Path | None = None) -> bool:
    """Start the worker in a detached process. False when a worker holds the lock, so none starts.

    The child is `vg facts worker --graph-home <graph home> --lock-fd <fd>`. It inherits this process's flock on
    `logs/facts-worker.lock` and holds it until it ends. Its output goes to `logs/facts-worker.log`.
    """
    logs = graph_home / FACTS_WORKER_LOCK.parent
    logs.mkdir(parents=True, exist_ok=True)
    lock_descriptor = os.open(graph_home / FACTS_WORKER_LOCK, os.O_RDWR | os.O_CREAT, 0o644)
    try:
        try:
            fcntl.flock(lock_descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return False
        arguments = [
            sys.executable,
            "-c",
            _WORKER_SCRIPT,
            "facts",
            "worker",
            "--graph-home",
            str(graph_home),
            "--lock-fd",
            str(lock_descriptor),
        ]
        if cache_dir is not None:
            arguments += ["--cache-dir", str(cache_dir)]
        log_path = graph_home / FACTS_WORKER_LOG
        mode = "wb" if log_path.exists() and log_path.stat().st_size > _LOG_MAX_BYTES else "ab"
        with log_path.open(mode) as log:
            subprocess.Popen(
                arguments,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                start_new_session=True,
                close_fds=True,
                pass_fds=(lock_descriptor,),
            )
    finally:
        # The child holds the same open lock, so closing this copy keeps it locked while the child lives.
        os.close(lock_descriptor)
    return True


def run_fact_worker(
    graph_home: Path,
    settings: FactsSettings,
    *,
    cache_dir: Path | None = None,
    lock_fd: int | None = None,
    now: Callable[[], datetime] | None = None,
    attach: AttachRunner = run_attach_facts,
    concept_loader: ConceptEmbedderLoader | None = None,
) -> FactWorkerRun | None:
    """Drain the queue under the worker lock. None when another worker holds the lock.

    `lock_fd` is a descriptor of `logs/facts-worker.lock` that is already locked, passed by `start_fact_worker`.
    Each job runs at most once per call. Jobs added while the worker runs are taken too. `concept_loader` builds
    the embedding model for concept candidates. The default reads `configs/embedding.json` and loads at most once.
    """
    clock = now or (lambda: datetime.now(UTC))
    descriptor = lock_fd
    if descriptor is None:
        (graph_home / FACTS_WORKER_LOCK.parent).mkdir(parents=True, exist_ok=True)
        descriptor = os.open(graph_home / FACTS_WORKER_LOCK, os.O_RDWR | os.O_CREAT, 0o644)
        try:
            fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            os.close(descriptor)
            return None
    concepts = fact_concepts(graph_home, concept_loader)
    try:
        return _drain(graph_home, settings, FactCache(cache_dir or fact_cache_dir(graph_home)), clock, attach, concepts)
    finally:
        os.close(descriptor)


def fact_concepts(graph_home: Path, concept_loader: ConceptEmbedderLoader | None = None) -> FactConcepts:
    """The concept dictionaries and embedding loader of one run, as the worker builds them.

    The default loader reads `configs/embedding.json` and loads the model at most once, only when needed.
    """
    embedding_config_path = graph_home / EMBEDDING_CONFIG
    return FactConcepts(
        loader=concept_loader or ConceptEmbedderLoader.from_config_path(embedding_config_path),
        embedding_config_path=embedding_config_path,
        phrases=ConceptPhrases(concept_phrases_path(graph_home)),
    )


def extract_part_facts(
    graph_home: Path,
    vault_root: Path,
    part: str,
    *,
    settings: FactsSettings,
    extractor: FactExtractor,
    cache: FactCache,
    attach: AttachRunner = run_attach_facts,
    concepts: FactConcepts | None = None,
    should_stop: Callable[[], bool] = lambda: False,
) -> PartFactsResult:
    """Extract one part the way a worker job does and send its facts once as `/2` (spec 2026-11-30 D4).

    `part` is relative to `vault_root`. The part reading, concept candidates (when `concepts` is given), cache and
    calls of at most `MAX_CALL_CHARS` are the worker's, and so is the new phrase count. `settings.extractor` and
    `settings.model` are the cache key and the attachment's `extractor` and `model`, and `extractor` makes the calls.
    Nothing picks or swaps the extractor. `should_stop` is asked before each call. When it answers true the result
    is `stopped` and the calls already made stay cached. A part with no facts sends nothing. A rejected `/2` is
    returned as it is and never sent again as `/1`.
    """
    job = FactJob(name=PurePosixPath(part).name, vault=None, vault_root=vault_root, part=part)
    try:
        read = _read_part(job.part_path)
    except _JobFailed as failed:
        return PartFactsResult(status="unreadable", message=failed.message)
    vault_concepts = concepts.for_vault(vault_root) if concepts is not None else None
    try:
        facts = _facts_with(read, settings, cache, extractor.extract, vault_concepts, should_stop)
    except _Stopped:
        return PartFactsResult(status="stopped")
    except _JobFailed as failed:
        return PartFactsResult(status=failed.reason, message=failed.message)
    if concepts is not None:
        _count_new_phrases(concepts.phrases, job, facts, vault_concepts)
    if not facts:
        return PartFactsResult(status="no_facts")
    outcome = _send(graph_home, job, _input_v2(read, settings, facts), attach)
    return PartFactsResult(status="sent", outcome=outcome)


def read_fact_failures(graph_home: Path) -> list[FactFailure]:
    """Entries of the failure log. A missing or unreadable file reads as no entries."""
    try:
        payload = json.loads(facts_failures_path(graph_home).read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return []
    if not isinstance(payload, list):
        return []
    failures: list[FactFailure] = []
    for item in payload:
        if not isinstance(item, dict) or not isinstance(item.get("job"), str):
            continue
        failures.append(
            FactFailure(
                job=item["job"],
                vault=_text_or_none(item.get("vault")),
                part=_text_or_none(item.get("part")),
                reason=str(item.get("reason", "")),
                message=str(item.get("message", "")),
                failed_at=str(item.get("failed_at", "")),
                retry_after=_text_or_none(item.get("retry_after")),
                closed=item.get("closed") is True,
            )
        )
    return failures


def _drain(
    graph_home: Path,
    settings: FactsSettings,
    cache: FactCache,
    clock: Callable[[], datetime],
    attach: AttachRunner,
    concepts: _Concepts,
) -> FactWorkerRun:
    extraction = _Extraction(settings, concepts=concepts)
    failures = {failure.job: failure for failure in read_fact_failures(graph_home)}
    seen: set[str] = set()
    held_back: list[str] = []
    results: list[FactJobResult] = []
    while True:
        pending = [path for path in list_fact_jobs(graph_home) if path.name not in seen]
        if not pending:
            break
        for path in pending:
            seen.add(path.name)
            previous = failures.get(path.name)
            if previous is not None and _waiting(previous, clock()):
                held_back.append(path.name)
                continue
            result, failure, chosen = _run_job(graph_home, path, cache, extraction, clock, attach)
            results.append(result)
            if chosen is not None:
                _write_last_job(graph_home, result, chosen, clock())
            if failure is None:
                failures.pop(path.name, None)
            else:
                failures[path.name] = failure
            _write_failures(graph_home, list(failures.values()))
    return FactWorkerRun(results=tuple(results), held_back=tuple(held_back))


def _run_job(
    graph_home: Path,
    path: Path,
    cache: FactCache,
    extraction: _Extraction,
    clock: Callable[[], datetime],
    attach: AttachRunner,
) -> tuple[FactJobResult, FactFailure | None, FactsSettings | None]:
    """Run one job. The third value is the extractor the job picked, or None when it failed before picking."""
    job: FactJob | None = None
    chosen: FactsSettings | None = None
    try:
        try:
            job = read_fact_job(path)
        except FactJobInvalid as exc:
            raise _JobFailed("job_invalid", str(exc), closed=True, retry=False) from exc
        part = _read_part(job.part_path)
        chosen = extraction.choose()
        vault_concepts = extraction.concepts.for_vault(job.vault_root) if extraction.concepts is not None else None
        facts = _facts_for_part(part, chosen, cache, extraction, vault_concepts)
        if extraction.concepts is not None:
            _count_new_phrases(extraction.concepts.phrases, job, facts, vault_concepts)
        if not facts:
            remove_fact_job(path)
            return FactJobResult(job=path.name, status="no_facts"), None, chosen
        outcome, note = _attach(graph_home, job, part, chosen, facts, attach, extraction.v1_vaults)
    except _JobFailed as failed:
        if failed.closed:
            remove_fact_job(path)
        failure = _failure(path.name, job, failed, clock())
        status = "closed" if failed.closed else "waiting"
        result = FactJobResult(job=path.name, status=status, reason=failed.reason, message=failed.message)
        return result, failure, chosen
    remove_fact_job(path)
    return FactJobResult(job=path.name, status=outcome.status, message=note), None, chosen


def _read_part(part_path: Path) -> _Part:
    try:
        raw = part_path.read_bytes()
    except OSError as exc:
        raise _JobFailed(
            "part_unreadable", f"cannot read {part_path}: {exc.strerror}", closed=True, retry=False
        ) from exc
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise _JobFailed("part_unreadable", f"{part_path} is not UTF-8", closed=True, retry=False) from exc
    front, body = _split_frontmatter(text)
    if front.get("schema") != "vault-session/v2" or not front.get("session_id"):
        raise _JobFailed(
            "part_unreadable", f"{part_path} is not a vault-session/v2 file with a session_id", closed=True, retry=False
        )
    fallback = (front.get("first_turn_at") or "")[:10]
    if not _real_date(fallback):
        match = _FILE_DATE.match(part_path.name)
        fallback = match.group(1) if match else ""
    return _Part(
        session_id=front["session_id"],
        sha256=hashlib.sha256(raw).hexdigest(),
        exchanges=tuple(_exchanges(body, fallback)),
        cwd=front.get("cwd") or None,
    )


def _split_frontmatter(text: str) -> tuple[dict[str, str], list[str]]:
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return {}, lines
    front: dict[str, str] = {}
    for index in range(1, len(lines)):
        if lines[index].strip() == "---":
            return front, lines[index + 1 :]
        if match := _FRONT_VALUE.match(lines[index]):
            front[match.group("key")] = match.group("value")
    return {}, lines


def _exchanges(lines: list[str], fallback_date: str) -> list[_Exchange]:
    """Exchanges with a `vg:exchange` meta line, in file order. Text is the lines after the meta line."""
    starts: list[tuple[int, str, str, frozenset[str], tuple[str, ...]]] = []
    for index in range(len(lines) - 1):
        if not _EXCHANGE_HEADING.match(lines[index]):
            continue
        meta = _EXCHANGE_META.match(lines[index + 1].strip())
        if meta is None or (id_match := _META_ID.search(meta.group("body"))) is None:
            continue
        started = _META_STARTED.search(meta.group("body"))
        day = started.group("value")[:10] if started else ""
        tools_match = _META_TOOLS.search(meta.group("body"))
        tools = frozenset(
            item.split(":", 1)[0] for item in (tools_match.group("value") if tools_match else "").split(",") if item
        )
        files_match = _META_FILES.search(meta.group("body"))
        files = tuple(unquote(item) for item in (files_match.group("value") if files_match else "").split(",") if item)
        starts.append((index, id_match.group("value"), day if _real_date(day) else fallback_date, tools, files))
    exchanges: list[_Exchange] = []
    for position, (index, exchange_id, day, tools, files) in enumerate(starts):
        end = starts[position + 1][0] if position + 1 < len(starts) else len(lines)
        text = "\n".join(lines[index + 2 : end]).strip()
        if text and day:
            exchanges.append(_Exchange(exchange_id=exchange_id, date=day, text=text, tools=tools, files=files))
    return exchanges


def extractor_text(text: str, tools: frozenset[str]) -> str:
    """`text` as the extractor reads it: without tool call lines and the non-user turns they leave empty (D1, D3).

    A tool call line is `- <name>` or `- <name> <arguments>` with `<name>` in `tools`, outside a `### user` turn.
    Returns an empty string when no turn text is left.
    """
    turns: list[tuple[str | None, list[str]]] = [(None, [])]
    for line in text.splitlines():
        if _TURN_HEADING.match(line) is not None:
            turns.append((line, []))
        else:
            turns[-1][1].append(line)
    kept: list[str] = []
    has_text = False
    for heading, body in turns:
        match = _TURN_HEADING.match(heading) if heading is not None else None
        user = match is not None and match.group("role") == "user"
        if not user:
            body = [line for line in body if not _tool_call_line(line, tools)]
        filled = any(line.strip() for line in body)
        if heading is not None and not user and not filled:
            continue
        has_text = has_text or filled
        if heading is not None:
            kept.append(heading)
        kept.extend(body)
    if not has_text:
        return ""
    return re.sub(r"\n{3,}", "\n\n", "\n".join(kept)).strip()


def _tool_call_line(line: str, tools: frozenset[str]) -> bool:
    match = _TOOL_LINE.match(line)
    return match is not None and match.group("name") in tools


def _facts_for_part(
    part: _Part,
    settings: FactsSettings,
    cache: FactCache,
    extraction: _Extraction,
    concepts: _VaultConcepts | None = None,
) -> list[ExtractedFact]:
    """Facts of every exchange of the part through the worker's extractor of this run (`_facts_with`)."""
    return _facts_with(part, settings, cache, lambda inputs: extraction.extract(settings, inputs), concepts)


def _facts_with(
    part: _Part,
    settings: FactsSettings,
    cache: FactCache,
    call: _ExtractorCall,
    concepts: _VaultConcepts | None = None,
    should_stop: Callable[[], bool] | None = None,
) -> list[ExtractedFact]:
    """Facts of every exchange of the part, from the cache, extracting only the misses (D20, F8).

    The cache key holds the exchange's candidates, so a changed dictionary misses the cache (spec 2026-11-27 I5).
    The misses go to `call` in calls of at most `MAX_CALL_CHARS` extractor text each (spec 2026-11-27 D15).
    `should_stop` is asked before each call. When it answers true, `_Stopped` is raised and the calls already made
    stay cached (spec 2026-11-30-facts-backfill D4, D10).
    """
    unique: dict[str, _Exchange] = {}
    for exchange in part.exchanges:
        unique.setdefault(exchange.exchange_id, exchange)
    texts = {key: extractor_text(item.text, item.tools) for key, item in unique.items()}
    hashes = {key: exchange_content_hash(item.text) for key, item in unique.items()}
    candidates = _candidates(texts, cache, concepts)
    known: dict[str, list[CachedFact]] = {}
    misses: list[_Exchange] = []
    for key, exchange in unique.items():
        cached = cache.get(settings.extractor, settings.model, hashes[key], candidates_hash(candidates[key]))
        if cached is None:
            misses.append(exchange)
        else:
            known[key] = cached
    for key in [item.exchange_id for item in misses if not texts[item.exchange_id]]:
        # An exchange with no extractor text goes to the cache as no facts and never to the extractor.
        cache.put(settings.extractor, settings.model, hashes[key], candidates_hash(candidates[key]), [])
        known[key] = []
    for batch in _batches([item for item in misses if texts[item.exchange_id]], texts):
        if should_stop is not None and should_stop():
            raise _Stopped
        extracted = _extract(batch, call, texts, candidates)
        # Each call's exchanges are cached before the next call, so a later failure keeps them (D15).
        for exchange in batch:
            key = exchange.exchange_id
            found = extracted.get(key, [])
            cache.put(settings.extractor, settings.model, hashes[key], candidates_hash(candidates[key]), found)
            known[key] = found
    # Cached answers pass the concept rules again: an entry written before a rule existed may break it (D16).
    return [
        ExtractedFact(
            text=fact.text, date=fact.date, exchange_id=key, kind=fact.kind, concepts=_kept_concepts(fact.concepts)
        )
        for key in unique
        for fact in known.get(key, [])
    ]


def _candidates(texts: dict[str, str], cache: FactCache, concepts: _VaultConcepts | None) -> dict[str, tuple[str, ...]]:
    """Candidate names of each exchange (D4, D14). Empty for an exchange with no text or a Vault without them.

    Cached candidate lists are used first, so a part whose exchanges are all cached loads no model.
    """
    found: dict[str, tuple[str, ...]] = {key: () for key in texts}
    if concepts is None or not concepts.entries:
        return found
    keys = {key: _candidates_key(concepts.fingerprint, text) for key, text in texts.items() if text}
    needed: list[str] = []
    for key, memo in keys.items():
        cached = cache.get_candidates(memo)
        if cached is None:
            needed.append(key)
        else:
            found[key] = cached
    if not needed or concepts.unavailable:
        return found
    try:
        nearest = concepts.candidates.nearest([texts[key] for key in needed])
    except Exception as exc:
        concepts.unavailable = True
        _log(f"concept candidates unavailable ({exc}); extracting without candidates for the rest of this run")
        return found
    for key, entries in zip(needed, nearest, strict=True):
        names = tuple(entry.name for entry in entries)
        found[key] = names
        cache.put_candidates(keys[key], names)
    return found


def _candidates_key(fingerprint: str, text: str) -> str:
    return hashlib.sha256(f"{fingerprint}\0{text[:MAX_QUERY_CHARS]}".encode()).hexdigest()


def _batches(misses: list[_Exchange], texts: dict[str, str]) -> list[list[_Exchange]]:
    """`misses` in order, in groups whose extractor text adds up to at most `MAX_CALL_CHARS` (D15, F14).

    An exchange longer than the budget is a group of its own. `_extract` sends only its first `MAX_CALL_CHARS`.
    """
    batches: list[list[_Exchange]] = []
    size = 0
    for exchange in misses:
        length = min(len(texts[exchange.exchange_id]), MAX_CALL_CHARS)
        if batches and size + length <= MAX_CALL_CHARS:
            batches[-1].append(exchange)
            size += length
        else:
            batches.append([exchange])
            size = length
    return batches


def _extract(
    misses: list[_Exchange],
    call: _ExtractorCall,
    texts: dict[str, str],
    candidates: dict[str, tuple[str, ...]],
) -> dict[str, list[CachedFact]]:
    inputs = [
        FactExchange(
            exchange_id=item.exchange_id,
            date=item.date,
            text=text[:MAX_CALL_CHARS],
            candidates=candidates[item.exchange_id],
        )
        for item in misses
        if (text := texts[item.exchange_id])
    ]
    if not inputs:
        return {}
    try:
        answer = call(inputs)
    except FactExtractorUnavailable as exc:
        raise _JobFailed("extractor_unavailable", str(exc), closed=False, retry=True) from exc
    except FactOutputInvalid as exc:
        raise _JobFailed("extractor_output_invalid", str(exc), closed=False, retry=True) from exc
    wanted = {item.exchange_id for item in inputs}
    found: dict[str, list[CachedFact]] = {}
    for index, fact in enumerate(answer):
        text = _SPACE.sub(" ", fact.text).strip() if isinstance(fact.text, str) else ""
        if len(text) > MAX_FACT_CHARS:
            raise _JobFailed(
                "extractor_output_invalid",
                f"fact {index} text is longer than {MAX_FACT_CHARS} characters",
                closed=False,
                retry=True,
            )
        if not isinstance(fact.date, str) or not _real_date(fact.date):
            message = f"fact {index} date is not YYYY-MM-DD: {fact.date!r}"
            raise _JobFailed("extractor_output_invalid", message, closed=False, retry=True)
        # F8: only facts naming an exchange that is not in the part, or with no text, are dropped.
        if not text or fact.exchange_id not in wanted:
            continue
        found.setdefault(fact.exchange_id, []).append(
            CachedFact(text=text, date=fact.date, kind=fact.kind, concepts=_kept_concepts(fact.concepts))
        )
    return found


def _kept_concepts(concepts: tuple[str, ...]) -> tuple[str, ...]:
    """The concepts that keep contract §2 once the `new:` prefix is removed, first of case-only repeats (I1).

    A `new:` phrase that looks like an id is dropped too (spec 2026-11-27 D16). Candidate names are never checked.
    """
    kept: list[str] = []
    seen: set[str] = set()
    for concept in concepts:
        if not isinstance(concept, str):
            continue
        name = concept.removeprefix(NEW_CONCEPT_PREFIX)
        if not valid_concept(name) or name.casefold() in seen:
            continue
        if concept.startswith(NEW_CONCEPT_PREFIX) and id_like_phrase(name):
            continue
        seen.add(name.casefold())
        kept.append(concept)
        if len(kept) == MAX_CONCEPTS:
            break
    return tuple(kept)


def _count_new_phrases(
    phrases: ConceptPhrases, job: FactJob, facts: list[ExtractedFact], concepts: _VaultConcepts | None
) -> None:
    """Count the job's `new:` phrases, cached answers too, but not dictionary terms (D7, D9, F6, I6)."""
    terms = concepts.terms if concepts is not None else frozenset()
    pairs = [
        (concept.removeprefix(NEW_CONCEPT_PREFIX), fact.text)
        for fact in facts
        for concept in fact.concepts
        if concept.startswith(NEW_CONCEPT_PREFIX) and concept.removeprefix(NEW_CONCEPT_PREFIX).casefold() not in terms
    ]
    if not pairs:
        return
    warning = phrases.record(job.vault_root, job.part, pairs)
    if warning is not None:
        _log(warning)


def _attach(
    graph_home: Path,
    job: FactJob,
    part: _Part,
    settings: FactsSettings,
    facts: list[ExtractedFact],
    attach: AttachRunner,
    v1_vaults: set[Path],
) -> tuple[AttachFactsOutcome, str | None]:
    """Send the facts as `/2`, or `/1` to a Vault that rejected `/2` earlier in this run (D2, D11).

    Returns the outcome and a note for the job result when the facts went again as `/1`.
    """
    note: str | None = None
    if job.vault_root in v1_vaults:
        outcome = _send(graph_home, job, _input_v1(part, settings, facts), attach)
    else:
        outcome = _send(graph_home, job, _input_v2(part, settings, facts), attach)
        reason = outcome.reason or ""
        if outcome.status == "rejected" and reason in _RESEND_REASONS:
            if reason == "bad_input":
                v1_vaults.add(job.vault_root)
            note = f"vault rejected input/2 with {reason}; sent input/1"
            outcome = _send(graph_home, job, _input_v1(part, settings, facts), attach)
    if outcome.status in ("written", "exists"):
        return outcome, note
    if outcome.status == "rejected":
        # F2: a `/1` sent again and rejected closes the job with the `/1` reason, as before.
        raise _JobFailed("attach_rejected", outcome.reason or "unknown", closed=True, retry=False)
    if outcome.status == "writer_missing":
        raise _JobFailed("facts_writer_missing", outcome.message or "", closed=False, retry=False)
    raise _JobFailed("facts_writer_failed", outcome.message or "", closed=False, retry=True)


def _input_v1(part: _Part, settings: FactsSettings, facts: list[ExtractedFact]) -> dict[str, Any]:
    """The `/1` input, exactly as before contract v2 (I4)."""
    payload = _input_head(ATTACH_FACTS_INPUT_SCHEMA_V1, part, settings)
    payload["facts"] = [{"date": fact.date, "text": fact.text, "exchange_id": fact.exchange_id} for fact in facts]
    return payload


def _input_v2(part: _Part, settings: FactsSettings, facts: list[ExtractedFact]) -> dict[str, Any]:
    """The `/2` input: each fact with its kind, its concepts and the anchors of its exchange (D1, D7, D9, F14).

    Concepts are the model's words: a candidate name as it is, a new phrase without `new:` (spec 2026-11-27 D7).
    """
    probe = GitProbe()
    by_exchange = {exchange.exchange_id: exchange for exchange in part.exchanges}
    anchors: dict[str, FactAnchors] = {}
    items: list[dict[str, Any]] = []
    for fact in facts:
        item: dict[str, Any] = {"date": fact.date, "text": fact.text, "exchange_id": fact.exchange_id}
        if fact.kind is not None:
            item["kind"] = fact.kind
        if fact.concepts:
            item["concepts"] = [concept.removeprefix(NEW_CONCEPT_PREFIX) for concept in fact.concepts]
        if fact.exchange_id not in anchors:
            exchange = by_exchange.get(fact.exchange_id)
            anchors[fact.exchange_id] = (
                exchange_anchors(exchange.files, exchange.text, part.cwd, probe)
                if exchange is not None
                else FactAnchors(files=(), commits=())
            )
        found = anchors[fact.exchange_id]
        block: dict[str, Any] = {}
        if found.files:
            block["files"] = [{"repo": repo, "path": path} for repo, path in found.files]
        if found.commits:
            block["commits"] = [{"repo": repo, "commit": sha} for repo, sha in found.commits]
        if block:
            item["anchors"] = block
        items.append(item)
    payload = _input_head(ATTACH_FACTS_INPUT_SCHEMA_V2, part, settings)
    payload["facts"] = items
    return payload


def _input_head(schema: str, part: _Part, settings: FactsSettings) -> dict[str, Any]:
    return {
        "schema": schema,
        "session_id": part.session_id,
        "source_sha256": part.sha256,
        "extractor": settings.extractor,
        "model": settings.model,
    }


def _send(graph_home: Path, job: FactJob, payload: dict[str, Any], attach: AttachRunner) -> AttachFactsOutcome:
    folder = graph_home / "facts" / "inputs"
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=folder, prefix=f"{job.name}.", suffix=".json", delete=False
    ) as stream:
        input_path = Path(stream.name)
        json.dump(payload, stream, ensure_ascii=False)
    try:
        return attach(job.vault_root, job.part_path, input_path)
    finally:
        input_path.unlink(missing_ok=True)


def _failure(name: str, job: FactJob | None, failed: _JobFailed, now: datetime) -> FactFailure:
    return FactFailure(
        job=name,
        vault=job.vault if job is not None else None,
        part=job.part if job is not None else None,
        reason=failed.reason,
        message=failed.message,
        failed_at=_iso(now),
        retry_after=_iso(now + RETRY_INTERVAL) if failed.retry else None,
        closed=failed.closed,
    )


def _waiting(failure: FactFailure, now: datetime) -> bool:
    if failure.closed or failure.retry_after is None:
        return False
    try:
        retry_after = datetime.fromisoformat(failure.retry_after.replace("Z", "+00:00"))
    except ValueError:
        return False
    return now < retry_after


def _write_failures(graph_home: Path, failures: list[FactFailure]) -> None:
    path = facts_failures_path(graph_home)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = [
        {
            "job": failure.job,
            "vault": failure.vault,
            "part": failure.part,
            "reason": failure.reason,
            "message": failure.message,
            "failed_at": failure.failed_at,
            "retry_after": failure.retry_after,
            "closed": failure.closed,
        }
        for failure in failures
    ]
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, prefix=".facts-failures-", suffix=".tmp", delete=False
        ) as stream:
            temporary = stream.name
            json.dump(payload, stream, ensure_ascii=False, indent=1)
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None and os.path.exists(temporary):
            os.unlink(temporary)


def _write_last_job(graph_home: Path, result: FactJobResult, chosen: FactsSettings, now: datetime) -> None:
    path = facts_last_job_path(graph_home)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "job": result.job,
        "status": result.status,
        "extractor": chosen.extractor,
        "model": chosen.model,
        "finished_at": _iso(now),
    }
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, prefix=".facts-last-job-", suffix=".tmp", delete=False
        ) as stream:
            temporary = stream.name
            json.dump(payload, stream, ensure_ascii=False)
        os.replace(temporary, path)
        temporary = None
    finally:
        if temporary is not None and os.path.exists(temporary):
            os.unlink(temporary)


def _real_date(value: str) -> bool:
    if not _DATE.match(value):
        return False
    try:
        date.fromisoformat(value)
    except ValueError:
        return False
    return True


def _iso(moment: datetime) -> str:
    return moment.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def _text_or_none(value: object) -> str | None:
    return value if isinstance(value, str) else None


__all__ = [
    "FACTS_WORKER_LOCK",
    "FACTS_WORKER_LOG",
    "RETRY_INTERVAL",
    "FactConcepts",
    "FactFailure",
    "FactJobResult",
    "FactWorkerRun",
    "PartFactsResult",
    "extract_part_facts",
    "fact_concepts",
    "read_fact_failures",
    "run_fact_worker",
    "start_fact_worker",
]
