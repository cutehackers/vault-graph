"""The `vg` command.

Claude Code runs `vg hook …` at every session start, prompt and session end, so those calls must
start fast. Loading every command group costs about 0.3 s. `vg hook` therefore loads only the hook
commands (about 0.2 s). Every other call loads the whole CLI. Both paths run the same functions.
"""

from __future__ import annotations

import sys


def main() -> None:
    if sys.argv[1:2] == ["hook"]:
        from vault_graph.interface.cli.hook_commands import hook_app

        hook_app(args=sys.argv[2:], prog_name="vg hook")
        return
    from vault_graph.interface.cli.main import app

    app()


__all__ = ["main"]
