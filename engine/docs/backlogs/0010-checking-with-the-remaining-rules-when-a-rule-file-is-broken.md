# 0010. Checking with the remaining rules when a rule file is broken

- Status: Open
- Area: Verify
- Added: 2026-12-08
- Closed by:

## What is missing

When `actions.ttl` or `rules.ttl` is broken, checks of tool calls do not run with the rules that can still be read.

## Why it matters

One broken rule turns every rule off.

## Done when

A broken rule block is skipped and named, the other rules still block, and a test holds this.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)

## Notes
