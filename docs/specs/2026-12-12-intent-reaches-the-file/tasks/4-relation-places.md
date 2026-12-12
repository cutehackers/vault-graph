# 4. place-centred relation check

## id
4

## title
Place-centred design relation check

## goal
Design relations are judged by places taken from M-block `at` values, so a concept map is not needed and the old map-line suggestion is gone.

## units
D10, D11, D12, D13, F6, A10, A11, A12, I1

## files
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/intent_check.rs
- engine/crates/vg-verify/tests/relation_places.rs
- engine/crates/vg-verify/tests/intent_check.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/src/gitflow.rs
- engine/crates/vg-verify/src/lib.rs (one-line export only, if needed)

## blockers
3, 5

## checks
- engine/crates/vg-verify/tests/relation_places.rs
- engine/crates/vg-cli/tests/verify.rs
- engine/crates/vg-cli/tests/new_links.rs (existing, unchanged, must stay green)
- engine/crates/vg-cli/tests/concept_binding.rs (existing, unchanged, must stay green)
- engine/crates/vg-verify/tests/intent_check.rs (must stay green)

## done-when
- [ ] A concept's place is the union of the `at` of live M blocks where it is `from` and the map files if the map has a line. One file may serve several concepts.
- [ ] Convergence order: to's symbol used in a from place file (not its definition line), then from imports to's place file, then one bridge import with `via <file>`. First hit by path and line. Otherwise Absence. Two bridges give Absence.
- [ ] Same-concept relations and relations with no place for `to` give no line; if the block also has no `at`, one Unchecked line. Same when `from` has no place.
- [ ] F6 cases give Unchecked with the reason in the evidence text: from file unread, unresolved import, unsupported language, same-file symbol-less `to`.
- [ ] No output contains "add a line like", and no evidence line has a line number.
- [ ] Without a map file, `vg verify` prints relation lines (gitflow.rs). new-links and concept-term binding output is unchanged (D13); the Stop hook's concept question is stopped without touching hooks.rs (owned by task 2), or the orchestrator is told.
- [ ] Old assertions in tests/intent_check.rs and vg-cli/tests/verify.rs (concept-map behaviour, and any invariant ones broken by task 3) are updated.
- [ ] Verdicts use no model (I1).
