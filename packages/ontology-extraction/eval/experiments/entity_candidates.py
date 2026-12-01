"""Experiment: how many judged entities can code alone find in the document text?

No model is called. Candidate terms are taken from the text by rules (repeated noun-like
phrases, headings, bold, definitions, "한국어(English)" pairs, backticks) and compared with
the entities that reviewers judged in eval/unseen and with the gold entities in eval/gold.

Usage: python eval/experiments/entity_candidates.py
"""

from __future__ import annotations

import json
import re
from collections import Counter
from pathlib import Path

PKG = Path(__file__).resolve().parents[2]
REPO = PKG.parents[1]

JOSA = sorted(
    [
        "으로부터",
        "에서부터",
        "에서는",
        "에서도",
        "에게서",
        "으로는",
        "으로도",
        "으로서",
        "으로써",
        "이라는",
        "이라고",
        "라는",
        "라고",
        "에서",
        "에게",
        "까지",
        "부터",
        "으로",
        "처럼",
        "보다",
        "마다",
        "이나",
        "이며",
        "이고",
        "이다",
        "입니다",
        "이란",
        "에는",
        "에도",
        "와는",
        "과는",
        "만을",
        "들이",
        "들은",
        "들을",
        "들의",
        "들",
        "란",
        "과",
        "와",
        "은",
        "는",
        "이",
        "가",
        "을",
        "를",
        "의",
        "에",
        "로",
        "도",
        "만",
        "나",
        "며",
    ],
    key=len,
    reverse=True,
)
VERB_END = re.compile(
    r"(다|한다|된다|했다|됐다|하고|하며|하면|해서|하여|하는|되는|있는|없는|같은|위한|대한|통한|따른|"
    r"위해|통해|대해|따라|하지|되지|않는|않고|한|된|할|될|있다|없다|이다|아니다|때문에|경우|때)$"
)
STOP = {
    "그",
    "이",
    "저",
    "및",
    "또는",
    "그리고",
    "등",
    "수",
    "것",
    "때",
    "중",
    "후",
    "전",
    "더",
    "각",
    "모든",
    "다른",
    "같은",
    "어떤",
    "여러",
    "한",
    "두",
    "세",
    "또",
    "즉",
    "단",
    "만약",
    "the",
    "a",
    "an",
    "of",
    "to",
    "in",
    "on",
    "for",
    "and",
    "or",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "by",
    "with",
    "as",
    "at",
    "from",
    "that",
    "this",
    "these",
    "those",
    "it",
    "its",
    "not",
    "no",
    "if",
    "then",
    "when",
    "which",
    "who",
    "what",
    "can",
    "may",
    "must",
    "should",
    "will",
    "would",
    "do",
    "does",
    "did",
    "has",
    "have",
    "had",
    "but",
    "so",
    "than",
    "each",
    "any",
    "all",
    "more",
    "most",
    "other",
    "such",
    "only",
    "also",
    "into",
    "over",
    "under",
    "between",
    "per",
    "via",
    "about",
    "after",
    "before",
}
SPLIT = re.compile(r"[.,;:!?()\[\]{}\"'“”‘’<>|=*#~…·→←↔+%]|--|—|\s-\s")
TOKEN_OK = re.compile(r"^[0-9A-Za-z가-힣][0-9A-Za-z가-힣_\-/.]*$")
CODE_LIKE = re.compile(
    r"[/\\]|\.(py|sh|md|json|ya?ml|toml|js|ts|sql|txt|lock)$|^--?\w|_\w|\(\)|^[A-Z_]{4,}$|\w\.\w+\("
)


def loose(text: str) -> str:
    return re.sub(r"[^0-9a-z가-힣]", "", text.lower())


def strip_josa(token: str) -> str:
    if not re.search(r"[가-힣]$", token):
        return token
    for josa in JOSA:
        if token.endswith(josa) and len(token) - len(josa) >= 2:
            return token[: -len(josa)]
    return token


def camel_words(name: str) -> str:
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", " ", name)


class Candidates:
    def __init__(self, text: str) -> None:
        self.code = {loose(m) for m in re.findall(r"`([^`\n]{1,80})`", text)}
        prose = re.sub(r"```.*?```", "\n", text, flags=re.DOTALL)
        self.strong: set[str] = set()  # found by structure: heading, bold, definition, pair
        self.pairs: list[tuple[str, str]] = []
        for match in re.finditer(r"^#{1,6}\s+(.+)$", prose, flags=re.MULTILINE):
            self._add_strong(match.group(1))
        for match in re.finditer(r"\*\*([^*\n]{2,60})\*\*", prose):
            self._add_strong(match.group(1))
        for match in re.finditer(
            r"([가-힣][가-힣 ]{1,30})\s?\(([A-Za-z][A-Za-z0-9 \-]{1,40})\)", prose
        ):
            ko, en = match.group(1).strip().split()[-3:], match.group(2).strip()
            self.pairs.append((" ".join(ko), en))
            for n in range(1, len(ko) + 1):
                self.strong.add(loose(" ".join(ko[-n:])))
            self.strong.add(loose(en))
        for match in re.finditer(
            r"([A-Za-z][A-Za-z0-9 \-]{1,40})\s?\(([가-힣][가-힣 ]{1,30})\)", prose
        ):
            self.pairs.append((match.group(2).strip(), match.group(1).strip()))
            self.strong.add(loose(match.group(1)))
            self.strong.add(loose(match.group(2)))
        for match in re.finditer(
            r"(?:^|[\n.]\s*)[-*]?\s*([^\n.,(]{2,40}?)(?:은|는|이란|란)\s[^\n]{3,80}?(?:이다|다)\.",
            prose,
        ):
            self._add_strong(match.group(1))
        for match in re.finditer(
            r"(?:^|[\n.]\s*)(?:An?|The)?\s?([A-Z][\w \-]{2,40}?) (?:is|are|means|refers to) (?:an?|the) ",
            prose,
        ):
            self._add_strong(match.group(1))
        self.count: Counter[str] = Counter()
        plain = prose.replace("`", " ")
        for segment in SPLIT.split(plain):
            run: list[str] = []
            for raw in segment.split() + [""]:
                token = raw.strip("-_/.")
                if (
                    not token
                    or not TOKEN_OK.match(token)
                    or token.lower() in STOP
                    or VERB_END.search(token)
                ):
                    stem = strip_josa(token) if token and TOKEN_OK.match(token) else ""
                    # a token that ends a noun phrase with a particle still closes the phrase
                    if (
                        stem
                        and stem != token
                        and stem.lower() not in STOP
                        and not VERB_END.search(stem)
                    ):
                        run.append(stem)
                    self._flush(run)
                    run = []
                    continue
                stem = strip_josa(token)
                run.append(stem)
                if stem != token:
                    self._flush(run)
                    run = []
        self.repeated = {phrase for phrase, n in self.count.items() if n >= 2}
        self.any = set(self.count)

    def _add_strong(self, phrase: str) -> None:
        words = [strip_josa(w) for w in re.sub(r"[`*_\[\]()#:]", " ", phrase).split()]
        for start in range(len(words)):
            for n in range(1, min(4, len(words) - start) + 1):
                key = loose(" ".join(words[start : start + n]))
                if len(key) >= 2:
                    self.strong.add(key)

    def _flush(self, run: list[str]) -> None:
        for start in range(len(run)):
            for n in range(1, min(4, len(run) - start) + 1):
                key = loose(" ".join(run[start : start + n]))
                if len(key) >= 2:
                    self.count[key] += 1

    def tier(self, forms: list[str]) -> str:
        keys = {loose(f) for f in forms} | {loose(strip_josa(f)) for f in forms}
        keys.discard("")
        if keys & self.strong:
            return "structure"
        if keys & self.repeated:
            return "repeated"
        if keys & self.any:
            return "once"
        if keys & self.code:
            return "code-only"
        return "missed"


def forms_of(name: str, terms: list[str]) -> list[str]:
    cleaned = [t.strip("`") for t in terms]
    return [*cleaned, name, camel_words(name)]


def code_like(terms: list[str], candidates: Candidates) -> bool:
    """Every surface form looks like code, or is only ever written inside backticks."""
    if not terms:
        return False
    for term in terms:
        bare = term.strip("`")
        in_code_only = loose(bare) in candidates.code and loose(bare) not in candidates.any
        if not (term.startswith("`") or CODE_LIKE.search(bare) or in_code_only):
            return False
    return True


def share(part: int, whole: int) -> str:
    return f"{part}/{whole} ({100 * part / whole:.1f}%)" if whole else "0/0"


def main() -> None:
    rows = []
    volumes = []
    pair_docs = pair_total = 0
    both = both_paired = 0
    for path in sorted((PKG / "eval/unseen").glob("*/*.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        text = (REPO / data["document"]).read_text(encoding="utf-8")
        cand = Candidates(text)
        volumes.append((len(text), len(cand.strong | cand.repeated), len(cand.any | cand.strong)))
        pair_total += len(cand.pairs)
        pair_docs += bool(cand.pairs)
        pair_keys = {(loose(k), loose(e)) for k, e in cand.pairs}
        for entity in data["entities"]:
            terms = entity["terms"]
            korean = any(re.search(r"[가-힣]", t) for t in terms)
            rows.append(
                {
                    "verdict": entity["verdict"],
                    "tier": cand.tier(forms_of(entity["name"], terms)),
                    "lang": "ko" if korean else "en",
                    "code": code_like(terms, cand),
                    "has_terms": bool(terms),
                }
            )
            ko_terms = [loose(t) for t in terms if re.search(r"[가-힣]", t)]
            en_terms = [loose(t) for t in terms if not re.search(r"[가-힣]", t)] + [
                loose(entity["name"])
            ]
            if ko_terms and len(en_terms) > 1:
                both += 1
                both_paired += any(
                    any(k.endswith(pk) or pk.endswith(k) for k in ko_terms) and pe in en_terms
                    for pk, pe in pair_keys
                )

    concept = [r for r in rows if r["verdict"] != "not_a_concept"]
    print(
        f"judged entities: {len(rows)} in 119 documents; concepts {len(concept)}, "
        f"not a concept {len(rows) - len(concept)}"
    )
    print("\nA. Where the text-only candidates find the judged concepts")
    for label, pick in (
        ("all", concept),
        ("Korean term", [r for r in concept if r["lang"] == "ko"]),
        ("no Korean term", [r for r in concept if r["lang"] == "en"]),
        ("has a surface term", [r for r in concept if r["has_terms"]]),
    ):
        tiers = Counter(r["tier"] for r in pick)
        strict = tiers["structure"] + tiers["repeated"]
        print(
            f"  {label}: structure or repeated {share(strict, len(pick))}; "
            f"plus seen once {share(strict + tiers['once'], len(pick))}; "
            f"code only {tiers['code-only']}; missed {tiers['missed']}"
        )
    chars = sum(v[0] for v in volumes)
    print("\nB. How many candidates that takes")
    print(
        f"  structure or repeated: {sum(v[1] for v in volumes)} candidates, "
        f"{1000 * sum(v[1] for v in volumes) / chars:.0f} per 1000 characters"
    )
    print(
        f"  every phrase: {sum(v[2] for v in volumes)} candidates, "
        f"{1000 * sum(v[2] for v in volumes) / chars:.0f} per 1000 characters"
    )
    print("\nC. Code-like filter (every surface form looks like code)")
    for verdict in ("not_a_concept", "correct", "wrong_definition", "duplicate"):
        pick = [r for r in rows if r["verdict"] == verdict]
        print(f"  flagged among {verdict}: {share(sum(r['code'] for r in pick), len(pick))}")
    print("\nD. Korean(English) pairs written in the text")
    print(f"  pairs found: {pair_total} in {pair_docs} of {len(volumes)} documents")
    print(
        f"  judged entities with both a Korean and a Latin form: {both}; "
        f"joined by a written pair: {share(both_paired, both)}"
    )

    print("\nE. Gold entities (eval/gold), required only")
    for path in sorted((PKG / "eval/gold").glob("*.json")):
        gold = json.loads(path.read_text(encoding="utf-8"))
        if "document" not in gold:
            continue
        text = (path.parent / gold["document"]).resolve().read_text(encoding="utf-8")
        cand = Candidates(text)
        required = [e for e in gold["entities"] if e.get("required")]
        tiers = Counter(cand.tier(forms_of(e["id"], e.get("aliases", []))) for e in required)
        strict = tiers["structure"] + tiers["repeated"]
        print(
            f"  {path.stem}: {share(strict, len(required))} structure or repeated, "
            f"{share(strict + tiers['once'], len(required))} with seen once, "
            f"{len(cand.strong | cand.repeated)} candidates in {len(text)} characters"
        )


if __name__ == "__main__":
    main()
