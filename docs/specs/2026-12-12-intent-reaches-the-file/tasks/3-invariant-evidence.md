# 3. invariant check by evidence

## id
3

## title
Invariant check by evidence and A-id prefix

## goal
`vg verify` finds an invariant's test by I-prefix, by the A block's evidence names, or by the A id prefix, so the false Absences disappear.

## units
D8, D9, F4, F5, A8, A9

## files
- engine/crates/vg-verify/src/invariant_check.rs
- engine/crates/vg-verify/tests/invariant_evidence.rs

## blockers
1

## checks
- engine/crates/vg-verify/tests/invariant_evidence.rs

## done-when
- [ ] (a) I<n> prefix works as before. (b) A whole name in evidence works, with the character after the name not a name character. (c) The a<n>_ prefix is used only when evidence names no test in the check file.
- [ ] Evidence is read from IntentEntry.fields (R1 settled; no import code is touched).
- [ ] A name matching only in part is not evidence.
- [ ] Two specs sharing a test by prefix are both Unchecked, or only the spec whose slug prefixes the name is Convergence. (b) is never an overlap.
- [ ] Manual-only checks are Unchecked. No covering A block gives Absence, and the text names all three ways.
- [ ] A reported failing test gives Invariant violation.
- [ ] Verdicts run on hand-built facts only, with no model (I1).
- [ ] tests/intent_check.rs and vg-cli/tests/verify.rs are not edited; any assertion broken there is reported for task 4.
