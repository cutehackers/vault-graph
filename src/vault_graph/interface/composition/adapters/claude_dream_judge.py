"""Dream judge that runs the logged-in Claude Code CLI (spec 2026-11-19 D2, C7).

The command is `claude -p --model <model> --json-schema <DREAM_SCHEMA> --output-format json
--no-session-persistence --tools "" --strict-mcp-config`. The child reads untrusted session text, so it gets no
built-in tools and no MCP servers, as the session fact extractor does. It never uses `--bare`, and the child
environment drops `ANTHROPIC_API_KEY`, so the CLI runs on the user's login. The child environment sets
`VAULT_GRAPH_FACTS_CHILD=1`, so the vault-graph hooks of the child session neither capture nor recall, and a dream
run never starts another dream run. The prompt goes to stdin, so session text is not in the process list.

`--output-format json` wraps the answer: `structured_output` holds the object that matches the schema and
`total_cost_usd` what the run cost.

The prompt, the answer schema and the check of the judgments are in `dream_judge.py`, shared with the llama-server
judge. This judge is built only when the dream settings name `claude` (`vg dream on --judge claude`).
"""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Mapping, Sequence
from pathlib import Path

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
from vault_graph.operation.scope.dream_settings import CLAUDE_DREAM_MODEL

CLAUDE_COMMAND = "claude"
CLAUDE_TIMEOUT_SECONDS = 600.0
DREAM_CHILD_ENV = "VAULT_GRAPH_FACTS_CHILD"


def parse_dream_answer(stdout: str, items: Sequence[DreamItem]) -> DreamAnswer:
    """Read the `--output-format json` result of the CLI and return its judgments.

    An answer off the schema raises ``DreamOutputInvalid``. A judgment for a key that is not in ``items``, and
    a second judgment for one key, are dropped (`dream_judge.judgments_from_payload`).
    """
    try:
        result = json.loads(stdout)
    except json.JSONDecodeError as exc:
        raise DreamOutputInvalid(f"dream judge output is not JSON: {excerpt(stdout)}") from exc
    if not isinstance(result, dict):
        raise DreamOutputInvalid(f"dream judge output is not a JSON object: {excerpt(stdout)}")
    if result.get("is_error") is True:
        raise DreamJudgeUnavailable(f"claude reported an error: {excerpt(str(result.get('result', '')))}")
    judgments = judgments_from_payload(result.get("structured_output"), items, shown=stdout)
    cost = result.get("total_cost_usd")
    return DreamAnswer(
        judgments=judgments,
        cost_usd=float(cost) if isinstance(cost, int | float) and not isinstance(cost, bool) else None,
    )


def dream_child_environment(environ: Mapping[str, str]) -> dict[str, str]:
    """`environ` without `ANTHROPIC_API_KEY`, with `VAULT_GRAPH_FACTS_CHILD=1`."""
    env = {key: value for key, value in environ.items() if key != "ANTHROPIC_API_KEY"}
    env[DREAM_CHILD_ENV] = "1"
    return env


def run_claude_cli(
    command: Sequence[str], prompt: str, timeout_seconds: float, cwd: Path | None
) -> subprocess.CompletedProcess[str]:
    """Run the CLI with the prompt on stdin, in the child environment."""
    return subprocess.run(
        list(command),
        input=prompt,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=dream_child_environment(os.environ),
        timeout=timeout_seconds,
        check=False,
        cwd=cwd,
    )


# `tests/conftest.py` replaces this, so no test runs the real `claude` unless it puts `run_claude_cli` back.
_run = run_claude_cli


class ClaudeDreamJudge:
    """`DreamJudge` that runs `claude -p` on the user's Claude Code login."""

    def __init__(
        self,
        *,
        model: str = CLAUDE_DREAM_MODEL,
        timeout_seconds: float = CLAUDE_TIMEOUT_SECONDS,
        cwd: Path | None = None,
    ) -> None:
        self.model = model
        self.cwd = cwd
        """The folder `claude -p` runs in. None leaves it to this process's folder."""
        self._timeout_seconds = timeout_seconds

    def command(self) -> list[str]:
        """The exact command line."""
        return [
            CLAUDE_COMMAND,
            "-p",
            "--model",
            self.model,
            "--json-schema",
            json.dumps(DREAM_SCHEMA),
            "--output-format",
            "json",
            "--no-session-persistence",
            "--tools",
            "",
            "--strict-mcp-config",
        ]

    def judge(self, items: Sequence[DreamItem], pages: Sequence[DreamPage]) -> DreamAnswer:
        if not items:
            return DreamAnswer(judgments=())
        try:
            completed = _run(self.command(), build_dream_prompt(items, pages), self._timeout_seconds, self.cwd)
        except subprocess.TimeoutExpired as exc:
            raise DreamJudgeUnavailable(f"claude did not answer within {self._timeout_seconds:g} seconds") from exc
        except OSError as exc:
            raise DreamJudgeUnavailable(f"claude cannot run: {exc}") from exc
        if completed.returncode != 0:
            detail = excerpt(f"{completed.stderr} {completed.stdout}")
            raise DreamJudgeUnavailable(f"claude failed with exit {completed.returncode}: {detail}")
        return parse_dream_answer(completed.stdout, items)


__all__ = [
    "CLAUDE_COMMAND",
    "CLAUDE_TIMEOUT_SECONDS",
    "DREAM_CHILD_ENV",
    "DREAM_SCHEMA",
    "ClaudeDreamJudge",
    "build_dream_prompt",
    "dream_child_environment",
    "parse_dream_answer",
    "run_claude_cli",
]
