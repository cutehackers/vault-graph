# A hook that cannot check lets the call pass and tells the user

Status: Decided while building the engine

## Decision

When a hook cannot do its work, for example because `rules.ttl` is not valid Turtle, it exits with 0 and denies nothing. It prints JSON with `systemMessage`, which Claude Code shows to the user: the check did not run, the error with the file name, and the advice to run `vg doctor`. On a prompt it also adds the same text to Claude's context, so Claude can tell the user.

`vg doctor` reports the same problem as a failure and says how to repair the file.

## Why

An engine that blocks every tool call because one file is broken makes Claude Code unusable, and the user would remove the hooks. An engine that silently stops checking is worse, because the user believes the rules still hold. So it does neither: it lets the work continue and says clearly that nothing is being checked.

## Rejected alternatives and open points

- Deny every call until the file is repaired: rejected. A typo in one file would stop all work in the project.
- Skip only the broken file and keep checking with the rest: not built. The originals are read as one graph today.
