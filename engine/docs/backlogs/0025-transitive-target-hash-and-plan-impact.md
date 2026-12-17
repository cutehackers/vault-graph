# 0025. Transitive target hash and `--plan` impact (P1)

- Status: Open
- Area: Verify
- Added: 2026-12-17
- Closed by:

## What is missing

`compute_target_hash` and `list_impacted_tests` only hash the direct AST `body_hash` of the symbol named in `I.at`. Editing a helper function called by `I.at` or an `impl` block split across another file leaves the direct body untouched, so `Trace` stays `Alive` and `vg verify --plan` omits the bound test.

## Why it matters

Real invariants often delegate core logic to private helpers or trait implementations; missing those downstream changes creates silent drift and incomplete `--plan` test selection.

## Done when

- `compute_target_hash` and `list_impacted_tests` include 1-hop `called_names` definitions in the target file (and related `impl` / SCIP references when present) in the computed signature.
- Unit and CLI tests confirm that editing a callee of `I.at` triggers `TraceState::Drift` and includes the bound test in `vg verify --plan`.

## Where it is written

- [intent_check.rs](../../crates/vg-verify/src/intent_check.rs)
- [invariant_check.rs](../../crates/vg-verify/src/invariant_check.rs)
- [trace_drift.rs](../../crates/vg-verify/src/trace_drift.rs)

## Notes

Planned for `0.3.0`.
