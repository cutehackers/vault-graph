from __future__ import annotations

from pathlib import Path

from tests.test_project_context_service import _Code, _Hit, _Search, _service
from vault_graph.project.context.project_context_models import (
    ProjectContextRequest,
    compact_project_context_value,
    estimate_project_context_tokens,
)
from vault_graph.project.context.project_context_service import LiveRepositoryRef


def test_project_context_serialized_output_stays_within_budget_for_long_evidence_fields(tmp_path: Path) -> None:
    context = _service(tmp_path, code=_Code()).build(ProjectContextRequest(task="x" * 500, max_tokens=512, limit=20))

    assert estimate_project_context_tokens(context) <= context.budget.max_tokens
    assert context.budget.used_tokens == estimate_project_context_tokens(context)


def test_project_context_budget_accounts_for_long_source_uris_and_warnings(tmp_path: Path) -> None:
    class LongEvidenceCode(_Code):
        def search(self, repository: LiveRepositoryRef, task: str, *, limit: int) -> _Search:
            return _Search(
                hits=tuple(
                    _Hit(
                        kind="symbol",
                        relative_path=("nested/" * 300) + f"source_{index}.py",
                        start_line=1,
                        end_line=2,
                        title="function run",
                        summary="def run()",
                        symbol_id=f"symbol-{index}",
                    )
                    for index in range(limit)
                ),
                warnings=("code_live_files_skipped", "code_live_read_truncated"),
                truncated=True,
            )

    context = _service(tmp_path, code=LongEvidenceCode()).build(
        ProjectContextRequest(task="Bound long evidence", max_tokens=512, limit=20)
    )

    assert estimate_project_context_tokens(context) <= 512
    assert context.budget.omitted_evidence > 0


def test_project_context_compaction_summarizes_all_oversized_arrays() -> None:
    compacted = compact_project_context_value(
        {
            "vault_ids": tuple(f"vault-{index}" for index in range(100)),
            "content_scopes": tuple(f"scope-{index}" for index in range(100)),
            "evidence_mappings": tuple(
                (f"code:{index}", f"vault:vault:doc-{index}:chunk-{index}") for index in range(100)
            ),
        }
    )

    assert isinstance(compacted, dict)
    for field in ("vault_ids", "content_scopes", "evidence_mappings"):
        values = compacted[field]
        assert isinstance(values, (tuple, list))
        assert len(values) == 9
        marker = values[-1]
        assert isinstance(marker, dict)
        assert "omitted_count" in marker
