"""Thin Typer adapter for concept proposals: `vg concepts pilot|propose`.

Spec 2026-11-27-concept-dictionary-facts D9, D10, D11, I3, F10.

- `propose` reads the new phrase list of one Vault (`<graph-home>/concepts/new-phrases.json`), groups the phrases
  seen in `--min-parts` parts or more and sends one draft per group to the Vault's `review propose`
  (`operation/concepts/concept_proposals.py`). A person accepts them with `vg review`.
- `pilot` runs the fact worker's reading, candidates, extraction and cache over the `--parts` most recent
  `vault-session/v2` parts under `raw/sessions/` of one Vault, whether `vg facts` is on or off. It counts the new
  phrases, then proposes with `--min-parts 1`. It never sends facts to `sessions attach-facts`.

The only Vault files either command creates are the review items `review propose` writes (I3). With
`--extractor llama-server` the pilot never falls back to claude: when llama-server does not answer, before the run
or during it, the command exits 1 and asks to start llama-server. Parts finished before that keep their cache
entries and counted phrases (F10).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, replace
from datetime import date
from pathlib import Path
from typing import TYPE_CHECKING

import typer

from vault_graph.errors import DataHomeNotInitializedError, VaultGraphError
from vault_graph.interface.composition.adapters import llama_health
from vault_graph.interface.composition.adapters.concept_candidates import ConceptEmbedderLoader
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.interface.composition.adapters.temporary_draft_files import TemporaryDraftFiles
from vault_graph.interface.composition.adapters.vault_publish_cli import VaultPublishCli
from vault_graph.interface.composition.adapters.vault_review_queue import review_item_state
from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
from vault_graph.operation.concepts.concept_proposals import DEFAULT_MIN_PARTS, PhraseRow, propose_concepts
from vault_graph.operation.integration.vault_map import open_vault_map, vault_map_path
from vault_graph.operation.memory.memory_write_service import PUBLISH_TIMEOUT_SECONDS
from vault_graph.operation.scope.catalog_service import CatalogService
from vault_graph.operation.scope.facts_settings import (
    FACT_EXTRACTORS,
    FactsSettings,
    default_facts_settings,
    facts_settings_path,
    read_facts_settings,
)
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput

if TYPE_CHECKING:
    from vault_graph.interface.composition.adapters import fact_worker
    from vault_graph.interface.composition.adapters.fact_cache import FactCache
    from vault_graph.interface.composition.adapters.fact_extractor import ExtractedFact
    from vault_graph.interface.composition.adapters.fact_queue import FactJob

concepts_app = typer.Typer(no_args_is_help=True)

DEFAULT_PILOT_PARTS = 20
SESSIONS_FOLDER = Path("raw") / "sessions"
SESSION_SCHEMA = "vault-session/v2"
EMBEDDING_CONFIG = Path("configs") / "embedding.json"
"""The embedding settings file, the same one the fact worker reads for concept candidates."""

# Module-level option values keep ruff B008 satisfied without a per-file ignore.
_GRAPH_HOME_OPTION = typer.Option(Path.home() / ".vault-graph", "--graph-home", help="Vault Graph Data Home path.")
_VAULT_OPTION = typer.Option(
    ..., "--vault", help="Vault name: a registered vault_id or display name, or a name in vault-map.json."
)
_VAULT_MAP_OPTION = typer.Option(None, "--vault-map", help="vault-map.json path. Default: the usual lookup.")
_MIN_PARTS_OPTION = typer.Option(
    DEFAULT_MIN_PARTS, "--min-parts", min=1, help="Propose only phrases seen in at least this many parts."
)
_PARTS_OPTION = typer.Option(DEFAULT_PILOT_PARTS, "--parts", min=1, help="Number of most recent parts to extract.")
_EXTRACTOR_OPTION = typer.Option(
    None, "--extractor", help=f"Fact extractor: {', '.join(FACT_EXTRACTORS)}. Default: the facts settings."
)

_NOT_INITIALIZED = "graph_home_not_initialized: run `vg init --vault PATH --graph-home PATH` first"


class _PilotStopped(Exception):
    """The extractor cannot run. The pilot ends with exit code 1 and this message."""


@dataclass(frozen=True)
class _Target:
    name: str
    root: Path


@concepts_app.command("propose")
def propose(
    vault: str = _VAULT_OPTION,
    min_parts: int = _MIN_PARTS_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """Propose new concepts and aliases from phrases seen in enough parts. Review them with `vg review`."""
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    if not _propose(graph_home, target, _concept_loader(graph_home), min_parts):
        raise typer.Exit(1)


@concepts_app.command("pilot")
def pilot(
    vault: str = _VAULT_OPTION,
    parts: int = _PARTS_OPTION,
    extractor: str | None = _EXTRACTOR_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """Extract facts from the most recent parts without attaching them, then propose every new phrase."""
    if extractor is not None and extractor not in FACT_EXTRACTORS:
        typer.echo(f"unknown fact extractor {extractor!r}; available: {', '.join(FACT_EXTRACTORS)}")
        raise typer.Exit(1)
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    settings = _pilot_settings(graph_home, extractor)
    if settings.extractor == "llama-server" and not _llama_answers(settings.endpoint or ""):
        typer.echo(_llama_down(settings, "does not answer"))
        raise typer.Exit(1)
    selected = recent_parts(target.root, parts)
    loader = _concept_loader(graph_home)
    try:
        _run_pilot(graph_home, target, settings, selected, loader)
    except _PilotStopped as stopped:
        typer.echo(str(stopped))
        raise typer.Exit(1) from stopped
    if not _propose(graph_home, target, loader, 1):
        raise typer.Exit(1)


def recent_parts(vault_root: Path, count: int) -> list[str]:
    """The `count` `vault-session/v2` parts under `raw/sessions/` with the latest `first_turn_at`, newest first.

    Paths are relative to `vault_root` with `/`. Fact files and parts without `first_turn_at` are left out.
    """
    folder = vault_root / SESSIONS_FOLDER
    if not folder.is_dir():
        return []
    found: list[tuple[str, str]] = []
    for path in folder.rglob("*.md"):
        if path.name.endswith(".facts.md") or not path.is_file():
            continue
        front = _frontmatter(path)
        started = front.get("first_turn_at") or ""
        if front.get("schema") != SESSION_SCHEMA or not started:
            continue
        found.append((started, path.relative_to(vault_root).as_posix()))
    found.sort(reverse=True)
    return [relative for _, relative in found[:count]]


def _run_pilot(
    graph_home: Path, target: _Target, settings: FactsSettings, selected: Sequence[str], loader: ConceptEmbedderLoader
) -> None:
    """Extract each part through the fact worker's own steps, newest first. Never attaches (I3)."""
    # Imported here so `vg search` and the other commands never load the extractor port (spec 2026-11-16 I2).
    from vault_graph.interface.composition.adapters import fact_worker
    from vault_graph.interface.composition.adapters.fact_cache import FactCache, fact_cache_dir
    from vault_graph.interface.composition.adapters.fact_extractor import NEW_CONCEPT_PREFIX
    from vault_graph.interface.composition.adapters.fact_queue import FactJob

    concepts = fact_worker._Concepts(
        loader=loader,
        embedding_config_path=graph_home / EMBEDDING_CONFIG,
        phrases=ConceptPhrases(concept_phrases_path(graph_home)),
    )
    extraction = fact_worker._Extraction(settings, concepts=concepts)
    cache = FactCache(fact_cache_dir(graph_home))
    vault_concepts = concepts.for_vault(target.root)
    total_facts = 0
    for relative in selected:
        job = FactJob(name="pilot", vault=target.name, vault_root=target.root, part=relative)
        found = _extract_part(job, settings, cache, extraction, vault_concepts)
        if found is None:
            continue
        chosen, facts = found
        fact_worker._count_new_phrases(concepts.phrases, job, facts, vault_concepts)
        new = sum(1 for fact in facts for concept in fact.concepts if concept.startswith(NEW_CONCEPT_PREFIX))
        total_facts += len(facts)
        typer.echo(f"pilot: {relative} extractor={chosen.extractor} facts={len(facts)} new_phrases={new}")
    typer.echo(f"pilot: parts={len(selected)} facts={total_facts}")


def _extract_part(
    job: FactJob,
    settings: FactsSettings,
    cache: FactCache,
    extraction: fact_worker._Extraction,
    vault_concepts: fact_worker._VaultConcepts | None,
) -> tuple[FactsSettings, list[ExtractedFact]] | None:
    """The facts of one part and the extractor that gave them, or None when the part is skipped.

    Only `auto` may move from llama-server to claude, as the worker does. A fixed extractor that cannot run stops
    the pilot (F10).
    """
    from vault_graph.interface.composition.adapters import fact_worker

    while True:
        chosen = extraction.choose()
        try:
            part = fact_worker._read_part(job.part_path)
            return chosen, fact_worker._facts_for_part(part, chosen, cache, extraction, vault_concepts)
        except fact_worker._JobFailed as failed:
            if failed.reason != "extractor_unavailable":
                typer.echo(f"pilot: {job.part} skipped {failed.reason}: {failed.message}")
                return None
            if settings.extractor == "auto" and chosen.extractor == "llama-server":
                continue
            if chosen.extractor == "llama-server":
                raise _PilotStopped(_llama_down(chosen, f"stopped answering ({failed.message})")) from failed
            raise _PilotStopped(f"pilot: {chosen.extractor} is unavailable: {failed.message}") from failed


def _propose(graph_home: Path, target: _Target, loader: ConceptEmbedderLoader, min_parts: int) -> bool:
    """Run one proposal pass for the Vault and print each result. False when it could not finish."""
    phrases = ConceptPhrases(concept_phrases_path(graph_home))
    listed, warning = phrases.read(target.root)
    if warning is not None:
        typer.echo(f"concepts: {warning}")
    rows = [PhraseRow(item.phrase, item.parts, item.example_fact, item.state, item.review_path) for item in listed]
    writer = VaultPublishCli()
    drafts = TemporaryDraftFiles()

    def send(draft: dict[str, object], summary: str) -> str | None:
        with drafts.stage(draft) as draft_path:
            outcome = writer.propose(target.root, draft_path, summary=summary, timeout_s=PUBLISH_TIMEOUT_SECONDS)
        if outcome.status == "proposed" and outcome.review_path:
            return outcome.review_path
        typer.echo(f"refused: {draft.get('path')} ({outcome.status})")
        for line in outcome.messages:
            typer.echo(f"  {line}")
        return None

    def status(review_path: str) -> str | None:
        found = review_item_state(target.root, review_path)
        if found == "missing":
            return None
        # A hand-set accept that published nothing still waits for a person.
        return "pending" if found == "unpublished" else found

    def mark(marked: Sequence[str], state: str, review_path: str | None) -> None:
        phrases.mark(target.root, marked, state, review_path)

    try:
        run = propose_concepts(
            target.root,
            rows,
            read_concept_dictionary(target.root),
            embeddings=_PhraseEmbeddings(loader),
            propose=send,
            review_status=status,
            mark=mark,
            today=date.today(),
            min_parts=min_parts,
        )
    except (VaultGraphError, OSError, ValueError) as exc:
        typer.echo(f"concepts: proposals stopped: {exc}")
        return False
    for proposal in run.proposals:
        if proposal.review_path is not None:
            typer.echo(
                f"proposed: {proposal.kind} {proposal.path} [{', '.join(proposal.phrases)}] {proposal.review_path}"
            )
    for phrase in run.waiting:
        typer.echo(f"waiting: {phrase}")
    for path in run.unreadable:
        typer.echo(f"unreadable: {path} aliases cannot be read; no alias proposal sent")
    sent = sum(1 for proposal in run.proposals if proposal.review_path is not None)
    typer.echo(f"concepts: proposed={sent} waiting={len(run.waiting)} rejected={len(run.rejected)}")
    if sent:
        typer.echo("Run `vg review` in a project folder linked to this Vault to accept or reject them.")
    return True


class _PhraseEmbeddings:
    """`PhraseEmbeddings` over the concept embedder. Phrases and dictionary terms both embed as documents."""

    def __init__(self, loader: ConceptEmbedderLoader) -> None:
        self._loader = loader

    def embed(self, texts: list[str]) -> list[tuple[float, ...]]:
        embedder = self._loader.get()
        inputs = tuple(EmbeddingInput(str(index), text) for index, text in enumerate(texts))
        return [vector.values for vector in embedder.embed(inputs)]


def _concept_loader(graph_home: Path) -> ConceptEmbedderLoader:
    """The embedding model of `configs/embedding.json`, built on first use. Tests replace this."""
    return ConceptEmbedderLoader.from_config_path(graph_home / EMBEDDING_CONFIG)


def _pilot_settings(graph_home: Path, extractor: str | None) -> FactsSettings:
    """The extractor settings of the pilot, turned on whatever `vg facts` says (D11)."""
    reading = read_facts_settings(facts_settings_path(graph_home))
    saved = reading.settings
    if extractor is None or (reading.source == "file" and extractor == saved.extractor):
        return replace(saved, enabled=True)
    return default_facts_settings(extractor)


def _llama_answers(endpoint: str) -> bool:
    return llama_health.llama_server_answers(endpoint, timeout_seconds=llama_health.WORKER_HEALTH_TIMEOUT_SECONDS)


def _llama_down(settings: FactsSettings, what: str) -> str:
    return (
        f"pilot: llama-server at {settings.endpoint} {what}. Claude is not used instead. "
        "Start llama-server and run again."
    )


def _frontmatter(path: Path) -> dict[str, str]:
    """Frontmatter values of a part, read only up to the closing `---`."""
    from vault_graph.interface.composition.adapters import fact_worker

    lines: list[str] = []
    try:
        with path.open(encoding="utf-8") as stream:
            first = stream.readline()
            if first.strip() != "---":
                return {}
            lines.append(first)
            for line in stream:
                lines.append(line)
                if line.strip() == "---":
                    break
    except (OSError, UnicodeDecodeError):
        return {}
    front, _ = fact_worker._split_frontmatter("".join(lines))
    return front


def _graph_home(state: Path) -> Path:
    try:
        return GraphHomeResolver().require_initialized(state).root_path
    except DataHomeNotInitializedError as exc:
        typer.echo(_NOT_INITIALIZED)
        raise typer.Exit(1) from exc


def _resolve_vault(graph_home: Path, name: str, vault_map: Path | None) -> _Target:
    """The Vault root for `name`: a registered vault_id or display name first, then a vault-map.json name."""
    try:
        catalog = CatalogService(graph_home_path=graph_home).load_catalog()
    except VaultGraphError:
        catalog = None
    if catalog is not None:
        for entry in catalog.entries():
            if name in (entry.vault_id, entry.display_name):
                return _Target(name, entry.root_path)
    opening = open_vault_map(vault_map_path(vault_map))
    if opening.vault_map is not None:
        for mapped in opening.vault_map.vaults:
            if mapped.name == name:
                return _Target(name, Path(mapped.path).expanduser().resolve())
    typer.echo(f"concepts: unknown Vault {name}. Use a registered vault_id or a Vault name from vault-map.json.")
    raise typer.Exit(1)


__all__ = ["DEFAULT_PILOT_PARTS", "concepts_app", "recent_parts"]
