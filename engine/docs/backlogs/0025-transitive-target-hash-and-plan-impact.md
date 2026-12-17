# 0025. Transitive target hash and `--plan` impact (P1)

- Status: Done
- Area: Verify
- Added: 2026-12-17
- Closed by: [pull request 79](https://github.com/cutehackers/vault-graph/pull/79)

## What was missing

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

- 2026-12-17: Implemented `compute_target_signature` (same-file 1-hop `called_names` excluding `field`/`typeparameter`/`module`/tests, `list_imported_symbols`-filtered cross-file imports and bounded `reexports`, split `impl`/`extension`/Go same-package implementations including `enum` types and 1-hop callees, and SCIP range references plus reverse `is_implementation` index via `<t1>`/`<t1>+<full>` dual signature), `list_impacted_tests_with_options`, `TraceJudgeOptions`, and `vg verify --plan`/trace CLI wiring. Covered by unit tests in `scip.rs`, `trace_drift.rs`, `invariant_evidence.rs` and CLI tests in `verify_invariants.rs`. Planned for `0.3.0`.
