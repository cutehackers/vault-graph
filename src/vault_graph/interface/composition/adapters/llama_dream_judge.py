"""Dream judge that calls a local `llama-server` (the default judge).

It posts one OpenAI-compatible request to `<endpoint>/v1/chat/completions` with the configured model, the prompt of
`build_dream_prompt` and `DREAM_SCHEMA` as a `json_schema` response format, with thinking turned off. It sends no
API key, and the request goes straight to the endpoint, never through a proxy from the environment. The answer text
is checked with `judgments_from_payload`, the same check the Claude CLI judge uses.

A server that does not answer raises ``DreamJudgeUnavailable``, so the run fails with `judge_unavailable` and its
reason in the `run` line. Nothing is sent to Claude instead, and this module does not start a server: the fact
worker does not start one for its jobs either, and the backfill's `llama_server_process.py` needs a server binary
and a readiness wait from the backfill settings.
"""

from __future__ import annotations

import http.client
import json
import urllib.error
import urllib.request
from collections.abc import Mapping, Sequence
from typing import Any

from vault_graph.interface.composition.adapters.dream_judge import (
    DREAM_SCHEMA,
    DreamAnswer,
    DreamItem,
    DreamJudgeUnavailable,
    DreamOutputInvalid,
    DreamPage,
    build_dream_prompt,
    excerpt,
    judgments_from_payload,
)
from vault_graph.operation.scope.dream_settings import LOCAL_DREAM_ENDPOINT

LLAMA_TIMEOUT_SECONDS = 900.0
SWITCH_HINT = "start llama-server there, or run `vg dream on --judge claude`"

_OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def post_chat_completion(url: str, body: Mapping[str, Any], timeout_seconds: float) -> bytes:
    """POST ``body`` as JSON to ``url`` and return the response bytes. The only header is the content type."""
    request = urllib.request.Request(
        url,
        data=json.dumps(body, ensure_ascii=False).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with _OPENER.open(request, timeout=timeout_seconds) as response:
        raw: bytes = response.read()
    return raw


# `tests/conftest.py` replaces this, so no test reaches a real server unless it puts `post_chat_completion` back.
_post = post_chat_completion


class LlamaDreamJudge:
    """`DreamJudge` that calls the `llama-server` chat completion endpoint."""

    def __init__(
        self,
        *,
        endpoint: str | None = LOCAL_DREAM_ENDPOINT,
        model: str,
        timeout_seconds: float = LLAMA_TIMEOUT_SECONDS,
    ) -> None:
        self.endpoint = (endpoint or LOCAL_DREAM_ENDPOINT).rstrip("/")
        self.model = model
        self._timeout_seconds = timeout_seconds

    def request_body(self, items: Sequence[DreamItem], pages: Sequence[DreamPage]) -> dict[str, Any]:
        """The exact request body."""
        return {
            "model": self.model,
            "messages": [{"role": "user", "content": build_dream_prompt(items, pages)}],
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": "dream_judgments", "strict": True, "schema": DREAM_SCHEMA},
            },
            "temperature": 0,
            "stream": False,
            # A thinking model otherwise reasons for thousands of tokens before the JSON answer.
            "chat_template_kwargs": {"enable_thinking": False},
        }

    def judge(self, items: Sequence[DreamItem], pages: Sequence[DreamPage]) -> DreamAnswer:
        if not items:
            return DreamAnswer(judgments=())
        url = f"{self.endpoint}/v1/chat/completions"
        try:
            raw = _post(url, self.request_body(items, pages), self._timeout_seconds)
        except urllib.error.HTTPError as exc:
            raise DreamJudgeUnavailable(f"llama-server at {url} answered HTTP {exc.code}") from exc
        except (urllib.error.URLError, http.client.HTTPException, OSError) as exc:
            raise DreamJudgeUnavailable(f"llama-server at {url} did not answer: {exc}; {SWITCH_HINT}") from exc
        content = _message_content(raw)
        try:
            payload = json.loads(content)
        except json.JSONDecodeError as exc:
            raise DreamOutputInvalid(f"dream judge output is not JSON: {excerpt(content)}") from exc
        return DreamAnswer(judgments=judgments_from_payload(payload, items, shown=content), cost_usd=None)


def _message_content(raw: bytes) -> str:
    try:
        payload: Any = json.loads(raw.decode("utf-8"))
        content = payload["choices"][0]["message"]["content"]
    except (UnicodeDecodeError, json.JSONDecodeError, KeyError, IndexError, TypeError) as exc:
        raise DreamOutputInvalid("llama-server answer is not a chat completion") from exc
    if not isinstance(content, str):
        raise DreamOutputInvalid("llama-server chat completion has no text content")
    return content


__all__ = ["LLAMA_TIMEOUT_SECONDS", "LlamaDreamJudge", "post_chat_completion"]
