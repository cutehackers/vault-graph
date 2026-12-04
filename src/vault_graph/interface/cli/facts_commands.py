"""Thin Typer adapter for session fact extraction: `vg facts on|off|status|worker`.

Spec 2026-11-16 D16, D18, D19, F13. Extraction is on with the local `llama-server` when `configs/facts.json` does
not exist. `claude` runs only after `vg facts on --extractor claude`. `off` writes `enabled: false`. `status` shows
the settings in use, the reason a broken file was rejected, the extractor a job uses (`extractor_now`, with whether
llama-server answers and what to do when it does not), the last job's extractor and model (`last_job`), and the job
queue and failure log of the fact worker when they exist. `worker` drains the job queue once
(`interface/composition/adapters/fact_worker.py`); the capture hook starts it detached.

`vg facts backfill run|on|off|status` and the hidden `scheduled` (spec 2026-11-30-facts-backfill D1, D13, D14, F11,
F12): `run` does one backfill now over every Vault of `vault-map.json` (or `--vault NAME`), with no time window.
`on [--at HH:MM] [--until HH:MM]` saves the window in `configs/backfill.json` and installs the launchd job, `off`
removes it, `status` shows the job, the window, what is left per Vault, the state file, blocked Vaults and the last
run. `scheduled` is what the job runs: the same as `run` except that it checks the window and, when nothing is left,
writes its run record, deletes the plist and boots its job out. Every run but `--dry-run` appends one line to
`logs/facts-backfill-runs.jsonl`. Backfill does not look at `vg facts on/off` (D17).
"""

from __future__ import annotations

import json
import os
from collections import Counter
from collections.abc import Callable, Mapping
from dataclasses import replace
from pathlib import Path
from typing import TYPE_CHECKING, Any

import typer

from vault_graph.errors import DataHomeNotInitializedError, VaultGraphError
from vault_graph.interface.composition.adapters import llama_health
from vault_graph.operation.scope.backfill_settings import (
    BackfillSettings,
    backfill_settings_path,
    load_backfill_settings,
    save_backfill_settings,
)
from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.operation.scope.dream_settings import is_valid_run_at
from vault_graph.operation.scope.facts_settings import (
    DEFAULT_FACT_EXTRACTOR,
    FACT_EXTRACTORS,
    FactsSettings,
    default_facts_settings,
    facts_failures_path,
    facts_last_job_path,
    facts_queue_dir,
    facts_settings_path,
    read_facts_settings,
    save_facts_settings,
)
from vault_graph.operation.scope.graph_home import GraphHomeResolver

if TYPE_CHECKING:
    from vault_graph.interface.composition.adapters.fact_backfill import BackfillRun
    from vault_graph.interface.composition.adapters.fact_backfill_schedule import BackfillSchedule

facts_app = typer.Typer(no_args_is_help=True)
backfill_app = typer.Typer(no_args_is_help=True)
facts_app.add_typer(
    backfill_app,
    name="backfill",
    help="Extract facts for the saved sessions that have none yet, once or every night.",
)

# Module-level option values keep ruff B008 satisfied without a per-file ignore.
_GRAPH_HOME_OPTION = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path.")
_EXTRACTOR_OPTION = typer.Option(
    None,
    "--extractor",
    help=f"Fact extractor: {', '.join(FACT_EXTRACTORS)}. Default: keep the saved one, else llama-server.",
)
_CACHE_DIR_OPTION = typer.Option(
    None, "--cache-dir", help="Fact cache folder. Default: <graph-home>/facts/cache. LongMemEval shares one."
)
_LOCK_FD_OPTION = typer.Option(
    None, "--lock-fd", hidden=True, help="Descriptor of logs/facts-worker.lock, already locked by the starter."
)

_VAULT_OPTION = typer.Option(None, "--vault", help="Only this Vault of vault-map.json. Default: every Vault.")
_DRY_RUN_OPTION = typer.Option(
    False, "--dry-run", help="List the targets and their count. Touches no server, lock, cache, state file or Vault."
)
_RETRY_SKIPPED_OPTION = typer.Option(
    False, "--retry-skipped", help="Also run the parts the state file recorded (no facts, unreadable, rejected)."
)
_AT_OPTION = typer.Option(None, "--at", help="Local start of the nightly window, HH:MM. Default: keep the saved one.")
_UNTIL_OPTION = typer.Option(
    None, "--until", help="Local stop of the nightly window, HH:MM. Earlier than --at means the next day."
)

_WORKER_SCRIPT = "from vault_graph.interface.cli.main import app; app()"
"""The `python -c` script the launchd job runs as `vg`, the same as the dream job's."""

BACKFILL_RUNS_LOG = Path("logs") / "facts-backfill-runs.jsonl"
"""One JSON line per backfill run, relative to the Graph Home (D14)."""

_NOT_INITIALIZED = "graph_home_not_initialized: run `vg setup --vault PATH --graph-home PATH` first"
_SOURCE_LABELS = {"default": "default (no file)", "file": "file", "broken": "broken"}


@facts_app.command("on")
def turn_on(extractor: str | None = _EXTRACTOR_OPTION, state: Path = _GRAPH_HOME_OPTION) -> None:
    """Turn session fact extraction on, optionally choosing the extractor."""
    if extractor is not None and extractor not in FACT_EXTRACTORS:
        typer.echo(f"unknown fact extractor {extractor!r}; available: {', '.join(FACT_EXTRACTORS)}")
        raise typer.Exit(1)
    try:
        catalog_service = _catalog_service(state)
        settings_path = facts_settings_path(catalog_service.graph_home_path)
        reading = read_facts_settings(settings_path)
        if reading.source == "file" and extractor in (None, reading.settings.extractor):
            settings = replace(reading.settings, enabled=True)
        else:
            settings = default_facts_settings(extractor or DEFAULT_FACT_EXTRACTOR)
        _save(catalog_service, settings_path, settings)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    typer.echo(f"facts: on {settings.extractor}")
    typer.echo(f"facts_settings: {settings_path}")


@facts_app.command("off")
def turn_off(state: Path = _GRAPH_HOME_OPTION) -> None:
    """Turn session fact extraction off.

    Keeps the chosen extractor; a broken file is replaced.
    """
    try:
        catalog_service = _catalog_service(state)
        settings_path = facts_settings_path(catalog_service.graph_home_path)
        reading = read_facts_settings(settings_path)
        saved = reading.settings if reading.source == "file" else default_facts_settings()
        settings = replace(saved, enabled=False)
        _save(catalog_service, settings_path, settings)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    typer.echo("facts: off")
    typer.echo(f"facts_settings: {settings_path}")


@facts_app.command("status")
def status(state: Path = _GRAPH_HOME_OPTION) -> None:
    """Show whether fact extraction is on, its extractor, its queue and its failures."""
    try:
        catalog_service = _catalog_service(state)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    graph_home = catalog_service.graph_home_path
    settings_path = facts_settings_path(graph_home)
    reading = read_facts_settings(settings_path)
    settings = reading.settings
    typer.echo(f"facts: {'on' if settings.enabled else 'off'}")
    typer.echo(f"extractor: {settings.extractor}")
    typer.echo(f"model: {settings.model}")
    if settings.endpoint is not None:
        typer.echo(f"endpoint: {settings.endpoint}")
    typer.echo(f"settings: {_SOURCE_LABELS[reading.source]} {settings_path}")
    if reading.problem is not None:
        typer.echo(f"problem: {reading.problem}")
    typer.echo(f"extractor_now: {_extractor_now(settings)}")
    typer.echo(f"last_job: {_last_job(facts_last_job_path(graph_home))}")
    typer.echo(f"queue: {_count_queue(facts_queue_dir(graph_home))} {facts_queue_dir(graph_home)}")
    typer.echo(f"failures: {_count_failures(facts_failures_path(graph_home))} {facts_failures_path(graph_home)}")


@facts_app.command("worker")
def worker(
    state: Path = _GRAPH_HOME_OPTION, cache_dir: Path | None = _CACHE_DIR_OPTION, lock_fd: int | None = _LOCK_FD_OPTION
) -> None:
    """Process the fact job queue until it is empty.

    Only one worker runs at a time.
    """
    try:
        catalog_service = _catalog_service(state)
    except VaultGraphError as exc:
        if lock_fd is not None:
            os.close(lock_fd)
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    graph_home = catalog_service.graph_home_path
    reading = read_facts_settings(facts_settings_path(graph_home))
    if not reading.settings.enabled:
        if lock_fd is not None:
            os.close(lock_fd)
        typer.echo("facts worker: fact extraction is off; the queue is kept")
        return
    # Imported here so `vg search` and the other commands never load the extractor port (spec 2026-11-16 I2).
    from vault_graph.interface.composition.adapters.fact_worker import run_fact_worker

    run = run_fact_worker(graph_home, reading.settings, cache_dir=cache_dir, lock_fd=lock_fd)
    if run is None:
        typer.echo("facts worker: another worker holds logs/facts-worker.lock")
        return
    for result in run.results:
        detail = f" {result.reason}: {result.message}" if result.reason else ""
        typer.echo(f"facts worker: {result.job} {result.status}{detail}")
    for name in run.held_back:
        typer.echo(f"facts worker: {name} waiting for its retry time")


@backfill_app.command("run")
def backfill_run(
    vault: str | None = _VAULT_OPTION,
    dry_run: bool = _DRY_RUN_OPTION,
    retry_skipped: bool = _RETRY_SKIPPED_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
) -> None:
    """Run the backfill once now, at any hour.

    Starts llama-server when it does not answer and stops it after.
    """
    _backfill(state, vault=vault, dry_run=dry_run, retry_skipped=retry_skipped, scheduled=False)


@backfill_app.command("scheduled", hidden=True)
def backfill_scheduled(state: Path = _GRAPH_HOME_OPTION) -> None:
    """The run the launchd job starts: only inside the window, and removes the job when nothing is left."""
    _backfill(state, vault=None, dry_run=False, retry_skipped=False, scheduled=True)


@backfill_app.command("on")
def backfill_on(
    at: str | None = _AT_OPTION, until: str | None = _UNTIL_OPTION, state: Path = _GRAPH_HOME_OPTION
) -> None:
    """Save the nightly window and install the job that runs the backfill each day."""
    for name, value in (("--at", at), ("--until", until)):
        if value is not None and not is_valid_run_at(value):
            typer.echo(f"facts backfill: {name} must be HH:MM from 00:00 to 23:59, got {value!r}")
            raise typer.Exit(1)
    try:
        catalog_service = _catalog_service(state)
        settings_path = backfill_settings_path(catalog_service.graph_home_path)
        saved = load_backfill_settings(settings_path)
        settings = replace(saved, start=at or saved.start, stop=until or saved.stop)
        catalog = catalog_service.load_catalog()
        catalog_service.assert_graph_home_write_target_safe(target_path=settings_path, catalog=catalog)
        save_backfill_settings(settings_path, settings)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    typer.echo(f"backfill: on {settings.start}-{settings.stop} (local)")
    typer.echo(f"backfill_settings: {settings_path}")
    result = _backfill_schedule_for(catalog_service.graph_home_path).install(settings.start)
    if result.status == "unsupported":
        typer.echo(f"schedule: {result.reason}")
        return
    if not result.ok:
        typer.echo(f"schedule: not installed: {result.reason}")
        raise typer.Exit(1)
    typer.echo(f"schedule: installed at {settings.start} {result.plist_path}")


@backfill_app.command("off")
def backfill_off(state: Path = _GRAPH_HOME_OPTION) -> None:
    """Remove the nightly backfill job.

    The window settings and the state file stay.
    """
    try:
        catalog_service = _catalog_service(state)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    result = _backfill_schedule_for(catalog_service.graph_home_path).remove()
    if result.status == "unsupported":
        typer.echo(f"schedule: {result.reason}")
    elif not result.ok:
        typer.echo(f"schedule: not removed: {result.reason}")
        raise typer.Exit(1)
    else:
        typer.echo("schedule: removed")


@backfill_app.command("status")
def backfill_status(state: Path = _GRAPH_HOME_OPTION) -> None:
    """Show the nightly job, its window, what is left per Vault and the last run.

    Also shows the state file and blocked Vaults.
    """
    try:
        catalog_service = _catalog_service(state)
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    graph_home = catalog_service.graph_home_path
    settings_path = backfill_settings_path(graph_home)
    try:
        settings = load_backfill_settings(settings_path)
        problem = None
    except VaultGraphError as exc:
        settings, problem = BackfillSettings(), str(exc)
    schedule = _backfill_schedule_for(graph_home).state(settings.start)
    if schedule.status == "unsupported":
        typer.echo(f"schedule: {schedule.reason}")
    else:
        detail = (
            str(schedule.plist_path) if schedule.plist_path is not None and not schedule.reason else schedule.reason
        )
        typer.echo(f"schedule: {schedule.status}" + (f" {detail}" if detail else ""))
    typer.echo(f"window: {settings.start}-{settings.stop} (local)")
    typer.echo(f"settings: {settings_path}")
    if problem is not None:
        typer.echo(f"problem: {problem}")
    _echo_vaults_left(graph_home)
    records = _read_backfill_runs(graph_home)
    last = records[-1] if records else None
    blocked = last.get("blocked") if last is not None else None
    if isinstance(blocked, list) and blocked:
        for item in blocked:
            if isinstance(item, list) and len(item) == 2:
                typer.echo(f"blocked: {item[0]} {item[1]}")
    else:
        typer.echo("blocked: none")
    typer.echo(f"last_run: {_last_backfill_run(last)}")


def _backfill(state: Path, *, vault: str | None, dry_run: bool, retry_skipped: bool, scheduled: bool) -> None:
    from vault_graph.operation.integration.vault_map import VaultMapError

    try:
        catalog_service = _catalog_service(state)
        graph_home = catalog_service.graph_home_path
        settings = load_backfill_settings(backfill_settings_path(graph_home))
    except VaultGraphError as exc:
        typer.echo(str(exc))
        raise typer.Exit(1) from exc
    try:
        run = _run_backfill(
            graph_home,
            settings,
            vault=vault,
            dry_run=dry_run,
            deadline=scheduled,
            retry_skipped=retry_skipped,
            on_line=typer.echo,
        )
    except VaultMapError as exc:
        typer.echo(f"facts backfill: {exc}")
        raise typer.Exit(1) from exc
    _echo_backfill(run)
    if run.dry_run:
        return
    command = "scheduled" if scheduled else "run"

    def record(done: bool | None) -> None:
        _append_backfill_run(graph_home, run, command=command, vault=vault, retry_skipped=retry_skipped, done=done)

    if not scheduled:
        record(None)
    elif run.remaining is None:
        record(False)
    else:
        from vault_graph.interface.composition.adapters.fact_backfill_schedule import finish_scheduled_backfill

        retired = finish_scheduled_backfill(_backfill_schedule_for(graph_home), remaining=run.remaining, record=record)
        if retired is not None:
            if retired.ok:
                typer.echo("schedule: removed (nothing left)")
            else:
                typer.echo(f"schedule: not removed: {retired.reason}")
    if run.exit_code:
        raise typer.Exit(run.exit_code)


def _echo_backfill(run: BackfillRun) -> None:
    """A summary line per Vault, the total, blocked Vaults and why the run stopped (D14). The part lines went out
    while the run went."""
    if run.dry_run:
        for item in run.targets:
            for target in item.targets:
                typer.echo(f"{target.vault} {target.path} {target.attachment} pending")
    for item in run.targets:
        name = item.vault.name
        if item.missing:
            typer.echo(f"summary {name} vault_missing")
            continue
        counts: Counter[str] = Counter(part.status for part in run.parts if part.target.vault == name)
        typer.echo(f"summary {name} targets={len(item.targets)}{_counts_text(counts)}")
    targets = sum(len(item.targets) for item in run.targets)
    if run.dry_run:
        typer.echo(f"total targets={targets} (dry run)")
        return
    remaining = "-" if run.remaining is None else str(run.remaining)
    typer.echo(
        f"total targets={targets}{_counts_text(run.counts)} remaining={remaining} blocked_parts={run.blocked_parts}"
    )
    for vault_name, reason in run.blocked:
        typer.echo(f"blocked: {vault_name} {reason}")
    typer.echo(f"stop: {run.stop}" + (f" {run.reason}" if run.reason else ""))


def _counts_text(counts: Mapping[str, object]) -> str:
    return "".join(f" {status}={count}" for status, count in sorted(counts.items()))


def _append_backfill_run(
    graph_home: Path,
    run: BackfillRun,
    *,
    command: str,
    vault: str | None,
    retry_skipped: bool,
    done: bool | None,
) -> None:
    """One line of `logs/facts-backfill-runs.jsonl`. ``done`` is set for a scheduled run: true when nothing is left
    and the job removes itself (D13)."""
    record: dict[str, Any] = {
        "command": command,
        "started_at": run.started_at.isoformat(timespec="seconds"),
        "ended_at": run.ended_at.isoformat(timespec="seconds"),
        "stop": run.stop,
        "reason": run.reason,
        "counts": run.counts,
        "remaining": run.remaining,
        "blocked": [list(item) for item in run.blocked],
        "blocked_parts": run.blocked_parts,
        "missing_vaults": list(run.missing_vaults),
        "vault": vault,
        "retry_skipped": retry_skipped,
    }
    if done is not None:
        record["done"] = done
    path = graph_home / BACKFILL_RUNS_LOG
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as stream:
        stream.write(json.dumps(record, ensure_ascii=False) + "\n")


def _read_backfill_runs(graph_home: Path) -> list[dict[str, Any]]:
    """The run records, skipping lines that are not a JSON object."""
    try:
        text = (graph_home / BACKFILL_RUNS_LOG).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return []
    records = []
    for line in text.splitlines():
        try:
            payload = json.loads(line)
        except ValueError:
            continue
        if isinstance(payload, dict):
            records.append(payload)
    return records


def _last_backfill_run(record: dict[str, Any] | None) -> str:
    if record is None:
        return "none"
    reason = f" {record['reason']}" if record.get("reason") else ""
    remaining = record.get("remaining")
    counts = record.get("counts")
    if not isinstance(counts, dict):
        counts = {}
    return (
        f"{record.get('ended_at', '-')} {record.get('command', '-')} {record.get('stop', '-')}{reason}"
        f"{_counts_text(counts)} remaining={'-' if remaining is None else remaining}"
    )


def _echo_vaults_left(graph_home: Path) -> None:
    """Per Vault of `vault-map.json`, the parts a run would take now, and what the state file holds."""
    from vault_graph.interface.composition.adapters.fact_backfill import (
        backfill_vaults,
        find_backfill_targets,
        load_backfill_state,
        pending_targets,
    )
    from vault_graph.operation.integration.vault_map import VaultMapError, load_vault_map, vault_map_path

    backfill_state = load_backfill_state(graph_home, on_line=typer.echo)
    try:
        vault_map = load_vault_map(vault_map_path())
    except VaultMapError as exc:
        typer.echo(f"vaults: {exc}")
    else:
        found = pending_targets(find_backfill_targets(backfill_vaults(vault_map)), backfill_state)
        for item in found:
            if item.missing:
                typer.echo(f"vault {item.vault.name} vault_missing")
                continue
            kinds = Counter(target.attachment for target in item.targets)
            typer.echo(f"vault {item.vault.name} remaining={len(item.targets)} none={kinds['none']} v1={kinds['v1']}")
    entries = [entry for parts in backfill_state.vaults.values() for entry in parts.values()]
    recorded: Counter[str] = Counter(entry.result for entry in entries)
    typer.echo(f"recorded: {sum(recorded.values())}{_counts_text(recorded)}")


def _default_run_backfill(graph_home: Path, settings: BackfillSettings, **options: Any) -> BackfillRun:
    # Imported here so the other commands never load the extractor port (spec 2026-11-16 I2).
    from vault_graph.interface.composition.adapters.fact_backfill import run_fact_backfill

    return run_fact_backfill(graph_home, settings, **options)


def _default_backfill_schedule(graph_home: Path) -> BackfillSchedule:
    from vault_graph.interface.composition.adapters.fact_backfill_schedule import LaunchdBackfillSchedule

    return LaunchdBackfillSchedule(graph_home, worker_script=_WORKER_SCRIPT)


# Tests replace these, so no test starts llama-server, writes a real LaunchAgent or runs `launchctl` (I6).
_run_backfill: Callable[..., BackfillRun] = _default_run_backfill
_backfill_schedule_for: Callable[[Path], BackfillSchedule] = _default_backfill_schedule


def _save(catalog_service: CatalogService, settings_path: Path, settings: FactsSettings) -> None:
    catalog = catalog_service.load_catalog()
    catalog_service.assert_graph_home_write_target_safe(target_path=settings_path, catalog=catalog)
    save_facts_settings(settings_path, settings)


def _local_answers(endpoint: str) -> bool:
    return llama_health.llama_server_answers(endpoint, timeout_seconds=llama_health.STATUS_HEALTH_TIMEOUT_SECONDS)


def _extractor_now(settings: FactsSettings) -> str:
    """The extractor and model a job uses, and what to do when the local llama-server does not answer."""
    if not settings.enabled:
        return "none"
    text = f"{settings.extractor} {settings.model}"
    if settings.extractor == "llama-server" and not _local_answers(settings.endpoint or ""):
        return (
            f"{text} (not answering at {settings.endpoint}; start llama-server there, "
            "or run `vg facts on --extractor claude`)"
        )
    return text


def _last_job(path: Path) -> str:
    """The last job record the worker wrote (format in `fact_worker.py`)."""
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return "none"
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return "unreadable"
    keys = ("job", "status", "extractor", "model", "finished_at")
    if not isinstance(payload, dict) or not all(isinstance(payload.get(key), str) for key in keys):
        return "unreadable"
    return " ".join(payload[key] for key in keys)


def _count_queue(queue_dir: Path) -> str:
    """Number of job files. Names starting with `.` are files still being written."""
    if not queue_dir.is_dir():
        return "0"
    try:
        return str(sum(1 for entry in queue_dir.iterdir() if entry.is_file() and not entry.name.startswith(".")))
    except OSError as exc:
        return f"unreadable ({exc.strerror})"


def _count_failures(failures_path: Path) -> str:
    """Number of entries of the failure log, a JSON list (format in `fact_worker.py`)."""
    try:
        payload = json.loads(failures_path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return "0"
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return "unreadable"
    if isinstance(payload, list):
        return str(len(payload))
    return "unreadable"


def _catalog_service(state: Path) -> CatalogService:
    try:
        descriptor = GraphHomeResolver().require_initialized(state)
    except DataHomeNotInitializedError as exc:
        raise DataHomeNotInitializedError(_NOT_INITIALIZED) from exc
    return CatalogService(graph_home_path=descriptor.root_path)
