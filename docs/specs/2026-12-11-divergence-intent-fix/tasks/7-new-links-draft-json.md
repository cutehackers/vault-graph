# 7. vg new-links draft emits SpecBlock JSON

## id
7

## title
Make `vg new-links draft` print SpecBlock JSON with the human's words in by

## goal
"Add to spec" produces a JSON draft that bake can take over a pipe (Intent, second point). Accepts A8.

## units
D11, D12, I4, A8

## files
- engine/crates/vg-cli/src/new_links.rs
- engine/crates/vg-cli/tests/new_links.rs

## blockers
6

## checks
- engine/crates/vg-cli/tests/new_links.rs

## done-when
- [ ] `vg new-links draft [pair]` prints a JSON array of SpecBlock.
- [ ] Each block has an empty id, kind M, title "from rel to", all eight schema fields, and fields by/from/rel/to/at.
- [ ] `rel` is filled only when exactly one relation definition fits.
- [ ] `by` carries the human's words, or just the date on old judgment lines.
- [ ] The "spec add" judgment records `words`, and the settle output points to this command.
- [ ] No bake execution and no bake file write anywhere in vg-cli (I4).
