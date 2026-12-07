# The engine takes the name `vg` and the Python tool becomes `vg-py`

Status: Confirmed by the user

## Decision

`cargo xtask install` installs the engine as `vg` in `~/.local/bin` (or `$VG_INSTALL_DIR`). A `vg` that is already there and is not this engine is renamed to `vg-py`. The installer then changes the two settings that named the old path: the `vg` entry of `~/.claude/vault-builder/vault-hooks.json`, and user-scope MCP servers whose command was that path. MCP servers are changed with `claude mcp remove` and `claude mcp add`, never by editing the file of Claude Code.

The installer tells the engine from the Python tool by the text of `vg --version`, which contains `vault-graph engine` only for the engine.

## Why

The engine is the tool the user runs every day from now on, so it gets the short name. The Python tool stays usable under `vg-py` until its code is replaced ([decision 0007](0007-same-repo-new-folder.md)).

## Rejected alternatives and open points

- Name the engine `vge` and leave `vg` alone: rejected by the user.
- Open point: `uv tool upgrade vault-graph` writes `~/.local/bin/vg` again and so replaces the engine. `vg doctor` reports it ("`vg` on PATH is not this engine"), and running `cargo xtask install` again repairs it.
- When the user types a command of the Python tool, `vg` answers that those commands are now `vg-py`.
