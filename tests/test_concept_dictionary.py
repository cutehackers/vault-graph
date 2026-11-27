"""Concept dictionary read from Vault pages (spec 2026-11-27-concept-dictionary-facts A1, A2)."""

from pathlib import Path

import pytest

from vault_graph.operation.concepts.concept_dictionary import (
    ConceptEntry,
    id_like_phrase,
    read_concept_dictionary,
    valid_concept,
)

LONG_TITLE = "A" * 70


def _page(root: Path, relative: str, *, title: str, page_type: str, status: str = "active", aliases: str = "") -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["---", f"title: {title}", f"type: {page_type}", f"status: {status}", "owner: agent"]
    if aliases:
        lines.append(aliases)
    lines += ["---", "", "Body text.", ""]
    path.write_text("\n".join(lines), encoding="utf-8")


@pytest.fixture
def vault(tmp_path: Path) -> Path:
    root = tmp_path / "vault"
    _page(root, "wiki/concepts/source-of-truth.md", title="Source of Truth", page_type="concept")
    _page(
        root,
        "wiki/concepts/long-title.md",
        title=LONG_TITLE,
        page_type="concept",
        aliases="aliases:\n  - 사실 계약\n  - facts contract",
    )
    _page(root, "wiki/concepts/old-idea.md", title="Old Idea", page_type="concept", status="retired")
    _page(
        root,
        "wiki/decisions/use-kakao-login.md",
        title="Use Kakao login for members because the old flow failed on iOS devices",
        page_type="decision",
        aliases="aliases:\n  - 카카오 회원 연결 실패\n  - PR 110\n  - one, two\n  - source of truth",
    )
    _page(root, "wiki/maps/topic-map.md", title="Topic Map", page_type="map", aliases="aliases: [topic overview]")
    _page(root, "wiki/index.md", title="Wiki Index", page_type="index", aliases="aliases: [wiki index]")
    (root / "wiki/maps/README.md").write_text("# Maps\n", encoding="utf-8")
    return root


def test_dictionary_uses_concept_pages_and_other_page_aliases(vault: Path) -> None:
    entries = read_concept_dictionary(vault)

    kakao = "wiki/decisions/use-kakao-login.md"
    assert entries == (
        ConceptEntry(name="사실 계약", aliases=("facts contract",), path="wiki/concepts/long-title.md", certified=True),
        ConceptEntry(name="Source of Truth", aliases=(), path="wiki/concepts/source-of-truth.md", certified=True),
        ConceptEntry(name="카카오 회원 연결 실패", aliases=(), path=kakao, certified=False),
        ConceptEntry(name="PR 110", aliases=(), path=kakao, certified=False),
    )
    names = {entry.name.casefold() for entry in entries}
    assert "one, two" not in names
    assert "old idea" not in names
    assert "topic overview" not in names
    assert "wiki index" not in names
    assert all(valid_concept(entry.name) for entry in entries)


def test_concept_page_without_valid_title_or_alias_is_left_out(tmp_path: Path) -> None:
    _page(tmp_path, "wiki/concepts/x.md", title=LONG_TITLE, page_type="concept", aliases="aliases: [a, ]")
    _page(tmp_path, "wiki/concepts/y.md", title=LONG_TITLE, page_type="concept")
    _page(tmp_path, "wiki/concepts/z.md", title="Deprecated", page_type="concept", status="deprecated")

    assert [entry.name for entry in read_concept_dictionary(tmp_path)] == ["a"]


def test_name_clash_keeps_concept_page_then_path_order(tmp_path: Path) -> None:
    _page(tmp_path, "wiki/decisions/a.md", title="Decision", page_type="decision", aliases="aliases: [Graph Home]")
    _page(tmp_path, "wiki/concepts/b.md", title="graph home", page_type="concept")
    _page(tmp_path, "wiki/concepts/a.md", title="Graph Home", page_type="concept", aliases="aliases: [GH]")
    _page(tmp_path, "wiki/systems/z.md", title="System", page_type="system", aliases="aliases: [gh, Vault]")
    _page(tmp_path, "wiki/decisions/y.md", title="Other", page_type="decision", aliases="aliases: [VAULT]")

    entries = read_concept_dictionary(tmp_path)

    assert [(entry.name, entry.path) for entry in entries] == [
        ("Graph Home", "wiki/concepts/a.md"),
        ("VAULT", "wiki/decisions/y.md"),
    ]
    assert entries[0].aliases == ("GH",)


def test_missing_wiki_folder_gives_empty_dictionary(tmp_path: Path) -> None:
    assert read_concept_dictionary(tmp_path) == ()


def test_same_vault_gives_same_dictionary_and_graph_home_files_do_not_change_it(vault: Path, tmp_path: Path) -> None:
    first = read_concept_dictionary(vault)
    graph_home = tmp_path / "graph-home"
    (graph_home / "facts").mkdir(parents=True)
    (graph_home / "facts" / "new-phrases.json").write_text('{"phrases": ["brand new idea"]}', encoding="utf-8")

    second = read_concept_dictionary(vault)

    assert second == first
    assert [(entry.name, entry.aliases) for entry in second] == [(entry.name, entry.aliases) for entry in first]
    assert "brand new idea" not in {entry.name for entry in second}


@pytest.mark.parametrize(
    "text",
    ["a", "사실 계약", "session-facts", "x" * 64, "PR 110"],
)
def test_valid_concept_accepts_contract_terms(text: str) -> None:
    assert valid_concept(text)


@pytest.mark.parametrize(
    "text",
    ["", "x" * 65, " lead", "trail ", "one, two", "tab\there", "line\nbreak", "sep arator", "para graph", "\x7f"],
)
def test_valid_concept_rejects_terms_outside_contract(text: str) -> None:
    assert not valid_concept(text)


@pytest.mark.parametrize(
    "text",
    [
        "PR #121",
        "APPS-2536",
        "VS-03",
        "T1",
        "Figma 노드 3343:7024",
        "verify.sh",
        "x.md",
        "fact_worker.py",
        "a1b2c3d4e5",
        "commit 3f9e2a7",
        "PR 117",
        "pr117",
        "이슈 42",
        "feat-jh-ci-speedup",
        "fix/jh/pub-cache",
        "REGISTER_FAILED",
    ],
)
def test_id_like_phrase_finds_numbers_file_names_and_hashes(text: str) -> None:
    assert id_like_phrase(text)


@pytest.mark.parametrize(
    "text",
    [
        "공용 컴포넌트",
        "CI 가속",
        "Qwen3.5",
        "v2 계약",
        "Node.js",
        "32k 문맥",
        "deadbeef",
        "session-facts",
        "UX",
        "feature flag",
        "fix 방식",
        "test-driven-development",
        "bake retro",
    ],
)
def test_id_like_phrase_keeps_ordinary_phrases(text: str) -> None:
    assert not id_like_phrase(text)
