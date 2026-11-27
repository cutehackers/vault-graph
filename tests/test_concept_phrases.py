"""New concept phrase list in Graph Home (spec 2026-11-27-concept-dictionary-facts D9, I2, I6, F11, F13, A9)."""

from __future__ import annotations

import json
import os
import stat
from pathlib import Path

import pytest

from vault_graph.interface.composition.adapters.concept_phrases import (
    ConceptPhrases,
    concept_phrases_path,
    phrase_key,
)


def _phrases(tmp_path: Path) -> ConceptPhrases:
    return ConceptPhrases(concept_phrases_path(tmp_path / "graph-home"))


def test_path_is_under_graph_home_concepts(tmp_path: Path) -> None:
    assert concept_phrases_path(tmp_path) == tmp_path / "concepts" / "new-phrases.json"


def test_phrase_key_ignores_case_and_outer_spaces_only() -> None:
    assert phrase_key("  Session 사실 ") == phrase_key("session 사실")
    assert phrase_key("session  사실") != phrase_key("session 사실")


def test_a9_case_and_space_variants_count_as_one_phrase_per_part(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault-a"
    # A9 names `세션 사실`, `세션 사실 `, `Session 사실`, but D9 merges only case and outer-space differences,
    # and `세션` and `Session` are different words. The variants here differ only in case and outer spaces.
    assert phrases.record(vault, "raw/sessions/a/part-1.md", [("Session 사실", "첫 사실")]) is None
    assert phrases.record(vault, "raw/sessions/a/part-2.md", [("session 사실 ", "둘째 사실")]) is None
    assert phrases.record(vault, "raw/sessions/b/part-1.md", [(" SESSION 사실", "셋째 사실")]) is None
    assert phrases.record(vault, "raw/sessions/b/part-1.md", [("Session 사실", "다시")]) is None

    listed, warning = phrases.read(vault)
    assert warning is None
    assert len(listed) == 1
    only = listed[0]
    assert only.phrase == "Session 사실"
    assert only.part_count == 3
    assert only.parts == ("raw/sessions/a/part-1.md", "raw/sessions/a/part-2.md", "raw/sessions/b/part-1.md")
    assert only.example_fact == "첫 사실"
    assert only.state == "new"
    assert only.review_path is None


def test_same_phrase_twice_in_one_part_counts_once(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("facts contract", "a"), ("Facts Contract", "b"), ("  ", "blank is skipped")])
    listed, _ = phrases.read(vault)
    assert [(item.phrase, item.part_count, item.example_fact) for item in listed] == [("facts contract", 1, "a")]


def test_a9_other_vault_counts_separately(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    first, second = tmp_path / "vault-a", tmp_path / "vault-b"
    phrases.record(first, "p1", [("세션 사실", "a")])
    phrases.record(first, "p2", [("세션 사실", "b")])
    phrases.record(second, "p1", [("세션 사실", "c")])

    assert [item.part_count for item in phrases.read(first)[0]] == [2]
    assert [(item.part_count, item.example_fact) for item in phrases.read(second)[0]] == [(1, "c")]
    assert phrases.read(tmp_path / "vault-c") == ([], None)


def test_file_records_phrase_part_count_example_and_state(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("세션 사실", "예시")])
    payload = json.loads(phrases.path.read_text(encoding="utf-8"))
    assert payload["schema"] == "vault-graph-concept-phrases/1"
    entry = payload["vaults"][str(vault.resolve())]["세션 사실"]
    assert entry == {
        "phrase": "세션 사실",
        "parts": ["p1"],
        "part_count": 1,
        "example_fact": "예시",
        "state": "new",
        "review_path": None,
    }


def test_a9_broken_file_reads_empty_with_one_warning_and_is_rewritten(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.path.parent.mkdir(parents=True)
    phrases.path.write_text("{not json", encoding="utf-8")

    listed, warning = phrases.read(vault)
    assert listed == []
    assert warning is not None and "\n" not in warning and str(phrases.path) in warning

    warning = phrases.record(vault, "p1", [("세션 사실", "a")])
    assert warning is not None and "\n" not in warning
    assert [item.part_count for item in phrases.read(vault)[0]] == [1]
    assert phrases.read(vault)[1] is None


@pytest.mark.parametrize(
    "payload",
    [
        [],
        {"schema": "other", "vaults": {}},
        {"schema": "vault-graph-concept-phrases/1", "vaults": {"/v": {"x": {"phrase": "x"}}}},
        {
            "schema": "vault-graph-concept-phrases/1",
            "vaults": {
                "/v": {
                    "x": {
                        "phrase": "x",
                        "parts": ["p"],
                        "part_count": 1,
                        "example_fact": "e",
                        "state": "maybe",
                        "review_path": None,
                    }
                }
            },
        },
    ],
)
def test_wrong_shape_reads_as_broken(tmp_path: Path, payload: object) -> None:
    phrases = _phrases(tmp_path)
    phrases.path.parent.mkdir(parents=True)
    phrases.path.write_text(json.dumps(payload), encoding="utf-8")
    listed, warning = phrases.read(Path("/v"))
    assert listed == []
    assert warning is not None


@pytest.mark.skipif(os.geteuid() == 0, reason="root ignores folder permissions")
def test_a9_write_failure_does_not_raise(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("세션 사실", "a")])
    folder = phrases.path.parent
    folder.chmod(stat.S_IRUSR | stat.S_IXUSR)
    try:
        warning = phrases.record(vault, "p2", [("세션 사실", "b")])
    finally:
        folder.chmod(stat.S_IRWXU)
    assert warning is not None and "\n" not in warning
    assert [item.part_count for item in phrases.read(vault)[0]] == [1]
    assert not [name for name in os.listdir(folder) if name.endswith(".tmp")]


@pytest.mark.skipif(os.geteuid() == 0, reason="root ignores folder permissions")
def test_write_failure_when_graph_home_cannot_be_created(tmp_path: Path) -> None:
    locked = tmp_path / "locked"
    locked.mkdir()
    locked.chmod(stat.S_IRUSR | stat.S_IXUSR)
    try:
        warning = ConceptPhrases(concept_phrases_path(locked / "graph-home")).record(tmp_path, "p1", [("x", "a")])
    finally:
        locked.chmod(stat.S_IRWXU)
    assert warning is not None


def test_mark_sets_review_state_for_a_group_and_keeps_it_on_new_parts(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("세션 사실", "a"), ("session facts", "b"), ("다른 말", "c")])

    phrases.mark(vault, ["세션 사실", " Session Facts"], "pending", "scratch/review/2026-11-27-x.md")
    phrases.record(vault, "p2", [("세션 사실", "d")])

    by_phrase = {item.phrase: item for item in phrases.read(vault)[0]}
    assert by_phrase["세션 사실"].state == "pending"
    assert by_phrase["세션 사실"].review_path == "scratch/review/2026-11-27-x.md"
    assert by_phrase["세션 사실"].part_count == 2
    assert by_phrase["session facts"].state == "pending"
    assert by_phrase["다른 말"].state == "new"

    phrases.mark(vault, ["세션 사실", "session facts"], "rejected", "scratch/review/2026-11-27-x.md")
    assert {item.phrase: item.state for item in phrases.read(vault)[0]} == {
        "세션 사실": "rejected",
        "session facts": "rejected",
        "다른 말": "new",
    }


def test_mark_rejects_unknown_state_and_ignores_unknown_phrase(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("세션 사실", "a")])
    with pytest.raises(ValueError):
        phrases.mark(vault, ["세션 사실"], "maybe", None)
    phrases.mark(vault, ["없는 말"], "pending", "scratch/review/x.md")
    assert [item.phrase for item in phrases.read(vault)[0]] == ["세션 사실"]


def test_read_orders_by_part_count_then_phrase(tmp_path: Path) -> None:
    phrases = _phrases(tmp_path)
    vault = tmp_path / "vault"
    phrases.record(vault, "p1", [("b", "x"), ("a", "x"), ("c", "x")])
    phrases.record(vault, "p2", [("c", "x")])
    assert [item.phrase for item in phrases.read(vault)[0]] == ["c", "a", "b"]
