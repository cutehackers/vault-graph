# 6. Concept headings inside frame groups

## id
6

## title
Group the new-link list by from-concept inside each frame group, in all four places

## goal
The list is grouped by from-concept under each frame group in the Stop hook, `vg new-links`, `vg diff` and the viewer (Intent, assumption). Accepts A7. Confirm the viewer source file name before writing.

## units
D10, A7

## files
- engine/crates/vg-verify/src/new_link_review.rs
- engine/crates/vg-cli/src/new_links.rs
- engine/crates/vg-cli/src/viewer.rs
- engine/crates/vg-verify/tests/new_link_review.rs
- engine/crates/vg-cli/tests/new_links.rs
- engine/crates/vg-cli/tests/viewer.rs

## blockers
2, 5

## checks
- engine/crates/vg-verify/tests/new_link_review.rs
- engine/crates/vg-cli/tests/new_links.rs
- engine/crates/vg-cli/tests/viewer.rs

## done-when
- [ ] Each group has a heading line per from-concept, and numbers continue across groups, so lines 1, 2 and 3 keep their numbers.
- [ ] The Stop hook text, `vg new-links`, `vg diff` and the viewer data are identical.
