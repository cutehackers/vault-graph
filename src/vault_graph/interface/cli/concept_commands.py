"""Thin Typer adapter for the concept dictionary: `vg concepts propose|extract|report|query|path|explain`.

The dictionary is the ``type: concept`` pages and aliases of one Vault (``concept_dictionary``). Two extractors
feed it new terms: the session fact extractor, and `onto` for documents (`extract`). Both only add to the new
phrase list. `propose` turns that list into proposals and a person accepts them with `vg review`.

`extract` also keeps the relations `onto` found as the Vault's concept graph in the Graph Home. `report`,
`query`, `path` and `explain` read the dictionary and that graph and use no model.

Spec 2026-11-27-concept-dictionary-facts D9, D10, I3.

`propose` reads the new phrase list of one Vault (`<graph-home>/concepts/new-phrases.json`), groups the phrases
seen in `--min-parts` parts or more and sends one draft per group to the Vault's `review propose`
(`operation/concepts/concept_proposals.py`). A person accepts them with `vg review`.

The only Vault files the command creates are the review items `review propose` writes (I3).
"""

from __future__ import annotations

import json
from collections.abc import Sequence
from dataclasses import dataclass
from datetime import UTC, date, datetime
from pathlib import Path

import typer

from vault_graph.errors import DataHomeNotInitializedError, VaultGraphError
from vault_graph.interface.composition.adapters.concept_candidates import ConceptEmbedderLoader
from vault_graph.interface.composition.adapters.concept_phrases import ConceptPhrases, concept_phrases_path
from vault_graph.interface.composition.adapters.onto_cli import ConceptGraphStore, OntoCli
from vault_graph.interface.composition.adapters.temporary_draft_files import TemporaryDraftFiles
from vault_graph.interface.composition.adapters.vault_publish_cli import VaultPublishCli
from vault_graph.interface.composition.adapters.vault_review_queue import review_item_state
from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
from vault_graph.operation.concepts.concept_graph import (
    ConceptGraph,
    build_graph,
    explain_lines,
    merge_extraction,
    path_lines,
    query_lines,
    report_lines,
    unknown_concepts,
)
from vault_graph.operation.concepts.concept_links import read_concept_links
from vault_graph.operation.concepts.concept_proposals import DEFAULT_MIN_PARTS, PhraseRow, propose_concepts
from vault_graph.operation.concepts.link_proposals import ProposeDraft, propose_links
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

_PATHS_ARGUMENT = typer.Argument(..., metavar="PATH...", help="Documents or folders of Markdown documents to read.")
_MODEL_OPTION = typer.Option(None, "--model", help="Model name passed to `onto`. Default: onto's own.")
_BASE_URL_OPTION = typer.Option(
    None, "--base-url", help="llama-server address passed to `onto`. Default: onto's own, a local server."
)
_INCLUDE_REVIEW_OPTION = typer.Option(
    False, "--include-review", help="Also keep items `onto` marked for review, not only the ones it accepted."
)
_TERM_ARGUMENT = typer.Argument(..., metavar="TERM", help="A concept name, an alias, or part of one.")
_FROM_ARGUMENT = typer.Argument(..., metavar="FROM", help="Name or alias of the first concept.")
_TO_ARGUMENT = typer.Argument(..., metavar="TO", help="Name or alias of the second concept.")
_NAME_ARGUMENT = typer.Argument(..., metavar="NAME", help="Name or alias of the concept.")

_NOT_INITIALIZED = "graph_home_not_initialized: run `vg setup --vault PATH --graph-home PATH` first"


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
    """Propose new concepts and aliases from phrases seen in enough parts.

    Review them with `vg review`.
    """
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    if not _propose(graph_home, target, _concept_loader(graph_home), min_parts):
        raise typer.Exit(1)


@concepts_app.command("extract")
def extract(
    paths: list[Path] = _PATHS_ARGUMENT,
    vault: str = _VAULT_OPTION,
    model: str | None = _MODEL_OPTION,
    base_url: str | None = _BASE_URL_OPTION,
    include_review: bool = _INCLUDE_REVIEW_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """Read documents with the local model and add what it finds to the concept graph.

    The documents are read with `onto`, and the graph is the one of the chosen Vault.

    Concepts the dictionary does not have yet go to the new phrase list. Nothing is written to the Vault:
    run `vg concepts propose` to turn them into proposals, then `vg review` to accept them.
    """
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    missing = [path for path in paths if not path.exists()]
    if missing:
        typer.echo(f"concepts: no such file or folder: {', '.join(str(path) for path in missing)}")
        raise typer.Exit(1)
    store = ConceptGraphStore(graph_home)
    run = OntoCli().extract(paths, store.work_folder(target.root), model=model, base_url=base_url)
    if run.ontology is None:
        typer.echo(f"concepts: extraction failed. {run.problem}")
        if run.output:
            typer.echo(run.output)
        raise typer.Exit(1)
    dictionary = read_concept_dictionary(target.root)
    extraction = merge_extraction(
        store.read(target.root),
        run.ontology,
        extracted_at=datetime.now(UTC).isoformat(timespec="seconds"),
        model=run.model,
        include_review=include_review,
    )
    try:
        store.write(target.root, extraction)
    except OSError as exc:
        typer.echo(f"concepts: the concept graph was not saved: {exc}")
        raise typer.Exit(1) from exc
    new = unknown_concepts(dictionary, run.ontology)
    phrases = ConceptPhrases(concept_phrases_path(graph_home))
    by_document: dict[str, list[tuple[str, str]]] = {}
    for name, document, example in new:
        by_document.setdefault(document, []).append((name, example))
    for document, found in by_document.items():
        warning = phrases.record(target.root, f"document:{document}", found)
        if warning is not None:
            typer.echo(f"concepts: {warning}")
    graph = build_graph(dictionary, extraction)
    typer.echo(
        f"concepts: extracted documents={len(extraction['documents'])} concepts={len(graph.nodes)} "
        f"relations={len(graph.edges)} new_phrases={len(new)}"
    )
    if new:
        typer.echo(f"Run `vg concepts propose --vault {vault} --min-parts 1` to propose the new concepts.")


@concepts_app.command("report")
def report(
    vault: str = _VAULT_OPTION, state: Path = _GRAPH_HOME_OPTION, vault_map: Path | None = _VAULT_MAP_OPTION
) -> None:
    """Summarize the concept graph: sizes, most connected concepts, gaps.

    No model runs.
    """
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    extraction = ConceptGraphStore(graph_home).read(target.root)
    for line in report_lines(build_graph(read_concept_dictionary(target.root), extraction), extraction):
        typer.echo(line)


@concepts_app.command("query")
def query(
    term: str = _TERM_ARGUMENT,
    vault: str = _VAULT_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """List the concepts whose name contains TERM, with their pages and relations.

    No model runs.
    """
    for line in query_lines(_open_graph(state, vault, vault_map), term):
        typer.echo(line)


@concepts_app.command("path")
def path(
    start: str = _FROM_ARGUMENT,
    end: str = _TO_ARGUMENT,
    vault: str = _VAULT_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """Show the shortest chain of relations between two concepts.

    No model runs.
    """
    for line in path_lines(_open_graph(state, vault, vault_map), start, end):
        typer.echo(line)


@concepts_app.command("explain")
def explain(
    name: str = _NAME_ARGUMENT,
    vault: str = _VAULT_OPTION,
    state: Path = _GRAPH_HOME_OPTION,
    vault_map: Path | None = _VAULT_MAP_OPTION,
) -> None:
    """Show one concept: its names, its page and its relations, each with its quote.

    No model runs.
    """
    for line in explain_lines(_open_graph(state, vault, vault_map), name):
        typer.echo(line)


def _open_graph(state: Path, vault: str, vault_map: Path | None) -> ConceptGraph:
    graph_home = _graph_home(state)
    target = _resolve_vault(graph_home, vault, vault_map)
    return build_graph(read_concept_dictionary(target.root), ConceptGraphStore(graph_home).read(target.root))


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
    sent += _propose_links(graph_home, target, send)
    typer.echo(f"concepts: proposed={sent} waiting={len(run.waiting)} rejected={len(run.rejected)}")
    if sent:
        typer.echo("Run `vg review` in a project folder linked to this Vault to accept or reject them.")
    return True


def _propose_links(graph_home: Path, target: _Target, send: ProposeDraft) -> int:
    """Send the alias, relation and pin proposals of the Vault that were not sent before. Returns how many."""
    record_path = graph_home / "concepts" / "link-proposals.json"
    try:
        record = json.loads(record_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        record = {}
    if not isinstance(record, dict):
        record = {}
    vault_key = str(target.root.resolve())
    stored = record.get(vault_key)
    sent: dict[str, object] = dict(stored) if isinstance(stored, dict) else {}
    dictionary = read_concept_dictionary(target.root)
    extraction = ConceptGraphStore(graph_home).read(target.root)
    try:
        proposals = propose_links(
            target.root,
            dictionary,
            read_concept_links(target.root, dictionary),
            build_graph(dictionary, extraction),
            extraction,
            propose=send,
            sent=set(sent),
        )
    except (VaultGraphError, OSError, ValueError) as exc:
        typer.echo(f"concepts: link proposals stopped: {exc}")
        return 0
    accepted = [proposal for proposal in proposals if proposal.review_path is not None]
    for proposal in accepted:
        typer.echo(f"proposed: {proposal.kind} {proposal.path} {proposal.summary} {proposal.review_path}")
    if accepted:
        record[vault_key] = {**sent, **{proposal.key: proposal.review_path for proposal in accepted}}
        try:
            record_path.parent.mkdir(parents=True, exist_ok=True)
            record_path.write_text(json.dumps(record, ensure_ascii=False, indent=2), encoding="utf-8")
        except OSError as exc:
            typer.echo(f"concepts: the sent proposals were not recorded: {exc}")
    return len(accepted)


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
