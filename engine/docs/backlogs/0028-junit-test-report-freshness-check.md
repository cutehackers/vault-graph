# 0028. JUnit `--test-report` freshness check (P4)

- Status: Done
- Area: Verify
- Added: 2026-12-17
- Closed by:

## What is missing

`vg verify --test-report <file>` parses JUnit XML outcomes without checking whether the report is older than the code or test files under verification.

## Why it matters

Passing a stale `junit.xml` generated before recent source edits still reports `Convergence` with `(보고서 통과)`, masking regressions until tests are re-run.

## Done when

- `vg verify --test-report` compares the report file's modification timestamp against changed/referenced `I.at` and `A.check` files.
- Stale reports emit a clear warning (or fail when configured) instead of presenting outdated passes as current.

## Where it is written

- [gitflow.rs](../../crates/vg-cli/src/gitflow.rs)
- [invariant_check.rs](../../crates/vg-verify/src/invariant_check.rs)
- [config.rs](../../crates/vg-store/src/config.rs)
- [verify_invariants.rs](../../crates/vg-cli/tests/verify_invariants.rs)

## Notes

- 2026-12-18: User chose warning by default (exit 0) and failing with `Stale report` (exit 1, skipping `cache/verified-commit`) when `[verify] fail_on_stale_report = true`. Checks both file and directory `I.at` / `A.check` targets. `Closed by` awaits the final commit hash.
