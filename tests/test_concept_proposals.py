"""Concept proposals from new phrases (spec 2026-11-27-concept-dictionary-facts A10: D9, D10, D12, F11)."""

from __future__ import annotations

from collections.abc import Sequence
from datetime import date
from pathlib import Path

import pytest

from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
from vault_graph.operation.concepts.concept_drafts import concept_slug
from vault_graph.operation.concepts.concept_proposals import PhraseRow, ProposalRun, propose_concepts
from vault_graph.operation.memory.memory_drafts import page_slug

TODAY = date(2026, 11, 27)

VECTORS: dict[str, list[float]] = {
    "session facts": [1.0, 0.0, 0.0, 0.0],
    "session-facts": [0.95, 0.1, 0.0, 0.0],
    "contract doc": [0.0, 1.0, 0.05, 0.0],
    "unrelated idea": [0.0, 0.0, 0.0, 1.0],
    "Facts Contract": [0.0, 0.98, 0.0, 0.0],
    "사실 계약": [0.0, 0.0, 1.0, 0.0],
}


class FakeEmbeddings:
    def __init__(self) -> None:
        self.calls: list[list[str]] = []

    def embed(self, texts: list[str]) -> Sequence[Sequence[float]]:
        self.calls.append(list(texts))
        return [VECTORS[text] for text in texts]


class FakeVault:
    def __init__(self, statuses: dict[str, str | None] | None = None) -> None:
        self.drafts: list[tuple[dict[str, object], str]] = []
        self.marks: list[tuple[tuple[str, ...], str, str | None]] = []
        self.statuses = statuses or {}

    def propose(self, draft: dict[str, object], summary: str) -> str | None:
        self.drafts.append((draft, summary))
        return f"scratch/review/2026-11-27-memory-{len(self.drafts):08d}.md"

    def review_status(self, review_path: str) -> str | None:
        return self.statuses.get(review_path)

    def mark(self, phrases: Sequence[str], state: str, review_path: str | None) -> None:
        self.marks.append((tuple(phrases), state, review_path))


def _row(phrase: str, parts: int, *, state: str = "new", review_path: str | None = None) -> PhraseRow:
    paths = tuple(f"raw/sessions/claude-code/{phrase.replace(' ', '_')}-{n}.md" for n in range(parts))
    return PhraseRow(phrase, paths, f"Fact that used {phrase}.", state, review_path)


@pytest.fixture
def vault(tmp_path: Path) -> Path:
    root = tmp_path / "vault"
    page = root / "wiki/concepts/facts-contract.md"
    page.parent.mkdir(parents=True)
    page.write_text(
        "---\ntitle: Facts Contract\ntype: concept\nstatus: active\nowner: human\n"
        "aliases:\n  - 사실 계약\n  - one, two\n---\n\n# Facts Contract\n",
        encoding="utf-8",
    )
    return root


def _run(vault: Path, rows: list[PhraseRow], fake: FakeVault, embeddings: FakeEmbeddings, **kwargs: int) -> ProposalRun:
    return propose_concepts(
        vault,
        rows,
        read_concept_dictionary(vault),
        embeddings=embeddings,
        propose=fake.propose,
        review_status=fake.review_status,
        mark=fake.mark,
        today=TODAY,
        **kwargs,
    )


def test_groups_become_one_upsert_or_alias_patch_each(vault: Path) -> None:
    fake = FakeVault({"scratch/review/old-pending.md": "pending", "scratch/review/old-rejected.md": "rejected"})
    embeddings = FakeEmbeddings()
    rows = [
        _row("session-facts", 2),
        _row("session facts", 3),
        _row("contract doc", 2),
        _row("unrelated idea", 2),
        _row("lonely", 1),
        _row("facts contract", 5),
        _row("waiting phrase", 2, state="pending", review_path="scratch/review/old-pending.md"),
        _row("refused phrase", 2, state="pending", review_path="scratch/review/old-rejected.md"),
        _row("already refused", 4, state="rejected", review_path="scratch/review/older.md"),
    ]

    run = _run(vault, rows, fake, embeddings)

    assert len(fake.drafts) == 3
    new_page, new_summary = fake.drafts[0]
    assert new_page["operation"] == "upsert-page"
    assert new_page["path"] == f"wiki/concepts/{page_slug('session facts')}.md"
    frontmatter = new_page["frontmatter"]
    assert isinstance(frontmatter, dict)
    assert frontmatter["title"] == "session facts"
    assert frontmatter["aliases"] == ["session-facts"]
    assert frontmatter["type"] == "concept"
    assert frontmatter["status"] == "seed"
    assert frontmatter["owner"] == "agent"
    assert frontmatter["created"] == frontmatter["updated"] == "2026-11-27"
    assert frontmatter["source_count"] == 5
    assert new_page["index"] == {"section": "Concepts", "target": "concepts/session-facts", "summary": "session facts"}
    body = new_page["body"]
    assert isinstance(body, str)
    for part in (*rows[1].parts, *rows[0].parts):
        assert f"- Evidence: {part}\n" in body
    assert "session facts" in new_summary

    patch, _ = fake.drafts[1]
    assert patch == {
        "version": 1,
        "operation": "patch-page",
        "path": "wiki/concepts/facts-contract.md",
        "frontmatter": {"aliases": ["사실 계약", "one, two", "contract doc"]},
        "log": {
            "event_type": "manual-note",
            "title": "Propose aliases: concepts/facts-contract",
            "items": ["Added aliases to [[concepts/facts-contract]]: contract doc"],
        },
    }

    other, _ = fake.drafts[2]
    assert other["operation"] == "upsert-page"
    assert other["path"] == "wiki/concepts/unrelated-idea.md"
    other_frontmatter = other["frontmatter"]
    assert isinstance(other_frontmatter, dict)
    assert "aliases" not in other_frontmatter

    embedded = {text for call in embeddings.calls for text in call}
    assert {"lonely", "facts contract", "waiting phrase", "refused phrase", "already refused"}.isdisjoint(embedded)

    assert [(proposal.kind, proposal.phrases) for proposal in run.proposals] == [
        ("new", ("session facts", "session-facts")),
        ("alias", ("contract doc",)),
        ("new", ("unrelated idea",)),
    ]
    assert run.waiting == ("waiting phrase",)
    assert run.rejected == ("refused phrase", "already refused")
    assert fake.marks == [
        (("refused phrase",), "rejected", "scratch/review/old-rejected.md"),
        (("session facts", "session-facts"), "pending", "scratch/review/2026-11-27-memory-00000001.md"),
        (("contract doc",), "pending", "scratch/review/2026-11-27-memory-00000002.md"),
        (("unrelated idea",), "pending", "scratch/review/2026-11-27-memory-00000003.md"),
    ]


def test_pending_rows_whose_review_item_was_accepted_are_marked_and_not_sent(vault: Path) -> None:
    fake = FakeVault({"scratch/review/a.md": "accepted"})
    embeddings = FakeEmbeddings()

    run = _run(vault, [_row("session facts", 3, state="pending", review_path="scratch/review/a.md")], fake, embeddings)

    assert run.proposals == ()
    assert fake.drafts == []
    assert embeddings.calls == []
    assert fake.marks == [(("session facts",), "accepted", "scratch/review/a.md")]


def test_min_parts_one_proposes_single_part_phrases(vault: Path) -> None:
    fake = FakeVault()

    run = _run(vault, [_row("unrelated idea", 1)], fake, FakeEmbeddings(), min_parts=1)

    assert [proposal.path for proposal in run.proposals] == ["wiki/concepts/unrelated-idea.md"]


def test_refused_draft_leaves_phrases_new(vault: Path) -> None:
    fake = FakeVault()
    marks: list[object] = []

    run = propose_concepts(
        vault,
        [_row("unrelated idea", 2)],
        read_concept_dictionary(vault),
        embeddings=FakeEmbeddings(),
        propose=lambda draft, summary: None,
        review_status=fake.review_status,
        mark=lambda phrases, state, path: marks.append((phrases, state, path)),
        today=TODAY,
    )

    assert [proposal.review_path for proposal in run.proposals] == [None]
    assert marks == []


@pytest.mark.parametrize("title", ["Session 사실", "facts contract v2", "a_b  c", "!!!", "x" * 120, "Ａｂｃ"])
def test_concept_slug_matches_page_slug(title: str) -> None:
    assert concept_slug(title) == page_slug(title)


def test_id_like_rows_are_not_proposed(vault: Path) -> None:
    # Spec 2026-11-27 D16: Graph Home may hold id-like phrases counted before the filter existed.
    fake = FakeVault()
    embeddings = FakeEmbeddings()
    rows = [_row("PR #121", 3), _row("APPS-2536", 2), _row("verify.sh", 2), _row("unrelated idea", 2)]

    run = _run(vault, rows, fake, embeddings)

    assert [proposal.phrases for proposal in run.proposals] == [("unrelated idea",)]
    assert {"PR #121", "APPS-2536", "verify.sh"}.isdisjoint(text for call in embeddings.calls for text in call)
    assert [marks[0] for marks in fake.marks] == [("unrelated idea",)]
