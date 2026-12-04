"""`vg status` prints each index, model or MCP problem with the command that fixes it."""

from __future__ import annotations

import json
from pathlib import Path

from typer.testing import CliRunner

from tests.helpers.graph_home import init_graph_home
from vault_graph.interface.cli.main import app
from vault_graph.interface.cli.status_problems import status_problems

runner = CliRunner()


def _home(tmp_path: Path) -> Path:
    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    graph_home = tmp_path / "graph-home"
    init_graph_home(vault_root, graph_home)
    return graph_home


def test_status_lists_a_vault_with_no_index_and_the_index_command_that_fixes_it(tmp_path: Path) -> None:
    graph_home = _home(tmp_path)

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home)])

    assert result.exit_code == 0
    lines = result.stdout.splitlines()
    assert any(line.startswith("problems: ") and line != "problems: 0" for line in lines)
    assert "  problem: index_missing vault_id=default: no document is indexed" in lines
    assert f"  fix: vg index --vault-id default --graph-home {graph_home}" in lines


def test_status_json_carries_the_same_problems(tmp_path: Path) -> None:
    graph_home = _home(tmp_path)

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home), "--format", "json"])

    problems = json.loads(result.stdout)["problems"]
    assert {"problem", "fix"} == set(problems[0])
    assert any(item["problem"].startswith("index_missing vault_id=default") for item in problems)


def test_every_fix_is_a_command_that_still_exists(tmp_path: Path) -> None:
    findings = status_problems(_home(tmp_path))

    assert findings
    for finding in findings:
        assert finding.fix.split()[:2] in (["vg", "index"], ["vg", "embedding"], ["vg", "mcp"], ["vg", "setup"])
