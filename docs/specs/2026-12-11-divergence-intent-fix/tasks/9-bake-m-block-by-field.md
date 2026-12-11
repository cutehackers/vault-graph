# 9. bake: M blocks accept by, SPEC and specifier mention amend

## id
9

## title
[bake repo] Let M blocks carry an optional by field and document the amend exception

## goal
A human's words can sit in an M block without check errors (Intent, second point). This is bake work: files are in /Users/jhlee/workspace/bake and are committed in the bake repo on its current branch feat/vg-verify-in-bake-verify, not in vg.

## units
D15

## files
- /Users/jhlee/workspace/bake/lib/specblocks.ts
- /Users/jhlee/workspace/bake/test/specblocks.spec.ts
- /Users/jhlee/workspace/bake/docs/SPEC.md
- /Users/jhlee/workspace/bake/agents/bake-specifier.md

## blockers
none

## checks
- /Users/jhlee/workspace/bake/test/specblocks.spec.ts

## done-when
- [ ] `FIELD_ORDER.M` has an optional `by` after `at`.
- [ ] `specblocks.spec.ts` has a test for it, written before the change.
- [ ] SPEC §5 has a new D number for "approved spec gets M blocks only via `bake spec amend`".
- [ ] The specifier text adds the amend exception to "the approved spec stays as it is".
- [ ] `npm run check` in bake passes.
