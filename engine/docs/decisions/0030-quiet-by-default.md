# The engine is silent unless a rule is involved, and asks once per session

Status: Decided while building the engine. Follows the experience principles of the third goal

## Decision

- The PreToolUse hook prints nothing when it allows a call.
- The UserPromptSubmit hook adds a note to Claude's context only when the prompt relates to a published rule or fact. The note lists at most five rules and five facts and is cut at 1200 characters. Later it also lists at most five Vault pages ([decision 0044](0044-vault-pages-are-nodes-in-the-cache.md)). It never mentions waiting proposals.
- The Stop hook asks about waiting proposals once per session, with at most five listed. After that it stays silent about proposals in that session whatever the answer was. Since [decision 0055](0055-a-correction-nobody-recorded-is-named-once.md) it can also remind Claude to record a correction, at most three times per session. A marker file `.vg/sessions/<session>.asked` records it.
- A problem that stops the check (broken file, newer format) is told once per session, at the first hook that meets it.
- The MCP server carries instructions that say which tool belongs to which moment, so the user never has to name a tool or a command.

## Why

A tool that talks during ordinary work gets turned off. The earlier Stop hook asked whenever something new waited, and the prompt hook reported the number of waiting proposals on every prompt. Both interrupt work that has nothing to do with rules.

## Rejected alternatives and open points

- Ask again when new proposals arrive in the same session: rejected. The user said "later" for this session.
- Remind in SessionStart: rejected. It costs context in every session for something that is rarely relevant.
- In the first real session of this goal Claude wrote a stated rule to `CLAUDE.md` because nothing told it about `vg_state`. The server instructions fixed that without adding output to hooks.
