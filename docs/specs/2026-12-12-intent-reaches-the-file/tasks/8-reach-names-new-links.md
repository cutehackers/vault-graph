# 8. reach without work, one-hop names, new links without the map

## id
8

## title
Invariants reach files without work records, names imported through one file are relation evidence, new links come from spec places

## goal
The three gaps left after tasks 1 to 7 are closed: a bake-only project gets its invariants at the file, fewer kept relations stay Unchecked, and structure outside the specs is found without a concept map.

## units
D22, D23, D24, A19, A20, A21

## files
- engine/crates/vg-verify/src/intent_places.rs
- engine/crates/vg-verify/tests/intent_places.rs
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/code_graph.rs
- engine/crates/vg-verify/tests/relation_places.rs
- engine/crates/vg-verify/src/new_links.rs
- engine/crates/vg-verify/src/new_link_review.rs
- engine/crates/vg-verify/tests/new_links.rs
- engine/crates/vg-verify/tests/new_link_review.rs
- engine/crates/vg-cli/tests/new_links.rs
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-verify/src/why.rs

## blockers
7

## checks
- engine/crates/vg-verify/tests/intent_places.rs (A19)
- engine/crates/vg-verify/tests/relation_places.rs (A20)
- engine/crates/vg-verify/tests/new_links.rs (A21)
- engine/crates/vg-verify/tests/new_link_review.rs (A21)
- engine/crates/vg-cli/tests/new_links.rs (A21)

## done-when
- [ ] A spec without work records hangs its live invariants on every file its items name in `at`; a spec with a work record does not.
- [ ] A name defined in a place file of `to` and imported through one file converges with `via`; an import that names nothing of that file does not.
- [ ] `vg new-links` lists a new import between two `at` places in a project without `.vg/ontology/concepts`.
- [ ] `vg verify` on this repository exits 0 with no Absence.
