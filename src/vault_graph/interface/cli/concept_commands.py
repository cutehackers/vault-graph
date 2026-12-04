"""Thin Typer adapter for concept proposals: `vg concepts propose`.

Spec 2026-11-27-concept-dictionary-facts D9, D10, I3.

`propose` reads the new phrase list of one Vault (`<graph-home>/concepts/new-phrases.json`), groups the phrases
seen in `--min-parts` parts or more and sends one draft per group to the Vault's `review propose`
(`operation/concepts/concept_proposals.py`). A person accepts them with `vg review`.

The only Vault files the command creates are the review items `review propose` writes (I3).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from datetime import date
from pathlib import Path

import typer

from vault_graph.errors import DataHomeNotInitializedError, VaultGraphError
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
from vault_graph.operation.scope.graph_home import GraphHomeResolver
from vault_graph.storage.interfaces.text_embeddings import EmbeddingInput

concepts_app = typer.Typer(no_args_is_help=True)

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

_NOT_INITIALIZED = "graph_home_not_initialized: run `vg init --vault PATH --graph-home PATH` first"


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


__all__ = ["concepts_app"]
