# 0001. Parent term judgment

- Status: Open
- Area: Frame
- Added: 2026-12-08
- Closed by:

## What is missing

The engine does not judge which term is the parent of another. `vg-reason` can expand a parent chain, and nothing fills it.

## Why it matters

Lookup cannot answer with facts about a broader term, and a rule written for a broad term does not reach the narrow ones.

## Done when

A build proposes a parent for a term the way a kind is judged: embeddings find candidates, the large model picks one or none, and a disagreement goes to the review list. A test shows a wrong parent is not assigned.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0013](../decisions/0013-parent-concept-staged.md)

## Notes
