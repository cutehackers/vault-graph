# 0009. Answer checking in the Stop hook

- Status: Open
- Area: Verify
- Added: 2026-12-08
- Closed by:

## What is missing

The Stop hook does not look for undefined terms or out-of-range values in the answer of Claude.

## Why it matters

A wrong statement in an answer passes unnoticed until someone reads it.

## Done when

The Stop hook reports such an answer once per session and prints nothing when the answer is unrelated. It informs and does not block.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)

## Notes
