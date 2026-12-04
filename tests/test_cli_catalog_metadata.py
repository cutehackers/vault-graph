from pathlib import Path

from typer.testing import CliRunner

from tests.helpers import add_vault, init_graph_home
from vault_graph.interface.cli.main import app

runner = CliRunner()


def test_cli_index_dry_run_reports_scope(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    (vault_root / "wiki" / "page.md").write_text("# Page\nBody\n", encoding="utf-8")
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)

    result = runner.invoke(app, ["index", "--graph-home", str(graph_home_path), "--dry-run"])

    assert result.exit_code == 0
    assert "vault_ids: default" in result.stdout
    assert "changed: 1" in result.stdout
    assert not (graph_home_path / "metadata").exists()


def test_cli_status_all_vaults_lists_every_registered_vault(tmp_path: Path) -> None:
    first = tmp_path / "first"
    second = tmp_path / "second"
    first.mkdir()
    second.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(first, graph_home_path)
    add_vault(graph_home_path, "work", second)

    result = runner.invoke(app, ["status", "--verbose", "--graph-home", str(graph_home_path), "--all-vaults"])

    assert result.exit_code == 0
    assert "active_vault_id: default" in result.stdout
    assert f"default {first.resolve()}" in result.stdout
    assert f"work {second.resolve()}" in result.stdout


def test_cli_index_rejects_conflicting_vault_scope_options(tmp_path: Path) -> None:
    first = tmp_path / "first"
    second = tmp_path / "second"
    first.mkdir()
    second.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(first, graph_home_path, vault_id="first")
    add_vault(graph_home_path, "second", second)

    result = runner.invoke(app, ["index", "--graph-home", str(graph_home_path), "--vault-id", "first", "--all-vaults"])

    assert result.exit_code != 0
    assert "Use either --vault-id or --all-vaults" in result.stdout
    assert not (graph_home_path / "metadata").exists()


def test_cli_index_accepts_full_option(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    (vault_root / "wiki").mkdir(parents=True)
    (vault_root / "wiki" / "page.md").write_text("# Page\nBody\n", encoding="utf-8")
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)

    result = runner.invoke(app, ["index", "--graph-home", str(graph_home_path), "--full", "--dry-run"])

    assert result.exit_code == 0
    assert "mode: full" in result.stdout


def test_cli_index_renders_unknown_vault_id_error(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)

    result = runner.invoke(app, ["index", "--graph-home", str(graph_home_path), "--vault-id", "missing", "--dry-run"])

    assert result.exit_code != 0
    assert "unknown vault_id: missing" in result.stdout


def test_cli_status_reports_paths_and_schema_health(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)

    result = runner.invoke(app, ["status", "--verbose", "--graph-home", str(graph_home_path)])

    assert result.exit_code == 0
    assert f"graph_home: {graph_home_path.resolve()}" in result.stdout
    assert f"default {vault_root.resolve()}" in result.stdout
    assert "metadata_schema_compatible: False" in result.stdout


def test_cli_status_reports_schema_incompatible_sqlite_file(tmp_path: Path) -> None:
    vault_root = tmp_path / "vault"
    vault_root.mkdir()
    graph_home_path = tmp_path / "state"
    init_graph_home(vault_root, graph_home_path)
    metadata_path = graph_home_path / "metadata" / "metadata.sqlite3"
    metadata_path.parent.mkdir(parents=True)
    metadata_path.write_text("not sqlite", encoding="utf-8")

    result = runner.invoke(app, ["status", "--verbose", "--graph-home", str(graph_home_path)])

    assert result.exit_code == 0
    assert "metadata_ok: False" in result.stdout
