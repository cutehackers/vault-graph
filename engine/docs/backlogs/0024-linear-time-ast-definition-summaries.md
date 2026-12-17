# 0024. Linear-time AST definition summaries (P0)

- Status: Done
- Area: Performance
- Added: 2026-12-17
- Closed by:

## What is missing

`collect_tree_facts` in `ast_grep.rs` calls `summarize_definition` on every AST node in the file (every expression, identifier, and inner block) and stores all of them in `node_summaries`, even though only outline/definition nodes need `end_line`, `has_assertion`, `body_hash`, and `called_names`.

## Why it matters

`summarize_definition` walks the entire subtree of the node (`read_text_without_comments`, `has_non_trivial_assertion`, `collect_called_names`, `hash_canonical_text`), which turns `AstGrepReader::read_facts` into $O(N^2)$ time and memory on large source files during `vg verify` and `vg trace record`.

## Done when

- `summarize_definition` runs only for nodes matching `table.definition_kinds` or outline ranges in `collect_tree_facts`.
- All existing `code_facts`, `invariant_evidence`, and `trace_drift` tests pass, and `vg verify` stays linear-time on multi-thousand-line files.

## Where it is written

- [ast_grep.rs](../../crates/vg-verify/src/code_facts/ast_grep.rs)
- [why.rs](../../crates/vg-cli/src/why.rs)

## Notes

Target for next patch release (`0.2.1`). Implemented in `ast_grep.rs` and `why.rs`; `Closed by` awaits the final commit hash.
