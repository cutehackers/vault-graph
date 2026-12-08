# 0004. Term merging with GLiNER-Relex

- Status: Open
- Area: Build
- Added: 2026-12-08
- Closed by:

## What is missing

The `TermMerger` slot holds an embedding-based implementation. The separate process that merges terms with GLiNER-Relex is not built.

## Why it matters

Two names of one thing stay two terms more often than the decided design allows.

## Done when

A build can run the merge as a separate process at build time only, and the embedding-based one stays as the fallback.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0014](../decisions/0014-decision-model-process.md)

## Notes
