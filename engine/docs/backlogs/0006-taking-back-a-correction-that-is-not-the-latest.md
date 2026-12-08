# 0006. Taking back a correction that is not the latest

- Status: Done
- Area: Viewer
- Added: 2026-12-08
- Closed by: `16ddb80`

## What is missing

Undo in the viewer takes back the latest correction only.

## Why it matters

A person who notices an old mistake has to redo the later corrections by hand.

## Done when

A person picks any correction from the list and takes it back, and the corrections after it still hold or are refused with a reason.

## Where it is written

- [Not built yet](../../ARCHITECTURE.md#not-built-yet)

## Notes

- 2026-12-08: any correction of the list is taken back, also one of an earlier review, and a take-back that a later correction blocks is refused with its name ([decision 0059](../decisions/0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)). Tests in `crates/vg-cli/tests/viewer.rs`. The oldest of three corrections and a correction of an earlier review were taken back in a real browser. The refusal was checked by the test only.
