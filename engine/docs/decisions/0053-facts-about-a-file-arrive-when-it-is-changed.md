# What the project knows about a file arrives when Claude opens it

Status: Decided while building. It waits for the user's confirmation.

## Decision

When a call of `Read`, `Edit`, `Write`, `MultiEdit` or `NotebookEdit` passes the rules, the PreToolUse hook looks up the terms the file path names. If it finds rules, facts or Vault pages, it returns them as `additionalContext`: at most five of each and 1200 characters, each fact with its sentence and document.

- It never sets `permissionDecision`, so it neither allows nor blocks a call. Only rules block.
- The path must name a term with a name of its own. A path that names only plain lowercase words, such as `docs/rules.md`, brings nothing.
- The same group of terms is told once per session. Ten files of `services/billing-api/` bring the note once.
- It calls no model and reads the same files as the prompt hook.

## Why

The prompt hook speaks only when the prompt names a term. A prompt such as "fix the failing test" names none, and Claude then opens `services/billing-api/src/db.rs` without the fact that billing-api moved to PostgreSQL or the decision page about it. Tools that index code know the functions of the file and not what was decided about the part it belongs to. The path is the one place where the part is always named.

Claude Code adds `additionalContext` of a PreToolUse hook to Claude's context next to the tool result, as its hooks reference says.

In a real session Claude read the file and then changed it with a shell command, without `Edit`. The note therefore also comes with `Read`, which is where Claude starts to work on a file.

## Limits

A file whose path does not contain the name of its part gets nothing. A shell command that names the file brings nothing. The note comes with the first read or change of the session and is not repeated when facts change later in that session.
