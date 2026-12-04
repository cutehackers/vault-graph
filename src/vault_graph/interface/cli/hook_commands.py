"""Claude Code hook entry points: ``vg hook session-start`` (spec 4.2.3, S4, S13) and
``vg hook capture`` (spec 2026-11-02 V5).

session-start: exit code 0 means handled (stdout may be empty). Exit code 3 means recall is not
possible and the hook should use ``recall.sh``. Any other code is an unexpected error. Stdout is
written only after recall finished, so a failure never leaves partial output. Before recall it
indexes changed files of the linked Vaults, metadata only, within ``--refresh-budget`` seconds
(``recall_index_refresh``). A failed refresh is a warning, never a hook failure. Block D gets one
cleanup backlog line when L1 notes or uncited session exchanges wait (``CandidateBacklogCounter``,
time-limited). The hook never cleans up.

Right after the change scan, before the refresh writes anything, the hook starts one detached
catch-up process, so a hook killed later by its launcher still leaves it running. The process waits
until the hook's refresh is done (or the hook is gone), then runs a normal ``vg index`` (with
embeddings) for Vaults with changed files, and for the other linked Vaults only when their vectors
are stale or missing. A catch-up that was killed is therefore run again at the next session start.
When none of the linked Vaults has an index, as at the first session start after install, the
catch-up runs in two stages: ``vg index --no-vector`` for each of them first, so keyword search
works with a ``vector_unavailable`` warning within minutes, then ``vg index`` with embeddings (spec
2026-11-11 §4.4.2). Recall of that session still hands off, because the index is not there yet.
The process holds an flock on ``logs/session-start-index.lock`` while it lives. A hook that finds
the lock taken starts nothing, so session starts never pile up background runs. A ``vg index`` of the
catch-up that exits non-zero without recording a vector failure, or a catch-up that stops on an
error, is recorded in ``logs/vector-index-failures.json`` too. Each recorded failure is one stderr
warning, and for the Vaults linked to the folder one line in block D of the recall output.

capture: normalizes the hook's ``transcript_path`` and runs ``vault_hooks.py capture --direct
--normalized <file>`` from the ``vault-map.json`` folder with the hook JSON unchanged (spec 2026-11-05
§4.2.5). When normalization fails or the launcher exits 2 (no ``--normalized``), it runs
``capture --direct`` so the Vault writes a v1 file. With Graph Home ``configs/session-export.json``
the same run exports the session. Exit code 0 means the launcher finished (written, no-new-turns and
skipped alike). Exit code 3 means the launcher was missing, failed or ran out of time, so the hook
launcher captures directly. vg never chooses the Vault, never indexes after capture and writes only
the normalized file and the export folder, outside every Vault.

After a ``written`` capture, when session fact extraction is on (spec 2026-11-16 D16, D19, I8) and the default
Graph Home is initialized, the hook writes one job file (the capturing Vault and the part path) and starts the
detached fact worker unless ``logs/facts-worker.lock`` is taken. It never waits for the worker, so the exit code and
output stay the same as with extraction off. The first job ever written prints one stderr notice and records it in
``facts/notice-shown``. Sessions captured before are never queued.

After a ``written`` capture, when dreaming is on (spec 2026-11-19 D2, ``vg dream on``) and the default Graph Home is
initialized, the hook also starts the detached dream worker for the hook's ``cwd`` unless ``logs/dream-worker.lock``
is taken. The worker decides whether a run is due. The hook never waits for it and never judges anything itself.

With ``VAULT_GRAPH_FACTS_CHILD=1`` (the Claude session the fact extractor or the dream judge runs) both hooks print
nothing and exit 0 without calling the launcher, the refresh or recall (spec 2026-11-16 D17, I9, F11).
"""

from __future__ import annotations

import fcntl
import json
import os
import select
import subprocess
import sys
from dataclasses import replace
from datetime import UTC, datetime
from pathlib import Path
from time import monotonic
from typing import NoReturn

import typer

from vault_graph.context.pack.prompt_recall import PromptRecall, prompt_recall
from vault_graph.context.pack.recall import (
    DEFAULT_RECALL_MAX_CHARS,
    DEFAULT_RECALL_MAX_TOKENS,
    RECALL_HANDOFF_EXIT_CODE,
    RecallUnavailable,
    recall,
)
from vault_graph.context.pack.recall_usage import read_assistant_text, used_events
from vault_graph.errors import VaultGraphError
from vault_graph.indexing.vector_failure_log import (
    VectorFailure,
    failure_warning,
    read_vector_failures,
    record_vector_failure,
    vector_retry_pending,
)
from vault_graph.interface.composition.adapters import llama_health
from vault_graph.interface.composition.adapters.fact_queue import enqueue_fact_job
from vault_graph.interface.composition.adapters.session_capture_runner import capture_hook
from vault_graph.interface.composition.adapters.vault_capture_cli import LAUNCHER_NAME, CaptureOutcome
from vault_graph.interface.composition.memory_candidate_sources import CandidateBacklogCounter
from vault_graph.interface.composition.read_only_service_factory import ReadOnlyServiceFactory
from vault_graph.interface.composition.recall_index_refresh import (
    DEFAULT_REFRESH_BUDGET_S,
    refresh_linked_vaults,
    vectors_need_catch_up,
)
from vault_graph.operation.integration.vault_map import VAULT_MAP_ENV, open_vault_map, vault_map_path
from vault_graph.operation.scope.dream_settings import dream_settings_path, read_dream_settings
from vault_graph.operation.scope.facts_settings import FactsSettings, facts_settings_path, read_facts_settings
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.storage.local.usage_log import JsonlUsageLog

COMMAND = "vg hook session-start"
PROMPT_COMMAND = "vg hook prompt"
CAPTURE_COMMAND = "vg hook capture"
CAPTURE_HANDOFF_EXIT_CODE = 3
# The hook launcher gives `vg hook capture` 25 seconds (계약6). Stop the launcher before that.
DEFAULT_CAPTURE_TIMEOUT_S = 20.0
CATCH_UP_LOG = Path("logs") / "session-start-index.log"
CATCH_UP_PID = Path("logs") / "session-start-index.pid"
CATCH_UP_LOCK = Path("logs") / "session-start-index.lock"
# Longest wait of the catch-up for the hook's refresh. The hook launcher stops the hook at 20 s.
_GATE_TIMEOUT_S = 60.0
_CATCH_UP_LOG_MAX_BYTES = 1_000_000
_CATCH_UP_SCRIPT = "from vault_graph.interface.cli.hook_commands import run_catch_up_index; run_catch_up_index()"
_VG_SCRIPT = "from vault_graph.interface.cli.main import app; app()"
FACTS_CHILD_ENV = "VAULT_GRAPH_FACTS_CHILD"
FACTS_NOTICE = Path("facts") / "notice-shown"
_FACTS_NOTICE_TEXT = {
    "claude": (
        "session fact extraction is on. After each captured session it runs the logged-in Claude Code "
        "(`claude -p`) in the background. Run `vg facts off` to turn it off."
    ),
    "llama-server": (
        "session fact extraction is on. After each captured session it runs the local llama-server "
        "in the background, and nothing is sent to Claude. Run `vg facts off` to turn it off."
    ),
}

# Same wording as VAULT_MAP_OPTION_HELP in main.py, which imports this module.
_VAULT_MAP_HELP = (
    f"vault-map.json path. Defaults to ${VAULT_MAP_ENV}, then $CLAUDE_CONFIG_DIR/vault-builder/vault-map.json "
    "when CLAUDE_CONFIG_DIR is set, then $HOME/.claude/vault-builder/vault-map.json."
)

hook_app = typer.Typer(no_args_is_help=True)


@hook_app.command("session-start")
def session_start(
    state: Path = typer.Option(
        Path.home() / ".vault-graph",
        "--graph-home",
        help="Vault Graph Data Home path.",
    ),
    vault_map: Path | None = typer.Option(
        None,
        "--vault-map",
        help=_VAULT_MAP_HELP,
    ),
    max_tokens: int = typer.Option(
        DEFAULT_RECALL_MAX_TOKENS, "--max-tokens", min=100, help="Token limit. The 9,000 character limit stays."
    ),
    refresh_budget: float = typer.Option(
        DEFAULT_REFRESH_BUDGET_S,
        "--refresh-budget",
        min=0.0,
        help="Seconds to bring the linked Vaults' metadata index up to date before recall. 0 skips it.",
    ),
) -> None:
    """Print the session start memory bundle for the SessionStart hook JSON on stdin.

    Before recall, changed files of the linked, indexed Vaults are indexed (metadata only, no
    embeddings). A refresh that fails or runs out of time prints one warning and recall reads the
    existing index.
    """

    if _facts_child():
        return
    catch_ups: list[CatchUp] = []

    def start_catch_up(
        index_vault_ids: tuple[str, ...], check_vault_ids: tuple[str, ...], first_vault_ids: tuple[str, ...]
    ) -> None:
        handle = _catch_up(state, index_vault_ids, check_vault_ids, first_vault_ids)
        if handle is not None:
            catch_ups.append(handle)

    try:
        cwd, source, session_id = _read_hook_input(sys.stdin.read())
        factory = ReadOnlyServiceFactory(graph_home_path=state)
        map_path = vault_map_path(vault_map)
        for notice in _sharable_notices(cwd, map_path):
            typer.echo(f"{COMMAND}: notice: {notice}", err=True)
        ports = factory.open_session_recall(vault_map_path=map_path)
        try:
            refresh = refresh_linked_vaults(
                cwd, ports=ports, graph_home_path=state, budget_s=refresh_budget, on_scanned=start_catch_up
            )
        finally:
            # The refresh is done, so the catch-up may take the projection lock now.
            for handle in catch_ups:
                handle.release()
        if refresh.warning:
            typer.echo(f"{COMMAND}: warning: {refresh.warning}", err=True)
        if refresh.status == "refreshed":
            # The ports read the generation that was active when they opened. Read the new one.
            ports = factory.open_session_recall(vault_map_path=map_path)
    except RecallUnavailable as exc:
        _handoff(str(exc))
    # Only counts the cleanup backlog for one block D line. Cleanup itself is `curate_memory` (spec 2026-11-05 §4.4.4).
    ports = replace(ports, backlog=CandidateBacklogCounter(graph_home=state, vault_map_path=map_path))
    failure_lines = _vector_failure_lines(state)
    bundle = recall(
        cwd,
        source=source,
        session_id=session_id,
        max_tokens=max_tokens,
        max_chars=DEFAULT_RECALL_MAX_CHARS,
        ports=ports,
        index_failures=failure_lines,
        facts_line=facts_recall_line(state),
    )
    for warning in bundle.warnings:
        typer.echo(f"{COMMAND}: warning: {warning}", err=True)
    if bundle.handoff:
        _handoff(bundle.reason or "Recall is not possible.")
    if bundle.text:
        typer.echo(bundle.text, nl=False)
    for _, line in sorted(failure_lines.items()):
        typer.echo(f"{COMMAND}: warning: {line}", err=True)


def facts_recall_line(graph_home: Path) -> str:
    """The session fact extractor line of block D.

    It names the extractor the settings name. llama-server is checked with the hook's short time limit, so a slow
    server reads as not answering. A server that does not answer is never replaced by ``claude``.
    """

    reading = read_facts_settings(facts_settings_path(graph_home))
    settings = reading.settings
    if reading.source == "broken":
        return "- facts: off (settings broken)"
    if not settings.enabled:
        return "- facts: off"
    if settings.extractor == "claude":
        return "- facts: claude"
    answers = llama_health.llama_server_answers(
        settings.endpoint or "", timeout_seconds=llama_health.HOOK_HEALTH_TIMEOUT_SECONDS
    )
    return "- facts: llama-server" if answers else "- facts: llama-server (not answering)"


def _sharable_notices(cwd: Path, map_path: Path) -> tuple[str, ...]:
    """Setup lines for this project's Vaults that are linked to several projects and lack ``sharable``.

    A missing or damaged map gives none: recall reports the damage itself (spec 2026-11-05 §4.4.2).
    """

    vault_map = open_vault_map(map_path).vault_map
    if vault_map is None:
        return ()
    return vault_map.sharable_notices(vault.name for vault in vault_map.vaults_for(cwd))


def _vector_failure_lines(graph_home: Path) -> dict[str, str]:
    """One line per Vault whose index keeps failing, by Vault id.

    Every line goes to stderr (spec 2026-11-05 §4.3.1). Lines of the Vaults linked to the folder also go
    in block D of the recall output, so the agent sees them (spec 2026-11-11 §4.4.1).
    """

    now = datetime.now(UTC)
    return {
        vault_id: failure_warning(failure, now=now) for vault_id, failure in read_vector_failures(graph_home).items()
    }


class CatchUp:
    """A started catch-up process. ``release`` lets it start indexing. Hook exit does the same."""

    def __init__(self, gate_descriptor: int) -> None:
        self._gate_descriptor: int | None = gate_descriptor

    def release(self) -> None:
        if self._gate_descriptor is not None:
            os.close(self._gate_descriptor)
            self._gate_descriptor = None


def start_catch_up_index(
    graph_home: Path,
    index_vault_ids: tuple[str, ...],
    check_vault_ids: tuple[str, ...] = (),
    first_vault_ids: tuple[str, ...] = (),
) -> CatchUp | None:
    """Start the catch-up in a detached process, or return None when one runs or nothing is asked.

    ``vg index --vault-id <id> --no-vector`` runs for each of ``first_vault_ids``, the Vaults without
    an index. Then ``vg index --vault-id <id>`` runs for each of ``first_vault_ids`` and
    ``index_vault_ids``, then for each of ``check_vault_ids`` whose vectors are stale or missing, one
    after another. The process has its
    own session, reads nothing and writes to ``<graph home>/logs``, so the hook and its launcher
    never wait for it. It inherits this hook's flock on ``logs/session-start-index.lock`` and holds
    it until it ends, killed or not. A process ID left in ``logs/session-start-index.pid`` is only
    information: the lock alone decides whether a catch-up runs.

    The process waits to start indexing until the returned ``CatchUp`` is released or this process
    ends, so its ``vg index`` never takes the projection lock before the hook's own refresh.
    """

    if not index_vault_ids and not check_vault_ids and not first_vault_ids:
        return None
    logs = graph_home / CATCH_UP_LOCK.parent
    logs.mkdir(parents=True, exist_ok=True)
    lock_descriptor = os.open(graph_home / CATCH_UP_LOCK, os.O_RDWR | os.O_CREAT, 0o644)
    try:
        try:
            fcntl.flock(lock_descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return None
        gate_read, gate_write = os.pipe()
        try:
            plan = json.dumps(
                {"first": list(first_vault_ids), "index": list(index_vault_ids), "check": list(check_vault_ids)}
            )
            log_path = graph_home / CATCH_UP_LOG
            mode = "wb" if log_path.exists() and log_path.stat().st_size > _CATCH_UP_LOG_MAX_BYTES else "ab"
            with log_path.open(mode) as log:
                process = subprocess.Popen(
                    [sys.executable, "-c", _CATCH_UP_SCRIPT, str(graph_home), str(gate_read), plan],
                    stdin=subprocess.DEVNULL,
                    stdout=log,
                    stderr=subprocess.STDOUT,
                    start_new_session=True,
                    close_fds=True,
                    pass_fds=(lock_descriptor, gate_read),
                )
        except BaseException:
            os.close(gate_write)
            raise
        finally:
            os.close(gate_read)
    finally:
        # The child holds the same open lock, so closing this copy keeps it locked while the child lives.
        os.close(lock_descriptor)
    (graph_home / CATCH_UP_PID).write_text(f"{process.pid}\n", encoding="utf-8")
    return CatchUp(gate_write)


def run_catch_up_index() -> None:
    """Body of the detached process: ``sys.argv`` is ``-c <graph home> <gate fd> <plan json>``."""

    graph_home, gate, plan_json = sys.argv[1:4]
    vault_id: str | None = None
    try:
        _wait_for_gate(int(gate), timeout_s=_GATE_TIMEOUT_S)
        plan = json.loads(plan_json)
        # A plan written before the two stages has no "first".
        first = plan.get("first", [])
        for vault_id in first:
            # Stage 1: metadata, keyword and graph, so search works before the embeddings are built.
            _run_vg_index(graph_home, vault_id, no_vector=True)
        for vault_id in [*first, *plan["index"]]:
            _run_vg_index(graph_home, vault_id)
        for vault_id in plan["check"]:
            # A check only ever leads to a vector run, which the retry interval holds back.
            if vector_retry_pending(Path(graph_home), vault_id, now=datetime.now(UTC)):
                continue
            if vectors_need_catch_up(Path(graph_home), vault_id):
                _run_vg_index(graph_home, vault_id)
    except Exception as exc:
        # The process dies, but the next session start shows why (spec 2026-11-11 §4.4.1).
        if vault_id is not None:
            _record_catch_up_failure(graph_home, vault_id, f"background catch-up stopped: {type(exc).__name__}: {exc}")
        raise
    finally:
        pid_path = Path(graph_home) / CATCH_UP_PID
        if _read_pid(pid_path) == os.getpid():
            pid_path.unlink(missing_ok=True)


def _run_vg_index(graph_home: str, vault_id: str, *, now: datetime | None = None, no_vector: bool = False) -> None:
    """Run ``vg index`` for one Vault. With ``no_vector`` or in its vector retry interval, metadata and graph only."""

    arguments = [sys.executable, "-c", _VG_SCRIPT, "index", "--graph-home", graph_home, "--vault-id", vault_id]
    if no_vector or vector_retry_pending(Path(graph_home), vault_id, now=now or datetime.now(UTC)):
        arguments.append("--no-vector")
    before = read_vector_failures(Path(graph_home)).get(vault_id)
    try:
        subprocess.run(arguments, stdin=subprocess.DEVNULL, check=True)
    except subprocess.CalledProcessError as exc:
        if _recorded_by_vg_index(before, read_vector_failures(Path(graph_home)).get(vault_id)):
            return
        code = exc.returncode
        reason = f"was killed by signal {-code}" if code < 0 else f"exited with code {code}"
        _record_catch_up_failure(graph_home, vault_id, f"background `vg index` {reason}")


def _recorded_by_vg_index(before: VectorFailure | None, after: VectorFailure | None) -> bool:
    """True when ``vg index`` itself wrote a vector failure during the run."""

    return after is not None and (before is None or after.last_failed_at != before.last_failed_at)


def _record_catch_up_failure(graph_home: str, vault_id: str, error: str) -> None:
    """Keep a catch-up that died for a reason other than vectors in the same failure record."""

    try:
        record_vector_failure(Path(graph_home), vault_id, error, now=datetime.now(UTC))
    except OSError as exc:
        print(f"warning: cannot update the vector failure record: {exc}", flush=True)


def _wait_for_gate(descriptor: int, *, timeout_s: float) -> bool:
    """Wait until the hook closes its end of the pipe. False when ``timeout_s`` passed first."""

    deadline = monotonic() + timeout_s
    try:
        while True:
            remaining = deadline - monotonic()
            if remaining <= 0:
                return False
            readable, _, _ = select.select([descriptor], [], [], remaining)
            if readable and not os.read(descriptor, 4096):
                return True
    finally:
        os.close(descriptor)


def _read_pid(pid_path: Path) -> int | None:
    try:
        pid = int(pid_path.read_text(encoding="utf-8").strip())
    except (OSError, ValueError):
        return None
    return pid if pid > 0 else None


def _catch_up(
    graph_home: Path,
    index_vault_ids: tuple[str, ...],
    check_vault_ids: tuple[str, ...],
    first_vault_ids: tuple[str, ...],
) -> CatchUp | None:
    try:
        return start_catch_up_index(graph_home, index_vault_ids, check_vault_ids, first_vault_ids)
    except OSError as exc:
        typer.echo(f"{COMMAND}: warning: cannot start the background `vg index`: {exc}.", err=True)
        return None


@hook_app.command("capture")
def capture(
    vault_map: Path | None = typer.Option(
        None,
        "--vault-map",
        help=f"{_VAULT_MAP_HELP} {LAUNCHER_NAME} is run from its folder.",
    ),
    timeout: float = typer.Option(
        DEFAULT_CAPTURE_TIMEOUT_S, "--timeout", min=0.1, help="Seconds before the launcher is stopped."
    ),
) -> None:
    """Hand the PreCompact or SessionEnd hook JSON on stdin and its normalized session to the Vault hook launcher.

    The export and fact extraction settings are read from the default Graph Home, ``$HOME/.vault-graph``.
    """

    if _facts_child():
        return
    hook_json = sys.stdin.buffer.read()
    map_path = vault_map_path(vault_map)
    graph_home = Path.home() / ".vault-graph"
    _record_recall_usage(graph_home, hook_json)
    result = capture_hook(
        hook_json,
        launcher=map_path.parent / LAUNCHER_NAME,
        vault_map=map_path,
        graph_home=graph_home,
        timeout_s=timeout,
    )
    for warning in result.warnings:
        typer.echo(f"{CAPTURE_COMMAND}: warning: {warning}", err=True)
    outcome = result.outcome
    if outcome.stderr:
        typer.echo(outcome.stderr, err=True, nl=not outcome.stderr.endswith("\n"))
    if not outcome.finished:
        typer.echo(f"{CAPTURE_COMMAND}: {outcome.problem}", err=True)
        raise typer.Exit(CAPTURE_HANDOFF_EXIT_CODE)
    typer.echo(
        f"{CAPTURE_COMMAND}: status={outcome.status} vault={outcome.vault or '-'} path={outcome.path or '-'} "
        f"input={'normalized' if result.normalized else 'transcript'}",
        err=True,
    )
    if outcome.status == "written":
        _queue_session_facts(graph_home, map_path, outcome)
        _start_dream(graph_home, hook_json, vault_map)


@hook_app.command("prompt")
def prompt(
    state: Path = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path."),
    vault_map: Path | None = typer.Option(None, "--vault-map", help=_VAULT_MAP_HELP),
) -> None:
    """Print memories whose concept the prompt names, for the UserPromptSubmit hook JSON on stdin.

    Prints nothing unless the prompt contains a term of the concept dictionary of a linked Vault and the
    match is strong. At most three memories are printed, and a memory already put in this session is not
    printed again. The command always exits 0, so it never blocks a prompt.
    """
    if _facts_child():
        return
    try:
        payload = json.loads(sys.stdin.read())
    except ValueError:
        return
    if not isinstance(payload, dict) or not isinstance(payload.get("prompt"), str):
        return
    cwd = payload.get("cwd")
    session_id = payload.get("session_id")
    try:
        bundle = _prompt_recall(
            state,
            vault_map_path(vault_map),
            cwd=Path(cwd) if isinstance(cwd, str) and cwd else Path.cwd(),
            prompt_text=payload["prompt"],
            session_id=session_id if isinstance(session_id, str) else "",
        )
    except (RecallUnavailable, VaultGraphError, OSError, ValueError) as exc:
        typer.echo(f"{PROMPT_COMMAND}: skipped: {' '.join(str(exc).split())}", err=True)
        return
    for warning in bundle.warnings:
        typer.echo(f"{PROMPT_COMMAND}: warning: {warning}", err=True)
    if bundle.text:
        typer.echo(bundle.text, nl=False)


def _prompt_recall(graph_home: Path, map_path: Path, *, cwd: Path, prompt_text: str, session_id: str) -> PromptRecall:
    """Prompt recall over the linked, indexed Vaults. Reads the metadata index, the Vault pages and ``usage/``."""
    from vault_graph.operation.concepts.concept_dictionary import ConceptEntry, read_concept_dictionary
    from vault_graph.operation.concepts.concept_links import ConceptLinks, read_concept_links
    from vault_graph.operation.scope.catalog_service import CatalogService

    ports = ReadOnlyServiceFactory(graph_home_path=graph_home).open_session_recall(vault_map_path=map_path)
    catalog = CatalogService(graph_home_path=GraphHomeResolver().resolve(graph_home).root_path).load_catalog()
    concepts: dict[str, tuple[ConceptEntry, ...]] = {}
    links: dict[str, ConceptLinks] = {}
    for vault_id in ports.scope.resolve(cwd).vault_ids:
        try:
            root = catalog.resolve(vault_id).root_path
            concepts[vault_id] = read_concept_dictionary(root)
            links[vault_id] = read_concept_links(root, concepts[vault_id])
        except (VaultGraphError, OSError):
            continue
    return prompt_recall(cwd, prompt=prompt_text, session_id=session_id, concepts=concepts, links=links, ports=ports)


def _record_recall_usage(graph_home: Path, hook_json: bytes) -> None:
    """Append ``used`` events for memories that session start injected and Claude then named in this session.

    Runs on every capture (PreCompact and SessionEnd), whatever the launcher does later. A memory gets one
    ``used`` event per session. A problem prints one warning and never changes the exit code.
    """
    try:
        payload = json.loads(hook_json)
    except ValueError:
        return
    if not isinstance(payload, dict):
        return
    session_id, transcript = payload.get("session_id"), payload.get("transcript_path")
    if not isinstance(session_id, str) or not session_id or not isinstance(transcript, str) or not transcript:
        return
    usage_log = JsonlUsageLog(graph_home)
    try:
        if not usage_log.directory.is_dir():
            return
        events = usage_log.read_events()
        if not any(event.get("event") == "injected" and event.get("session_id") == session_id for event in events):
            return
        found = used_events(
            events, session_id=session_id, text=read_assistant_text(Path(transcript)), at=datetime.now(UTC)
        )
        usage_log.append_events(found)
    except OSError as exc:
        typer.echo(f"{CAPTURE_COMMAND}: warning: recall usage was not recorded: {exc}", err=True)


def facts_notice_path(graph_home: Path) -> Path:
    """Record that the one-time fact extraction notice was shown (spec 2026-11-16 F13)."""
    return graph_home / FACTS_NOTICE


def _facts_child() -> bool:
    return os.environ.get(FACTS_CHILD_ENV) == "1"


def _queue_session_facts(graph_home: Path, map_path: Path, outcome: CaptureOutcome) -> None:
    """Write one fact job for a `written` capture and start the worker without waiting (spec 2026-11-16 D16, I8).

    Nothing happens when extraction is off, the settings file is broken, or the Graph Home is not initialized,
    because no worker could run there. A problem prints one warning and never changes the exit code.
    """
    try:
        if not GraphHomeResolver().resolve(graph_home).initialized:
            return
    except (VaultGraphError, OSError):
        return
    settings = read_facts_settings(facts_settings_path(graph_home)).settings
    if not settings.enabled:
        return
    if not outcome.vault or not outcome.path:
        return
    try:
        vault_root = _vault_root(map_path, outcome.vault)
        if vault_root is None:
            typer.echo(
                f"{CAPTURE_COMMAND}: warning: no fact job: Vault {outcome.vault} is not in {map_path}.", err=True
            )
            return
        enqueue_fact_job(graph_home, vault_root=vault_root, vault=outcome.vault, part=outcome.path)
        _show_facts_notice_once(graph_home, settings)
        # Imported here so the other commands never load the extractor port (spec 2026-11-16 I2).
        from vault_graph.interface.composition.adapters.fact_worker import start_fact_worker

        start_fact_worker(graph_home)
    except (VaultGraphError, OSError) as exc:
        typer.echo(f"{CAPTURE_COMMAND}: warning: session fact job not started: {exc}", err=True)


def _start_dream(graph_home: Path, hook_json: bytes, vault_map: Path | None) -> None:
    """Start the detached dream worker for the hook's ``cwd`` when dreaming is on (spec 2026-11-19 D2).

    Nothing happens when dreaming is off, the settings file is broken, the Graph Home is not initialized or the
    hook JSON names no ``cwd``. The worker checks whether a run is due. A problem prints one warning and never
    changes the exit code.
    """
    try:
        if not GraphHomeResolver().resolve(graph_home).initialized:
            return
    except (VaultGraphError, OSError):
        return
    if not read_dream_settings(dream_settings_path(graph_home)).settings.enabled:
        return
    try:
        cwd = json.loads(hook_json).get("cwd")
    except (ValueError, AttributeError):
        return
    if not isinstance(cwd, str) or not cwd:
        return
    try:
        # Imported here so the other commands never load the dream judge port and the memory write service.
        from vault_graph.interface.composition.adapters.dream_worker import start_dream_worker

        start_dream_worker(graph_home, Path(cwd), vault_map_file=vault_map)
    except (VaultGraphError, OSError) as exc:
        typer.echo(f"{CAPTURE_COMMAND}: warning: dream worker not started: {exc}", err=True)


def _vault_root(map_path: Path, vault_name: str) -> Path | None:
    opening = open_vault_map(map_path)
    if opening.vault_map is None:
        return None
    for vault in opening.vault_map.vaults:
        if vault.name == vault_name:
            return vault.path
    return None


def _show_facts_notice_once(graph_home: Path, settings: FactsSettings) -> None:
    record = facts_notice_path(graph_home)
    if record.exists():
        return
    text = _FACTS_NOTICE_TEXT.get(settings.extractor, _FACTS_NOTICE_TEXT["llama-server"])
    typer.echo(f"{CAPTURE_COMMAND}: notice: {text}", err=True)
    record.parent.mkdir(parents=True, exist_ok=True)
    record.write_text(datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ") + "\n", encoding="utf-8")


def _read_hook_input(raw: str) -> tuple[Path, str, str]:
    try:
        payload = json.loads(raw)
    except ValueError as exc:
        raise RecallUnavailable("SessionStart hook input is not JSON.") from exc
    if not isinstance(payload, dict):
        raise RecallUnavailable("SessionStart hook input is not a JSON object.")
    cwd = payload.get("cwd")
    source = payload.get("source")
    session_id = payload.get("session_id")
    return (
        Path(cwd) if isinstance(cwd, str) and cwd else Path.cwd(),
        source if isinstance(source, str) else "",
        session_id if isinstance(session_id, str) else "",
    )


def _handoff(reason: str) -> NoReturn:
    typer.echo(f"{COMMAND}: {reason}", err=True)
    raise typer.Exit(RECALL_HANDOFF_EXIT_CODE)


__all__ = ["CatchUp", "hook_app", "run_catch_up_index", "start_catch_up_index"]
