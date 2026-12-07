# The user confirms approvals in Claude Code's permission prompt

Status: Confirmed by the user (2026-12-07). Replaces the earlier check for an approval word in the user's prompt

## Decision

Three requests may only come from the user: approving a proposed rule (`vg_review approve`), narrowing a published rule (`vg_rule fix`), and letting one blocked call pass once (`vg_rule allow_once`).

When Claude calls one of them, the PreToolUse hook answers with `permissionDecision: "ask"`. Claude Code then shows the user its own permission prompt with the text the hook wrote: which rule, what changes, and the tried examples. The hook also notes that the prompt was opened for exactly this request (tool action, id, text, pattern, values). The MCP tool runs only when it finds that note, and uses it up. The note expires after ten minutes.

Where no prompt can be shown, the request is refused and Claude is told which terminal command the user can run instead: in the permission modes `bypassPermissions` and `dontAsk` the hook denies the call, in headless runs (`claude -p`) Claude Code denies a call that would prompt, and in a session without the hooks the MCP tool finds no note.

Listing, trying and editing a waiting rule, and rejecting one, need no prompt.

## Why

The first design looked for a word such as `approve` in the user's latest prompt. The user called it too primitive, and it is: "do not approve this" passes, and it guesses intent from wording. A permission prompt is a real act of the user on a described request, and Claude cannot answer it.

The note closes the gap of a session without hooks: there the tool would otherwise run unconfirmed.

## Rejected alternatives and open points

- Approval word in the latest prompt: replaced, see above.
- Word plus the name of the rule: rejected. Still a comparison of text.
- Terminal only: rejected. A wrong block must be repairable without leaving the conversation.
- A user who added the `vg` tools to `permissions.allow`: the Claude Code documentation says that `ask` from a hook prompts the user, and does not say whether an allow rule suppresses that prompt. To be checked by hand, see `docs/checklist.md`.
- If the user declines the prompt, the note stays until it expires. It can only be used by the same request, which again goes through a prompt.

## Update after the safety review of 2026-12-07

The note is written before the user answers, so a declined prompt used to leave a note behind for ten minutes. The note now names the session that opened it. A new prompt of the same session replaces the older notes of that session, and the Stop hook drops the notes of its session that nobody used. A note still expires after ten minutes.
