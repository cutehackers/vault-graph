# 0028. JUnit `--test-report` freshness check (P4)

- Status: Open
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

## Notes

Requires user choice on whether stale `--test-report` should warn only or exit 1.
