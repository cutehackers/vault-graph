# 7. docs and measurements

## id
7

## title
Decision record 0075, ARCHITECTURE, backlog, verification measurements

## goal
The change is written down with its measurements, and the asks to bake are on record. Done by the orchestrator.

## units
D21, A7, A17, A18

## files
- engine/docs/decisions/0075-intent-reaches-the-file.md
- engine/docs/decisions/README.md
- engine/ARCHITECTURE.md
- engine/docs/backlogs/README.md
- engine/docs/verification.md

## blockers
6

## checks
- 수동: `cargo xtask measure` (A7); three timed runs of the self-check step (A17); read 0075, the README line, ARCHITECTURE and the backlog, then run `cargo xtask ci` (A18)

## done-when
- [ ] 0075 names the five records it changes (0068, 0069, 0070, 0073 "map needed" part, 0074 recorded line) and the R2 decision.
- [ ] ARCHITECTURE covers the fourth path, the three invariant ways, place-centred relations, `vg why`, and the CI self-check.
- [ ] The backlog has the two bake asks (export work from task files, pass the test report) and the other non-goals.
- [ ] verification.md has hook-open medians for read and edit (10 ms or less, measured with work-record intent files), the self-check time over 3 runs and its share of total CI, verdict counts, and task 6's false/real classification.
- [ ] `cargo xtask ci` passes.
