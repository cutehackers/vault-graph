"""Aliases and relations `onto` found, and repeated corrections, become review proposals sent once."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from tests.test_concept_links import page, vault
from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
from vault_graph.operation.concepts.concept_graph import build_graph, empty_extraction
from vault_graph.operation.concepts.concept_links import read_concept_links
from vault_graph.operation.concepts.concept_view import repeated_corrections
from vault_graph.operation.concepts.link_proposals import LinkProposal, propose_links

EXTRACTION: dict[str, Any] = {
    **empty_extraction(),
    "nodes": [
        {
            "name": "배포 절차",
            "aliases": ["출시 순서", "PR #12"],
            "description": "",
            "kind": None,
            "documents": ["a.md"],
        },
        {"name": "결제 모듈", "aliases": [], "description": "", "kind": None, "documents": ["a.md"]},
        {"name": "모르는 개념", "aliases": ["다른 이름"], "description": "", "kind": None, "documents": ["a.md"]},
    ],
    "edges": [
        {"source": "배포 절차", "predicate": "requires", "target": "결제 모듈", "document": "a.md", "quote": "q"},
        {"source": "배포 절차", "predicate": "precedes", "target": "롤백 절차", "document": "a.md", "quote": "q"},
        {"source": "배포 절차", "predicate": "uses", "target": "모르는 개념", "document": "a.md", "quote": "q"},
    ],
}


def run(root: Path, sent: set[str] | None = None) -> tuple[list[LinkProposal], list[dict[str, object]]]:
    dictionary = read_concept_dictionary(root)
    drafts: list[dict[str, object]] = []

    def send(draft: dict[str, object], summary: str) -> str | None:
        drafts.append(draft)
        return f"review/{len(drafts)}.md"

    proposals = propose_links(
        root,
        dictionary,
        read_concept_links(root, dictionary),
        build_graph(dictionary, EXTRACTION),
        EXTRACTION,
        propose=send,
        sent=sent or set(),
    )
    return proposals, drafts


def test_an_alias_onto_found_for_a_dictionary_concept_is_proposed_for_its_page(tmp_path: Path) -> None:
    proposals, drafts = run(vault(tmp_path))

    alias = next(index for index, proposal in enumerate(proposals) if proposal.kind == "alias")
    assert proposals[alias].path == "wiki/concepts/deploy.md"
    assert drafts[alias]["operation"] == "patch-page"
    assert drafts[alias]["frontmatter"] == {"aliases": ["릴리스 절차", "출시 순서"]}
    assert sum(1 for proposal in proposals if proposal.kind == "alias") == 1


def test_a_relation_between_two_dictionary_concepts_is_proposed_unless_a_person_already_tied_them(
    tmp_path: Path,
) -> None:
    proposals, drafts = run(vault(tmp_path))

    related = [index for index, proposal in enumerate(proposals) if proposal.kind == "related"]
    assert len(related) == 1
    assert drafts[related[0]]["path"] == "wiki/concepts/deploy.md"
    assert drafts[related[0]]["frontmatter"] == {"related": ["concepts/billing"]}
    assert "requires" in proposals[related[0]].summary


def test_two_corrections_about_one_concept_propose_pinning_the_newest(tmp_path: Path) -> None:
    root = vault(tmp_path)
    proposals, drafts = run(root)

    pin = [index for index, proposal in enumerate(proposals) if proposal.kind == "pin"]
    assert len(pin) == 1
    assert drafts[pin[0]]["path"] == "wiki/decisions/tag.md"
    assert drafts[pin[0]]["frontmatter"] == {"pin": True}
    assert "2 corrections or rules are about 배포 절차" in proposals[pin[0]].summary


def test_a_pinned_correction_or_a_single_one_proposes_nothing(tmp_path: Path) -> None:
    root = vault(tmp_path)
    page(
        root,
        "wiki/decisions/tag.md",
        "title: 태그로 버전을 정한다\ntype: decision\nstatus: active\nmemory_kind: rule\npin: true",
        "릴리스 절차의 첫 단계는 태그다.\n",
    )
    dictionary = read_concept_dictionary(root)

    assert repeated_corrections(read_concept_links(root, dictionary)) == []


def test_a_proposal_sent_before_is_not_sent_again(tmp_path: Path) -> None:
    root = vault(tmp_path)
    first, _ = run(root)

    second, drafts = run(root, sent={proposal.key for proposal in first})

    assert len(first) == 3 and second == [] and drafts == []
