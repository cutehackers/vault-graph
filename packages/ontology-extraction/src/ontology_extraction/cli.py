"""Command line entry point: `ontology-extract {health,extract,eval,audit,export}`."""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import webbrowser
from dataclasses import asdict
from pathlib import Path

from .chunking import SourceDocument, load_documents
from .evaluation import DocScore, Tally, audit, load_facts, load_gold, score, summarize
from .extract import PROMPT_VERSION, ChunkCache, ExtractionConfig, run_pipeline
from .llm import LlamaServerClient, LlmError
from .models import MergedOntology
from .reliability import accepted_only
from .schema import load_schema
from .turtle import to_turtle
from .typed import PassageCache, TypedConfig, run_typed
from .viewer import to_html

DEFAULT_BASE_URL = os.environ.get("LLAMA_BASE_URL", "http://127.0.0.1:8080/v1")
DEFAULT_NAMESPACE = "https://example.org/onto#"


def _client(args: argparse.Namespace) -> LlamaServerClient:
    return LlamaServerClient(
        base_url=args.base_url,
        model=getattr(args, "model", "local"),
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


def cmd_extract(args: argparse.Namespace) -> int:
    try:
        docs = load_documents(args.paths, args.glob)
    except FileNotFoundError as e:
        print(f"input not found: {e}", file=sys.stderr)
        return 2
    if not docs:
        print("no documents matched", file=sys.stderr)
        return 2

    client = _client(args)
    try:
        client.list_models()
    except LlmError as e:
        print(f"llama-server unreachable: {e}", file=sys.stderr)
        return 2

    try:
        config = _config(args, client, concurrency=args.concurrency)
    except ValueError as e:
        print(str(e), file=sys.stderr)
        return 2
    out: Path = args.out
    out.mkdir(parents=True, exist_ok=True)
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
        try:
            report = run_typed(docs, client, typed, passages)
        except RuntimeError as e:  # a missing optional package
            print(str(e), file=sys.stderr)
            return 2
    else:
        cache = None if args.no_cache else ChunkCache(out / "cache", client.model, config)
        report = run_pipeline(docs, client, config, cache)

    onto = report.ontology
    (out / "ontology.json").write_text(onto.model_dump_json(indent=2), encoding="utf-8")
    (out / "report.json").write_text(
        report.model_dump_json(indent=2, exclude={"ontology"}), encoding="utf-8"
    )
    if "ttl" in args.format:
        (out / "ontology.ttl").write_text(to_turtle(onto, args.namespace), encoding="utf-8")
    if "html" in args.format:
        (out / "ontology.html").write_text(to_html(onto, out.resolve().name), encoding="utf-8")

    print(
        f"{report.documents} documents, {report.chunks_total} chunks "
        f"({report.chunks_cached} cached, {len(report.failures)} failed) -> "
        f"{len(onto.entities)} entities ({report.entities_accepted} accepted), "
        f"{len(onto.relationships)} relationships ({report.relationships_accepted} accepted), "
        f"{len(onto.warnings)} warnings, {report.llm_calls} model calls, "
        f"{report.seconds:.0f}s. Output: {out}"
    )
    for f in report.failures:
        kept = " (earlier stages kept)" if f.partial else ""
        print(f"  {f.document}#{f.chunk} {f.stage} failed{kept}: {f.error}", file=sys.stderr)
    return 1 if report.failures else 0


def cmd_export(args: argparse.Namespace) -> int:
    onto = MergedOntology.model_validate_json(Path(args.ontology).read_text(encoding="utf-8"))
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
        onto = MergedOntology.model_validate_json(source.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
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
    parser = argparse.ArgumentParser(prog="ontology-extract", description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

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

    p_view = sub.add_parser("view", help="write ontology.json as one HTML page to look at")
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
