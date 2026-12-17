# 0026. Cross-file test helpers and scoped Tier 1 reachability (P2)

- Status: Open
- Area: Verify
- Added: 2026-12-17
- Closed by:

## What is missing

Assertion propagation and target call lookup stop at helper functions in the same test file. Shared test modules (`tests/common/mod.rs`, `test_utils.ts`) trigger false `InvariantViolation` or `Unchecked` verdicts. Conversely, Tier 1 reachability checks `called_names` and file imports independently, so importing a target module anywhere in the file lets an unrelated same-named method call pass.

## Why it matters

Integration test suites commonly share setup and assertion helpers across files, while common method names (`new`, `check`, `run`) should not satisfy target reachability via an unrelated import.

## Done when

- `invariant_check.rs` follows resolved 1-hop imports from bound tests to helper modules for both `has_assertion` and `I.at` reachability.
- Tier 1 checks verify that the called or imported symbol aligns with the resolved target import rather than matching file imports globally.

## Where it is written

- [invariant_check.rs](../../crates/vg-verify/src/invariant_check.rs)

## Notes

Planned for `0.3.0`.
