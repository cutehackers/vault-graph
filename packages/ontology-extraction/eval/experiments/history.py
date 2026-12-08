"""Keep every measurement in one file and show the latest score of each extractor.

entity_step.py and relation_step.py append one line per scoring run to
eval/results/history.jsonl. A line records when it ran, on which commit, which step,
which model, which pilot round, the hashes of the prompt and of the reference tables,
and the counts and P/R/F1 for all, Korean, and English passages.

Usage: python eval/experiments/history.py [--all]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from datetime import datetime
from pathlib import Path

PKG = Path(__file__).resolve().parents[2]
HISTORY = PKG / "eval" / "results" / "history.jsonl"


def prf(hit: int, found: int, wanted: int) -> dict[str, float]:
    p = hit / found if found else 0.0
    r = hit / wanted if wanted else 0.0
    f = 2 * p * r / (p + r) if p + r else 0.0
    return {"p": round(p, 3), "r": round(r, 3), "f1": round(f, 3)}


def sha(*parts: str | Path) -> str:
    """Short hash of texts and files, to tell which prompt and reference a score belongs to."""
    digest = hashlib.sha256()
    for part in parts:
        digest.update(part.read_bytes() if isinstance(part, Path) else part.encode("utf-8"))
    return digest.hexdigest()[:10]


def commit() -> str:
    def git(*args: str) -> str:
        return subprocess.run(
            ["git", *args], cwd=PKG, capture_output=True, text=True, check=False
        ).stdout.strip()

    return git("rev-parse", "--short", "HEAD") + ("+" if git("status", "--porcelain") else "")


def record(row: dict, path: Path = HISTORY) -> None:
    path.parent.mkdir(exist_ok=True)
    row = {
        "time": datetime.now().astimezone().isoformat(timespec="seconds"),
        "commit": commit(),
        **row,
    }
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")


def rows() -> list[dict]:
    if not HISTORY.exists():
        return []
    return [json.loads(line) for line in HISTORY.read_text(encoding="utf-8").splitlines() if line]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--all", action="store_true", help="같은 조건의 예전 기록도 모두 보여 준다")
    args = parser.parse_args()
    shown = rows()
    if not args.all:
        latest = {}
        for row in shown:
            latest[(row["step"], row["label"], row["round"], row["prompt"], row["reference"])] = row
        shown = list(latest.values())
    shown.sort(key=lambda r: (r["step"], r["reference"], -r["scores"]["전체"]["main"]["f1"]))
    print("| 날짜 | 단계 | 모델 | 회차 | 지시문 | 정답 | 전체 F1 | 한국어 F1 | 영어 F1 | 비고 |")
    print("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    for row in shown:
        f1 = [f"{row['scores'][g]['main']['f1']:.2f}" for g in ("전체", "한국어 구간", "영어 구간")]
        print(
            f"| {row['time'][:16]} | {row['step']} | {row['label']} | {row['round']} | {row['prompt']} | "
            f"{row['reference']} | {' | '.join(f1)} | {row.get('note', '')} |"
        )


if __name__ == "__main__":
    main()
