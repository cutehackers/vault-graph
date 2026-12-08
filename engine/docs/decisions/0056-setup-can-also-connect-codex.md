# Setup can also connect Codex CLI

Status: Decided while building. Confirmed by the user on 2026-12-08.

## Decision

`vg setup --codex` writes, next to the Claude Code settings:

- `.codex/hooks.json` with the same four hooks (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `Stop`) and the same commands,
- `[mcp_servers.vg]` with `command = "vg"` and `args = ["mcp"]`, added to the end of `.codex/config.toml`. A file that already has that table is left as it is. Nothing else in the file is changed.

The hooks themselves are the same program. One addition: for the tool `apply_patch` the PreToolUse hook reads the file path from the `*** Update File:`, `*** Add File:` or `*** Delete File:` line of the patch, so the facts about that part arrive as they do for `Edit` ([decision 0053](0053-facts-about-a-file-arrive-when-it-is-changed.md)).

Without `--codex` nothing about Codex is written.

## Why

A team rarely uses one agent. Rules that hold only in Claude Code are not team rules. The Codex documentation (read on 2026-12-08, `learn.chatgpt.com/docs/hooks`) describes hooks with the same events, the same input fields (`session_id`, `prompt`, `tool_name`, `tool_input`, `stop_hook_active`) and the same output (`hookSpecificOutput.permissionDecision`, `additionalContext`, `decision: "block"`) as Claude Code. A shell command arrives as tool `Bash` with `tool_input.command`, so a rule written for Claude Code applies unchanged.

## Limits

- Not run with Codex. Codex is not installed on the development machine. Only the written files and the hook's answer to input of the documented shape are tested.
- Codex loads `.codex/` only in a trusted project and runs a new or changed hook only after the user reviewed it with `/hooks`. The setup says so.
- The documentation says a Stop hook must print JSON when it exits with 0. The engine prints nothing when it has nothing to say. Whether Codex accepts that is not checked.
- `vg doctor` does not check the Codex files.
- Cursor is not connected. Its documentation could not be read on that day: the pages redirected to another site. The user chose on 2026-12-08 to leave Cursor for later.
