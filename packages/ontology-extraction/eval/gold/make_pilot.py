"""시험 판정용 구간을 연습용 문서에서 고르고 빈 표를 만든다.

구간은 고정된 난수로 고른다. 지침의 예와 초안 점검에 쓴 문서는 뺀다.
최종 시험용 문서는 읽지 않는다.

    python eval/gold/make_pilot.py --round 1
"""

from __future__ import annotations

import argparse
import csv
import json
import random
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
MANIFEST = HERE.parent / "corpus" / "manifest.jsonl"
CORPUS = Path.home() / "llm" / "corpus" / "ontology-extraction"

# 지침의 예와 초안 점검에서 이미 읽은 문서. 시험 판정에는 쓰지 않는다.
SEEN = {
    "ko/korea-kr/148969347.md",
    "ko/wikipedia/길드.md",
    "ko/wikipedia/인수-합병.md",
    "ko/wikipedia/화학-혁명.md",
    "ko/wikipedia/사이버스토킹.md",
    "ko/kubernetes/windows-user-guide.md",
    "ko/kubernetes/cluster-administration-manage-deployment.md",
    "ko/mdn/web-svg-tutorials-svg_from_scratch-basic_shapes-index.md",
    "en/wikipedia/TED-spread.md",
    "en/wikipedia/Distributive-shock.md",
    "en/wikipedia/Dave-Gregory-cricketer.md",
    "en/wikipedia/Operational-availability.md",
    "en/kubernetes/policy-resource-quotas.md",
    "en/federal-register/2025-06394.md",
}

# 구간 하나씩 뽑을 묶음: (언어, 출처들)
STRATA = [
    ("ko", {"korea-kr"}),
    ("ko", {"wikipedia", "wikibooks"}),
    ("ko", {"mdn", "kubernetes"}),
    ("en", {"wikipedia"}),
    ("en", {"mdn", "kubernetes"}),
    ("en", {"wikibooks", "wikivoyage", "federal-register"}),
]

MIN_CHARS, MAX_CHARS = 250, 600
# "린든 B. 존슨"처럼 대문자 한 글자 뒤의 마침표에서는 나누지 않는다.
SENTENCE_END = re.compile(r"(?<!\s[A-Z]\.)(?<=[.!?。])\s+")

ENTITY_COLUMNS = ["구간", "번호", "표기", "종류", "확신"]
RELATION_COLUMNS = [
    "구간",
    "A",
    "관계",
    "B",
    "근거 문장 번호",
    "근거 종류",
    "사실성",
    "시점",
    "확신",
    "메모",
]


def paragraphs(text: str) -> list[str]:
    """코드, 표, 제목, 목록을 뺀 본문 구간.

    한 문장이 한 문단인 문서가 있어서, 이어진 본문 문단을 길이가 찰 때까지 붙인다.
    """
    text = re.sub(r"```.*?```", "\n\n#\n\n", text, flags=re.DOTALL)
    out, buffer = [], []
    for block in re.split(r"\n\s*\n", text):
        block = block.strip()
        if not block or block.startswith(("#", "=", "|", ">", "-", "*", "{", "◆")):
            buffer = []
            continue
        buffer.append(block)
        joined = "\n".join(buffer)
        if len(joined) < MIN_CHARS:
            continue
        if len(joined) <= MAX_CHARS and len(sentences(joined)) >= 3:
            out.append(joined)
        buffer = []
    return out


def sentences(block: str) -> list[str]:
    parts = []
    for line in block.splitlines():
        parts.extend(s.strip() for s in SENTENCE_END.split(line) if s.strip())
    return parts


def pick(seed: int) -> list[dict]:
    docs = [json.loads(line) for line in MANIFEST.read_text(encoding="utf-8").splitlines()]
    docs = [d for d in docs if d["split"] == "tune" and d["path"] not in SEEN]
    rng = random.Random(seed)
    chosen = []
    for lang, sources in STRATA:
        pool = [d for d in docs if d["lang"] == lang and d["source"] in sources]
        rng.shuffle(pool)
        for doc in pool:
            blocks = paragraphs((CORPUS / doc["path"]).read_text(encoding="utf-8"))
            if blocks:
                chosen.append({"path": doc["path"], "lang": lang, "text": rng.choice(blocks)})
                break
    return chosen


def write(round_no: int, chosen: list[dict]) -> Path:
    out = HERE / f"pilot{round_no}"
    out.mkdir(exist_ok=True)
    lines = [f"# 시험 판정 {round_no}회: 구간", ""]
    for i, item in enumerate(chosen, 1):
        lines += [f"## P{i}", "", f"출처: `{item['path']}`", ""]
        lines += [f"- S{n}. {s}" for n, s in enumerate(sentences(item["text"]), 1)]
        lines.append("")
    (out / "passages.md").write_text("\n".join(lines), encoding="utf-8")
    for name, columns in (("entities", ENTITY_COLUMNS), ("relations", RELATION_COLUMNS)):
        for turn in ("first", "second"):
            with (out / f"{name}_{turn}.csv").open("w", encoding="utf-8-sig", newline="") as f:
                csv.writer(f).writerow(columns)
    return out


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--round", type=int, default=1)
    args = parser.parse_args()
    chosen = pick(seed=20261202 + args.round)
    out = write(args.round, chosen)
    print(out, len(chosen))


if __name__ == "__main__":
    main()
