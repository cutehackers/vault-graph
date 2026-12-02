"""Compare two extraction results of the same documents without a reference table.

One result is the baseline (the extractor in use) and the other is the candidate (another
model or another pipeline setting, run beside it). Nothing is scored as right or wrong. The
script counts what both found and what only one found, and appends a row to
eval/results/shadow.jsonl.

Usage: python eval/experiments/shadow.py BASE/ontology.json CANDIDATE/ontology.json \\
           --base gemma-4-31b --candidate qwen3.5-27b --note "..."
"""

from __future__ import annotations

import argparse
from collections import Counter
from pathlib import Path

import history

from ontology_extraction.merge import name_key
from ontology_extraction.models import MergedOntology

SHADOW = history.HISTORY.with_name("shadow.jsonl")


def load(path: Path) -> MergedOntology:
    return MergedOntology.model_validate_json(path.read_text(encoding="utf-8"))


def compare(base: MergedOntology, cand: MergedOntology) -> dict:
    """Counts of shared and one-sided entities and relations. Entities match by any shared name."""
    keys = {name_key(n): e.name for e in base.entities for n in (e.name, *e.aliases)}
    same = {}  # candidate entity name -> base entity name
    for e in cand.entities:
        hit = next((keys[k] for n in (e.name, *e.aliases) if (k := name_key(n)) in keys), None)
        if hit is not None:
            same[e.name] = hit
    shared_entities = len(set(same.values()))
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
            "shared": shared_entities,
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


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("base_file", type=Path)
    parser.add_argument("candidate_file", type=Path)
    parser.add_argument("--base", required=True, help="기준 추출기 이름")
    parser.add_argument("--candidate", required=True, help="옆에서 돌린 추출기 이름")
    parser.add_argument("--note", default="")
    parser.add_argument("--no-record", action="store_true")
    args = parser.parse_args()

    row = compare(load(args.base_file), load(args.candidate_file))
    e, r = row["entities"], row["relations"]
    print(f"{args.base} 대 {args.candidate}")
    print(
        f"  엔티티: 기준 {e['base']}개, 후보 {e['candidate']}개, 둘 다 찾음 {e['shared']}개, "
        f"그중 종류가 같음 {e['kind_same']}개"
    )
    print(
        f"  관계: 기준 {r['base']}줄, 후보 {r['candidate']}줄, 양 끝이 같음 {r['same_pair']}줄, "
        f"이름과 방향까지 같음 {r['same_pair_name_direction']}줄"
    )
    print(f"  승인된 관계: 기준 {r['accepted_base']}줄, 후보 {r['accepted_candidate']}줄")
    for names, n in row["renamed"].items():
        print(f"  이름이 갈림 {n}줄: {names}")
    if not args.no_record:
        history.record(
            {"base": args.base, "candidate": args.candidate, "note": args.note, **row}, path=SHADOW
        )


if __name__ == "__main__":
    main()
