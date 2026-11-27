"""Claude CLI and `llama-server` fact extractor adapters.

Spec 2026-11-16 D17, I2, I9, F11, A13. Every test fakes the child process or the HTTP call, so no test runs a
real extraction.
"""

from __future__ import annotations

import ast
import io
import json
import subprocess
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

import pytest

from vault_graph.interface.composition.adapters.claude_fact_extractor import (
    ClaudeFactExtractor,
    build_facts_prompt,
    facts_schema,
    parse_facts_answer,
)
from vault_graph.interface.composition.adapters.fact_cache import (
    FACT_SCHEMA_VERSION,
    CachedFact,
    FactCache,
    candidates_hash,
)
from vault_graph.interface.composition.adapters.fact_extractor import (
    FACT_KINDS,
    MAX_CONCEPTS,
    ExtractedFact,
    FactExchange,
    FactExtractor,
    FactExtractorUnavailable,
    FactOutputInvalid,
)
from vault_graph.interface.composition.adapters.llama_fact_extractor import LlamaFactExtractor
from vault_graph.operation.concepts.concept_dictionary import valid_concept

EXCHANGES = [
    FactExchange(exchange_id="x0001", date="2023-05-20", text="사용자: 물려받은 보석 감정을 어디서 받나요?"),
    FactExchange(exchange_id="x0002", date="2023-05-21", text="User: I moved to Lisbon last week."),
]

SRC = Path(__file__).resolve().parents[1] / "src" / "vault_graph"


def _answer(*facts: dict[str, Any]) -> str:
    return json.dumps({"facts": list(facts)}, ensure_ascii=False)


class FakeRun:
    """Stands in for `subprocess.run` and records each call."""

    def __init__(self, stdout: str = "", returncode: int = 0, stderr: str = "", error: Exception | None = None):
        self.stdout = stdout
        self.returncode = returncode
        self.stderr = stderr
        self.error = error
        self.calls: list[dict[str, Any]] = []

    def __call__(self, args: list[str], **kwargs: Any) -> subprocess.CompletedProcess[str]:
        self.calls.append({"args": args, **kwargs})
        if self.error is not None:
            raise self.error
        return subprocess.CompletedProcess(args, self.returncode, stdout=self.stdout, stderr=self.stderr)


@pytest.fixture
def fake_run(monkeypatch: pytest.MonkeyPatch) -> FakeRun:
    fake = FakeRun(
        stdout=_answer(
            {
                "text": "사용자는 물려받은 보석 감정을 알아보고 있다.",
                "date": "2023-05-20",
                "exchange_id": "x0001",
                "kind": "question",
                "concepts": [],
            }
        )
    )
    monkeypatch.setattr(subprocess, "run", fake)
    return fake


class FakeResponse(io.BytesIO):
    def __enter__(self) -> FakeResponse:
        return self

    def __exit__(self, *exc: object) -> None:
        self.close()


class FakeUrlopen:
    """Stands in for `urllib.request.urlopen` and records each request."""

    def __init__(self, body: bytes = b"", error: Exception | None = None):
        self.body = body
        self.error = error
        self.requests: list[tuple[urllib.request.Request, float | None]] = []

    def __call__(self, request: urllib.request.Request, timeout: float | None = None) -> FakeResponse:
        self.requests.append((request, timeout))
        if self.error is not None:
            raise self.error
        return FakeResponse(self.body)


def _chat_body(content: str) -> bytes:
    return json.dumps({"choices": [{"message": {"role": "assistant", "content": content}}]}).encode("utf-8")


@pytest.fixture
def fake_urlopen(monkeypatch: pytest.MonkeyPatch) -> FakeUrlopen:
    fake = FakeUrlopen(
        _chat_body(
            _answer(
                {
                    "text": "The user moved to Lisbon.",
                    "date": "2023-05-14",
                    "exchange_id": "x0002",
                    "kind": "change",
                    "concepts": [],
                }
            )
        )
    )
    monkeypatch.setattr(urllib.request, "urlopen", fake)
    return fake


# Claude CLI adapter


def test_claude_runs_the_fixed_command_without_bare(fake_run: FakeRun) -> None:
    extractor = ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5")

    extractor.extract(EXCHANGES)

    (call,) = fake_run.calls
    args = call["args"]
    assert args == [
        "claude",
        "-p",
        "--model",
        "claude-sonnet-5-5",
        "--json-schema",
        json.dumps(facts_schema(())),
        "--no-session-persistence",
        "--tools",
        "",
        "--strict-mcp-config",
    ]
    assert "--bare" not in args
    assert call["timeout"] > 0


def test_claude_default_model_is_sonnet() -> None:
    extractor = ClaudeFactExtractor()

    assert extractor.extractor == "claude"
    assert extractor.model == "claude-sonnet-5-5"
    assert isinstance(extractor, FactExtractor)


def test_claude_child_environment_drops_api_key_and_marks_child(
    fake_run: FakeRun, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ANTHROPIC_API_KEY", "sk-should-not-pass")
    monkeypatch.setenv("PATH", "/usr/bin:/bin")

    ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)

    env = fake_run.calls[0]["env"]
    assert "ANTHROPIC_API_KEY" not in env
    assert env["VAULT_GRAPH_FACTS_CHILD"] == "1"
    assert env["PATH"] == "/usr/bin:/bin"


def test_claude_prompt_goes_to_stdin_and_asks_for_the_session_language(fake_run: FakeRun) -> None:
    ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)

    call = fake_run.calls[0]
    prompt = call["input"]
    assert all(EXCHANGES[0].text not in arg for arg in call["args"])
    assert "사용자: 물려받은 보석 감정을 어디서 받나요?" in prompt
    assert "x0001" in prompt and "2023-05-20" in prompt
    assert "x0002" in prompt and "2023-05-21" in prompt
    assert "same language" in prompt
    assert "Do not translate" in prompt
    assert "YYYY-MM-DD" in prompt
    assert "exchange_id" in prompt


def test_claude_returns_facts_in_the_session_language(fake_run: FakeRun) -> None:
    facts = ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)

    assert facts == [
        ExtractedFact(
            text="사용자는 물려받은 보석 감정을 알아보고 있다.", date="2023-05-20", exchange_id="x0001", kind="question"
        )
    ]


def test_claude_with_no_exchanges_does_not_run(fake_run: FakeRun) -> None:
    assert ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract([]) == []
    assert fake_run.calls == []


@pytest.mark.parametrize(
    "error",
    [FileNotFoundError("claude"), subprocess.TimeoutExpired(["claude"], 1), PermissionError("claude")],
)
def test_claude_that_cannot_run_is_unavailable(monkeypatch: pytest.MonkeyPatch, error: Exception) -> None:
    monkeypatch.setattr(subprocess, "run", FakeRun(error=error))

    with pytest.raises(FactExtractorUnavailable):
        ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)


def test_claude_nonzero_exit_is_unavailable(monkeypatch: pytest.MonkeyPatch) -> None:
    fake = FakeRun(stdout="Claude usage limit reached", returncode=1, stderr="Not logged in")
    monkeypatch.setattr(subprocess, "run", fake)

    with pytest.raises(FactExtractorUnavailable, match="exit 1"):
        ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)


@pytest.mark.parametrize(
    "stdout",
    [
        "",
        "not json",
        "[]",
        json.dumps({"items": []}),
        json.dumps({"facts": "x"}),
        _answer({"text": "a", "date": "2023-05-20"}),
        _answer({"text": "a", "date": "20-05-2023", "exchange_id": "x0001", "kind": "other", "concepts": []}),
        _answer({"text": "a", "date": "2023-02-30", "exchange_id": "x0001", "kind": "other", "concepts": []}),
        _answer({"text": "a" * 401, "date": "2023-05-20", "exchange_id": "x0001", "kind": "other", "concepts": []}),
        _answer({"text": 3, "date": "2023-05-20", "exchange_id": "x0001", "kind": "other", "concepts": []}),
    ],
)
def test_claude_answer_off_schema_is_invalid(monkeypatch: pytest.MonkeyPatch, stdout: str) -> None:
    monkeypatch.setattr(subprocess, "run", FakeRun(stdout=stdout))

    with pytest.raises(FactOutputInvalid):
        ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)


def test_facts_with_unknown_exchange_or_empty_text_are_dropped_and_text_is_one_line(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    stdout = _answer(
        {
            "text": "  The user moved\nto Lisbon.  ",
            "date": "2023-05-14",
            "exchange_id": "x0002",
            "kind": "change",
            "concepts": [],
        },
        {"text": "   ", "date": "2023-05-20", "exchange_id": "x0001", "kind": "other", "concepts": []},
        {"text": "Invented.", "date": "2023-05-20", "exchange_id": "x9999", "kind": "decision", "concepts": []},
    )
    monkeypatch.setattr(subprocess, "run", FakeRun(stdout=stdout))

    facts = ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(EXCHANGES)

    assert facts == [
        ExtractedFact(text="The user moved to Lisbon.", date="2023-05-14", exchange_id="x0002", kind="change")
    ]


def test_facts_schema_matches_the_contract_fields() -> None:
    item = facts_schema(())["properties"]["facts"]["items"]
    assert sorted(item["required"]) == ["concepts", "date", "exchange_id", "kind", "text"]
    assert item["properties"]["kind"] == {"type": "string", "enum": list(FACT_KINDS)}
    assert set(FACT_KINDS) == {"decision", "change", "problem", "preference", "question", "other"}
    assert item["properties"]["text"]["maxLength"] == 400
    assert item["properties"]["text"]["minLength"] == 1
    assert item["additionalProperties"] is False


# Fact kinds (spec 2026-11-26-session-facts-v2-input-2 D8, F12, A8)


def _fact(**extra: Any) -> dict[str, Any]:
    return {"text": "The user chose Postgres.", "date": "2023-05-21", "exchange_id": "x0002", "concepts": [], **extra}


def test_kind_decision_is_kept_and_other_becomes_none() -> None:
    facts = parse_facts_answer(_answer(_fact(kind="decision"), _fact(kind="other")), EXCHANGES)

    assert [fact.kind for fact in facts] == ["decision", None]


@pytest.mark.parametrize("kind", ["decision", "change", "problem", "preference", "question"])
def test_every_named_kind_is_kept(kind: str) -> None:
    (fact,) = parse_facts_answer(_answer(_fact(kind=kind)), EXCHANGES)

    assert fact.kind == kind


@pytest.mark.parametrize("answer", [_answer(_fact()), _answer(_fact(kind="Decision")), _answer(_fact(kind="note"))])
def test_missing_or_unknown_kind_is_invalid(answer: str) -> None:
    with pytest.raises(FactOutputInvalid):
        parse_facts_answer(answer, EXCHANGES)


def test_extra_key_beside_kind_is_invalid() -> None:
    with pytest.raises(FactOutputInvalid):
        parse_facts_answer(_answer(_fact(kind="decision", anchors=["src/a.py"])), EXCHANGES)


def test_extracted_fact_kind_defaults_to_none() -> None:
    assert ExtractedFact(text="a", date="2023-05-20", exchange_id="x0001").kind is None


def test_prompt_names_the_five_kinds_and_other() -> None:
    prompt = build_facts_prompt(EXCHANGES)

    for kind in ("decision", "change", "problem", "preference", "question", "other"):
        assert kind in prompt
    assert '"kind"' in prompt


def test_fact_cache_is_version_3_and_keeps_kind(tmp_path: Path) -> None:
    cache = FactCache(tmp_path)
    facts = [CachedFact(text="a", date="2023-05-20", kind="decision"), CachedFact(text="b", date="2023-05-21")]

    cache.put("claude", "m", "h" * 64, candidates_hash(()), facts)

    assert FACT_SCHEMA_VERSION == 3
    assert cache.get("claude", "m", "h" * 64, candidates_hash(())) == facts
    (entry,) = tmp_path.rglob("*.json")
    stored = json.loads(entry.read_text(encoding="utf-8"))["facts"]
    assert stored == [
        {"text": "a", "date": "2023-05-20", "kind": "decision", "concepts": []},
        {"text": "b", "date": "2023-05-21", "kind": None, "concepts": []},
    ]


def test_fact_cache_entry_with_bad_kind_is_a_miss(tmp_path: Path) -> None:
    cache = FactCache(tmp_path)
    cache.put("claude", "m", "h" * 64, candidates_hash(()), [CachedFact(text="a", date="2023-05-20", kind="decision")])
    (entry,) = tmp_path.rglob("*.json")
    payload = json.loads(entry.read_text(encoding="utf-8"))
    payload["facts"][0]["kind"] = "note"
    entry.write_text(json.dumps(payload), encoding="utf-8")

    assert cache.get("claude", "m", "h" * 64, candidates_hash(())) is None


# llama-server adapter


def test_llama_posts_chat_completion_with_schema_to_the_configured_endpoint(fake_urlopen: FakeUrlopen) -> None:
    extractor = LlamaFactExtractor(endpoint="http://127.0.0.1:9999/", model="/models/qwen.gguf")

    facts = extractor.extract(EXCHANGES)

    assert facts == [
        ExtractedFact(text="The user moved to Lisbon.", date="2023-05-14", exchange_id="x0002", kind="change")
    ]
    ((request, timeout),) = fake_urlopen.requests
    assert request.full_url == "http://127.0.0.1:9999/v1/chat/completions"
    assert request.get_method() == "POST"
    assert request.get_header("Content-type") == "application/json"
    assert request.get_header("Authorization") is None
    assert timeout is not None and timeout > 0
    assert isinstance(request.data, bytes)
    body = json.loads(request.data)
    assert body["model"] == "/models/qwen.gguf"
    assert body["response_format"] == {
        "type": "json_schema",
        "json_schema": {"name": "session_facts", "strict": True, "schema": facts_schema(())},
    }
    # Thinking models such as Qwen3.5 would spend thousands of tokens reasoning before the JSON answer.
    assert body["response_format"]["json_schema"]["schema"]["properties"]["facts"]["items"]["required"] == [
        "text",
        "date",
        "exchange_id",
        "kind",
        "concepts",
    ]
    assert body["chat_template_kwargs"] == {"enable_thinking": False}
    prompt = body["messages"][-1]["content"]
    assert body["messages"][-1]["role"] == "user"
    assert "사용자: 물려받은 보석 감정을 어디서 받나요?" in prompt
    assert "same language" in prompt


def test_llama_names_itself_and_its_model() -> None:
    extractor = LlamaFactExtractor(endpoint="http://127.0.0.1:8080", model="/models/qwen.gguf")

    assert extractor.extractor == "llama-server"
    assert extractor.model == "/models/qwen.gguf"
    assert isinstance(extractor, FactExtractor)


def test_llama_with_no_exchanges_does_not_call(fake_urlopen: FakeUrlopen) -> None:
    assert LlamaFactExtractor(endpoint="http://127.0.0.1:8080", model="m").extract([]) == []
    assert fake_urlopen.requests == []


@pytest.mark.parametrize(
    "error",
    [
        urllib.error.URLError(ConnectionRefusedError(61, "Connection refused")),
        urllib.error.HTTPError("http://127.0.0.1:8080/v1/chat/completions", 503, "Loading model", {}, None),  # type: ignore[arg-type]
        TimeoutError("timed out"),
        ConnectionResetError(54, "reset"),
    ],
)
def test_llama_that_does_not_answer_is_unavailable(monkeypatch: pytest.MonkeyPatch, error: Exception) -> None:
    monkeypatch.setattr(urllib.request, "urlopen", FakeUrlopen(error=error))

    with pytest.raises(FactExtractorUnavailable):
        LlamaFactExtractor(endpoint="http://127.0.0.1:8080", model="m").extract(EXCHANGES)


@pytest.mark.parametrize(
    "body",
    [
        b"not json",
        json.dumps({"choices": []}).encode(),
        json.dumps({"choices": [{"message": {"content": None}}]}).encode(),
        _chat_body("not json"),
        _chat_body(_answer({"text": "a", "date": "2023-05-20"})),
    ],
)
def test_llama_answer_off_schema_is_invalid(monkeypatch: pytest.MonkeyPatch, body: bytes) -> None:
    monkeypatch.setattr(urllib.request, "urlopen", FakeUrlopen(body))

    with pytest.raises(FactOutputInvalid):
        LlamaFactExtractor(endpoint="http://127.0.0.1:8080", model="m").extract(EXCHANGES)


# Concepts (spec 2026-11-27-concept-dictionary-facts D5, D6, I1, F3-F5, A5, A6)

CANDIDATE_EXCHANGES = [
    FactExchange(
        exchange_id="x0001",
        date="2023-05-20",
        text="사용자: 사실 계약을 고치자.",
        candidates=("사실 계약", "facts contract"),
    ),
    FactExchange(exchange_id="x0002", date="2023-05-21", text="User: index the wiki.", candidates=("wiki index",)),
]


def _concept_item(schema: dict[str, Any]) -> dict[str, Any]:
    concepts: dict[str, Any] = schema["properties"]["facts"]["items"]["properties"]["concepts"]
    return concepts


def test_facts_schema_offers_the_candidates_or_a_new_phrase() -> None:
    schema = facts_schema(["a", "b"])

    item = schema["properties"]["facts"]["items"]
    assert "concepts" in item["required"]
    concepts = _concept_item(schema)
    assert concepts["type"] == "array"
    assert concepts["maxItems"] == MAX_CONCEPTS == 8
    assert concepts["items"] == {
        "anyOf": [{"type": "string", "enum": ["a", "b"]}, {"type": "string", "pattern": "^new:"}]
    }


def test_facts_schema_without_candidates_has_only_the_new_pattern() -> None:
    assert _concept_item(facts_schema(()))["items"] == {"type": "string", "pattern": "^new:"}


def test_prompt_gives_each_exchange_its_candidates_and_the_concept_rules() -> None:
    prompt = build_facts_prompt(CANDIDATE_EXCHANGES)

    payload = json.loads(prompt[prompt.index("[\n") :])
    assert [item["candidates"] for item in payload] == [["사실 계약", "facts contract"], ["wiki index"]]
    assert "new:" in prompt
    assert "exactly" in prompt
    assert '"concepts"' in prompt


def test_claude_command_carries_the_schema_of_its_call(fake_run: FakeRun) -> None:
    ClaudeFactExtractor(endpoint=None, model="claude-sonnet-5-5").extract(CANDIDATE_EXCHANGES)

    args = fake_run.calls[0]["args"]
    schema = json.loads(args[args.index("--json-schema") + 1])
    assert schema == facts_schema(["사실 계약", "facts contract", "wiki index"])
    assert "사실 계약" in fake_run.calls[0]["input"]


def test_llama_request_carries_the_schema_of_its_call(fake_urlopen: FakeUrlopen) -> None:
    LlamaFactExtractor(endpoint="http://127.0.0.1:8080", model="m").extract(CANDIDATE_EXCHANGES)

    ((request, _timeout),) = fake_urlopen.requests
    assert isinstance(request.data, bytes)
    body = json.loads(request.data)
    assert body["response_format"]["json_schema"]["schema"] == facts_schema(
        ["사실 계약", "facts contract", "wiki index"]
    )


def _concept_fact(exchange_id: str, concepts: Any) -> dict[str, Any]:
    return {
        "text": "a fact",
        "date": "2023-05-20",
        "exchange_id": exchange_id,
        "kind": "decision",
        "concepts": concepts,
    }


def test_only_the_bad_concepts_are_dropped() -> None:
    answer = _answer(
        _concept_fact(
            "x0001",
            [
                "사실 계약",  # this exchange's candidate
                "wiki index",  # another exchange's candidate in the same call
                "session-facts",  # neither a candidate nor new:
                "new:",  # empty new phrase
                "new:" + "x" * 65,  # 65 characters
                "new:a, b",  # comma
                "new:\tbad",  # control character
                "new: 사실 첨부",  # outer space after the prefix
                "new:사실 첨부",  # a good new phrase
                "FACTS CONTRACT",  # case-only duplicate of no candidate, not new: either
                "new:사실 첨부",  # exact duplicate
                "new:WIKI INDEX",  # case-only duplicate of a kept name
            ],
        )
    )

    (fact,) = parse_facts_answer(answer, CANDIDATE_EXCHANGES)

    assert fact.concepts == ("사실 계약", "wiki index", "new:사실 첨부")
    assert fact.text == "a fact" and fact.kind == "decision" and fact.exchange_id == "x0001"
    assert all(valid_concept(concept.removeprefix("new:")) for concept in fact.concepts)


def test_concepts_keep_the_first_eight_distinct() -> None:
    # Not `c0`: one letter and digits is an id shape (D16).
    phrases = [f"new:topic {index}" for index in range(10)]

    (fact,) = parse_facts_answer(_answer(_concept_fact("x0002", ["new:Topic 0", *phrases])), CANDIDATE_EXCHANGES)

    assert fact.concepts == ("new:Topic 0", *(f"new:topic {index}" for index in range(1, 8)))
    assert len(fact.concepts) == MAX_CONCEPTS


def test_non_string_concept_is_dropped_alone() -> None:
    (fact,) = parse_facts_answer(_answer(_concept_fact("x0002", [3, None, "wiki index"])), CANDIDATE_EXCHANGES)

    assert fact.concepts == ("wiki index",)


@pytest.mark.parametrize("concepts", ["wiki index", None, {"a": 1}])
def test_concepts_that_are_not_a_list_are_invalid(concepts: Any) -> None:
    with pytest.raises(FactOutputInvalid):
        parse_facts_answer(_answer(_concept_fact("x0002", concepts)), CANDIDATE_EXCHANGES)


def test_fact_without_concepts_is_invalid() -> None:
    fact = _concept_fact("x0002", [])
    del fact["concepts"]

    with pytest.raises(FactOutputInvalid):
        parse_facts_answer(_answer(fact), CANDIDATE_EXCHANGES)


def test_exchange_candidates_and_fact_concepts_default_to_empty() -> None:
    assert FactExchange(exchange_id="x0001", date="2023-05-20", text="t").candidates == ()
    assert ExtractedFact(text="a", date="2023-05-20", exchange_id="x0001").concepts == ()


# I2: search, indexing and recall do not import the adapters


def _imported_modules(path: Path) -> set[str]:
    names: set[str] = set()
    for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
        if isinstance(node, ast.Import):
            names.update(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module is not None:
            names.add(node.module)
            names.update(f"{node.module}.{alias.name}" for alias in node.names)
    return names


def test_no_module_imports_the_adapters_except_the_llama_adapter() -> None:
    adapters = {
        "vault_graph.interface.composition.adapters.claude_fact_extractor",
        "vault_graph.interface.composition.adapters.llama_fact_extractor",
    }
    allowed = {SRC / "interface/composition/adapters/llama_fact_extractor.py"}
    offenders = [
        path.relative_to(SRC).as_posix()
        for path in SRC.rglob("*.py")
        if path not in allowed and _imported_modules(path) & adapters
    ]
    assert offenders == []
    selection = (SRC / "interface/composition/adapters/fact_extractor_selection.py").read_text(encoding="utf-8")
    assert "importlib.import_module" in selection


# ID-like new phrases (spec 2026-11-27-concept-dictionary-facts D16, A17)

ID_EXCHANGES = [
    FactExchange(
        exchange_id="x0001",
        date="2023-05-20",
        text="사용자: PR #121과 APPS-2536을 보자.",
        candidates=("PR #121", "APPS-2536", "T1", "verify.sh", "a1b2c3d4e5"),
    )
]


@pytest.mark.parametrize(
    "phrase",
    [
        "PR #121",
        "APPS-2536",
        "T1",
        "VS-03",
        "Figma 노드 3343:7024",
        "verify.sh",
        "x.md",
        "fact_worker.py",
        "a1b2c3d4e5",
        "commit 3f9e2a7",
    ],
)
def test_a17_an_id_like_new_phrase_is_dropped_alone(phrase: str) -> None:
    answer = _answer(_concept_fact("x0001", ["new:" + phrase, "new:공용 컴포넌트"]))

    (fact,) = parse_facts_answer(answer, ID_EXCHANGES)

    assert fact.concepts == ("new:공용 컴포넌트",)


def test_a17_ordinary_new_phrases_with_digits_are_kept() -> None:
    kept = ["new:공용 컴포넌트", "new:CI 가속", "new:Qwen3.5", "new:v2 계약", "new:Node.js", "new:32k 문맥"]
    answer = _answer(_concept_fact("x0001", kept))

    (fact,) = parse_facts_answer(answer, ID_EXCHANGES)

    assert fact.concepts == tuple(kept)


def test_a17_candidate_names_of_the_same_shapes_are_kept() -> None:
    candidates = ["PR #121", "APPS-2536", "T1", "verify.sh", "a1b2c3d4e5"]

    (fact,) = parse_facts_answer(_answer(_concept_fact("x0001", candidates)), ID_EXCHANGES)

    assert fact.concepts == tuple(candidates)


def test_a17_prompt_says_numbers_file_names_and_hashes_are_not_concepts() -> None:
    prompt = build_facts_prompt(ID_EXCHANGES)

    assert (
        "Ticket, PR, issue and node numbers, spec item codes (such as T1 or VS-03), file names, commit hashes, "
        "branch names and error codes (such as REGISTER_FAILED) are not concepts." in prompt
    )
