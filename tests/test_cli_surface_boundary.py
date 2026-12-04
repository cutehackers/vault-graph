import re
from pathlib import Path

from typer.testing import CliRunner

from tests.helpers import init_graph_home
from vault_graph.interface.cli.main import app

runner = CliRunner()
ANSI_ESCAPE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")


def test_cli_status_exposes_vector_fields(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)

    result = runner.invoke(app, ["status", "--verbose", "--graph-home", str(graph_home_path)])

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
    "setup": (),
    "index": (),
    "search": (),
    "trace": (),
    "status": (),
    "serve": (),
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


HELP_PANELS = {
    "Memory": {"review", "search", "trace", "status"},
    "Setup and settings": {"setup", "facts", "dream", "embedding", "reranker", "concepts"},
    "Run by hooks and agents": {"hook", "serve", "mcp", "index", "session"},
}


def _first_help_line(command: object) -> str:
    lines = (getattr(command, "help", None) or "").strip().splitlines()
    return lines[0].strip() if lines else ""


def _visible_commands(group: object, prefix: str = "") -> dict[str, object]:
    found: dict[str, object] = {}
    for name, command in getattr(group, "commands", {}).items():
        if getattr(command, "hidden", False):
            continue
        found[f"{prefix}{name}"] = command
        found.update(_visible_commands(command, f"{prefix}{name} "))
    return found


def test_every_visible_command_has_a_help_line() -> None:
    import typer

    commands = _visible_commands(typer.main.get_command(app))

    assert set(EXPECTED_COMMANDS) <= set(commands)
    assert [name for name, command in commands.items() if not _first_help_line(command)] == []


def test_every_top_level_command_is_in_one_of_the_three_help_panels() -> None:
    import typer

    root = typer.main.get_command(app)
    panels: dict[str, set[str]] = {}
    for name, command in getattr(root, "commands", {}).items():
        panels.setdefault(str(getattr(command, "rich_help_panel", None)), set()).add(name)

    assert panels == HELP_PANELS


def test_help_starts_with_what_vg_is_and_prints_the_panels_in_order() -> None:
    result = runner.invoke(app, ["--help"], env={"COLUMNS": "200", "TERM": "dumb"})
    output = ANSI_ESCAPE.sub("", result.output)

    assert result.exit_code == 0
    assert "Long-term memory for Claude Code" in output
    assert "vg setup" in output and "vg review" in output
    positions = [output.index(f" {panel} ") for panel in HELP_PANELS]
    assert positions == sorted(positions)
    assert output.index(" review ") < output.index(" search ") < output.index(" setup ") < output.index(" hook ")
