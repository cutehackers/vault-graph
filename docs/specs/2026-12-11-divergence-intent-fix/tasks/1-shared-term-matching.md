# 1. Shared term-name matching in vg-store

## id
1

## title
Move term-name matching into vg-store so every caller picks the same term

## goal
Concept names, the frame grouping and the M-block check all resolve to the same term, which is the base for making the frame do real work (Intent, first point).

## units
D6

## files
- engine/crates/vg-store/src/ontology.rs
- engine/crates/vg-verify/src/intent.rs
- engine/crates/vg-verify/src/lookup.rs
- engine/crates/vg-store/tests/concepts.rs

## blockers
none

## checks
- engine/crates/vg-store/tests/concepts.rs

## done-when
- [ ] vg-store has one `Ontology::find_named_term`, with the fold rule moved from vg-verify.
- [ ] vg-verify's `find_term` and `fold_text` call it.
- [ ] Existing vg-verify tests still pass.
