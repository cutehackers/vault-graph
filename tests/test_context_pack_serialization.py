from __future__ import annotations

import json
import math
from dataclasses import replace

import pytest

from tests.test_context_pack_contract import make_pack, make_pack_with_warning
from vault_graph.context.pack.context_pack import (
    ContextEvidenceRef,
    ContextPackItem,
    ContextPackSignal,
)
from vault_graph.context.pack.context_pack_serialization import render_context_pack_json, with_computed_pack_id
from vault_graph.errors import ContextPackError


def test_context_pack_json_keeps_null_optional_fields_and_sorted_keys() -> None:
    pack = make_pack_with_warning()
    rendered = render_context_pack_json(pack)
    payload = json.loads(rendered)

    assert rendered.endswith("\n")
    assert payload["backend"]["graph_store"]["name"] is None
    assert payload["warnings"][0]["scope_key"] is None
    assert list(payload.keys()) == sorted(payload.keys())


def test_pack_id_excludes_generated_at() -> None:
    first = with_computed_pack_id(make_pack(generated_at="2026-06-12T00:00:00+00:00"))
    second = with_computed_pack_id(make_pack(generated_at="2026-06-12T01:00:00+00:00"))

    assert first.pack_id == second.pack_id
    assert len(first.pack_id) == 64


def test_context_pack_json_rejects_non_finite_float_scores() -> None:
    ref = ContextEvidenceRef("main", "doc-1", "chunk-1")
    item = ContextPackItem(
        item_id="item-1",
        item_type="page",
        title="Page",
        summary="Summary",
        evidence_refs=(ref,),
        retrieval_signals=(ContextPackSignal(kind="vector", rank=1, score=math.nan, explanation="vector matched"),),
        relationship_status=None,
        rank=1,
        warnings=(),
    )
    pack = replace(make_pack(), relevant_pages=(item,))

    with pytest.raises(ContextPackError, match="non-finite float"):
        render_context_pack_json(pack)
