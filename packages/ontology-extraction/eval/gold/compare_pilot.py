"""시험 판정의 첫 번째 표와 두 번째 표를 항목별로 맞춰 본다.

엔티티는 구간과 표기로 맞춘다. 관계는 번호를 표기로 바꾼 뒤 구간과 엔티티 쌍으로 맞춘다.

    python eval/gold/compare_pilot.py --round 2
"""

from __future__ import annotations

import argparse
import csv
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
NOT_IN_LIST = "목록에 없음"


def rows(path: Path) -> list[dict]:
    with path.open(encoding="utf-8-sig", newline="") as f:
        return [r for r in csv.DictReader(f) if any(r.values())]


def entities(path: Path) -> tuple[dict, dict]:
    """(구간, 표기) -> 종류 와 (구간, 번호) -> 표기."""
    kinds, names = {}, {}
    for r in rows(path):
        key = (r["구간"], r["표기"].strip())
        kinds[key] = r["종류"]
        names[(r["구간"], r["번호"])] = r["표기"].strip()
    return kinds, names


def relations(path: Path, names: dict) -> dict:
    """(구간, 엔티티 쌍) -> 관계 줄. 번호가 아니라 표기로 적힌 줄도 받는다."""
    out = {}
    for r in rows(path):
        a = names.get((r["구간"], r["A"]), r["A"])
        b = names.get((r["구간"], r["B"]), r["B"])
        out[(r["구간"], frozenset((a, b)))] = {**r, "A": a, "B": b}
    return out


def share(same: int, total: int) -> str:
    return f"{same}/{total} ({same / total:.0%})" if total else "0/0"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, required=True)
    out = HERE / f"pilot{parser.parse_args().round}"

    kinds1, names1 = entities(out / "entities_first.csv")
    kinds2, names2 = entities(out / "entities_second.csv")
    both = kinds1.keys() & kinds2.keys()
    print("엔티티")
    print(f"  첫 번째 {len(kinds1)}개, 두 번째 {len(kinds2)}개, 둘 다 {len(both)}개")
    print(f"  표기 일치 F1: {2 * len(both) / (len(kinds1) + len(kinds2)):.2f}")
    print(
        f"  둘 다 적은 엔티티의 종류 일치: {share(sum(kinds1[k] == kinds2[k] for k in both), len(both))}"
    )
    for label, only in (
        ("첫 번째에만", kinds1.keys() - both),
        ("두 번째에만", kinds2.keys() - both),
    ):
        for passage, name in sorted(only):
            print(f"  {label}: {passage} {name}")

    rel1 = relations(out / "relations_first.csv", names1)
    rel2 = relations(out / "relations_second.csv", names2)
    pairs = rel1.keys() & rel2.keys()
    print("관계")
    print(f"  첫 번째 {len(rel1)}줄, 두 번째 {len(rel2)}줄, 같은 엔티티 쌍 {len(pairs)}줄")
    print(f"  엔티티 쌍 일치 F1: {2 * len(pairs) / (len(rel1) + len(rel2)):.2f}")
    for field in ("관계", "A", "근거 종류", "사실성", "확신"):
        same = sum(rel1[k][field] == rel2[k][field] for k in pairs)
        name = "방향" if field == "A" else field
        print(f"  같은 쌍의 {name} 일치: {share(same, len(pairs))}")
    for label, mine, other in (("첫 번째에만", rel1, rel2), ("두 번째에만", rel2, rel1)):
        for key in sorted(mine.keys() - other.keys(), key=lambda k: (k[0], sorted(k[1]))):
            r = mine[key]
            print(f"  {label}: {key[0]} {r['A']} {r['관계']} {r['B']}")
    for key in sorted(pairs, key=lambda k: (k[0], sorted(k[1]))):
        if rel1[key]["관계"] != rel2[key]["관계"]:
            r1, r2 = rel1[key], rel2[key]
            print(f"  관계가 다름: {key[0]} {r1['A']} {r1['관계']} → {r2['관계']} {r1['B']}")

    print("관계별 줄 수 (첫 번째, 두 번째)")
    count1 = Counter(r["관계"] for r in rel1.values())
    count2 = Counter(r["관계"] for r in rel2.values())
    for name in sorted(count1.keys() | count2.keys(), key=lambda n: -(count1[n] + count2[n])):
        print(f"  {name}: {count1[name]}, {count2[name]}")
    total = len(rel1) + len(rel2)
    print(f"  {NOT_IN_LIST}: {share(count1[NOT_IN_LIST] + count2[NOT_IN_LIST], total)}")


if __name__ == "__main__":
    main()
