"""Minimal client for llama-server's OpenAI-compatible API (standard library only)."""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from dataclasses import dataclass
from typing import Any, Protocol


class LlmError(RuntimeError):
    """The server could not be reached or returned an unusable response."""


class LlmTruncated(LlmError):
    """The response hit max_tokens; retrying with the same budget will not help."""


class JsonCompleter(Protocol):
    model: str

    def complete_json(
        self,
        messages: list[dict[str, str]],
        schema: dict[str, Any],
        *,
        temperature: float,
        max_tokens: int,
    ) -> str: ...


@dataclass
class LlamaServerClient:
    base_url: str = "http://127.0.0.1:8080/v1"
    model: str = "local"
    api_key: str | None = None
    timeout: float = 600.0
    thinking: bool = False

    def _request(self, method: str, path: str, body: dict[str, Any] | None = None) -> Any:
        url = self.base_url.rstrip("/") + path
        headers = {"Content-Type": "application/json"}
        if self.api_key:
            headers["Authorization"] = f"Bearer {self.api_key}"
        data = json.dumps(body).encode("utf-8") if body is not None else None
        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                return json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as e:
            detail = e.read().decode("utf-8", "replace")[:500]
            raise LlmError(f"{method} {url} -> HTTP {e.code}: {detail}") from e
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            raise LlmError(f"{method} {url} failed: {e}") from e

    def list_models(self) -> list[str]:
        payload = self._request("GET", "/models")
        return [m.get("id", "?") for m in payload.get("data", [])]

    def complete_json(
        self,
        messages: list[dict[str, str]],
        schema: dict[str, Any],
        *,
        temperature: float,
        max_tokens: int,
    ) -> str:
        body: dict[str, Any] = {
            "model": self.model,
            "messages": messages,
            "temperature": temperature,
            "max_tokens": max_tokens,
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": "domain_ontology", "strict": True, "schema": schema},
            },
            "cache_prompt": True,
        }
        if not self.thinking:
            body["chat_template_kwargs"] = {"enable_thinking": False}
        payload = self._request("POST", "/chat/completions", body)
        try:
            choice = payload["choices"][0]
            content = choice["message"]["content"]
        except (KeyError, IndexError, TypeError) as e:
            raise LlmError(f"unexpected response shape: {str(payload)[:300]}") from e
        if choice.get("finish_reason") == "length":
            raise LlmTruncated(f"response hit max_tokens={max_tokens}")
        if not isinstance(content, str) or not content.strip():
            raise LlmError("empty response content")
        return content
