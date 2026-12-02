"""Experiment: find entities with GLiNER, then trim Korean particles with Kiwi.

GLiNER marks spans word by word, so a Korean span keeps its particle ("국세청은").
Kiwi reads the passage and cuts the particle off the end of each span ("국세청").
Both the raw spans and the trimmed spans are saved in the shape entity_step.py scores.

Needs extra packages:
    uv run --with gliner --with kiwipiepy --with sentencepiece --with protobuf --with tiktoken \\
        python eval/experiments/gliner_entities.py --round 3 --threshold 0.5
Then score: python eval/experiments/entity_step.py --round 3 --label gliner-multi-t0.5+kiwi --score-only
"""

from __future__ import annotations

import argparse
import json
import time

import history
from entity_step import GOLD, OUT, passages

from ontology_extraction.boundary import trim_span
from ontology_extraction.typed import GLINER_LABELS

MODEL = "urchade/gliner_multi-v2.1"
LABELS = GLINER_LABELS


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--threshold", type=float, nargs="+", default=[0.3, 0.5, 0.7])
    args = parser.parse_args()

    from gliner import GLiNER

    model = GLiNER.from_pretrained(MODEL)
    texts = passages(GOLD / f"pilot{args.round}")
    OUT.mkdir(exist_ok=True)
    for threshold in args.threshold:
        started = time.time()
        raw, trimmed = {}, {}
        for name, text in texts.items():
            spans = model.predict_entities(text, list(LABELS), threshold=threshold)
            raw[name] = [{"surfaces": [s["text"]], "kind": LABELS[s["label"]]} for s in spans]
            trimmed[name] = []
            for s in spans:
                start, end = trim_span(text, s["start"], s["end"])
                trimmed[name].append({"surfaces": [text[start:end]], "kind": LABELS[s["label"]]})
        seconds = round(time.time() - started, 1)
        prompt = history.sha(MODEL, str(LABELS), str(threshold))
        for suffix, found in (("", raw), ("+kiwi", trimmed)):
            label = f"gliner-multi-t{threshold}{suffix}"
            saved = {"label": label, "prompt": prompt, "seconds": seconds, "passages": found}
            path = OUT / f"pilot{args.round}-{label}.json"
            path.write_text(json.dumps(saved, ensure_ascii=False, indent=1), encoding="utf-8")
            print(path.name, sum(len(v) for v in found.values()))


if __name__ == "__main__":
    main()
