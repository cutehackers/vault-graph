from __future__ import annotations

from dataclasses import replace
from pathlib import Path
from typing import cast

from tests.test_context_pack_contract import make_pack
from tests.test_graph_retrieval_contract import make_metadata_evidence_from_graph_ref
from tests.test_graph_store_contract import make_entity, make_relationship
from tests.test_retrieval_result_contract import make_evidence, make_signal, make_store_revisions
from vault_graph.context.pack.context_pack import (
    ContextEvidence,
    ContextEvidenceRef,
    ContextPack,
    ContextPackItem,
    ContextPackSignal,
    ContextPackWarning,
)
from vault_graph.interface.mcp.mcp_tool_serialization import (
    decision_trace_response_to_payload,
    query_scope_to_dict,
    resource_links_for_search,
)
from vault_graph.operation.scope.vault_catalog import QueryScope
from vault_graph.retrieval.graph.graph_retrieval import (
    DecisionTraceResponse,
    DecisionTraceStep,
    GraphRetrievalRevision,
    RelatedItem,
    RelatedResponse,
)
from vault_graph.retrieval.graph.projection.graph_projection import GRAPH_PROJECTION_VERSION
from vault_graph.retrieval.search.retrieval_result import RetrievalResult
from vault_graph.retrieval.search.search_response import SearchResponse, SearchStoreRevision


def make_search_response(*, path: str = "wiki/page.md") -> SearchResponse:
    evidence = replace(make_evidence(vault_id="main"), path=path)
    result = RetrievalResult(
        result_id="main:chunk-1",
        vault_id="main",
        kind="evidence_chunk",
        title=f"{path}#section",
        summary="Body",
        rank=1,
        evidence=(evidence,),
        signals=(make_signal(kind="keyword"),),
        relationship_status="not_applicable",
        warnings=(),
        store_revisions=make_store_revisions(),
    )
    return SearchResponse(
        query_text="GraphRAG",
        requested_scope=QueryScope(vault_ids=("main",), content_scopes=("wiki",)),
        actual_scopes=(QueryScope(vault_ids=("main",), content_scopes=("wiki",)),),
        limit=10,
        result_count=1,
        candidate_count=1,
        dropped_candidate_count=0,
        results=(result,),
        warnings=(),
        degraded=False,
        store_revisions=(
            SearchStoreRevision(
                kind="metadata",
                revision="metadata-1",
                scope_key="main:wiki",
                vault_id="main",
            ),
        ),
        generated_at="2026-06-18T00:00:00+00:00",
    )


def make_pack_with_item() -> ContextPack:
    evidence_ref = ContextEvidenceRef(vault_id="main", document_id="doc-1", chunk_id="chunk-1")
    evidence = ContextEvidence(
        ref=evidence_ref,
        path="wiki/page.md",
        section="Section",
        anchor="section",
        content_hash="chunk-hash",
        raw_sha256="raw-hash",
        metadata_index_revision="metadata-1",
        vault_revision="vault-1",
        excerpt="Evidence excerpt",
        excerpt_token_count=2,
        truncated=False,
        retrieval_reasons=("keyword",),
        warnings=(),
    )
    item = ContextPackItem(
        item_id="item-1",
        item_type="current_state",
        title="Current state",
        summary="Project is ready",
        evidence_refs=(evidence_ref,),
        retrieval_signals=(
            ContextPackSignal(
                kind="keyword",
                rank=1,
                score=0.7,
                explanation="matched goal terms",
            ),
        ),
        relationship_status="not_applicable",
        rank=1,
        warnings=(),
    )
    return replace(make_pack(), current_state=(item,), evidence=(evidence,))


def make_multi_vault_pack_with_warning() -> ContextPack:
    main_ref = ContextEvidenceRef(vault_id="main", document_id="doc-1", chunk_id="chunk-1")
    other_ref = ContextEvidenceRef(vault_id="other", document_id="doc-2", chunk_id="chunk-2")
    main_evidence = ContextEvidence(
        ref=main_ref,
        path="wiki/main.md",
        section=None,
        anchor=None,
        content_hash="main-hash",
        raw_sha256=None,
        metadata_index_revision="metadata-1",
        vault_revision=None,
        excerpt="Main evidence",
        excerpt_token_count=2,
        truncated=False,
        retrieval_reasons=("keyword",),
        warnings=(),
    )
    other_evidence = ContextEvidence(
        ref=other_ref,
        path="wiki/other.md",
        section=None,
        anchor=None,
        content_hash="other-hash",
        raw_sha256=None,
        metadata_index_revision="metadata-1",
        vault_revision=None,
        excerpt="Other evidence",
        excerpt_token_count=2,
        truncated=False,
        retrieval_reasons=("keyword",),
        warnings=(),
    )
    item = ContextPackItem(
        item_id="item-1",
        item_type="current_state",
        title="Cross vault item",
        summary="Uses two vaults",
        evidence_refs=(main_ref, other_ref),
        retrieval_signals=(),
        relationship_status=None,
        rank=1,
        warnings=(),
    )
    return replace(
        make_pack(),
        current_state=(item,),
        evidence=(main_evidence, other_evidence),
        warnings=(
            ContextPackWarning(
                code="other_vault_stale",
                severity="warning",
                message="Other vault evidence is stale",
                affected_vault_ids=("other",),
                evidence_refs=(other_ref,),
            ),
        ),
    )


def make_related_response() -> RelatedResponse:
    source = make_entity("main")
    target = make_entity("main", name="Search")
    relationship = make_relationship(source, target)
    item = RelatedItem(
        rank=1,
        entity=target,
        relationship_path=(relationship,),
        evidence=(make_metadata_evidence_from_graph_ref(relationship.evidence_refs[0]),),
        score=0.9,
        explanation="GraphRAG depends_on Search",
    )
    return RelatedResponse(
        target="GraphRAG",
        resolved_target=source,
        target_candidates=(),
        requested_scope=QueryScope(vault_ids=("main",), content_scopes=("wiki",)),
        actual_scopes=(QueryScope(vault_ids=("main",), content_scopes=("wiki",)),),
        projection_build_id="projection-1",
        graph_projection_version=GRAPH_PROJECTION_VERSION,
        result_count=1,
        items=(item,),
        warnings=(),
        store_revisions=(
            GraphRetrievalRevision(kind="graph", revision="graph-1", scope_key="main:wiki:local", vault_id="main"),
        ),
        generated_at="2026-06-18T00:00:00+00:00",
    )


def make_decision_trace_response() -> DecisionTraceResponse:
    entity = make_entity("main", name="Phase 5")
    step = DecisionTraceStep(
        rank=1,
        role="decision",
        entity=entity,
        relationship_path=(),
        evidence=(make_metadata_evidence_from_graph_ref(entity.evidence_refs[0]),),
        relationship_status="not_applicable",
        explanation="resolved decision",
    )
    return DecisionTraceResponse(
        topic="Phase 5",
        trace_kind="decision",
        resolved_target=entity,
        target_candidates=(),
        requested_scope=QueryScope(vault_ids=("main",), content_scopes=("wiki",)),
        actual_scopes=(QueryScope(vault_ids=("main",), content_scopes=("wiki",)),),
        projection_build_id=None,
        graph_projection_version=GRAPH_PROJECTION_VERSION,
        steps=(step,),
        warnings=(),
        store_revisions=(
            GraphRetrievalRevision(kind="graph", revision="graph-1", scope_key="main:wiki:local", vault_id="main"),
        ),
        generated_at="2026-06-18T00:00:00+00:00",
    )


def test_query_scope_to_dict_preserves_cross_vault_state() -> None:
    scope = QueryScope(vault_ids=("main", "work"), content_scopes=("wiki",), include_cross_vault=True)

    assert query_scope_to_dict(scope) == {
        "vault_ids": ["main", "work"],
        "content_scopes": ["wiki"],
        "include_cross_vault": True,
    }


def test_search_resource_links_use_phase_5b_uri_encoding() -> None:
    response = make_search_response(path="wiki/decisions/phase 5.md")

    links = resource_links_for_search(response)

    assert ("evidence", "vault://main/documents/wiki%2Fdecisions%2Fphase%205.md") in {
        (link.rel, link.uri) for link in links
    }
    assert ("page", "vault://main/pages/wiki%2Fdecisions%2Fphase%205.md") in {(link.rel, link.uri) for link in links}


def test_decision_trace_payload_includes_result_id() -> None:
    response = make_decision_trace_response()
    payload = decision_trace_response_to_payload(response)
    step = cast(list[dict[str, object]], payload["steps"])[0]

    result_id = cast(str, step["result_id"])
    assert result_id.startswith("decision_trace:")
    assert result_id.count(":") == 1
    assert len(result_id) <= 48


def test_graph_result_ids_are_fixed_length_for_unbounded_user_input() -> None:
    decision_trace = replace(make_decision_trace_response(), topic="Phase 5:" + ("x" * 512))

    trace_id = cast(
        str,
        cast(list[dict[str, object]], decision_trace_response_to_payload(decision_trace)["steps"])[0]["result_id"],
    )

    assert trace_id.startswith("decision_trace:")
    assert trace_id.count(":") == 1
    assert len(trace_id) <= 48


def test_tool_serialization_does_not_import_cli_helpers() -> None:
    source = Path("src/vault_graph/interface/mcp/mcp_tool_serialization.py").read_text(encoding="utf-8")

    assert "vault_graph.interface.cli" not in source
