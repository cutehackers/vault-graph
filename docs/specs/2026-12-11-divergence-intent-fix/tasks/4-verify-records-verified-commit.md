# 4. vg verify records the verified commit

## id
4

## title
Make vg verify write cache/verified-commit for a clean passing commit

## goal
A clean `vg verify` leaves its commit in `cache/verified-commit`, so the Stop hook can ask only after verification (Intent, third point). Accepts A5.

## units
D8, D9, I2, A5

## files
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-cli/tests/verify.rs

## blockers
none

## checks
- engine/crates/vg-cli/tests/verify.rs

## done-when
- [ ] With 0 failures and no changed code, the file holds HEAD.
- [ ] With a failure, or after a code file is edited, the file is untouched.
- [ ] "Changed code" means tracked changes or non-ignored new files outside `.vg/` (O2 decided).
- [ ] The dirty check is a `pub(crate)` helper that task 5 reuses.
- [ ] No other file under `.vg`, and no git status, changes.
