# 8. Docs, decision 0072 and the final checks

## id
8

## title
Update ARCHITECTURE, write decision 0072, run both repos' checks and the clone run

## goal
The docs match the code, both repos' checks pass, and the clone run proves the whole path (Intent, all points). Accepts A11 and A12. Runs commands in both repos but writes only vg files.

## units
D16, R5, A11, A12

## files
- engine/ARCHITECTURE.md
- engine/docs/decisions/0072-concepts-bind-to-terms-and-new-links-wait-for-verify.md
- engine/docs/verification.md

## blockers
2, 3, 4, 5, 6, 7, 10

## checks
- 수동: `cargo xtask ci` in `engine`, `npm run check` in /Users/jhlee/workspace/bake, and a read of ARCHITECTURE and 0072 against the code. For A12, run the clone steps in done-when.

## done-when
- [ ] ARCHITECTURE updates the batch list, verify (no longer "writes nothing"), Stop hook and settle sections, and the cache list adds `verified-commit`.
- [ ] 0072 gives the reasons for the three fixes.
- [ ] Both repos' checks pass.
- [ ] bake SPEC §5 has the amend D number (written in task 9).
- [ ] On this repo's clone, one sentence binds a concept and `vg new-links` shows its line in another group, and one pair goes through `vg new-links draft | bake spec amend`. The pair then appears in neither the waiting lines nor the Divergence lines.
- [ ] The clone result is written to `engine/docs/verification.md`.
- [ ] R5 is measured and written there.
