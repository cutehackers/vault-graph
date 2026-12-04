"""Command line entry point: `onto {open,health,extract,review,history,view,export,eval,audit}`.

The same program is also installed under its older name, `ontology-extract`.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import threading
import time
import webbrowser
from dataclasses import asdict
from pathlib import Path
from typing import Any

from . import corrections as fixes
from . import launch, record, review
from .chunking import SourceDocument, load_documents
from .evaluation import DocScore, Tally, audit, load_facts, load_gold, score, summarize
from .extract import PROMPT_VERSION, ChunkCache, ExtractionConfig, run_pipeline
from .llm import LlamaServerClient, LlmError
from .models import ExtractionReport
from .reliability import accepted_only
from .schema import load_schema
from .turtle import read_rdf, to_turtle
from .typed import PassageCache, TypedConfig, run_typed
from .viewer import to_html

DEFAULT_BASE_URL = launch.DEFAULT_BASE_URL
DEFAULT_NAMESPACE = "https://example.org/onto#"
DEFAULT_SHADOW_MODEL = launch.DEFAULT_SHADOW_MODEL


def _client(
    args: argparse.Namespace, model: str | None = None, base_url: str | None = None
) -> LlamaServerClient:
    return LlamaServerClient(
        base_url=base_url or args.base_url,
        model=model or str(getattr(args, "model", "local")),
        api_key=os.environ.get(getattr(args, "api_key_env", "LLAMA_API_KEY")) or None,
        timeout=getattr(args, "timeout", 600.0),
        thinking=getattr(args, "thinking", False),
    )


def _config(
    args: argparse.Namespace, client: LlamaServerClient, concurrency: int = 1
) -> ExtractionConfig:
    config = ExtractionConfig(
        max_chars=args.max_chars,
        context_chars=args.context_chars,
        glean_passes=args.glean,
        min_mentions=args.min_mentions,
        review_entities=not args.no_review,
        relation_mode=args.relations,
        relation_batch=args.relation_batch,
        relation_glean_passes=args.relation_glean,
        verify_relationships=not args.no_verify,
        reanchor=not args.no_evidence_search,
        drop_implied=args.strict,
        canonicalize=not args.no_name_merge,
        recheck=not args.no_recheck,
        confirm=not args.no_confirm,
        schema=load_schema(args.schema) if args.schema else None,
        unverified=args.unverified,
        context_tokens=client.context_size(),
        verbose=getattr(args, "verbose", False),
        temperature=args.temperature,
        max_tokens=args.max_tokens,
        max_retries=args.retries,
        concurrency=concurrency,
        dangling=args.dangling,
        endpoint_check=args.endpoint_check,
    )
    config.char_budget()  # raises ValueError when the server's context window is too small
    return config


def cmd_health(args: argparse.Namespace) -> int:
    try:
        models = _client(args).list_models()
    except LlmError as e:
        print(f"llama-server unreachable: {e}", file=sys.stderr)
        return 2
    print("ok: " + (", ".join(models) or "(no models listed)"))
    return 0


def _extract_with(
    args: argparse.Namespace, docs: list[SourceDocument], client: LlamaServerClient, out: Path
) -> ExtractionReport:
    """Run the chosen pipeline with one model.

    Raises ValueError when the server's context window is too small and RuntimeError when an
    optional package is missing.
    """
    if args.pipeline == "typed":
        typed = TypedConfig(
            max_chars=args.passage_chars,
            entity_finder=args.entity_finder,
            gliner_threshold=args.gliner_threshold,
            trim=args.trim,
            relation_passes=args.relation_passes,
            temperature=args.temperature,
            max_retries=args.retries,
        )
        passages = None if args.no_cache else PassageCache(out / "cache", client.model, typed)
        return run_typed(docs, client, typed, passages)
    config = _config(args, client, concurrency=args.concurrency)
    cache = None if args.no_cache else ChunkCache(out / "cache", client.model, config)
    return run_pipeline(docs, client, config, cache)


def _own_name(second: str, main: str) -> bool:
    """Whether the second model can be kept beside the main one. Saved outputs and the cache
    are kept by model name."""
    if record.slug(second) != record.slug(main):
        return True
    print("the second model needs a name of its own: it is left out", file=sys.stderr)
    return False


def _record_run(
    out: Path, reports: list[ExtractionReport], made: list[fixes.Correction]
) -> dict[str, Any]:
    """Add an extraction's line to the history. `reports` holds the main model's first."""
    outputs = {record.slug(r.model): r.ontology for r in reports}
    row = record.run_row("extract", outputs, made, reports)
    record.append_history(out, row)
    return row


def _extract_all(
    args: argparse.Namespace, docs: list[SourceDocument], out: Path
) -> list[ExtractionReport] | None:
    """Run the main model, then the second one if there is one. None when the main run cannot
    start. A second model that cannot run is reported and left out."""
    models = [(args.model, args.base_url)]
    shadow = (args.shadow_model, args.shadow_base_url or args.base_url)
    if args.shadow_model and shadow != models[0] and _own_name(args.shadow_model, args.model):
        models.append(shadow)
    reports: list[ExtractionReport] = []
    for model, base_url in models:
        client = _client(args, model, base_url)
        try:
            client.list_models()
            report = _extract_with(args, docs, client, out)
        except (LlmError, ValueError, RuntimeError) as e:
            print(f"{model}: {e}", file=sys.stderr)
            if not reports:
                return None
            continue
        record.save_extracted(out, client.model, report.ontology)
        reports.append(report)
    return reports


def _corrections_path(args: argparse.Namespace, out: Path) -> Path:
    return Path(args.corrections) if args.corrections else out / record.CORRECTIONS


def _documents(args: argparse.Namespace) -> list[SourceDocument] | None:
    """The documents the command names, or None (after saying why) when there are none."""
    try:
        docs = load_documents(args.paths, args.glob)
    except FileNotFoundError as e:
        print(f"input not found: {e}", file=sys.stderr)
        return None
    if not docs:
        print("no documents matched", file=sys.stderr)
    return docs or None


def cmd_extract(args: argparse.Namespace) -> int:
    code, _ = _extract(args)
    return code


def _extract(
    args: argparse.Namespace, second_follows: bool = False
) -> tuple[int, list[ExtractionReport]]:
    """Extract, apply the corrections, and write the output folder. Returns the exit code and
    what each model reported: nothing when no output was written. `second_follows` says the
    caller runs the second model afterwards."""
    docs = _documents(args)
    if docs is None:
        return 2, []
    out: Path = args.out
    out.mkdir(parents=True, exist_ok=True)
    try:  # before the long run, so a broken line is not found out after it
        made = fixes.load(_corrections_path(args, out))
    except (OSError, ValueError) as e:
        print(f"cannot read the corrections: {e}", file=sys.stderr)
        return 2, []

    reports = _extract_all(args, docs, out)
    if reports is None:
        return 2, []
    report = reports[0]
    record.keep_extracted(out, [r.model for r in reports])

    # What a person corrected before is applied again to the main model's new output.
    onto, outcomes = fixes.apply(report.ontology, made)
    record.write_ontology(out, onto, set(args.format), args.namespace, out.resolve().name)
    (out / "report.json").write_text(
        report.model_dump_json(indent=2, exclude={"ontology"}), encoding="utf-8"
    )
    row = _record_run(out, reports, made)

    print(
        f"{report.documents} documents, {report.chunks_total} chunks "
        f"({report.chunks_cached} cached, {len(report.failures)} failed) -> "
        f"{len(onto.entities)} entities, {len(onto.relationships)} relationships "
        f"({sum(r.decision == 'accepted' for r in onto.relationships)} accepted), "
        f"{len(onto.warnings)} warnings, {report.llm_calls} model calls, "
        f"{report.seconds:.0f}s. Output: {out}"
    )
    if made:
        used = sum(outcome != "absent" for outcome in outcomes.values())
        print(f"corrections: {used} of {len(made)} matched this extraction")
    if second_follows:
        print("the second model runs while the page is open")
    else:
        _print_second_model(reports, row["agreement"])
    failures = [f for r in reports for f in r.failures]
    for f in failures:
        kept = " (earlier stages kept)" if f.partial else ""
        print(f"  {f.document}#{f.chunk} {f.stage} failed{kept}: {f.error}", file=sys.stderr)
    return (1 if failures else 0), reports


def cmd_open(args: argparse.Namespace) -> int:
    """Extract with the main model and open the result for correcting. The second model runs
    after the page is open, so the person does not wait for it."""
    try:
        settings = launch.load_settings()
    except ValueError as e:
        print(f"cannot read the settings: {e}", file=sys.stderr)
        return 2
    out = args.out or launch.default_out(args.paths[0], settings)
    run = build_parser().parse_args([
        "extract", *args.paths, "--glob", args.glob, "--out", str(out),
        "--format", "json", "html", "--pipeline", settings.pipeline,
        "--model", settings.model, "--base-url", settings.base_url, *settings.options,
    ])
    run.shadow_model = None  # the main model first; the second one follows below

    def answers() -> bool:
        try:
            _client(run).list_models()
        except LlmError:
            return False
        return True

    try:
        with launch.model_server(settings, answers):
            code, reports = _extract(run, second_follows=bool(settings.shadow_model))
            if not reports:
                return code
            session = review.Session(out, _corrections_path(run, out), run.namespace)
            second = threading.Thread(
                target=_run_second_model, args=(run, settings, session, reports[0]), daemon=True
            )
            if settings.shadow_model:
                second.start()
            review.serve(session, args.port, not args.no_open)
            if second.is_alive():
                print("the second model was stopped before it finished. The passages it got "
                      "through are cached, so the next run goes on from there.")
    except (RuntimeError, OSError, ValueError) as e:
        print(str(e), file=sys.stderr)
        return 2
    return code


def _run_second_model(
    run: argparse.Namespace, settings: launch.Settings, session: review.Session,
    main: ExtractionReport,
) -> None:
    """What `extract` does for the second model, done while the page is open: keep its output
    and add the line to the history that compares the two."""
    if not _own_name(str(settings.shadow_model), main.model):
        return
    client = _client(run, settings.shadow_model)
    docs = load_documents(run.paths, run.glob)
    try:
        report = _extract_with(run, docs, client, session.out)
    except (LlmError, ValueError, RuntimeError) as e:
        print(f"{client.model}: {e}", file=sys.stderr)
        return
    with session.lock:  # the page may be saving a correction right now
        record.save_extracted(session.out, client.model, report.ontology)
        made = fixes.load(session.corrections_path)
        reports = [main, report]
        row = _record_run(session.out, reports, made)
    _print_second_model(reports, row["agreement"])


def _print_second_model(reports: list[ExtractionReport], agreement: dict[str, Any] | None) -> None:
    if agreement is None:
        print("one model only: set --shadow-model or ONTOLOGY_SHADOW_MODEL to run a second one")
        return
    second, ents, rels = reports[1], agreement["entities"], agreement["relations"]
    print(
        f"second model {second.model}: {ents['candidate']} entities ({ents['shared']} shared), "
        f"{rels['candidate']} relationships ({rels['same_pair_name_direction']} the same), "
        f"{second.seconds:.0f}s"
    )


def cmd_review(args: argparse.Namespace) -> int:
    out: Path = args.out
    try:
        session = review.Session(out, _corrections_path(args, out), args.namespace)
    except (OSError, ValueError) as e:
        print(f"cannot read the extraction in {out}: {e}", file=sys.stderr)
        return 2
    try:
        review.serve(session, args.port, not args.no_open)
    except OSError as e:
        print(f"cannot listen on port {args.port}: {e}", file=sys.stderr)
        return 2
    return 0


def _judged(counts: dict[str, int]) -> str:
    ruled = counts["right"] + counts["wrong"]
    share = f" ({counts['right'] / ruled:.0%})" if ruled else ""
    return f"{counts['right']}/{ruled}{share}, missed {counts['missed']}"


def cmd_history(args: argparse.Namespace) -> int:
    rows = record.load_history(args.out)
    if not rows:
        print(f"no history in {args.out}", file=sys.stderr)
        return 2
    print("time | event | model | entities | relations (accepted) | "
          "entities right/judged | relations right/judged | same as main")
    for row in rows:
        same = row["agreement"]["relations"]["same_pair_name_direction"] if row["agreement"] else ""
        for i, m in enumerate(row["models"]):
            print(
                f"{row['time'][:16]} | {row['event']} | {m['model']} | {m['entities']} | "
                f"{m['relations']} ({m['relations_accepted']}) | "
                f"{_judged(m['judged']['entities'])} | {_judged(m['judged']['relations'])} | "
                f"{same if i else ''}"
            )
    return 0


def cmd_export(args: argparse.Namespace) -> int:
    onto = record.read_ontology(Path(args.ontology))
    if args.accepted_only:
        onto = accepted_only(onto, keep_descriptions=args.keep_descriptions)
    if args.format == "json":
        text = onto.model_dump_json(indent=2)
        if args.out:
            Path(args.out).write_text(text, encoding="utf-8")
        else:
            sys.stdout.write(text + "\n")
        return 0
    ttl = to_turtle(onto, args.namespace)
    if args.out:
        Path(args.out).write_text(ttl, encoding="utf-8")
    else:
        sys.stdout.write(ttl)
    return 0


def cmd_view(args: argparse.Namespace) -> int:
    source = Path(args.ontology)
    try:
        if source.suffix == ".json":
            onto = record.read_ontology(source)
        else:
            onto = read_rdf(source)  # Turtle and the other RDF formats
    except (OSError, ValueError, RuntimeError) as e:
        print(f"cannot read {source}: {e}", file=sys.stderr)
        return 2
    out = Path(args.out) if args.out else source.with_suffix(".html")
    out.write_text(to_html(onto, args.title or source.resolve().parent.name), encoding="utf-8")
    print(out)
    if args.open:
        webbrowser.open(out.resolve().as_uri())
    return 0


def cmd_eval(args: argparse.Namespace) -> int:
    gold_files: list[Path] = []
    for raw in args.gold:
        p = Path(raw)
        gold_files += sorted(p.glob("*.json")) if p.is_dir() else [p]
    if not gold_files:
        print("no gold files found", file=sys.stderr)
        return 2
    golds = [load_gold(p) for p in gold_files]

    client = _client(args)
    try:
        client.list_models()
    except LlmError as e:
        print(f"llama-server unreachable: {e}", file=sys.stderr)
        return 2
    try:
        config = _config(args, client)
    except ValueError as e:
        print(str(e), file=sys.stderr)
        return 2

    def quiet(_: str) -> None:
        pass

    scores: dict[str, list[DocScore]] = {g.path.stem: [] for g in golds}
    outputs: dict[str, list[object]] = {g.path.stem: [] for g in golds}
    failed = 0
    for run in range(args.runs):
        for g in golds:
            start = time.monotonic()
            docs = [
                SourceDocument(p.name, text)
                for p, text in zip(g.document_paths, g.texts, strict=True)
            ]
            report = run_pipeline(docs, client, config, cache=None, progress=quiet)
            failed += len(report.failures)
            s = score(report.ontology, g)
            s.seconds = time.monotonic() - start
            scores[g.path.stem].append(s)
            outputs[g.path.stem].append(report.ontology.model_dump())
            print(
                f"run {run + 1} {s.document}: entity P={s.entity_precision:.2f} "
                f"R={s.entity_recall:.2f}, relationship P={s.relationship_precision:.2f} "
                f"R={s.relationship_recall:.2f}, evidence={s.evidence_rate:.2f}, "
                f"{s.seconds:.0f}s, failed chunks={len(report.failures)}",
                flush=True,
            )
            a = score(accepted_only(report.ontology), g)
            a_ents = [e for e in report.ontology.entities if e.decision == "accepted"]
            print(
                f"  accepted: {len(a_ents)}/{len(report.ontology.entities)} entities, "
                f"{report.relationships_accepted}/{len(report.ontology.relationships)} "
                f"relationships, relationship P={a.relationship_precision:.2f} "
                f"R={a.relationship_recall:.2f}",
                flush=True,
            )
            for f in report.failures:
                print(f"  {f.document}#{f.chunk} {f.stage} failed: {f.error}", flush=True)

    print(f"\n{args.label}: mean (min-max) over {args.runs} runs")
    header = ["document", "ent P", "ent R", "rel P", "rel R", "evidence", "seconds"]
    print(" | ".join(header))
    keys = ["entity_precision", "entity_recall", "relationship_precision",
            "relationship_recall", "evidence_rate", "seconds"]
    for name, runs in scores.items():
        summary = summarize(runs)
        cells = [
            f"{summary[k]['mean']:.2f} ({summary[k]['min']:.2f}-{summary[k]['max']:.2f})"
            if k != "seconds" else f"{summary[k]['mean']:.0f}"
            for k in keys
        ]
        print(" | ".join([name, *cells]))

    if args.out:
        payload = {
            "label": args.label,
            "model": client.model,
            "prompt_version": PROMPT_VERSION,
            "config": vars(config),
            "runs": args.runs,
            "documents": {
                name: {
                    "summary": summarize(runs),
                    "runs": [asdict(r) for r in runs],
                    "ontologies": outputs[name],
                }
                for name, runs in scores.items()
            },
        }
        Path(args.out).write_text(json.dumps(payload, ensure_ascii=False, indent=2), "utf-8")
    return 1 if failed else 0


def cmd_audit(args: argparse.Namespace) -> int:
    files: list[Path] = []
    for raw in args.facts:
        p = Path(raw)
        files += sorted(p.glob("*.json")) if p.is_dir() else [p]
    if not files:
        print("no fact files found", file=sys.stderr)
        return 2
    client = _client(args)
    try:
        client.list_models()
        config = _config(args, client)
    except LlmError as e:
        print(f"llama-server unreachable: {e}", file=sys.stderr)
        return 2
    except ValueError as e:
        print(str(e), file=sys.stderr)
        return 2

    def quiet(_: str) -> None:
        pass

    def cell(t: Tally) -> str:
        judged = t.total - t.unjudged
        return f"{t.wrong}/{judged} wrong ({t.error_rate:.1%}), {t.unjudged} unjudged"

    totals = [Tally(), Tally(), Tally(), Tally()]
    failed = 0
    for path in files:
        facts, doc_path, text = load_facts(path)
        report = run_pipeline([SourceDocument(doc_path.name, text)], client, config, None, quiet)
        failed += len(report.failures)
        result = audit(report.ontology, facts, path.stem)
        parts = [result.accepted_entities, result.review_entities,
                 result.accepted_relationships, result.review_relationships]
        for total, part in zip(totals, parts, strict=True):
            total.total += part.total
            total.wrong += part.wrong
            total.unjudged += part.unjudged
        print(f"{path.stem}: accepted relationships {cell(parts[2])}; review {cell(parts[3])}; "
              f"accepted entities {cell(parts[0])}; review {cell(parts[1])}", flush=True)
        for line in result.wrong_accepted:
            print(f"  accepted but wrong: {line}", flush=True)
    print(f"all: accepted relationships {cell(totals[2])}; review {cell(totals[3])}; "
          f"accepted entities {cell(totals[0])}; review {cell(totals[1])}")
    return 1 if failed else 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="onto", description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    p_open = sub.add_parser(
        "open", help="extract an ontology from documents and open it in the browser to correct"
    )
    p_open.add_argument("paths", nargs="+", help="files or directories")
    p_open.add_argument("--glob", default="**/*.md", help="file pattern inside directories")
    p_open.add_argument("--out", type=Path,
                        help="default: <data folder>/projects/<project>/<name of the first path>")
    p_open.add_argument("--port", type=int, default=0, help="default: any free port")
    p_open.add_argument("--no-open", action="store_true", help="do not open the browser")
    p_open.set_defaults(func=cmd_open)

    def server_opts(p: argparse.ArgumentParser) -> None:
        p.add_argument("--base-url", default=DEFAULT_BASE_URL)
        p.add_argument("--api-key-env", default="LLAMA_API_KEY")
        p.add_argument("--timeout", type=float, default=600.0)

    def extraction_opts(p: argparse.ArgumentParser) -> None:
        p.add_argument("--model", default="local")
        p.add_argument("--max-chars", type=int, default=30000,
                       help="documents up to this length are read whole")
        p.add_argument("--context-chars", type=int, default=80000,
                       help="longer documents up to this length are sent whole with each section")
        p.add_argument("--glean", type=int, default=2, help="missed-entity passes per chunk")
        p.add_argument("--min-mentions", type=int, default=3,
                       help="drop entities the document mentions fewer times (0: keep all)")
        p.add_argument("--no-review", action="store_true",
                       help="keep every extracted entity without classifying it")
        p.add_argument("--relations", choices=["document", "sentence"], default="document",
                       help="list from the whole text, or ask per entity pair sharing a passage")
        p.add_argument("--relation-batch", type=int, default=8,
                       help="source entities per relationship request")
        p.add_argument("--relation-glean", type=int, default=0,
                       help="missed-relationship passes per chunk")
        p.add_argument("--no-verify", action="store_true",
                       help="skip the check that the text states each relationship")
        p.add_argument("--no-evidence-search", action="store_true",
                       help="do not look for a passage naming both ends of a relationship")
        p.add_argument("--strict", action="store_true",
                       help="also drop relationships the check finds only implied")
        p.add_argument("--no-name-merge", action="store_true",
                       help="do not merge entities that name the same concept")
        p.add_argument("--schema", default=None, metavar="core|FILE",
                       help="fixed relation vocabulary: 'core' or a JSON schema file")
        p.add_argument("--no-recheck", action="store_true",
                       help="do not ask again for the two ends of each relationship")
        p.add_argument("--no-confirm", action="store_true",
                       help="do not ask the strict second question; accepts about nine times as "
                            "many relationships, about one in seven of them wrong")
        p.add_argument("--unverified", choices=["keep", "drop"], default="keep",
                       help="for items whose quote is not found in the text")
        p.add_argument("--max-tokens", type=int, default=4096)
        p.add_argument("--temperature", type=float, default=0.0)
        p.add_argument("--retries", type=int, default=2)
        p.add_argument("--thinking", action="store_true")
        p.add_argument("--dangling", choices=["create", "drop"], default="create")
        p.add_argument("--endpoint-check", choices=["off", "warn", "drop"], default="off",
                       help="for relationships whose quote does not name both ends")

    p_health = sub.add_parser("health", help="check that llama-server answers")
    server_opts(p_health)
    p_health.set_defaults(func=cmd_health)

    p_ext = sub.add_parser("extract", help="extract an ontology from documents")
    server_opts(p_ext)
    p_ext.add_argument("paths", nargs="+", help="files or directories")
    p_ext.add_argument("--glob", default="**/*.md", help="file pattern inside directories")
    p_ext.add_argument("--out", type=Path, default=Path("out"))
    extraction_opts(p_ext)
    p_ext.add_argument("--concurrency", type=int, default=1)
    p_ext.add_argument("--pipeline", choices=["concepts", "typed"], default="concepts",
                       help="concepts: domain concepts with free predicates and acceptance "
                            "checks; typed: entities with a kind and relations from a fixed list")
    p_ext.add_argument("--passage-chars", type=int, default=1500,
                       help="typed: most characters read at once")
    p_ext.add_argument("--entity-finder", choices=["llm", "gliner"], default="llm",
                       help="typed: what finds the entities")
    p_ext.add_argument("--gliner-threshold", type=float, default=0.1,
                       help="typed: lowest GLiNER score kept")
    p_ext.add_argument("--trim", choices=["none", "kiwi"], default="none",
                       help="typed: cut Korean particles and endings off surfaces with Kiwi")
    p_ext.add_argument("--relation-passes", type=int, choices=[1, 2], default=2,
                       help="typed: 2 finds related pairs first and names each one after; "
                            "1 asks for all relations at once")
    p_ext.add_argument("--format", nargs="+", choices=["json", "ttl", "html"],
                       default=["json", "ttl"])
    p_ext.add_argument("--namespace", default=DEFAULT_NAMESPACE)
    p_ext.add_argument("--no-cache", action="store_true")
    p_ext.add_argument("--shadow-model", default=DEFAULT_SHADOW_MODEL,
                       help="a second model to run on the same documents; its output and how "
                            "it compares are recorded (default: $ONTOLOGY_SHADOW_MODEL)")
    p_ext.add_argument("--shadow-base-url", help="default: the same server as the main model")
    p_ext.add_argument("--corrections",
                       help="corrections to apply again (default: OUT/corrections.jsonl)")
    p_ext.add_argument("--verbose", action="store_true",
                       help="report every finished stage of a chunk")
    p_ext.set_defaults(func=cmd_extract)

    p_eval = sub.add_parser("eval", help="score extraction against gold sets")
    server_opts(p_eval)
    p_eval.add_argument("gold", nargs="+", help="gold JSON files or directories")
    p_eval.add_argument("--runs", type=int, default=1)
    p_eval.add_argument("--label", default="run")
    p_eval.add_argument("--out", help="write per-run scores as JSON")
    extraction_opts(p_eval)
    p_eval.set_defaults(func=cmd_eval)

    p_audit = sub.add_parser(
        "audit", help="extract fact-checked documents and count accepted items that are wrong"
    )
    server_opts(p_audit)
    p_audit.add_argument("facts", nargs="+", help="fact JSON files or directories")
    extraction_opts(p_audit)
    p_audit.set_defaults(func=cmd_audit)

    p_exp = sub.add_parser("export", help="convert ontology.json to Turtle")
    p_exp.add_argument("ontology")
    p_exp.add_argument("--out")
    p_exp.add_argument("--namespace", default=DEFAULT_NAMESPACE)
    p_exp.add_argument("--format", choices=["ttl", "json"], default="ttl")
    p_exp.add_argument("--accepted-only", action="store_true",
                       help="keep accepted relationships and the entities they need")
    p_exp.add_argument("--keep-descriptions", action="store_true",
                       help="with --accepted-only, keep the model-written descriptions")
    p_exp.set_defaults(func=cmd_export)

    p_rev = sub.add_parser(
        "review", help="open an output folder in the browser and save what you correct"
    )
    p_rev.add_argument("out", type=Path, help="the folder `extract` wrote")
    p_rev.add_argument("--corrections", help="default: OUT/corrections.jsonl")
    p_rev.add_argument("--port", type=int, default=8377)
    p_rev.add_argument("--no-open", action="store_true", help="do not open the browser")
    p_rev.add_argument("--namespace", default=DEFAULT_NAMESPACE,
                       help="for ontology.ttl, when the folder has one")
    p_rev.set_defaults(func=cmd_review)

    p_hist = sub.add_parser("history", help="show what each run and review session recorded")
    p_hist.add_argument("out", type=Path)
    p_hist.set_defaults(func=cmd_history)

    p_view = sub.add_parser(
        "view", help="write ontology.json or an RDF file (.ttl and others) as one HTML page"
    )
    p_view.add_argument("ontology")
    p_view.add_argument("--out", help="default: next to the input, with .html")
    p_view.add_argument("--title", help="default: the name of the folder holding the input")
    p_view.add_argument("--open", action="store_true", help="open the page in the browser")
    p_view.set_defaults(func=cmd_view)
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
