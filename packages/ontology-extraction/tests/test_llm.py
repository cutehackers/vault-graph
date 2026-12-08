from __future__ import annotations

import json
import threading
from collections.abc import Iterator
from http.server import BaseHTTPRequestHandler, HTTPServer
from typing import Any

import pytest

from ontology_extraction import LlamaServerClient, LlmContextOverflow, LlmError, LlmTruncated


class Server:
    """A local HTTP server that answers with queued (status, body) pairs and records requests."""

    def __init__(self) -> None:
        self.answers: list[tuple[int, Any]] = []
        self.requests: list[tuple[str, Any]] = []
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def _answer(self) -> None:
                size = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(size)) if size else None
                outer.requests.append((self.path, body))
                status, payload = outer.answers.pop(0)
                data = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
                self.send_response(status)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            do_GET = do_POST = _answer

            def log_message(self, *args: Any) -> None:
                pass

        self.httpd = HTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def client(self, **kwargs: Any) -> LlamaServerClient:
        port = self.httpd.server_address[1]
        return LlamaServerClient(f"http://127.0.0.1:{port}/v1", retry_wait=0.0, **kwargs)


@pytest.fixture
def server() -> Iterator[Server]:
    srv = Server()
    yield srv
    srv.httpd.shutdown()
    srv.httpd.server_close()


def _completion(content: str, finish: str = "stop") -> dict[str, Any]:
    return {
        "choices": [{"message": {"content": content}, "finish_reason": finish}],
        "usage": {"prompt_tokens": 100, "completion_tokens": 7},
    }


def _ask(client: LlamaServerClient) -> str:
    messages = [{"role": "user", "content": "hi"}]
    return client.complete_json(messages, {"type": "object"}, temperature=0.0, max_tokens=64)


def test_request_shape_and_usage(server: Server) -> None:
    server.answers = [(200, _completion('{"a": 1}'))]
    client = server.client(api_key="k")
    assert _ask(client) == '{"a": 1}'
    path, body = server.requests[0]
    assert path == "/v1/chat/completions"
    assert body["response_format"]["json_schema"]["schema"] == {"type": "object"}
    assert body["cache_prompt"] is True and body["max_tokens"] == 64
    assert body["chat_template_kwargs"] == {"enable_thinking": False}
    assert (client.usage.calls, client.usage.prompt_tokens, client.usage.completion_tokens) == (
        1, 100, 7
    )


def test_cut_off_answer_carries_its_text(server: Server) -> None:
    server.answers = [(200, _completion('{"entities": [{"name"', finish="length"))]
    with pytest.raises(LlmTruncated) as caught:
        _ask(server.client())
    assert caught.value.partial == '{"entities": [{"name"'


def test_server_error_is_retried_and_client_error_is_not(server: Server) -> None:
    server.answers = [(503, {"error": "loading model"}), (200, _completion("{}"))]
    assert _ask(server.client()) == "{}"
    assert len(server.requests) == 2

    server.answers = [(500, {"error": "x"})] * 3
    with pytest.raises(LlmError, match="HTTP 500"):
        _ask(server.client())
    assert len(server.requests) == 5

    server.answers = [(400, {"error": "bad schema"})]
    with pytest.raises(LlmError, match="HTTP 400"):
        _ask(server.client())
    assert len(server.requests) == 6


def test_context_overflow_has_its_own_error(server: Server) -> None:
    server.answers = [(400, {"error": {"message": "request exceeds the available context size"}})]
    with pytest.raises(LlmContextOverflow):
        _ask(server.client())


def test_unusable_answers(server: Server) -> None:
    server.answers = [(200, {"choices": []})]
    with pytest.raises(LlmError, match="unexpected response shape"):
        _ask(server.client())
    server.answers = [(200, _completion("  "))]
    with pytest.raises(LlmError, match="empty response"):
        _ask(server.client())
    server.answers = [(200, b"not json")]
    with pytest.raises(LlmError, match="non-JSON"):
        _ask(server.client())


def test_context_size_and_models(server: Server) -> None:
    server.answers = [
        (200, {"default_generation_settings": {"n_ctx": 65536}}),
        (200, {"other": 1}),
        (200, {"data": [{"id": "qwen"}]}),
    ]
    client = server.client()
    assert client.context_size() == 65536
    assert server.requests[0][0] == "/props"
    assert client.context_size() is None
    assert client.list_models() == ["qwen"]


def test_unreachable_server() -> None:
    client = LlamaServerClient("http://127.0.0.1:9/v1", timeout=1, transport_retries=0)
    with pytest.raises(LlmError, match="failed"):
        client.list_models()
