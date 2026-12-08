"""Experiment: how well does a local model find entities when that is all it is asked to do?

Each passage of a pilot round is sent alone to llama-server. The model returns entity
surfaces and kinds. They are compared with the first-pass tables of that round.
The reference tables were drafted by a language model and reviewed by a person, and were
not audited, so the scores show differences between extractors, not absolute quality.

Usage: python eval/experiments/entity_step.py --round 3 --label qwen3.5-27b
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import time
from pathlib import Path

import history

from ontology_extraction import typed
from ontology_extraction.llm import LlamaServerClient

PKG = Path(__file__).resolve().parents[2]
GOLD = PKG / "eval" / "gold"
OUT = Path(__file__).resolve().parent / "entity_step"

# The prompt, the kinds, and the entity stage are the ones the typed pipeline uses.
SYSTEM = typed.ENTITY_SYSTEM
KINDS = typed.KINDS


def norm(surface: str) -> str:
    """Compare without markdown marks, case, or spacing differences."""
    return " ".join(re.sub(r"[`*]", "", surface).split()).casefold()


def passages(round_dir: Path) -> dict[str, str]:
    text = (round_dir / "passages.md").read_text(encoding="utf-8")
    out = {}
    for name, body in re.findall(r"^## (P\d+)\n(.*?)(?=^## |\Z)", text, re.DOTALL | re.MULTILINE):
        out[name] = " ".join(re.findall(r"^- S\d+\. (.*)$", body, re.MULTILINE))
    return out


def gold(round_dir: Path) -> dict[str, list[dict]]:
    out: dict[str, list[dict]] = {}
    with (round_dir / "entities_first.csv").open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            if not row["표기"]:
                continue
            surfaces = {norm(s) for s in row["표기"].split("/") if s.strip()}
            out.setdefault(row["구간"], []).append({"surfaces": surfaces, "kind": row["종류"]})
    return out


def overlaps(a: set[str], b: set[str]) -> bool:
    """One surface contains the other."""
    return any(x in y or y in x for x in a for y in b)


def score(found: list[dict], wanted: list[dict]) -> dict[str, int]:
    """Match each found entity to at most one reference entity."""
    counts = {"found": len(found), "wanted": len(wanted), "exact": 0, "kind": 0, "loose": 0}
    left = list(wanted)
    rest = []
    for entity in found:
        hit = next((w for w in left if entity["surfaces"] & w["surfaces"]), None)
        if hit is None:
            rest.append(entity)
            continue
        left.remove(hit)
        counts["exact"] += 1
        counts["kind"] += entity["kind"] == hit["kind"]
    counts["loose"] = counts["exact"]
    for entity in rest:
        hit = next((w for w in left if overlaps(entity["surfaces"], w["surfaces"])), None)
        if hit is not None:
            left.remove(hit)
            counts["loose"] += 1
    return counts


def prf(hit: int, found: int, wanted: int) -> str:
    p = hit / found if found else 0.0
    r = hit / wanted if wanted else 0.0
    f = 2 * p * r / (p + r) if p + r else 0.0
    return f"P {p:.2f} R {r:.2f} F1 {f:.2f}"


def groups(names: list[str]) -> dict[str, list[str]]:
    """The first half of a round's passages is Korean, the second half English."""
    half = len(names) // 2
    return {
        "전체": names,
        "한국어 구간": [p for p in names if int(p[1:]) <= half],
        "영어 구간": [p for p in names if int(p[1:]) > half],
    }


def report(label: str, rows: dict[str, dict[str, int]]) -> dict[str, dict]:
    print(label)
    scores = {}
    for name, members in groups(list(rows)).items():
        total = {k: sum(rows[p][k] for p in members) for k in next(iter(rows.values()))}
        kind = f"{total['kind']}/{total['exact']}" if total["exact"] else "0/0"
        print(
            f"  {name}: 정답 {total['wanted']}개, 모델 {total['found']}개 | "
            f"표기가 같음 {prf(total['exact'], total['found'], total['wanted'])} | "
            f"한쪽이 다른 쪽을 포함해도 인정 {prf(total['loose'], total['found'], total['wanted'])} | "
            f"종류 일치 {kind}"
        )
        scores[name] = {
            "counts": total,
            "main": history.prf(total["exact"], total["found"], total["wanted"]),
            "loose": history.prf(total["loose"], total["found"], total["wanted"]),
        }
    return scores


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--label", required=True, help="결과 파일 이름으로 쓸 모델 이름")
    parser.add_argument("--base-url", default="http://127.0.0.1:8080/v1")
    parser.add_argument("--score-only", action="store_true", help="저장된 결과를 다시 채점한다")
    parser.add_argument("--finder", choices=["llm", "gliner"], default="llm")
    parser.add_argument("--trim", action="store_true", help="Kiwi로 표기 끝의 조사와 어미를 뗀다")
    parser.add_argument("--note", default="", help="기록에 남길 한 줄 설명")
    parser.add_argument("--no-record", action="store_true", help="기록 파일에 남기지 않는다")
    args = parser.parse_args()

    round_dir = GOLD / f"pilot{args.round}"
    out_path = OUT / f"pilot{args.round}-{args.label}.json"
    if args.score_only:
        saved = json.loads(out_path.read_text(encoding="utf-8"))
    else:
        client = LlamaServerClient(base_url=args.base_url)
        config = typed.TypedConfig(entity_finder=args.finder)
        saved = {"label": args.label, "prompt": config.fingerprint(), "passages": {}}
        started = time.time()
        for name, text in passages(round_dir).items():
            found = typed.find_entities(client, text, config)
            saved["passages"][name] = [e.model_dump() for e in found]
        saved["seconds"] = round(time.time() - started, 1)
        saved["completion_tokens"] = client.usage.completion_tokens
        OUT.mkdir(exist_ok=True)
        out_path.write_text(json.dumps(saved, ensure_ascii=False, indent=1), encoding="utf-8")

    wanted = gold(round_dir)
    rows = {}
    clean = norm
    if args.trim:
        from ontology_extraction.boundary import trim

        def clean(surface: str) -> str:
            return norm(trim(surface))

    for name, entities in saved["passages"].items():
        found = [
            {"surfaces": {clean(s) for s in e["surfaces"] if s.strip()}, "kind": e["kind"]}
            for e in entities
        ]
        rows[name] = score([e for e in found if e["surfaces"]], wanted.get(name, []))
    label = f"{args.label}+kiwi" if args.trim else args.label
    scores = report(f"{label} ({saved.get('seconds', '?')}초)", rows)
    if not args.no_record:
        history.record(
            {
                "step": "엔티티",
                "label": label,
                "round": args.round,
                "prompt": saved.get("prompt") or history.sha(SYSTEM),
                "reference": history.sha(round_dir / "entities_first.csv"),
                "seconds": saved.get("seconds"),
                "note": args.note,
                "scores": scores,
            }
        )


if __name__ == "__main__":
    main()
