"""Count wrong relationships in the judged samples of this folder.

Usage: python eval/unseen/summary.py
"""

from __future__ import annotations

import json
from pathlib import Path

RIGHT = {"true_stated", "true_implied"}
GROUPS = (
    ("accepted (passed every check and the confirm question)", lambda r: r["accepted"]),
    ("passed the other checks (accepted with --no-confirm)", lambda r: r["passed_other_checks"]),
    (
        "passed the other checks, failed the confirm question",
        lambda r: r["passed_other_checks"] and not r["accepted"],
    ),
    ("failed another check", lambda r: not r["passed_other_checks"]),
)


def main() -> None:
    here = Path(__file__).parent
    batches = sorted(p for p in here.iterdir() if p.is_dir())
    for label, files in [(b.name, sorted(b.glob("*.json"))) for b in batches] + [
        ("all", sorted(here.glob("*/*.json")))
    ]:
        rows = [
            r for f in files for r in json.loads(f.read_text(encoding="utf-8"))["relationships"]
        ]
        print(f"{label}: {len(files)} documents, {len(rows)} judged")
        for name, pick in GROUPS:
            chosen = [r for r in rows if pick(r)]
            wrong = sum(r["verdict"] not in RIGHT for r in chosen)
            share = 100 * wrong / len(chosen) if chosen else 0.0
            print(f"  {name}: {len(chosen)}, {wrong} wrong ({share:.1f}%)")


if __name__ == "__main__":
    main()
