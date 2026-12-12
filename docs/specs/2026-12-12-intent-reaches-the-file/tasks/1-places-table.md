# 1. places table

## id
1

## title
Places table: work path, order, cache format 4

## goal
A file's path yields the live invariants and decisions of work records without waiting for the record branch, ordered I, D, M with newest spec first. Serves the Intent "the promise reaches the file".

## units
D1, D2, D3, I4, F1, A1, A2, A3

## files
- engine/crates/vg-verify/src/intent_places.rs
- engine/crates/vg-verify/tests/intent_places.rs
- engine/crates/vg-verify/src/lib.rs (one-line export only, if a new pub item needs it)

## blockers
none

## checks
- engine/crates/vg-verify/tests/intent_places.rs
- engine/crates/vg-cli/tests/links.rs (existing, unchanged, must stay green)

## done-when
- [ ] A work record hangs only live I and D items on each of its files, with no observed link and no Trace.
- [ ] Superseded items and M blocks are not hung by work.
- [ ] A missing file path gives no error (F1).
- [ ] Order is I, D, M; within a kind spec id descending, then number ascending. The cache first line is format 4, and a format-3 cache is discarded and rebuilt.
- [ ] The at, Implements and rename-following paths behave as before (D2).
