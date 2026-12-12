# 6. repository .vg and CI self-check

## id
6

## title
Commit this repository's `.vg` and add the xtask CI self-check

## goal
This repository uses vg on its own specs, and its own `vg verify` failing fails CI. Done by the orchestrator.

## units
D17, D18, D19, D20, I5, F8, A15, A16

## files
- .vg/ (config plus 10 intent files; 9 specs get work records from their task files)
- engine/xtask/src/main.rs
- docs/specs/2026-12-10-spec-verification-ripgrep/ (correct the stale `at` of M4; R2 decided: fix the spec, do not move code)
- .gitignore (only if Trace and cache need excluding)

## blockers
1, 2, 3, 4, 5

## checks
- 수동: git ls-files .vg; run `vg hook pre-tool` on trace.rs; run `cargo xtask ci` in engine/ until the self-check shows 0 failures; break one `at` and confirm CI fails

## done-when
- [ ] Only config and the intent files are tracked; Trace and cache are not.
- [ ] The trace.rs hook output starts with invariants.
- [ ] `vg verify` on this repository shows 0 failures; each leftover failure is classified false or real and noted for task 7.
- [ ] A self-check step runs after test; with no `.vg` it is skipped with one printed line. A broken `at` fails `cargo xtask ci`; Unchecked and Drift warnings do not.
- [ ] The stale `at` in the 2026-12-10-spec-verification-ripgrep spec is corrected.
