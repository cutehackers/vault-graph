# 0027. Transitive `forbid_link` and test-module exclusion in `ast_forbid` (P3)

- Status: Done
- Area: Verify
- Added: 2026-12-17
- Closed by:

## What is missing

Track A `forbid_link: A -> B` checks only direct edges emitted by `draw_arrows`, missing indirect `A -> C -> B` chains or barrel re-exports. In addition, `ast_forbid` inspects the whole file including inline Rust `#[cfg(test)] mod tests` blocks, causing production rules (such as forbidding `unwrap`) to fail on unit tests in the same file.

## Why it matters

Architecture boundaries are easily bypassed through intermediate modules, and Rust projects routinely place unit tests inside production source files.

## Done when

- `forbid_link` walks `ImportResolver` / `reexports` (and SCIP edges when present) transitively across project modules between `A` and `B`.
- `ast_forbid` supports skipping `#[cfg(test)]` blocks (or explicit test-scope exclusion) so production pattern rules do not trigger false positives on inline tests.

## Where it is written

- [structural_check.rs](../../crates/vg-verify/src/structural_check.rs)
- [invariant_evidence.rs](../../crates/vg-verify/tests/invariant_evidence.rs)

## Notes

- 2026-12-18: Completed transitive BFS `forbid_link` across `ImportResolver`, barrel `reexports`, and SCIP edges, plus `#[cfg(test)]` / `#![cfg(test)]` exclusion in `ast_forbid` while still checking `#[cfg(not(test))]` and `#[cfg(any(test, ...))]`. `Closed by` awaits the final commit hash.
