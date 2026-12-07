# Shared settings run `vg` from PATH and do nothing without it

Status: Confirmed by the user (decision 27 of the third goal), details decided while building

## Decision

`vg setup` writes hook commands of the form `command -v vg >/dev/null 2>&1 && vg hook <kind> || true` and the MCP command `vg`. No path of one person is in the files, so `.claude/settings.json` and `.mcp.json` are committed and work for every teammate.

On a machine without the engine every hook exits with 0 and prints nothing. Only the SessionStart hook prints one `systemMessage` with the install line. `vg setup --absolute` writes the full path of the running binary instead, for a setup that is not shared.

Claude Code reads the shared settings only from the folder a session starts in. `vg setup` run in a subfolder of a project writes the same two files there and creates no second `.vg`.

## Why

A new teammate should get the team rules by installing one binary and cloning. A teammate who has not installed it yet must not be blocked or flooded with hook errors, or the team would not commit the settings at all.

## Rejected alternatives and open points

- Absolute paths, as before: rejected. They differ per person and cannot be committed.
- A hook that fails when `vg` is missing: rejected. It would break Claude Code for everyone who has not installed the engine.
- Falling back to `~/.local/bin/vg` when `vg` is not on PATH: not built. The MCP entry could not do the same, and the two would disagree.
