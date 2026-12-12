# 0023. What decision 0075 left open

- Status: Open
- Area: Intent layer
- Added: 2026-12-12
- Closed by:

## What is missing

- The new hook text and `vg why` were not seen in a real Claude Code session, and no release has them. The installed `vg` 0.1.0 has no `intent` command.
- Only commits `vg verify` passed should tie items to files; today every `work` record does.
- New links still need the concept map; they could use the places of the specs as the relation check does.
- A call written as `crate::x::f()` without a `use` is not a link, and `M` blocks with `from` and no `to` give no place.
- `vg why` reads the spec file path from the intent file text, because `IntentEntry` does not carry it.
- The trace as a ledger of answers ("who accepted this line") is not built; the trace stays uncommitted.
- This repository's `.claude/settings.json` has no `vg` hooks, so a teammate's session gets the hook only after `vg setup`.

## Why it matters

Each line is a place where the promise of a spec can still miss the agent or the reader.

## Done when

Each line is closed by a change or by a sentence of the user that it stays as it is. A release needs the user's word on the version.

## Where it is written

- [decision 0075](../decisions/0075-intent-reaches-the-file.md)

## Notes
