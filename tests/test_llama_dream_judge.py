"""The llama-server dream judge: the request it sends and how it checks the answer.

A fake HTTP server on 127.0.0.1 stands for llama-server. `tests/conftest.py` refuses the real request function, so
each test here puts it back.
"""

from __future__ import annotations

import json
import socket
import threading
from collections.abc import Iterator
from http.server import BaseHTTPRequestHandler, HTTPServer
from typing import Any

import pytest

from vault_graph.interface.composition.adapters import llama_dream_judge
from vault_graph.interface.composition.adapters.claude_dream_judge import parse_dream_answer
from vault_graph.interface.composition.adapters.dream_judge import (
    DREAM_SCHEMA,
    DreamItem,
    DreamJudge,
    DreamJudgeUnavailable,
    DreamJudgment,
    DreamOutputInvalid,
    DreamPage,
    build_dream_prompt,
)
from vault_graph.interface.composition.adapters.llama_dream_judge import LlamaDreamJudge
from vault_graph.operation.scope.facts_settings import LOCAL_FACTS_ENDPOINT

ITEM = DreamItem(
    key="session:abc",
    date="2026-11-10",
    user_text="임베딩 모델은 arctic-m으로 정했어",
    exchange_text="### user\n임베딩 모델은 arctic-m으로 정했어\n### assistant\n알겠습니다.",
    pages=("wiki/decisions/embedding.md",),
)
PAGE = DreamPage(path="wiki/decisions/embedding.md", title="Embedding model", text="# Embedding model\n\ne5-small")
REMEMBER = {
    "key": "session:abc",
    "action": "remember",
    "quote": "임베딩 모델은 arctic-m으로 정했어",
    "title": "임베딩 모델은 arctic-m",
    "kind": "decision",
    "summary": "임베딩 모델을 arctic-m으로 정했다.",
    "body": "기본 임베딩 모델은 arctic-m이다.",
}


def completion(content: Any) -> bytes:
    text = content if isinstance(content, str) else json.dumps(content, ensure_ascii=False)
    return json.dumps({"choices": [{"message": {"role": "assistant", "content": text}}]}).encode("utf-8")


class FakeLlamaServer:
    """Answers every POST with `status` and `body`; `requests` records path, headers and JSON body."""

    def __init__(self) -> None:
        self.status = 200
        self.body = completion({"judgments": [{"key": "session:abc", "action": "none"}]})
        self.requests: list[dict[str, Any]] = []
        fake = self

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                length = int(self.headers.get("Content-Length", "0"))
                raw = self.rfile.read(length)
                fake.requests.append(
                    {
                        "path": self.path,
                        "headers": {name.lower(): value for name, value in self.headers.items()},
                        "body": json.loads(raw.decode("utf-8")),
                    }
                )
                self.send_response(fake.status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(fake.body)))
                self.end_headers()
                self.wfile.write(fake.body)

            def log_message(self, format: str, *args: Any) -> None:
                return

        self._server = HTTPServer(("127.0.0.1", 0), Handler)
        self.endpoint = f"http://127.0.0.1:{self._server.server_address[1]}"
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()

    def close(self) -> None:
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=5)


@pytest.fixture(autouse=True)
def _real_request_function(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(llama_dream_judge, "_post", llama_dream_judge.post_chat_completion)


@pytest.fixture
def server() -> Iterator[FakeLlamaServer]:
    fake = FakeLlamaServer()
    try:
        yield fake
    finally:
        fake.close()


def judge_for(server: FakeLlamaServer) -> LlamaDreamJudge:
    return LlamaDreamJudge(endpoint=server.endpoint + "/", model="/models/gemma.gguf", timeout_seconds=5.0)


def test_it_is_a_dream_judge_with_the_local_endpoint_by_default() -> None:
    judge: DreamJudge = LlamaDreamJudge(model="/models/gemma.gguf")

    assert judge.model == "/models/gemma.gguf"
    assert LlamaDreamJudge(model="m").endpoint == LOCAL_FACTS_ENDPOINT
    assert LlamaDreamJudge(endpoint=None, model="m").endpoint == LOCAL_FACTS_ENDPOINT


def test_one_request_carries_the_prompt_the_schema_and_thinking_off(server: FakeLlamaServer) -> None:
    judge_for(server).judge([ITEM], [PAGE])

    [request] = server.requests
    assert request["path"] == "/v1/chat/completions"
    assert request["body"] == {
        "model": "/models/gemma.gguf",
        "messages": [{"role": "user", "content": build_dream_prompt([ITEM], [PAGE])}],
        "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "dream_judgments", "strict": True, "schema": DREAM_SCHEMA},
        },
        "temperature": 0,
        "stream": False,
        "chat_template_kwargs": {"enable_thinking": False},
    }


def test_the_request_sends_no_key_even_when_the_environment_holds_one(
    server: FakeLlamaServer, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("ANTHROPIC_API_KEY", "secret-anthropic")
    monkeypatch.setenv("OPENAI_API_KEY", "secret-openai")
    # A proxy from the environment must not see the session text either.
    monkeypatch.setenv("http_proxy", "http://127.0.0.1:1")
    monkeypatch.setenv("HTTP_PROXY", "http://127.0.0.1:1")

    judge_for(server).judge([ITEM], [PAGE])

    [request] = server.requests
    headers = request["headers"]
    assert "authorization" not in headers
    assert "x-api-key" not in headers
    assert headers["content-type"] == "application/json"
    assert "secret" not in json.dumps(request, ensure_ascii=False)


def test_the_judgments_come_back_without_a_cost(server: FakeLlamaServer) -> None:
    server.body = completion({"judgments": [REMEMBER]})

    answer = judge_for(server).judge([ITEM], [PAGE])

    assert answer.judgments == (DreamJudgment(**REMEMBER),)
    assert answer.cost_usd is None


def test_the_answer_is_checked_like_the_claude_answer(server: FakeLlamaServer) -> None:
    judgments = [
        {"key": "session:other", "action": "none"},
        {"key": "session:abc", "action": "none"},
        {"key": "session:abc", "action": "remember", "quote": "x"},
    ]
    server.body = completion({"judgments": judgments})

    answer = judge_for(server).judge([ITEM], [PAGE])

    claude = parse_dream_answer(json.dumps({"is_error": False, "structured_output": {"judgments": judgments}}), [ITEM])
    assert answer.judgments == claude.judgments == (DreamJudgment(key="session:abc", action="none"),)


def test_no_items_sends_nothing(server: FakeLlamaServer) -> None:
    assert judge_for(server).judge([], [PAGE]).judgments == ()
    assert server.requests == []


@pytest.mark.parametrize(
    "body",
    [
        b"not json",
        json.dumps({"choices": []}).encode(),
        json.dumps({"choices": [{"message": {"content": None}}]}).encode(),
        completion("not json"),
        completion([]),
        completion({"judgments": "none"}),
        completion({"judgments": [], "extra": 1}),
        completion({"judgments": [{"key": "session:abc"}]}),
        completion({"judgments": [{"key": "session:abc", "action": "publish"}]}),
        completion({"judgments": [{"key": "session:abc", "action": "none", "pin": "true"}]}),
        completion({"judgments": [{"key": "session:abc", "action": "none", "quote": 3}]}),
        completion({"judgments": [{"key": "", "action": "none"}]}),
    ],
)
def test_an_answer_off_the_schema_is_invalid(server: FakeLlamaServer, body: bytes) -> None:
    server.body = body

    with pytest.raises(DreamOutputInvalid):
        judge_for(server).judge([ITEM], [PAGE])


@pytest.mark.parametrize("status", [500, 503])
def test_an_http_error_is_unavailable(server: FakeLlamaServer, status: int) -> None:
    server.status = status

    with pytest.raises(DreamJudgeUnavailable, match=f"answered HTTP {status}"):
        judge_for(server).judge([ITEM], [PAGE])


def test_a_server_that_does_not_answer_is_unavailable_and_says_what_to_do() -> None:
    with socket.socket() as closed:
        closed.bind(("127.0.0.1", 0))
        endpoint = f"http://127.0.0.1:{closed.getsockname()[1]}"

    with pytest.raises(DreamJudgeUnavailable) as raised:
        LlamaDreamJudge(endpoint=endpoint, model="m", timeout_seconds=2.0).judge([ITEM], [PAGE])

    message = str(raised.value)
    assert f"llama-server at {endpoint}/v1/chat/completions did not answer" in message
    assert "start llama-server there, or run `vg dream on --judge claude`" in message


def test_a_silent_server_times_out_as_unavailable() -> None:
    with socket.socket() as silent:
        silent.bind(("127.0.0.1", 0))
        silent.listen()
        endpoint = f"http://127.0.0.1:{silent.getsockname()[1]}"

        with pytest.raises(DreamJudgeUnavailable, match="did not answer"):
            LlamaDreamJudge(endpoint=endpoint, model="m", timeout_seconds=0.3).judge([ITEM], [PAGE])
