from __future__ import annotations

import hashlib
from dataclasses import FrozenInstanceError, fields, replace
from typing import cast

import pytest

from vault_graph.project.code.code_models import (
    CODE_EXTRACTION_STATUSES,
    CODE_FRESHNESS_STATES,
    CODE_PARSER_SPEC_VERSION,
    CODE_PROJECTION_SCHEMA_VERSION,
    CODE_RELATION_KINDS,
    CODE_SYMBOL_KINDS,
    CodeFileInput,
    CodeFileSnapshot,
    CodeParseDiagnostic,
    CodeParseResult,
    CodeReferenceRecord,
    CodeSymbolRecord,
)


def _file() -> CodeFileSnapshot:
    return CodeFileSnapshot(
        repository_id="demo",
        relative_path="lib/example.py",
        language="python",
        content_hash="a" * 64,
        byte_count=20,
        line_count=3,
        source_revision="content-hash:a",
        is_test_file=False,
        parser_spec_version=CODE_PARSER_SPEC_VERSION,
    )


def _symbol() -> CodeSymbolRecord:
    return CodeSymbolRecord(
        symbol_id="symbol-1",
        repository_id="demo",
        file_id="file-1",
        kind="function",
        language_kind="function_definition",
        name="hello",
        qualified_name="example.hello",
        signature="hello(name)",
        start_line=1,
        end_line=3,
        start_column=0,
        end_column=17,
        content_hash="a" * 64,
        source_revision="content-hash:a",
        parser_spec_version=CODE_PARSER_SPEC_VERSION,
    )


def test_primary_records_are_frozen_and_expose_parser_versions() -> None:
    file = _file()
    symbol = _symbol()

    assert file.parser_spec_version == CODE_PARSER_SPEC_VERSION
    assert symbol.parser_spec_version == CODE_PARSER_SPEC_VERSION
    with pytest.raises(FrozenInstanceError):
        file.line_count = 8  # type: ignore[misc]
    with pytest.raises(FrozenInstanceError):
        symbol.end_line = 8  # type: ignore[misc]


def test_contract_enum_values_are_closed_and_stable() -> None:
    assert CODE_EXTRACTION_STATUSES == ("extracted", "inferred", "ambiguous", "unresolved")
    assert CODE_RELATION_KINDS == ("CONTAINS", "DEFINES", "IMPORTS", "CALLS", "EXTENDS", "IMPLEMENTS", "TESTS")
    assert "function" in CODE_SYMBOL_KINDS
    assert CODE_FRESHNESS_STATES == ("fresh", "stale", "syncing", "partial", "unavailable", "unknown")


def test_primary_records_reject_empty_identity_and_invalid_ranges() -> None:
    with pytest.raises(ValueError, match="repository_id"):
        CodeFileSnapshot(
            repository_id="",
            relative_path="x.py",
            language="python",
            content_hash="a" * 64,
            byte_count=1,
            line_count=1,
            source_revision="rev",
            is_test_file=False,
            parser_spec_version=CODE_PARSER_SPEC_VERSION,
        )

    with pytest.raises(ValueError, match="relative_path"):
        CodeFileSnapshot(
            repository_id="demo",
            relative_path="",
            language="python",
            content_hash="a" * 64,
            byte_count=1,
            line_count=1,
            source_revision="rev",
            is_test_file=False,
            parser_spec_version=CODE_PARSER_SPEC_VERSION,
        )

    with pytest.raises(ValueError, match="line range"):
        CodeSymbolRecord(
            symbol_id="symbol-1",
            repository_id="demo",
            file_id="file-1",
            kind="function",
            language_kind="function_definition",
            name="hello",
            qualified_name="example.hello",
            signature=None,
            start_line=3,
            end_line=2,
            start_column=0,
            end_column=1,
            content_hash="a" * 64,
            source_revision="rev",
            parser_spec_version=CODE_PARSER_SPEC_VERSION,
        )


def test_file_input_rejects_content_hash_mismatch() -> None:
    content = b"def hello():\n    return 1\n"
    with pytest.raises(ValueError, match="content_hash does not match content"):
        CodeFileInput(
            repository_id="demo",
            relative_path="lib/example.py",
            language="python",
            content=content,
            content_hash="a" * 64,
            source_revision="content-hash:a",
            is_test_file=False,
            parser_spec_version=CODE_PARSER_SPEC_VERSION,
        )

    valid = CodeFileInput(
        repository_id="demo",
        relative_path="lib/example.py",
        language="python",
        content=content,
        content_hash=hashlib.sha256(content).hexdigest(),
        source_revision="content-hash:valid",
        is_test_file=False,
        parser_spec_version=CODE_PARSER_SPEC_VERSION,
    )
    assert valid.snapshot().content_hash == hashlib.sha256(content).hexdigest()


def test_parse_result_rejects_dangling_reference_file_identity_and_anchor() -> None:
    expected_file_id = hashlib.sha256(b"code-file-v1\0demo\0lib/example.py").hexdigest()
    valid_reference = CodeReferenceRecord(
        reference_id="reference-1",
        repository_id="demo",
        source_file_id=expected_file_id,
        source_symbol_id=None,
        relation_kind="IMPORTS",
        target_key="other",
        anchor_start_line=3,
        anchor_start_column=0,
        parser_spec_version=CODE_PARSER_SPEC_VERSION,
    )
    valid = CodeParseResult(file=_file(), symbols=(), references=(valid_reference,))
    assert valid.references == (valid_reference,)

    with pytest.raises(ValueError, match="source_file_id"):
        CodeParseResult(file=_file(), symbols=(), references=(replace(valid_reference, source_file_id="other"),))
    with pytest.raises(ValueError, match="anchor_start_line"):
        CodeParseResult(file=_file(), symbols=(), references=(replace(valid_reference, anchor_start_line=0),))
    with pytest.raises(ValueError, match="anchor_start_line"):
        CodeParseResult(file=_file(), symbols=(), references=(replace(valid_reference, anchor_start_line=4),))
    with pytest.raises(ValueError, match="source_symbol_id"):
        CodeParseResult(
            file=_file(),
            symbols=(),
            references=(replace(valid_reference, source_symbol_id="dangling-symbol"),),
        )


def test_nested_sequences_are_normalized_to_immutable_tuples() -> None:
    file = _file()
    symbols = [replace(_symbol(), content_hash=file.content_hash, source_revision=file.source_revision)]
    result = CodeParseResult(
        file=file,
        symbols=cast(tuple[CodeSymbolRecord, ...], symbols),
        references=cast(tuple[CodeReferenceRecord, ...], []),
        diagnostics=cast(tuple[CodeParseDiagnostic, ...], []),
    )
    symbols.append(replace(symbols[0], symbol_id="symbol-2"))

    assert result.symbols == (symbols[0],)
    assert result.references == ()
    assert result.diagnostics == ()


def test_parse_result_requires_matching_source_and_parser_identity() -> None:
    file = _file()
    symbol = CodeSymbolRecord(
        symbol_id="symbol-1",
        repository_id=file.repository_id,
        file_id="file-1",
        kind="function",
        language_kind="function_definition",
        name="hello",
        qualified_name="example.hello",
        signature=None,
        start_line=1,
        end_line=1,
        start_column=0,
        end_column=5,
        content_hash=file.content_hash,
        source_revision=file.source_revision,
        parser_spec_version="other-parser-spec",
    )
    with pytest.raises(ValueError, match="parser_spec_version"):
        CodeParseResult(file=file, symbols=(symbol,), references=())


def test_bool_fields_reject_integer_values() -> None:
    with pytest.raises(ValueError, match="is_test_file must be a bool"):
        replace(_file(), is_test_file=1)  # type: ignore[arg-type]
    content = b"x = 1\n"
    with pytest.raises(ValueError, match="is_test_file must be a bool"):
        CodeFileInput(
            repository_id="demo",
            relative_path="lib/example.py",
            language="python",
            content=content,
            content_hash=hashlib.sha256(content).hexdigest(),
            source_revision="content-hash:valid",
            is_test_file=0,  # type: ignore[arg-type]
            parser_spec_version=CODE_PARSER_SPEC_VERSION,
        )


def test_boundary_records_are_available_without_duplicate_module_types() -> None:
    assert CODE_PROJECTION_SCHEMA_VERSION == "code-projection-v1"
    assert CODE_PARSER_SPEC_VERSION
    expected = {
        CodeFileSnapshot,
        CodeFileInput,
        CodeSymbolRecord,
        CodeReferenceRecord,
        CodeParseDiagnostic,
        CodeParseResult,
    }
    assert len(expected) == 6
    assert all(fields(record) for record in expected)
