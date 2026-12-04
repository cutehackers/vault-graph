import re
from pathlib import Path

from typer.testing import CliRunner

from vault_graph.interface.cli.main import app

runner = CliRunner()
ANSI_ESCAPE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")


def test_cli_status_exposes_vector_fields(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = tmp_path / "state"
    runner.invoke(app, ["init", "--vault", str(vault_root), "--graph-home", str(graph_home_path)])

    result = runner.invoke(app, ["status", "--graph-home", str(graph_home_path)])

    assert result.exit_code == 0
    assert "metadata_ok:" in result.stdout
    assert "vector_ok:" in result.stdout
    assert "vector_schema_compatible:" in result.stdout


def test_cli_uses_graph_home_without_state_alias() -> None:
    help_result = runner.invoke(app, ["status", "--help"])
    legacy_result = runner.invoke(app, ["status", "--state", "/tmp/legacy-state"])
    help_output = ANSI_ESCAPE.sub("", help_result.stdout)
    legacy_output = ANSI_ESCAPE.sub("", legacy_result.output)

    assert "--graph-home" in help_output
    assert "--state" not in help_output
    assert legacy_result.exit_code != 0
    assert "No such option: --state" in legacy_output


# The whole command surface. The product keeps three loops: save (session, hook capture), refine (review, with
# facts and dream making proposals) and recall (hook session-start, hook prompt, search, trace, concepts).
# A new command belongs to one of them or it does not ship.
EXPECTED_COMMANDS = {
    "doctor": (),
    "init": (),
    "setup": (),
    "index": (),
    "search": (),
    "trace": (),
    "status": (),
    "serve": (),
    "vault": ("add", "list"),
    "mcp": ("register", "unregister"),
    "hook": ("capture", "prompt", "session-start"),
    "embedding": ("list", "use"),
    "facts": ("backfill", "off", "on", "status", "worker"),
    # scheduled and worker are hidden: the daily launchd job and the session-start hook run them.
    "dream": ("at", "off", "on", "run", "scheduled", "status", "worker"),
    "reranker": ("off", "use"),
    "review": ("accept", "list", "reject", "show"),
    "concepts": ("explain", "extract", "path", "propose", "query", "report"),
    "session": ("export",),
}


def test_command_surface_is_exactly_the_three_loops() -> None:
    import typer

    root = typer.main.get_command(app)
    found: dict[str, tuple[str, ...]] = {}
    for name, command in getattr(root, "commands", {}).items():
        found[name] = tuple(sorted(getattr(command, "commands", ())))

    assert found == EXPECTED_COMMANDS
