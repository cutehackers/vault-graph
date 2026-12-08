# 0019. Hooks in a session that starts in a subfolder

- Status: Open
- Area: Tools
- Added: 2026-12-08
- Closed by:

## What is missing

A session that starts in a subfolder without its own settings does not load the hooks. Claude Code decides that. Running `vg setup` in the subfolder is the way around it.

## Why it matters

Checks are silently off in such a session.

## Done when

Either Claude Code loads the settings of the parent folder, or `vg doctor` and the session start report that the hooks are not loaded here.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)

## Notes
