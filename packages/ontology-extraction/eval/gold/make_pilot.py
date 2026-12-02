"""시험 판정용 구간을 연습용 문서에서 고르고 빈 표를 만든다.

구간은 고정된 난수로 고른다. 지침에 문장이 실린 문서와 앞선 회차에서 쓴 문서는
되도록 쓰지 않는다. 남은 문서가 없는 묶음에서는 그 문서를 다시 쓰되, 지침이나
앞선 회차의 구간에 실린 문장이 들어 있는 구간은 고르지 않는다.
최종 시험용 문서는 읽지 않는다.

    python eval/gold/make_pilot.py --round 3 --per-stratum 2

1회 자료는 이 규칙을 고치기 전에 만들었다. 다시 만들면 다른 구간이 나온다.
이미 만든 회차는 덮어쓰지 않는다.
"""

from __future__ import annotations

import argparse
import csv
import json
import random
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MANIFEST = HERE.parent / "corpus" / "manifest.jsonl"
CORPUS = Path.home() / "llm" / "corpus" / "ontology-extraction"
GUIDELINE = HERE / "guideline.md"

# 지침에 문장이 실린 문서.
GUIDELINE_DOCS = {
    "ko/korea-kr/148969347.md",
    "ko/wikipedia/길드.md",
    "ko/wikipedia/인수-합병.md",
    "ko/wikipedia/화학-혁명.md",
    "ko/mdn/web-svg-tutorials-svg_from_scratch-basic_shapes-index.md",
    "en/wikipedia/TED-spread.md",
    "en/wikipedia/Distributive-shock.md",
    "en/wikipedia/Dave-Gregory-cricketer.md",
    "en/kubernetes/policy-resource-quotas.md",
    "en/federal-register/2025-06394.md",
    "ko/korea-kr/148961193.md",
    "ko/kubernetes/windows-user-guide.md",
    "en/wikipedia/Operational-availability.md",
    "en/wikivoyage/Nuweiba.md",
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
MIN_OVERLAP_CHARS = 20
MIN_SENTENCES = 3
MIN_SENTENCE_CHARS = 12
# "린든 B. 존슨", "U.S. Coast Guard"처럼 대문자 한 글자 뒤의 마침표에서는 나누지 않는다.
# "Dr. Shishkebab"처럼 흔한 줄임말 뒤에서도 나누지 않는다.
SENTENCE_END = re.compile(
    r"(?<![\s.][A-Z]\.)(?<!\bDr\.)(?<!\bMr\.)(?<!\bMs\.)(?<!\bSt\.)(?<!\bNo\.)(?<!\bvs\.)(?<!Mrs\.)(?<=[.!?。])\s+"
)
SOURCE_LINE = re.compile(r"^출처: `(.+)`$", re.MULTILINE)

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

    이어진 본문 문단의 문장을 차례로 모아 길이가 차면 구간 하나로 끊는다.
    한 문장이 한 문단인 문서와 문단 하나가 아주 긴 문서를 같은 방식으로 다룬다.
    """
    text = re.sub(r"```.*?```", "\n\n#\n\n", text, flags=re.DOTALL)
    out, buffer = [], []
    for block in re.split(r"\n\s*\n", text):
        block = block.strip()
        # 수식이 든 문단은 문장이 아니므로 뺀다.
        if not block or "=" in block or block.startswith(("#", "|", ">", "-", "*", "{", "◆")):
            buffer = []
            continue
        # 문장 중간에서 줄을 바꾼 문서가 있어서 문단 안의 줄바꿈은 편다.
        for sentence in sentences(" ".join(block.split())):
            buffer.append(sentence)
            length = sum(len(s) + 1 for s in buffer)
            if length < MIN_CHARS:
                continue
            if length <= MAX_CHARS and len(buffer) >= MIN_SENTENCES:
                out.append("\n".join(buffer))
            buffer = []
    return out


def sentences(block: str) -> list[str]:
    parts = []
    for line in block.splitlines():
        parts.extend(s.strip() for s in SENTENCE_END.split(line) if s.strip())
    return parts


def earlier_rounds(round_no: int) -> tuple[set[str], str]:
    """앞선 회차에서 쓴 문서와, 지침과 앞선 구간에 실린 글."""
    docs, shown = set(), GUIDELINE.read_text(encoding="utf-8")
    for earlier in range(1, round_no):
        path = HERE / f"pilot{earlier}" / "passages.md"
        if path.exists():
            text = path.read_text(encoding="utf-8")
            docs.update(SOURCE_LINE.findall(text))
            shown += text
    return docs, shown


def is_fresh(block: str, shown: str) -> bool:
    """구간의 어느 문장도 지침이나 앞선 구간에 실리지 않았고, 조각난 문장이 없다."""
    parts = sentences(block)
    # "III."처럼 제목 조각이 섞인 구간은 쓰지 않는다.
    if any(len(s) < MIN_SENTENCE_CHARS for s in parts):
        return False
    return not any(len(s) >= MIN_OVERLAP_CHARS and s in shown for s in parts)


def pick(round_no: int, per_stratum: int) -> list[dict]:
    docs = [json.loads(line) for line in MANIFEST.read_text(encoding="utf-8").splitlines()]
    docs = [d for d in docs if d["split"] == "tune"]
    pilot_docs, shown = earlier_rounds(round_no)
    used_docs = pilot_docs | GUIDELINE_DOCS
    rng = random.Random(20261202 + round_no)
    chosen = []
    for lang, sources in STRATA:
        pool = [d for d in docs if d["lang"] == lang and d["source"] in sources]
        rng.shuffle(pool)
        # 아직 쓰지 않은 문서, 앞선 회차에서 쓴 문서, 지침에 실린 문서 순으로 본다.
        pool.sort(key=lambda d: (d["path"] in GUIDELINE_DOCS) * 2 + (d["path"] in pilot_docs))
        fresh = {}
        for doc in pool:
            text = (CORPUS / doc["path"]).read_text(encoding="utf-8")
            blocks = [b for b in paragraphs(text) if is_fresh(b, shown)]
            rng.shuffle(blocks)
            if blocks:
                fresh[doc["path"]] = blocks
        # 문서마다 구간 하나씩 뽑는다. 문서가 모자라면 같은 문서에서 다른 구간을 더 뽑는다.
        # 지침에 문장이 실린 문서는 다른 문서의 구간이 다 떨어졌을 때만 쓴다.
        picked = []
        for tier in (False, True):
            group = {p: b for p, b in fresh.items() if (p in GUIDELINE_DOCS) == tier}
            while len(picked) < per_stratum and any(group.values()):
                for path, blocks in group.items():
                    if blocks and len(picked) < per_stratum:
                        picked.append(
                            {
                                "path": path,
                                "lang": lang,
                                "text": blocks.pop(),
                                "reused": path in used_docs,
                            }
                        )
        chosen += picked
    return chosen


def write(round_no: int, chosen: list[dict]) -> Path:
    out = HERE / f"pilot{round_no}"
    if (out / "passages.md").exists():
        sys.exit(f"{out} 은 이미 있다. 덮어쓰지 않는다.")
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
    parser.add_argument("--round", type=int, required=True)
    parser.add_argument("--per-stratum", type=int, default=1, help="묶음마다 뽑을 구간 수")
    args = parser.parse_args()
    chosen = pick(args.round, args.per_stratum)
    out = write(args.round, chosen)
    print(out, len(chosen))
    for item in chosen:
        print(item["path"], "다시 쓴 문서" if item["reused"] else "새 문서")


if __name__ == "__main__":
    main()
