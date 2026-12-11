# 2. Concept lines in the batch list and concept binding

## id
2

## title
Add concept lines to the batch list and bind concepts to terms (vg-build)

## goal
A concept with no matching term becomes a numbered line, and one sentence ties it to a term as an alias or a new term (Intent, first point). Accepts A1, A3, A4.

## units
D1, D2, D3, D4, D5, F2, F3, R2, R6, A1, A3, A4

## files
- engine/crates/vg-build/src/review.rs
- engine/crates/vg-build/src/correct.rs
- engine/crates/vg-build/src/lib.rs
- engine/crates/vg-build/tests/concept_binding.rs
- engine/crates/vg-verify/tests/new_link_review.rs

## blockers
1

## checks
- engine/crates/vg-build/tests/concept_binding.rs
- engine/crates/vg-verify/tests/new_link_review.rs

## done-when
- [ ] `list_batch` appends concept lines (created at read time, not stored) after the kind and relation-definition proposals.
- [ ] `BatchDecision` takes `4=term:X` and `4=new:Kind`.
- [ ] The new `bind_concept` correction adds the alias or creates the term, and writes a judgment line with the words.
- [ ] An unknown kind becomes a kind proposal.
- [ ] Only the wrong numbers fail (F3).
- [ ] A rejected concept, or one removed from the map, never reappears.
- [ ] "Approve" alone leaves a concept line in the list and writes no judgment (D5).
- [ ] `unbind` is available as a function.
- [ ] The A1 test checks that vg-store matching, the frame grouping and the M-block check pick the same term for the same name pair.
