# 10. bake spec amend

## id
10

## title
[bake repo] Add `bake spec amend` to put M blocks into the approved spec

## goal
"Add to spec" becomes a path where a structured block goes into the current task's approved spec, is recorded and is re-imported (Intent, second point). Accepts A9 and A10. This is bake work: files are in /Users/jhlee/workspace/bake and are committed in the bake repo on its current branch feat/vg-verify-in-bake-verify, not in vg.

## units
D13, D14, I3, I4, F6, F7, F8, R1, R3, R4, A9, A10

## files
- /Users/jhlee/workspace/bake/lib/node/commands/spec.ts
- /Users/jhlee/workspace/bake/lib/node/commands/spec-amend.ts
- /Users/jhlee/workspace/bake/test/spec-amend.spec.ts
- /Users/jhlee/workspace/bake/test/cli-golden.spec.ts

## blockers
9

## checks
- 수동: in /Users/jhlee/workspace/bake run `npm run check` and confirm `test/spec-amend.spec.ts` passes, including its reject cases.

## done-when
- [ ] `bake spec amend [--task <id>]` falls back to `BAKE_TASK_ID`.
- [ ] It resolves the spec from the task record's last spec line.
- [ ] Its order is: validate input, number the next M, write at the end of the Design section in the spec's own format (HTML or Markdown), index, check, record, then `vg intent import -`.
- [ ] Each F6 case prints one reason and exits 1, with the spec and record unchanged.
- [ ] F7 restores the original spec bytes and writes no record.
- [ ] F8 keeps the block and record and prints the skip line.
- [ ] `amendments.jsonl` gets one line (time, task, block id, from, rel, to, by).
- [ ] Nothing else is written outside the index, and nothing under `.vg`.
- [ ] Tests use a fake vg for both the HTML and the Markdown spec.
- [ ] `test/cli-golden.spec.ts` is touched only if the new subcommand changes the golden output; spec-amend.ts is optional if the logic stays in spec.ts.
- [ ] `npm run check` passes.
