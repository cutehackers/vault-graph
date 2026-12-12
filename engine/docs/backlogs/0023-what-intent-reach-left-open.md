# 0023. What decisions 0075 and 0076 left open

- Status: Open
- Area: Intent layer
- Added: 2026-12-12
- Closed by:

## What is missing

- No release has the new hook text, `vg why`, or the rules of 0076. The installed `vg` 0.1.0 has no `intent` command. (Seen in a real Claude Code session with the built binary on 2026-12-12.)
- Only commits `vg verify` passed should tie items to files; today every `work` record does.
- A new link is named by one of the several concepts a file can carry; the first in sort order may not be the one a person expects.
- The twelve new links this branch shows in this repository wait for a sentence of the user. Eight of them are named by a file path ([decision 0077](../decisions/0077-a-new-link-to-a-file-outside-every-spec.md)).
- A relation kept only by a method call on a value (`store.read_intent_layer()`) stays `Unchecked`, and `M` blocks with `from` and no `to` give no place to the relation check.
- A test named `a<n>_` in a check file shared by two specs can count for the wrong spec when only one of them claims the file.
- `vg why` reads the spec file path from the intent file text, because `IntentEntry` does not carry it.
- The trace as a ledger of answers ("who accepted this line") is not built; the trace stays uncommitted.
- This repository's `.claude/settings.json` has no `vg` hooks, so a teammate's session gets the hook only after `vg setup`.

## Why it matters

Each line is a place where the promise of a spec can still miss the agent or the reader.

## Done when

Each line is closed by a change or by a sentence of the user that it stays as it is. A release needs the user's word on the version.

## Where it is written

- [decision 0075](../decisions/0075-intent-reaches-the-file.md)
- [decision 0076](../decisions/0076-reach-without-work-and-new-links-without-the-map.md)
- [decision 0077](../decisions/0077-a-new-link-to-a-file-outside-every-spec.md)

## Notes
