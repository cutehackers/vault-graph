# A rule has exceptions, and a wrong block is fixed by adding one

Status: Approved by the user on 2026-12-08, after a real Claude Code session showed the problem. Built and run with the release binary.

## Context

A rule had one regular expression and blocked whatever it matched. When the user said "that rule blocked `npm publish --dry-run` by mistake", the only fix was a new expression that matches `npm publish` and not `npm publish --dry-run`. The engine's regular expressions have no "not followed by", so Claude wrote the exclusion out letter by letter. The dialog that asks the user to confirm showed an expression of several hundred characters, cut off at the end. The user could not tell what they would approve.

## Decision

- An action has a list of exceptions next to its pattern. Each exception is a short regular expression for calls the rule lets pass, such as `npm\s+publish\s+--dry-run`. In `actions.ttl` it is `vg:exception`.
- `fix` of `vg_rule` takes `exception`. The pattern stays as it is. The dialog shows four short lines: the rule, the text it will allow, the example it keeps blocking, and the exception.
- A `fix` with a new pattern of more than 200 characters is refused before the user is asked. The engine also tries the change first, and asks the user only when the rule would still block its own example and let the text pass.
- `vg rules edit` and `vg review edit` take `--add-exception` and `--remove-exception`. `vg rules` shows each exception as `except: /.../`.
- Removing an exception also removes the "must allow" examples that are blocked again without it.

How an exception is matched:

- It applies to one match of the pattern, at the place where that match starts. `npm publish --dry-run && npm publish` is still blocked, because the second command is a match of its own without the exception.
- For a `Bash` command it must end at the end of a word, and it cannot reach past `;`, `&`, `|`, a line break, a backquote or `(`. So `npm\s+publish.*--dry-run` does not let `npm publish; echo --dry-run` pass, and `--dry-run` does not cover `--dry-running` or `--dry-run=false`.
- An exception that does not compile is ignored and reported, so the rule keeps blocking.
- A rule has at most 20 exceptions of at most 200 characters each.

## Why

- A person approves the change, so the person must be able to read it. One short expression for what passes can be read. A long expression with the exclusion folded in cannot.
- The pattern the user approved first stays untouched, so a fix cannot loosen the rule in a place nobody looked at.
- The limits at command separators are fixed in the engine, because an exception weakens a rule and a careless `.*` would otherwise open it for the rest of the line.

## Rejected alternatives and open points

- Show only examples in the dialog and keep the long pattern: the stored rule would stay unreadable.
- A regular expression engine with "not followed by": it gives up the guarantee that a check takes a bounded time.
- Exceptions on the rule instead of the action: two rules that share an action also share its pattern today, so the exception follows the pattern. The dialog names the other rules the change applies to.
- A command line with two matches of one pattern is judged by its first match that no exception covers. Judging every match on its own is not built.
