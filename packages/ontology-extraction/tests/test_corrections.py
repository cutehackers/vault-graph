from __future__ import annotations

import json
import threading
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

import pytest
from test_typed import ENTITIES, NAMED, PAIRS, TEXT, FakeClient

from ontology_extraction import SourceDocument, record, review, run_typed
from ontology_extraction import corrections as fixes
from ontology_extraction.cli import main
from ontology_extraction.models import MergedOntology

USES = {"source": "국세청", "predicate": "uses", "target": "AI 기반 자동검사시스템",
        "factuality": "asserted"}
LOCATED = {"source": "시스템", "predicate": "locatedIn", "target": "세무서",
           "factuality": "negated"}


def extracted() -> MergedOntology:
    client = FakeClient([ENTITIES, PAIRS, *NAMED])
    return run_typed([SourceDocument("a.md", TEXT)], client, progress=lambda _: None).ontology


def correction(number: int, **fields: Any) -> fixes.Correction:
    return fixes.Correction(id=f"c{number}", **fields)


def triples(onto: MergedOntology) -> list[tuple[str, str, str, str | None]]:
    return [(r.source, r.predicate, r.target, r.factuality) for r in onto.relationships]


def test_relation_corrections_confirm_reject_change_and_add() -> None:
    onto = extracted()
    made = [
        correction(1, action="confirm_relation", relation=LOCATED),  # named by an alias
        correction(2, action="change_relation", relation=USES, to={**USES, "predicate": "creates"}),
        correction(3, action="add_relation",
                   relation={"source": "세무서", "predicate": "partOf", "target": "국세청",
                             "factuality": "asserted"}),
        correction(4, action="reject_relation", relation=LOCATED),
    ]
    fixed, outcomes = fixes.apply(onto, made[:3])
    assert set(outcomes.values()) == {"applied"}
    by_name = {r.predicate: r for r in fixed.relationships}
    assert by_name["locatedIn"].decision == "accepted"
    assert by_name["locatedIn"].corrected == "confirmed"
    assert by_name["creates"].corrected == "changed" and by_name["creates"].evidence
    assert by_name["partOf"].corrected == "added"
    assert triples(onto) == [tuple(USES.values()),
                             ("AI 기반 자동검사시스템", "locatedIn", "세무서", "negated")]

    fixed, outcomes = fixes.apply(onto, made)
    assert "locatedIn" not in [r.predicate for r in fixed.relationships]
    assert outcomes["c4"] == "applied"


def test_entity_corrections_rename_merge_kind_and_reject() -> None:
    onto = extracted()
    made = [
        correction(1, action="rename", entity="국세청", value="National Tax Service"),
        correction(2, action="set_kind", entity="National Tax Service", value="장소"),
        correction(3, action="merge", entity="세무서", value="국세청"),
        correction(4, action="reject_entity", entity="시스템"),
    ]
    fixed, outcomes = fixes.apply(onto, made[:3])
    assert set(outcomes.values()) == {"applied"}
    assert [e.name for e in fixed.entities] == ["National Tax Service", "AI 기반 자동검사시스템"]
    tax = fixed.entities[0]
    assert tax.aliases == ["국세청", "세무서"] and tax.kind == "장소"
    # The line that pointed at 세무서 now points at the merged entity.
    assert ("AI 기반 자동검사시스템", "locatedIn", "National Tax Service", "negated") in triples(fixed)
    # `uses` wants an agent as its first end, so the new kind fails its check.
    uses = next(r for r in fixed.relationships if r.predicate == "uses")
    assert uses.checks["kinds_fit"] is (uses.decision == "accepted")

    fixed, _ = fixes.apply(onto, made)
    assert [e.name for e in fixed.entities] == ["National Tax Service"]
    assert fixed.relationships == []


def test_corrections_judge_another_models_output() -> None:
    made = [
        correction(1, action="reject_relation", relation=USES),
        correction(2, action="confirm_relation", relation=LOCATED),
        correction(3, action="set_kind", entity="세무서", value="조직"),
        correction(4, action="add_relation",
                   relation={"source": "세무서", "predicate": "partOf", "target": "국세청",
                             "factuality": "asserted"}),
    ]
    _, outcomes = fixes.apply(extracted(), made)
    assert fixes.judge(made, outcomes) == {
        "entities": {"right": 0, "wrong": 1, "missed": 0},
        "relations": {"right": 1, "wrong": 1, "missed": 1},
    }
    # A model that wrote neither line and already had the kind and the missing line.
    other = MergedOntology.model_validate({
        "entities": [{"name": "국세청", "kind": "조직"}, {"name": "세무서", "kind": "조직"}],
        "relationships": [{"source": "세무서", "predicate": "partOf", "target": "국세청",
                           "factuality": "asserted"}],
    })
    _, outcomes = fixes.apply(other, made)
    assert fixes.judge(made, outcomes) == {
        "entities": {"right": 1, "wrong": 0, "missed": 0},
        "relations": {"right": 1, "wrong": 0, "missed": 1},
    }


def test_a_correction_must_carry_what_its_action_needs() -> None:
    with pytest.raises(ValueError, match="needs relation"):
        fixes.Correction(action="reject_relation", entity="국세청")


def test_file_keeps_corrections_in_order_and_takes_one_back(tmp_path: Path) -> None:
    path = tmp_path / "corrections.jsonl"
    first = fixes.append(path, fixes.Correction(action="reject_entity", entity="세무서"))
    second = fixes.append(path, fixes.Correction(action="reject_relation", relation=USES))
    assert first.id and first.time and [c.id for c in fixes.load(path)] == [first.id, second.id]
    assert fixes.remove(path, first.id) and not fixes.remove(path, first.id)
    assert [c.action for c in fixes.load(path)] == ["reject_relation"]


def fake_clients(monkeypatch: Any) -> None:
    """Every model gets the same answers, except that `second` finds no relations."""

    def client(args: Any, model: str | None = None, base_url: str | None = None) -> FakeClient:
        answers = [ENTITIES, {"pairs": []}] if model == "second" else [ENTITIES, PAIRS, *NAMED]
        fake = FakeClient(answers)
        fake.model = model or "main"
        fake.list_models = lambda: [fake.model]  # type: ignore[attr-defined]
        return fake

    monkeypatch.setattr("ontology_extraction.cli._client", client)


def run_extract(tmp_path: Path) -> Path:
    (tmp_path / "a.md").write_text(TEXT, encoding="utf-8")
    out = tmp_path / "out"
    code = main(["extract", str(tmp_path / "a.md"), "--out", str(out), "--pipeline", "typed",
                 "--format", "json", "--no-cache", "--model", "main", "--shadow-model", "second"])
    assert code == 0
    return out


def test_extract_runs_both_models_records_them_and_applies_corrections(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    out = run_extract(tmp_path)
    assert sorted(p.name for p in (out / "extracted").iterdir()) == ["main.json", "second.json"]
    row = record.load_history(out)[-1]
    assert [m["model"] for m in row["models"]] == ["main", "second"]
    assert [m["relations"] for m in row["models"]] == [2, 0]
    assert row["agreement"]["entities"]["shared"] == 3

    fixes.append(out / "corrections.jsonl", fixes.Correction(action="reject_relation", relation=USES))
    run_extract(tmp_path)
    saved = json.loads((out / "ontology.json").read_text(encoding="utf-8"))
    assert [r["predicate"] for r in saved["relationships"]] == ["locatedIn"]
    # The untouched output stays on disk, and the history says who wrote the rejected line.
    assert len(record.load_extracted(out)["main"].relationships) == 2
    row = record.load_history(out)[-1]
    assert [m["judged"]["relations"]["wrong"] for m in row["models"]] == [1, 0]
    assert main(["history", str(out)]) == 0


def call(url: str, method: str, token: str = "", body: Any = None) -> tuple[int, Any]:
    data = json.dumps(body).encode("utf-8") if body is not None else None
    request = urllib.request.Request(url, data=data, method=method, headers={"X-Token": token})
    try:
        with urllib.request.urlopen(request, timeout=5) as response:
            return response.status, response.read().decode("utf-8")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8")


def test_review_server_saves_corrections_and_refuses_requests_without_the_token(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    out = run_extract(tmp_path)
    session = review.Session(out, out / "corrections.jsonl", "https://example.org/onto#")
    server = review.make_server(session, 0)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_address[1]}"
    try:
        status, page = call(f"{url}/", "GET")
        assert status == 200 and session.token in page

        reject = {"action": "reject_relation", "relation": USES}
        assert call(f"{url}/corrections", "POST", "wrong", reject)[0] == 403
        assert call(f"{url}/corrections", "POST", session.token, {"action": "merge"})[0] == 400
        status, body = call(f"{url}/corrections", "POST", session.token, reject)
        data = json.loads(body)
        assert status == 200 and [r["predicate"] for r in data["relationships"]] == ["locatedIn"]
        assert data["corrections"][0]["outcome"] == "applied"
        saved = json.loads((out / "ontology.json").read_text(encoding="utf-8"))
        assert len(saved["relationships"]) == 1

        made = data["corrections"][0]["id"]
        status, body = call(f"{url}/corrections/{made}", "DELETE", session.token)
        assert status == 200 and len(json.loads(body)["relationships"]) == 2
    finally:
        server.shutdown()
        server.server_close()
    # The session left one line, brought up to date by its second change.
    events = [row["event"] for row in record.load_history(out)]
    assert events == ["extract", "review"]
    assert record.load_history(out)[-1]["corrections"] == 0


def test_a_kind_chosen_again_replaces_the_earlier_choice(tmp_path: Path) -> None:
    path = tmp_path / "corrections.jsonl"
    fixes.append(path, fixes.Correction(action="set_kind", entity="국세청", value="사람"))
    fixes.append(path, fixes.Correction(action="set_kind", entity="국세청", value="조직"))
    made = fixes.load(path)
    assert [c.value for c in made] == ["조직"]
    # The person went back to the model's own kind, so the model was right, once.
    _, outcomes = fixes.apply(extracted(), made)
    assert fixes.judge(made, outcomes)["entities"] == {"right": 1, "wrong": 0, "missed": 0}


def test_corrections_that_depend_on_an_earlier_one_are_found() -> None:
    made = [
        correction(1, action="rename", entity="세무서", value="세무서 2"),
        correction(2, action="reject_relation", relation=USES),
        correction(3, action="set_kind", entity="세무서 2", value="장소"),  # by the new name
        correction(4, action="set_kind", entity="국세청", value="장소"),
    ]
    onto = extracted()
    assert [c.id for c in fixes.needed_by(onto, made, "c1")] == ["c3"]
    assert fixes.needed_by(onto, made, "c2") == []


def test_a_change_that_would_join_an_entity_to_itself_is_not_made() -> None:
    made = [correction(1, action="change_relation", relation=USES, to={**USES, "target": "국세청"})]
    fixed, outcomes = fixes.apply(extracted(), made)
    assert outcomes == {"c1": "absent"} and len(fixed.relationships) == 2


def test_lines_written_by_hand_get_ids_and_bad_input_is_refused(tmp_path: Path) -> None:
    path = tmp_path / "corrections.jsonl"
    line = json.dumps({"action": "reject_relation", "relation": USES}, ensure_ascii=False)
    path.write_text(f"{line}\n{line}\n", encoding="utf-8")
    assert [c.id for c in fixes.load(path)] == ["line-1", "line-2"]
    with pytest.raises(ValueError):
        fixes.Correction(action="add_relation", relation={**USES, "predicate": ""})


def test_extract_reads_corrections_first_and_drops_outputs_of_other_models(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    out = run_extract(tmp_path)
    record.save_extracted(out, "an-earlier-model", extracted())
    (out / "history.jsonl").open("a", encoding="utf-8").write('{"time": "cut sho')
    run_extract(tmp_path)
    assert sorted(record.load_extracted(out)) == ["main", "second"]
    assert [row["event"] for row in record.load_history(out)] == ["extract", "extract"]

    (out / "corrections.jsonl").write_text("not json\n", encoding="utf-8")
    before = (out / "ontology.json").read_text(encoding="utf-8")
    assert main(["extract", str(tmp_path / "a.md"), "--out", str(out), "--pipeline", "typed"]) == 2
    assert (out / "ontology.json").read_text(encoding="utf-8") == before


def test_review_server_refuses_an_undo_others_depend_on_and_odd_requests(
    tmp_path: Path, monkeypatch: Any
) -> None:
    fake_clients(monkeypatch)
    out = run_extract(tmp_path)
    session = review.Session(out, out / "corrections.jsonl", "https://example.org/onto#")
    server = review.make_server(session, 0)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_address[1]}"
    try:
        def post(body: Any, token: str = session.token) -> tuple[int, Any]:
            return call(f"{url}/corrections", "POST", token, body)

        status, body = post({"action": "rename", "entity": "세무서", "value": "세무서 2"})
        rename = json.loads(body)["corrections"][0]["id"]
        assert post({"action": "set_kind", "entity": "세무서 2", "value": "장소"})[0] == 200
        status, body = call(f"{url}/corrections/{rename}", "DELETE", session.token)
        assert status == 409 and json.loads(body)["refused"] is True
        assert len(fixes.load(out / "corrections.jsonl")) == 2

        # A relationship written into a typed ontology uses its lists.
        added = {"source": "세무서 2", "predicate": "madeUp", "target": "국세청", "factuality": "asserted"}
        assert post({"action": "add_relation", "relation": added})[0] == 400
        assert post({"action": "add_relation", "relation": {**added, "predicate": "partOf",
                                                            "factuality": None}})[0] == 400
        assert post({"action": "reject_relation", "relation": USES}, "tökén")[0] == 403

        request = urllib.request.Request(f"{url}/", headers={"Host": "evil.example"})
        with pytest.raises(urllib.error.HTTPError) as refused:
            urllib.request.urlopen(request, timeout=5)
        assert refused.value.code == 403
    finally:
        server.shutdown()
        server.server_close()
