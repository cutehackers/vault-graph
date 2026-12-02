"""Write the instructions and passages of one step to a text file, for a model that
llama-server cannot serve (for example a remote model).

The file holds the same system prompt and the same passages the local models get.
Save the model's answer in the shape the step scripts store and score it with --score-only.

Usage: python eval/experiments/export_inputs.py --round 3 --step entities --out DIR
       python eval/experiments/export_inputs.py --round 3 --step relations-gold --out DIR
       python eval/experiments/export_inputs.py --round 3 --step relations-own --label claude --out DIR
"""

from __future__ import annotations

import argparse
from pathlib import Path

import entity_step
import relation_step


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument(
        "--step", choices=["entities", "relations-gold", "relations-own"], required=True
    )
    parser.add_argument("--label", help="relations-own에서 엔티티를 읽을 모델 이름")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    round_dir = entity_step.GOLD / f"pilot{args.round}"
    if args.step == "entities":
        body = [entity_step.SYSTEM, "", "Allowed kind values: " + ", ".join(entity_step.KINDS), ""]
        for name, text in entity_step.passages(round_dir).items():
            body += [f"=== {name} ===", text, ""]
    else:
        if args.step == "relations-gold":
            given = relation_step.gold_entities(round_dir)
        else:
            if not args.label:
                parser.error("relations-own에는 --label이 필요하다")
            given = relation_step.own_entities(args.round, args.label)
        allowed = ", ".join(relation_step.FACTUALITY)
        body = [relation_step.SYSTEM, "", f"Allowed factuality values: {allowed}", ""]
        for name, text in relation_step.numbered(round_dir).items():
            listing = "\n".join(
                f"{number}: {' / '.join(e['surfaces'])} ({e['kind']})"
                for number, e in given.get(name, {}).items()
            )
            body += [f"=== {name} ===", "Passage:", text, "", "Entities:", listing, ""]
    args.out.mkdir(parents=True, exist_ok=True)
    path = args.out / f"pilot{args.round}-{args.step}-input.md"
    path.write_text("\n".join(body), encoding="utf-8")
    print(path)


if __name__ == "__main__":
    main()
