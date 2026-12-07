# reasonable is used as a vendored copy with a one-line patch

Status: Decided while building the engine. Needs the user's confirmation

## Decision

`vendor/reasonable` holds the source of reasonable 0.4.4 and `[patch.crates-io]` selects it. One place is changed: the function `oxrdf_to_rio` in `src/common.rs`. The `match` on the object gained a catch-all arm.

## Why

The rudof shacl crate enables the `rdf-12` feature of oxrdf. Cargo unifies features within one build, so reasonable is compiled against oxrdf with that feature on. `TermRef` then has a `Triple` variant, and reasonable 0.4.4 and 0.5.0-a2 do not handle it and fail to compile. This patch is the smallest change that keeps both confirmed choices, reasonable for reasoning and shacl for rule checking. BSD-3-Clause permits modification.

## Rejected alternatives and open points

- Move the reasoner to a second binary: rejected. It breaks the single binary decision.
- Drop shacl and write the check by hand: rejected. It discards an implementation that passes the standard test suite.
- Write the inference by hand: rejected. It breaks the reasoner decision.

The vendored copy is removed when reasonable releases a version that handles `rdf-12`.
