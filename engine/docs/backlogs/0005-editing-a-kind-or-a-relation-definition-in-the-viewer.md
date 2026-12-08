# 0005. Editing a kind or a relation definition in the viewer

- Status: Done
- Area: Viewer
- Added: 2026-12-08
- Closed by: `16ddb80`

## What is missing

The viewer cannot change the name or the description of a kind or a relation definition, and cannot remove one. They change through proposals and the review list.

## Why it matters

A wrong name of a kind stays until a new proposal replaces it.

## Done when

The viewer renames, describes and removes a kind and a relation definition, each change is recorded as a judgment, and undo takes it back. Checked in a real browser.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)
- [decision 0042](../decisions/0042-viewer-is-built.md)

## Notes

- 2026-12-08: the 틀 tab renames, describes and removes a kind and a relation definition ([decision 0059](../decisions/0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)). Test `a_kind_and_a_relation_definition_are_renamed_described_and_removed_in_the_viewer`. Clicked in a real browser ([verification](../verification.md)).
