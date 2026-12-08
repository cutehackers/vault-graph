# Setup can also connect Cursor

Status: Asked for by the user on 2026-12-08. Built from the documentation, not run in Cursor.

## Decision

`vg setup --cursor` writes, next to the Claude Code settings:

- `.cursor/hooks.json` with `version: 1` and five hooks: `sessionStart`, `beforeSubmitPrompt`, `preToolUse`, `postToolUse` and `stop`. Each runs `vg hook <kind> --cursor`. Hooks that are already in the file are kept.
- `.cursor/mcp.json` with `mcpServers.vg`: `type: "stdio"`, `command: "vg"`, `args: ["mcp"]`. Other servers in the file are kept.

`--cursor` on a hook makes the same program read the input of Cursor and write its output. The verdict, the lookups and the limits are the ones of the Claude Code hooks.

| What Cursor sends | How the hook reads it |
| --- | --- |
| `conversation_id` | The session. `session_id` when it is missing. |
| `workspace_roots[0]` | The folder, when `cwd` is missing. |
| tool `Shell` with `tool_input.command` | Tool `Bash`, so a rule written for Claude Code applies unchanged. |
| `loop_count` above 0 at `stop` | The stop is the answer to a follow-up of a hook, and nothing more is asked. |

| Hook | What it answers |
| --- | --- |
| `preToolUse` | `{"permission": "deny", "user_message", "agent_message"}` with the rule, its sentence and the alternative, or `{"permission": "allow"}`. |
| `beforeSubmitPrompt` | `{"continue": true}`. It records the prompt and adds nothing. |
| `postToolUse` | `{"additional_context"}` with the facts for the last prompt, once per prompt, and the facts about the file of the call, once per session. `{}` otherwise. |
| `stop` | `{"followup_message"}` with the reminder to record a statement or the list that waits for review. `{}` otherwise. |
| `sessionStart` | `{}`. It reads the Vault pages as the Claude Code hook does. |

A hook started with `--cursor` always prints valid JSON, also when the folder is not a vg project, when the input is not JSON and when the engine hit a defect. The shell line of each hook prints the same default when `vg` is not on `PATH`.

A hook started without `--cursor` prints nothing when its input has the field `cursor_version`.

## Why

- A team rarely uses one agent ([decision 0056](0056-setup-can-also-connect-codex.md)).
- Cursor's hooks differ from Claude Code's in event names, input fields and output fields, so the settings file alone is not enough, as it was for Codex.
- `beforeSubmitPrompt` can stop a prompt and cannot add text for the model. `preToolUse` gives text to the model only with a denial. `postToolUse` has `additional_context`. So the facts go out after a tool call. A fact must not deny a call to be heard: only approved rules block.
- Cursor's documentation says that a permission hook whose output is not valid JSON blocks the action. A hook that prints nothing would block every tool call in a folder without vg, so the hook always answers.
- Cursor also loads the hooks of `.claude/settings.json` by default ("third-party hooks"). Without the check for `cursor_version` every check would run twice, once in each format.

## Where this comes from

The documentation was read on 2026-12-08. Every page under `cursor.com/docs` answered with a permanent redirect to `docs.grok.com/build/agents-window/`. The pages there are titled "Agents Window hooks", name the product Grok Build, and describe `.cursor/hooks.json`, `.cursor/mcp.json` and `cursor_version`. Read: `hooks.md`, `mcp.md` and `reference/third-party-hooks`.

## Limits

- Not run with Cursor. It is not installed on the development machine. The tests cover the written files and the answer of each hook to input of the documented shape.
- The facts for a prompt arrive after the first tool call of the turn. A turn without a tool call gets none. The tool `vg_lookup` still answers.
- The documentation does not give the fields of `tool_input` for `Read` and `Write`. The hook looks for `file_path` and `path`. With another name the facts about a file do not arrive.
- The documentation does not say whether a Claude Code hook that Cursor imported gets `cursor_version`. If it does not, both sets of hooks answer, and a call is checked twice.
- With `postToolUse`, facts about a file arrive after the file was read or changed, not before.
- The approval of the review list by the user's own words depends on the prompt that `beforeSubmitPrompt` records. A forum of Cursor reports versions in which that hook did not fire in its command line mode. In such a version the list cannot be approved from the conversation, and `vg review approve --all` in the terminal still works.
- `vg doctor` does not check the Cursor files.
