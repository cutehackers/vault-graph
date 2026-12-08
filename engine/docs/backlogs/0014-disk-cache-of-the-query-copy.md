# 0014. Disk cache of the query copy

- Status: Open
- Area: Performance
- Added: 2026-12-08
- Closed by:

## What is missing

The query copy is built in memory on every run. A check no longer builds it, so the cache would speed up the prompt hook and the MCP tools only.

## Why it matters

The prompt hook gets slower as the ontology grows.

## Done when

The query copy is read from a cache file that is rebuilt when an original file changes, and `cargo xtask measure` shows the difference.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0019](../decisions/0019-query-copy-in-memory.md)

## Notes
