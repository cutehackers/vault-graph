"""Experiment: how well does a local model find relations between entities it is given?

Each passage of a pilot round is sent to llama-server with a numbered entity list.
Two entity lists are tried:

- gold: the entities of the first-pass table (the relation step alone)
- own: the entities the same model found in entity_step.py (both steps chained)

The relations are compared with the first-pass relation table. That table was drafted
by a language model and was not audited, so the scores show differences between
extractors and between the two conditions, not absolute quality.

Usage: python eval/experiments/relation_step.py --round 3 --label qwen3.5-27b --entities gold

--passes 2 (default) asks for related pairs first and names each pair after. Its files and
history rows carry the label with "-2pass" added. --passes 1 asks for everything at once.
"""

from __future__ import annotations

import argparse
import csv
import json
import time
from pathlib import Path

import history
from entity_step import GOLD, groups, norm, overlaps, passages, prf

from ontology_extraction import typed
from ontology_extraction.llm import LlamaServerClient, LlmError

HERE = Path(__file__).resolve().parent
OUT = HERE / "relation_step"
# The relation list, the prompts, and the relation stage are the ones the typed pipeline uses.
NOT_IN_LIST = typed.NOT_IN_LIST
RELATIONS = typed.RELATIONS
SYSTEM = typed.RELATION_SYSTEM
# Names merged into another relation. True means A and B swap places.
MERGED = {"contains": ("partOf", True), "supports": ("targets", False)}
FACTUALITY = {
    "asserted": "단정",
    "negated": "부정",
    "conditional": "조건",
    "planned": "계획",
    "reported": "전언",
}


def merged(a: str, relation: str, b: str) -> tuple[str, str, str]:
    """Rewrite a relation that used a merged name, so old tables and old outputs stay usable."""
    name, swap = MERGED.get(relation, (relation, False))
    return (b, name, a) if swap else (a, name, b)


def numbered(round_dir: Path) -> dict[str, str]:
    """Passages with sentence numbers kept, as the annotator saw them."""
    text = (round_dir / "passages.md").read_text(encoding="utf-8")
    out = {}
    for block in text.split("\n## ")[1:]:
        name, _, body = block.partition("\n")
        lines = [line[2:] for line in body.splitlines() if line.startswith("- S")]
        out[name.strip()] = "\n".join(lines)
    return out


def gold_entities(round_dir: Path) -> dict[str, dict[str, dict]]:
    out: dict[str, dict[str, dict]] = {}
    with (round_dir / "entities_first.csv").open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            if row["표기"]:
                surfaces = [s.strip() for s in row["표기"].split("/") if s.strip()]
                out.setdefault(row["구간"], {})[row["번호"]] = {
                    "surfaces": surfaces,
                    "kind": row["종류"],
                }
    return out


def gold_relations(round_dir: Path) -> dict[str, list[dict]]:
    out: dict[str, list[dict]] = {}
    with (round_dir / "relations_first.csv").open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            if row["관계"]:
                name = NOT_IN_LIST if row["관계"] == "목록에 없음" else row["관계"]
                a, name, b = merged(row["A"], name, row["B"])
                out.setdefault(row["구간"], []).append(
                    {"a": a, "relation": name, "b": b, "factuality": row["사실성"]}
                )
    return out


def own_entities(round_no: int, label: str) -> dict[str, dict[str, dict]]:
    saved = json.loads((HERE / "entity_step" / f"pilot{round_no}-{label}.json").read_text("utf-8"))
    return {
        name: {f"E{i}": e for i, e in enumerate(entities, 1)}
        for name, entities in saved["passages"].items()
    }


def to_gold_ids(given: dict[str, dict], wanted: dict[str, dict]) -> dict[str, str]:
    """Map the given entity numbers to reference numbers by surface: same text first, then containment."""
    mapping: dict[str, str] = {}
    free = dict(wanted)
    for test in (lambda a, b: bool(a & b), overlaps):
        for number, entity in given.items():
            if number in mapping:
                continue
            mine = {norm(s) for s in entity["surfaces"]}
            hit = next(
                (g for g, w in free.items() if test(mine, {norm(s) for s in w["surfaces"]})), None
            )
            if hit is not None:
                mapping[number] = hit
                del free[hit]
    return mapping


def score(found: list[dict], wanted: list[dict], mapping: dict[str, str]) -> dict:
    counts: dict = {"found": 0, "wanted": len(wanted), "pair": 0, "name": 0, "strict": 0, "fact": 0}
    confused: dict[str, int] = {}
    left = list(wanted)
    seen = set()
    for r in found:
        r_a, relation, r_b = merged(r["a"], r["relation"], r["b"])
        key = (r_a, relation, r_b)
        if r_a == r_b or key in seen:
            continue
        seen.add(key)
        counts["found"] += 1
        a, b = mapping.get(r_a), mapping.get(r_b)
        if a is None or b is None:
            continue
        same_pair = [w for w in left if {w["a"], w["b"]} == {a, b}]
        if not same_pair:
            continue
        same_name = [w for w in same_pair if w["relation"] == relation]
        strict = [w for w in same_name if w["a"] == a]
        hit = (strict or same_name or same_pair)[0]
        left.remove(hit)
        counts["pair"] += 1
        counts["name"] += bool(same_name)
        counts["strict"] += bool(strict)
        counts["fact"] += bool(strict) and FACTUALITY[r["factuality"]] == hit["factuality"]
        if not same_name:
            pair = f"{hit['relation']} > {relation}"
            confused[pair] = confused.get(pair, 0) + 1
    counts["confused"] = confused
    return counts


def report(label: str, rows: dict[str, dict]) -> dict[str, dict]:
    print(label)
    scores = {}
    for name, members in groups(list(rows)).items():
        t = {
            k: sum(rows[p][k] for p in members)
            for k in next(iter(rows.values()))
            if k != "confused"
        }
        fact = f"{t['fact']}/{t['strict']}"
        print(
            f"  {name}: 정답 {t['wanted']}줄, 모델 {t['found']}줄 | "
            f"엔티티 쌍 {prf(t['pair'], t['found'], t['wanted'])} | "
            f"쌍과 관계 이름 {prf(t['name'], t['found'], t['wanted'])} | "
            f"쌍, 이름, 방향 {prf(t['strict'], t['found'], t['wanted'])} | 사실성 일치 {fact}"
        )
        scores[name] = {
            "counts": t,
            "main": history.prf(t["strict"], t["found"], t["wanted"]),
            "pair": history.prf(t["pair"], t["found"], t["wanted"]),
            "name": history.prf(t["name"], t["found"], t["wanted"]),
        }
    confused: dict[str, int] = {}
    for row in rows.values():
        for pair, n in row["confused"].items():
            confused[pair] = confused.get(pair, 0) + n
    scores["전체"]["confused"] = dict(sorted(confused.items(), key=lambda kv: -kv[1]))
    return scores


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--label", required=True, help="결과 파일 이름으로 쓸 모델 이름")
    parser.add_argument("--entities", choices=["gold", "own"], required=True)
    parser.add_argument(
        "--passes",
        type=int,
        choices=[1, 2],
        default=2,
        help="2: 쌍을 먼저 고르고 이름을 따로 고른다(기록 이름에 -2pass가 붙는다). 1: 한 번에 고른다",
    )
    parser.add_argument("--base-url", default="http://127.0.0.1:8080/v1")
    parser.add_argument("--score-only", action="store_true", help="저장된 결과를 다시 채점한다")
    parser.add_argument("--note", default="", help="기록에 남길 한 줄 설명")
    parser.add_argument("--no-record", action="store_true", help="기록 파일에 남기지 않는다")
    args = parser.parse_args()

    round_dir = GOLD / f"pilot{args.round}"
    wanted_entities = gold_entities(round_dir)
    given = wanted_entities if args.entities == "gold" else own_entities(args.round, args.label)
    label = f"{args.label}-2pass" if args.passes == 2 else args.label
    out_path = OUT / f"pilot{args.round}-{label}-{args.entities}.json"
    if args.score_only:
        saved = json.loads(out_path.read_text(encoding="utf-8"))
    else:
        client = LlamaServerClient(base_url=args.base_url)
        config = typed.TypedConfig(relation_passes=args.passes)
        saved = {
            "label": label,
            "entities": args.entities,
            "prompt": config.fingerprint(),
            "passages": {},
            "truncated": [],
        }
        started = time.time()
        for name, text in numbered(round_dir).items():
            entities = {
                number: typed.FoundEntity(surfaces=e["surfaces"], kind=e["kind"])
                for number, e in given.get(name, {}).items()
            }
            try:
                found, warnings = typed.find_relations(client, text, entities, config)
            except LlmError:
                found, warnings = [], ["cut off"]
            saved["passages"][name] = [r.model_dump() for r in found]
            if any("cut off" in w for w in warnings):
                saved["truncated"].append(name)
        saved["seconds"] = round(time.time() - started, 1)
        OUT.mkdir(exist_ok=True)
        out_path.write_text(json.dumps(saved, ensure_ascii=False, indent=1), encoding="utf-8")

    wanted = gold_relations(round_dir)
    rows = {}
    for name in passages(round_dir):
        entities = given.get(name, {})
        if args.entities == "gold":
            mapping = {number: number for number in entities}
        else:
            mapping = to_gold_ids(entities, wanted_entities.get(name, {}))
        rows[name] = score(saved["passages"].get(name, []), wanted.get(name, []), mapping)
    cut = f", 응답이 끊긴 구간 {' '.join(saved['truncated'])}" if saved.get("truncated") else ""
    scores = report(f"{label}, 엔티티 {args.entities} ({saved.get('seconds', '?')}초{cut})", rows)
    if not args.no_record:
        history.record(
            {
                "step": "관계(정답 엔티티)"
                if args.entities == "gold"
                else "관계(직접 찾은 엔티티)",
                "label": label,
                "round": args.round,
                "prompt": saved.get("prompt", "38개"),
                "reference": history.sha(
                    round_dir / "relations_first.csv", round_dir / "entities_first.csv", str(MERGED)
                ),
                "seconds": saved.get("seconds"),
                "truncated": saved.get("truncated", []),
                "note": args.note,
                "scores": scores,
            }
        )


if __name__ == "__main__":
    main()
