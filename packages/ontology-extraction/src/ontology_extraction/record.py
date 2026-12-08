"""What every run leaves behind in an output folder, so runs can be compared later.

    ontology.json (.ttl, .html)  the main model's output with the corrections applied
    extracted/<model>.json   what each model extracted, before any correction
    corrections.jsonl        what a person corrected in the viewer (`corrections.py`)
    history.jsonl            one line per extraction and per review session: the size of each
                             model's output, how the models agree with each other, and how
                             each stands against the corrections

Nothing here says a model is right in general. `judged` counts only the entities and
relationships a person has ruled on, and people rule on what the main model showed them, so
lines only the second model wrote stay unjudged.
"""

from __future__ import annotations

import json
import re
from collections import Counter
from collections.abc import Sequence
from datetime import datetime
from pathlib import Path
from typing import Any

from . import corrections as fixes
from . import files
from .merge import name_key, name_keys
from .models import ExtractionReport, MergedOntology
from .turtle import to_turtle
from .viewer import to_html

EXTRACTED = "extracted"
CORRECTIONS = "corrections.jsonl"
HISTORY = "history.jsonl"


def write_ontology(
    out: Path, onto: MergedOntology, formats: set[str], namespace: str, title: str
) -> None:
    """Write the ontology in the given formats. JSON is always written."""
    files.write_text(out / "ontology.json", onto.model_dump_json(indent=2))
    if "ttl" in formats:
        files.write_text(out / "ontology.ttl", to_turtle(onto, namespace))
    if "html" in formats:
        files.write_text(out / "ontology.html", to_html(onto, title))


def read_ontology(path: Path) -> MergedOntology:
    return MergedOntology.model_validate_json(path.read_text(encoding="utf-8"))


def main_model(out: Path) -> str:
    """The model whose output the person looks at: the one `report.json` names."""
    try:
        model = json.loads((out / "report.json").read_text(encoding="utf-8"))["model"]
    except (OSError, ValueError, KeyError):
        return "model"
    return slug(str(model))


def slug(model: str) -> str:
    """A model name as it is used for file names and in the history."""
    return re.sub(r"[^\w.-]+", "_", model)


def extracted_path(out: Path, model: str) -> Path:
    return out / EXTRACTED / f"{slug(model)}.json"


def save_extracted(out: Path, model: str, onto: MergedOntology) -> None:
    files.write_text(extracted_path(out, model), onto.model_dump_json(indent=2))


def keep_extracted(out: Path, models: Sequence[str]) -> None:
    """Remove the saved output of every model that is not one of `models`. A model that an
    earlier run used would otherwise be compared and judged as if it had run this time."""
    kept = {extracted_path(out, model) for model in models}
    for path in (out / EXTRACTED).glob("*.json"):
        if path not in kept:
            path.unlink()


def load_extracted(out: Path) -> dict[str, MergedOntology]:
    """Every model's saved output, by file name without the extension. The main model's
    comes first."""
    found = {path.stem: read_ontology(path) for path in sorted((out / EXTRACTED).glob("*.json"))}
    main = main_model(out)
    return {main: found.pop(main), **found} if main in found else found


def compare(base: MergedOntology, cand: MergedOntology) -> dict[str, Any]:
    """Counts of shared and one-sided entities and relations. Entities match by any shared name.

    Nothing is scored as right or wrong: this is how far two outputs agree.
    """
    keys = {key: e.name for e in base.entities for key in name_keys(e)}
    same: dict[str, str] = {}  # candidate entity name -> base entity name
    for e in cand.entities:
        hit = next((keys[k] for n in (e.name, *e.aliases) if (k := name_key(n)) in keys), None)
        if hit is not None:
            same[e.name] = hit
    kinds = {e.name: e.kind for e in base.entities}
    kind_same = sum(kinds[same[e.name]] == e.kind for e in cand.entities if e.name in same)

    base_pairs: dict[frozenset[str], list[tuple[str, str, str]]] = {}
    for r in base.relationships:
        base_pairs.setdefault(frozenset((r.source, r.target)), []).append(
            (r.source, r.predicate, r.target)
        )
    pair = strict = 0
    renamed: Counter[str] = Counter()
    for r in cand.relationships:
        a, b = same.get(r.source), same.get(r.target)
        there = base_pairs.get(frozenset((a, b))) if a and b else None
        if not there:
            continue
        pair += 1
        if (a, r.predicate, b) in there:
            strict += 1
        elif all(p != r.predicate for _, p, _ in there):
            renamed[f"{there[0][1]} > {r.predicate}"] += 1
    return {
        "entities": {
            "base": len(base.entities),
            "candidate": len(cand.entities),
            "shared": len(set(same.values())),
            "kind_same": kind_same,
        },
        "relations": {
            "base": len(base.relationships),
            "candidate": len(cand.relationships),
            "same_pair": pair,
            "same_pair_name_direction": strict,
            "accepted_base": sum(r.decision == "accepted" for r in base.relationships),
            "accepted_candidate": sum(r.decision == "accepted" for r in cand.relationships),
        },
        "renamed": dict(renamed.most_common(10)),
    }


def model_row(
    model: str, onto: MergedOntology, made: Sequence[fixes.Correction]
) -> dict[str, Any]:
    """The size of one model's output and how the corrections found it."""
    _, outcomes = fixes.apply(onto, made)
    return {
        "model": model,
        "entities": len(onto.entities),
        "relations": len(onto.relationships),
        "relations_accepted": sum(r.decision == "accepted" for r in onto.relationships),
        "judged": fixes.judge(made, outcomes),
    }


def run_row(
    event: str,
    outputs: dict[str, MergedOntology],
    made: Sequence[fixes.Correction],
    reports: Sequence[ExtractionReport] = (),
) -> dict[str, Any]:
    """One line of history. `outputs` holds the main model first, then the second one."""
    models = [model_row(name, onto, made) for name, onto in outputs.items()]
    for row, report in zip(models, reports, strict=False):
        row |= {
            "seconds": report.seconds,
            "llm_calls": report.llm_calls,
            "failed_chunks": len(report.failures),
            "settings": report.prompt_version,
        }
    both = list(outputs.values())
    return {
        "time": datetime.now().astimezone().isoformat(timespec="seconds"),
        "event": event,
        "corrections": len(made),
        "models": models,
        "agreement": compare(both[0], both[1]) if len(both) > 1 else None,
    }


def append_history(out: Path, row: dict[str, Any]) -> None:
    path = out / HISTORY
    # After a line that a crash cut short, start on a new line so this one stays readable.
    before = path.read_text(encoding="utf-8") if path.exists() else ""
    cut = bool(before) and not before.endswith("\n")
    with path.open("a", encoding="utf-8") as f:
        f.write(("\n" if cut else "") + json.dumps(row, ensure_ascii=False) + "\n")


def put_session_row(out: Path, row: dict[str, Any]) -> None:
    """Add a review session's line, in place of the line that session wrote before.

    Other lines may have been added since (the second model finishing), so the session's
    earlier line is looked for by its `session` value, not taken to be the last one.
    """
    rows = [r for r in load_history(out) if r.get("session") != row["session"]]
    text = "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in [*rows, row])
    files.write_text(out / HISTORY, text)


def load_history(out: Path) -> list[dict[str, Any]]:
    path = out / HISTORY
    if not path.exists():
        return []
    rows = []
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            rows.append(json.loads(line))
        except ValueError:
            continue  # a line cut short by a crash, or an empty one
    return [row for row in rows if isinstance(row, dict)]
