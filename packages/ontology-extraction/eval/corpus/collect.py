"""Draw a seeded random sample of openly licensed documents and store them outside the repository.

Usage: python eval/corpus/collect.py OUT_DIR [--batch 1]

Texts go to OUT_DIR/<lang>/<source>/<id>.md. The manifest (one JSON line per document: url,
licence, fetched date, sha256, language, domain, source, characters) goes to
eval/corpus/manifest.jsonl. Documents are never picked by hand: every source is listed,
shuffled with a fixed seed, and taken in that order while the text is 3,000 to 40,000
characters long, until the quota of the cell is full.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import random
import re
import time
import urllib.parse
import urllib.request
from datetime import date
from pathlib import Path

UA = "corpus-sampler/0.1 (research text sampling)"
MIN_CHARS, MAX_CHARS = 3000, 40000
SEED = 20261201
PAUSE = 1.0

# Sections that end the prose of a Wikimedia article.
TAIL = re.compile(
    r"\n==+\s*(각주|같이 보기|외부 링크|참고 문헌|참고 자료|출처|주해|내용주|참조주"
    r"|See also|References|External links|Notes|Further reading|Citations|Bibliography|Footnotes)\s*==+",
)

WIKI_LICENCE = "CC BY-SA 4.0"
# (domain, root categories). Members are listed to depth 2, shuffled, and taken in order.
WIKI_DOMAINS = {
    "ko": [
        ("medicine", ["분류:질병", "분류:의학"]),
        ("law", ["분류:법", "분류:법률 용어"]),
        ("economics", ["분류:경제학", "분류:금융"]),
        ("science", ["분류:물리학", "분류:화학", "분류:생물학", "분류:공학"]),
        ("history-society", ["분류:역사", "분류:사회"]),
        ("policy", ["분류:공공정책", "분류:행정"]),
    ],
    "en": [
        ("medicine", ["Category:Diseases and disorders", "Category:Medicine"]),
        ("law", ["Category:Law", "Category:Legal terminology"]),
        ("economics", ["Category:Economics", "Category:Finance"]),
        (
            "science",
            ["Category:Physics", "Category:Chemistry", "Category:Biology", "Category:Engineering"],
        ),
        ("history-society", ["Category:History", "Category:Society"]),
        ("policy", ["Category:Public policy", "Category:Public administration"]),
    ],
}


def get(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": UA})
    for attempt in range(6):
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                data: bytes = response.read()
            time.sleep(PAUSE)
            return data
        except OSError:
            time.sleep(10 * (attempt + 1))
    raise OSError(f"could not fetch {url}")


def api(host: str, **params: str) -> dict:
    query = urllib.parse.urlencode({"format": "json", "formatversion": "2", **params})
    return json.loads(get(f"https://{host}/w/api.php?{query}"))


def category_pool(host: str, roots: list[str], depth: int = 2, cap: int = 4000) -> list[str]:
    """Article titles under the root categories, to the given depth.

    At most 120 categories are read. A category that cannot be read is skipped.
    """
    titles: set[str] = set()
    seen: set[str] = set()
    level = list(roots)
    for _ in range(depth + 1):
        following: list[str] = []
        for category in level:
            if category in seen or len(titles) >= cap or len(seen) >= 120:
                continue
            seen.add(category)
            cont: dict[str, str] = {}
            while True:
                try:
                    data = api(
                        host,
                        action="query",
                        list="categorymembers",
                        cmtitle=category,
                        cmlimit="500",
                        cmtype="page|subcat",
                        **cont,
                    )
                except OSError:
                    break
                for member in data["query"]["categorymembers"]:
                    if member["ns"] == 14:
                        following.append(member["title"])
                    elif member["ns"] == 0:
                        titles.add(member["title"])
                if "continue" not in data or len(titles) >= cap:
                    break
                cont = {"cmcontinue": data["continue"]["cmcontinue"]}
        level = following
    return sorted(titles)


def random_pool(host: str, count: int) -> list[str]:
    titles: list[str] = []
    while len(titles) < count:
        data = api(host, action="query", list="random", rnnamespace="0", rnlimit="50")
        titles += [page["title"] for page in data["query"]["random"]]
    return titles


def wiki_text(host: str, title: str) -> str:
    data = api(host, action="query", prop="extracts", explaintext="1", titles=title, redirects="1")
    pages = data["query"].get("pages", [])
    text = pages[0].get("extract", "") if pages else ""
    cut = TAIL.search(text)
    return (text[: cut.start()] if cut else text).strip()


class Store:
    def __init__(self, out: Path, manifest: Path, batch: int) -> None:
        self.out, self.manifest, self.batch = out, manifest, batch
        self.have: set[str] = set()
        if manifest.exists():
            for line in manifest.read_text(encoding="utf-8").splitlines():
                self.have.add(json.loads(line)["url"])

    def add(
        self, *, lang: str, source: str, domain: str, url: str, licence: str, name: str, text: str
    ) -> int:
        if url in self.have or not MIN_CHARS <= len(text) <= MAX_CHARS:
            return 0
        slug = re.sub(r"[^\w가-힣-]+", "-", name).strip("-")[:80] or "doc"
        path = self.out / lang / source / f"{slug}.md"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text + "\n", encoding="utf-8")
        row = {
            "path": str(path.relative_to(self.out)),
            "lang": lang,
            "source": source,
            "domain": domain,
            "url": url,
            "licence": licence,
            "chars": len(text),
            "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "fetched": date.today().isoformat(),
            "batch": self.batch,
        }
        with self.manifest.open("a", encoding="utf-8") as handle:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")
        self.have.add(url)
        return len(text)


def fill(store: Store, quota: int, candidates: list[str], fetch, describe) -> int:
    got = 0
    for candidate in candidates:
        if got >= quota:
            break
        try:
            text = fetch(candidate)
        except OSError:
            continue
        got += store.add(text=text, **describe(candidate))
    return got


def wikimedia(
    store: Store,
    lang: str,
    host: str,
    source: str,
    domain: str,
    titles: list[str],
    quota: int,
    rng: random.Random,
) -> int:
    titles = list(titles)
    rng.shuffle(titles)
    return fill(
        store,
        quota,
        titles,
        lambda t: wiki_text(host, t),
        lambda t: {
            "lang": lang,
            "source": source,
            "domain": domain,
            "licence": WIKI_LICENCE,
            "name": t,
            "url": f"https://{host}/wiki/{urllib.parse.quote(t.replace(' ', '_'))}",
        },
    )


def strip_markdown_front(text: str) -> str:
    text = re.sub(r"\A---\n.*?\n---\n", "", text, flags=re.DOTALL)
    text = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    text = re.sub(r"\{\{[<%].*?[>%]\}\}", "", text, flags=re.DOTALL)
    return text.strip()


def github_docs(
    store: Store,
    lang: str,
    repo: str,
    branch: str,
    prefix: str,
    source: str,
    licence: str,
    quota: int,
    rng: random.Random,
) -> int:
    tree = json.loads(get(f"https://api.github.com/repos/{repo}/git/trees/{branch}?recursive=1"))
    paths = sorted(
        p["path"]
        for p in tree["tree"]
        if p["path"].startswith(prefix) and p["path"].endswith(".md")
    )
    rng.shuffle(paths)
    raw = f"https://raw.githubusercontent.com/{repo}/{branch}/"
    return fill(
        store,
        quota,
        paths,
        lambda p: strip_markdown_front(get(raw + urllib.parse.quote(p)).decode("utf-8")),
        lambda p: {
            "lang": lang,
            "source": source,
            "domain": "software",
            "licence": licence,
            "name": p[len(prefix) :].replace("/", "-")[:-3],
            "url": f"https://github.com/{repo}/blob/{branch}/{p}",
        },
    )


def federal_register(store: Store, quota: int, rng: random.Random) -> int:
    """Final rules published on seeded random days of 2025."""
    got = 0
    days = [f"2025-{m:02d}-{d:02d}" for m in range(1, 13) for d in range(1, 29)]
    rng.shuffle(days)
    for day in days:
        if got >= quota:
            break
        query = urllib.parse.urlencode(
            [
                ("per_page", "20"),
                ("conditions[type][]", "RULE"),
                ("conditions[publication_date][is]", day),
                ("fields[]", "title"),
                ("fields[]", "raw_text_url"),
                ("fields[]", "document_number"),
                ("fields[]", "html_url"),
            ]
        )
        found = json.loads(get(f"https://www.federalregister.gov/api/v1/documents.json?{query}"))
        rows = sorted(found.get("results", []), key=lambda r: r["document_number"])
        rng.shuffle(rows)
        for row in rows[:3]:
            if got >= quota or not row.get("raw_text_url"):
                continue
            try:
                body = get(row["raw_text_url"]).decode("utf-8", errors="replace")
            except OSError:
                continue
            body = re.sub(r"<[^>]+>", "", body)
            body = re.sub(r"\n{3,}", "\n\n", body).strip()
            got += store.add(
                lang="en",
                source="federal-register",
                domain="law",
                licence="US government work (17 USC 105)",
                name=row["document_number"],
                url=row["html_url"],
                text=body,
            )
    return got


def html_text(fragment: str) -> str:
    fragment = re.sub(
        r"<(script|style|figure|figcaption)[^>]*>.*?</\1>", "", fragment, flags=re.DOTALL
    )
    fragment = re.sub(r"<br\s*/?>|</p>|</div>|</li>|</h\d>", "\n", fragment)
    text = re.sub(r"<[^>]+>", "", fragment)
    for entity, char in (
        ("&nbsp;", " "),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", '"'),
        ("&#39;", "'"),
        ("&middot;", "·"),
    ):
        text = text.replace(entity, char)
    lines = [re.sub(r"[ \t]+", " ", line).strip() for line in text.splitlines()]
    return re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip()


def korea_kr(store: Store, quota: int, rng: random.Random) -> int:
    """Policy news of korea.kr that carries the KOGL type 1 mark."""
    sitemap = get("https://www.korea.kr/sitemap_policy.xml").decode("utf-8")
    urls = sorted(set(re.findall(r"<loc>([^<]+policyNewsView[^<]+)</loc>", sitemap)))
    rng.shuffle(urls)

    def fetch(url: str) -> str:
        page = get(url.replace("&amp;", "&")).decode("utf-8", errors="replace")
        if "공공누리 공공저작물 자유이용허락 1유형" not in page:
            return ""
        body = re.search(
            r'class="article_body"[^>]*>(.*?)<div class="article_footer"', page, re.DOTALL
        )
        return html_text(body.group(1)) if body else ""

    return fill(
        store,
        quota,
        urls[:400],
        fetch,
        lambda url: {
            "lang": "ko",
            "source": "korea-kr",
            "domain": "policy",
            "licence": "KOGL type 1 (attribution)",
            "name": url.rsplit("=", 1)[-1],
            "url": url.replace("&amp;", "&"),
        },
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("--batch", type=int, default=1)
    parser.add_argument("--scale", type=float, default=1.0, help="multiplies every quota")
    parser.add_argument("--only", default="", help="run one source: korea-kr")
    args = parser.parse_args()
    store = Store(args.out, Path(__file__).parent / "manifest.jsonl", args.batch)
    rng = random.Random(SEED + args.batch)

    def q(chars: int) -> int:
        return int(chars * args.scale)

    if args.only == "korea-kr":
        print("ko korea-kr", korea_kr(store, q(45000), rng), "chars", flush=True)
        return

    for lang in ("ko", "en"):
        host = f"{lang}.wikipedia.org"
        for domain, roots in WIKI_DOMAINS[lang]:
            pool = category_pool(host, roots)
            got = wikimedia(store, lang, host, "wikipedia", domain, pool, q(33000), rng)
            print(lang, "wikipedia", domain, len(pool), "candidates", got, "chars", flush=True)
        got = wikimedia(
            store, lang, host, "wikipedia", "random", random_pool(host, 400), q(33000), rng
        )
        print(lang, "wikipedia random", got, "chars", flush=True)
        books = f"{lang}.wikibooks.org"
        got = wikimedia(
            store, lang, books, "wikibooks", "how-to", random_pool(books, 400), q(35000), rng
        )
        print(lang, "wikibooks", got, "chars", flush=True)

    got = wikimedia(
        store,
        "en",
        "en.wikivoyage.org",
        "wikivoyage",
        "how-to",
        random_pool("en.wikivoyage.org", 200),
        q(15000),
        rng,
    )
    print("en wikivoyage", got, "chars", flush=True)
    for lang, quota in (("ko", 30000), ("en", 25000)):
        got = github_docs(
            store,
            lang,
            "kubernetes/website",
            "main",
            f"content/{lang}/docs/concepts/",
            "kubernetes",
            "CC BY 4.0",
            q(quota),
            rng,
        )
        print(lang, "kubernetes", got, "chars", flush=True)
    for lang, folder, quota in (("ko", "files/ko/", 25000),):
        got = github_docs(
            store,
            lang,
            "mdn/translated-content",
            "main",
            folder,
            "mdn",
            "CC BY-SA 2.5",
            q(quota),
            rng,
        )
        print(lang, "mdn", got, "chars", flush=True)
    got = github_docs(
        store, "en", "mdn/content", "main", "files/en-us/web/", "mdn", "CC BY-SA 2.5", q(25000), rng
    )
    print("en mdn", got, "chars", flush=True)
    got = federal_register(store, q(40000), rng)
    print("en federal-register", got, "chars", flush=True)


if __name__ == "__main__":
    main()
