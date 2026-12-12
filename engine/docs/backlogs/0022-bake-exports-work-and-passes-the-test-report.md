# 0022. bake exports work from task files and passes the test report

- Status: Open
- Area: Intent layer
- Added: 2026-12-12
- Closed by:

## What is missing

`bake spec export` leaves `work` empty, so the fourth path of the path table (decision 0075) has nothing to read unless a script fills it. bake also runs `vg verify` without `--test-report`, so an invariant converges on a test name, not on a test that passed.

## Why it matters

Without `work`, invariants and decisions reach no file in a project that only uses bake. Without the report, a failing test still counts as evidence.

## Done when

- `bake spec export` writes one `work` record per task file: `items` from its units, `files` from its files. bake imports the spec again after the tasks are written and after they change.
- When the adapter's verify command writes a JUnit file, bake passes it as `vg verify --test-report <file>`.

Both changes are in bake's repository. The user allowed asking bake for them on 2026-12-12.

## Where it is written

- [decision 0075](../decisions/0075-intent-reaches-the-file.md)

## Notes

The first line of "Done when" is built in bake's repository as commit `b083704` on its `main` (2026-12-12): `work` from task files, and `bake task files` imports again. It is not pushed or released. The test report is not built.

The script used for this repository read `## units` and `## files` of each task file and kept the units whose kind is `I` or `D`.
