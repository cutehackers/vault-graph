"""Pages are tied to concepts by what the pages say, and concepts to each other only by concept pages."""

from __future__ import annotations

from pathlib import Path

from tests.test_session_recall import CWD, NOW, FakeUsage, day, doc, ports
from vault_graph.context.pack.prompt_recall import prompt_recall
from vault_graph.context.pack.recall import memory_item_id
from vault_graph.operation.concepts.concept_dictionary import read_concept_dictionary
from vault_graph.operation.concepts.concept_links import ConceptLinks, read_concept_links


def page(root: Path, path: str, frontmatter: str, body: str = "") -> None:
    target = root / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(f"---\n{frontmatter}\n---\n{body}", encoding="utf-8")


def vault(tmp_path: Path) -> Path:
    root = tmp_path / "vault"
    page(root, "wiki/concepts/deploy.md", "title: 배포 절차\ntype: concept\nstatus: active\naliases:\n  - 릴리스 절차")
    page(
        root,
        "wiki/concepts/rollback.md",
        "title: 롤백 절차\ntype: concept\nstatus: active\nrelated:\n  - concepts/deploy",
    )
    page(root, "wiki/concepts/billing.md", "title: 결제 모듈\ntype: concept\nstatus: active")
    page(
        root,
        "wiki/decisions/friday.md",
        "title: 금요일에는 배포 절차를 시작하지 않는다\ntype: decision\nstatus: active\nupdated: 2026-12-01\n"
        "memory_kind: correction",
    )
    page(
        root,
        "wiki/decisions/tag.md",
        "title: 태그로 버전을 정한다\ntype: decision\nstatus: active\nupdated: 2026-12-02\nmemory_kind: rule",
        "# 태그\n\n릴리스 절차의 첫 단계는 태그다.\n",
    )
    page(
        root,
        "wiki/decisions/old.md",
        "title: 배포 절차는 수동으로 한다\ntype: decision\nstatus: superseded\nupdated: 2026-10-01",
    )
    page(
        root,
        "wiki/decisions/undo.md",
        "title: 되돌릴 때는 이전 태그를 다시 배포한다\ntype: decision\nstatus: active\nupdated: 2026-11-20",
        "자세한 순서는 [[concepts/rollback]]에 있다.\n",
    )
    page(
        root,
        "wiki/decisions/pay.md",
        "title: 카드 결제만 받는다\ntype: decision\nstatus: active\nconcepts:\n  - 결제 모듈",
    )
    page(root, "wiki/index.md", "title: Index\ntype: index", "배포 절차 롤백 절차 결제 모듈\n")
    return root


def links_of(root: Path) -> ConceptLinks:
    return read_concept_links(root, read_concept_dictionary(root))


def test_a_page_is_tied_to_a_concept_by_mention_alias_link_or_field(tmp_path: Path) -> None:
    links = links_of(vault(tmp_path))

    deploy = {bound.path: bound for bound in links.bound["배포 절차"]}
    assert set(deploy) == {"wiki/decisions/friday.md", "wiki/decisions/tag.md", "wiki/decisions/old.md"}
    assert deploy["wiki/decisions/tag.md"].how == "mention"
    assert deploy["wiki/decisions/friday.md"].is_correction and deploy["wiki/decisions/tag.md"].is_correction
    assert [bound.how for bound in links.bound["롤백 절차"]] == ["link"]
    assert [(bound.path, bound.how) for bound in links.bound["결제 모듈"]] == [("wiki/decisions/pay.md", "field")]


def test_superseded_pages_stay_tied_but_are_not_current_and_newest_comes_first(tmp_path: Path) -> None:
    links = links_of(vault(tmp_path))

    assert links.paths("배포 절차") == ("wiki/decisions/tag.md", "wiki/decisions/friday.md")
    assert links.paths("배포 절차", current_only=False)[-1] == "wiki/decisions/old.md"


def test_concepts_are_related_only_through_a_concept_page_in_both_directions(tmp_path: Path) -> None:
    links = links_of(vault(tmp_path))

    assert links.related == {"롤백 절차": ("배포 절차",), "배포 절차": ("롤백 절차",)}


def test_navigation_pages_tie_nothing(tmp_path: Path) -> None:
    links = links_of(vault(tmp_path))

    assert all(bound.path != "wiki/index.md" for pages in links.bound.values() for bound in pages)


def test_prompt_naming_a_concept_gets_its_decisions_then_those_of_a_related_concept(tmp_path: Path) -> None:
    root = vault(tmp_path)
    dictionary = read_concept_dictionary(root)
    docs = (
        doc("wiki/concepts/deploy.md", title="배포 절차", type="concept", status="active", updated=day(30)),
        doc(
            "wiki/decisions/friday.md", title="금요일에는 배포 절차를 시작하지 않는다", type="decision", updated=day(3)
        ),
        doc("wiki/decisions/tag.md", title="태그로 버전을 정한다", type="decision", updated=day(2)),
        doc("wiki/decisions/old.md", title="배포 절차는 수동으로 한다", type="decision", status="superseded"),
        doc("wiki/decisions/undo.md", title="되돌릴 때는 이전 태그를 다시 배포한다", type="decision", updated=day(9)),
        doc("wiki/decisions/pay.md", title="카드 결제만 받는다", type="decision", updated=day(1)),
    )
    log = FakeUsage()

    result = prompt_recall(
        CWD,
        prompt="릴리스 절차 문서를 고쳐줘",
        session_id="s1",
        concepts={"main": dictionary},
        links={"main": read_concept_links(root, dictionary)},
        ports=ports(docs, usage=log),
        now=NOW,
    )

    lines = [line for line in result.text.splitlines() if line.startswith("- [")]
    shown = [line.split("]")[0].removeprefix("- [") for line in lines]
    assert shown == [
        memory_item_id("main", path)
        for path in (
            "wiki/decisions/tag.md",
            "wiki/decisions/friday.md",
            "wiki/concepts/deploy.md",
            "wiki/decisions/undo.md",
        )
    ]
    assert lines[3].endswith("걸린 개념: 릴리스 절차 → 관련 개념: 롤백 절차")
    assert "수동으로" not in result.text and "카드 결제" not in result.text
    assert len(log.events) == 4


def test_at_most_five_memories_are_put_in_front_of_a_prompt(tmp_path: Path) -> None:
    root = tmp_path / "vault"
    page(root, "wiki/concepts/deploy.md", "title: 배포 절차\ntype: concept\nstatus: active")
    docs = []
    for number in range(8):
        path = f"wiki/decisions/d{number}.md"
        page(
            root,
            path,
            f"title: 배포 절차 규칙 {number}\ntype: decision\nstatus: active\nupdated: 2026-11-0{number + 1}",
        )
        docs.append(doc(path, title=f"배포 절차 규칙 {number}", type="decision", updated=day(number)))
    dictionary = read_concept_dictionary(root)

    result = prompt_recall(
        CWD,
        prompt="배포 절차를 알려줘",
        session_id="s1",
        concepts={"main": dictionary},
        links={"main": read_concept_links(root, dictionary)},
        ports=ports(tuple(docs), usage=FakeUsage()),
        now=NOW,
    )

    assert sum(1 for line in result.text.splitlines() if line.startswith("- [")) == 5
