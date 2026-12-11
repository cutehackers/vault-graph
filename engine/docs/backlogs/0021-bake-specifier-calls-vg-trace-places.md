# 0021. bake specifier calls vg trace places

- Status: Open
- Area: Intent layer
- Added: 2026-12-11
- Closed by:

## What is missing

`vg trace places` lists, for each concept, the code places whose recorded line is still in the code. Nothing calls it when a new spec is written, so a spec writer still looks for the place of a concept by hand.

## Why it matters

Step 8 of the plan wants a new spec to reuse the concepts and code places that earlier specs already settled. Without the call, the same concept gets a second place or a second name.

## Done when

When bake writes a spec in a project with a trace, its specifier reads `vg trace places --json` and uses the listed places for the `at` of blocks about a listed concept. The change is in bake's repository and needs the user's word on how bake finds `vg`.

## Where it is written

- [decision 0074](../decisions/0074-trace-drift-and-long-memory.md)

## Notes
