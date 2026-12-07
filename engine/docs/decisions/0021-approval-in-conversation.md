# The engine asks the user to confirm approvals in a dialog of its own

Status: Confirmed by the user (2026-12-07). Replaces, in this order, the check for an approval word in the user's prompt and the permission prompt opened by the PreToolUse hook

## Decision

Three requests may only come from the user: approving a proposed rule (`vg_review approve`), narrowing a published rule (`vg_rule fix`), and letting one blocked call pass once (`vg_rule allow_once`).

When Claude calls one of them, the MCP server first checks what it can check without the user: the proposal exists, the rule really blocks the named text, the call really was blocked a moment ago. Then it asks the user through MCP elicitation. Claude Code shows the description the server wrote, with the choices to accept or decline, and returns the answer to the same tool call. The request runs only on accept.

- Decline or dismiss: nothing changes, and Claude is told not to ask again unless the user brings it up.
- A client that did not declare elicitation, or a dialog that cannot be shown: the request is refused and Claude is told which terminal command the user can run instead.

Listing, trying and editing a waiting rule, and rejecting one, ask nothing.

The server offers MCP protocol versions up to 2025-11-25. From 2026-07-28 on the protocol does not let a server send a request to the client, and rmcp refuses to send one there.

## Why

The engine has to know the user's answer, not guess it.

The design before this one had the PreToolUse hook answer `ask`, so that Claude Code showed its permission prompt, and the hook left a note that the prompt had been opened. The MCP tool ran when it found the note. That had three weak points. The engine never saw what the user pressed. The note existed before the user answered and lived for ten minutes. And it leaned on behaviour the Claude Code documentation does not state: whether the prompt still appears when the tool is in `permissions.allow`, and what the modes `acceptEdits`, `bypassPermissions` and `dontAsk` do with `ask` from a hook.

With elicitation the answer is the return value of a request the engine itself sent. There is no note and no time limit, a decline is told apart from a missing dialog, and a test can play the client and answer accept or decline, so the whole path runs in CI.

## Rejected alternatives and open points

- Approval word in the latest prompt: the first design. The user called it too primitive, and it is: "do not approve this" passes.
- Permission prompt through the hook plus a note: the second design, see above.
- Elicitation with the hook prompt as a fallback for older Claude Code: rejected by the user's choice of one path. Two ways to confirm mean two things to test, and the fallback is the part that leans on undocumented behaviour. Older versions use the terminal commands.
- A hook on the `Elicitation` event can answer the dialog without showing it. Only the user or the team can add such a hook to the settings. `vg doctor` warns when the project or user settings have one.
- Not verified by the engine's own tests: how the dialog looks in Claude Code, and what the permission modes that skip prompts do with it. If no dialog can be shown the engine gets no accept, so the request does not run. Rows 4 to 6 of [checklist.md](../checklist.md).
- A form without fields is valid by the specification. If a client draws it badly, add one checkbox.
