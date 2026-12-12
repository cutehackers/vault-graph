# A spec concept's new arrow to a code file outside every spec is a new link, named by the file path

Status: Asked for by the user on 2026-12-12 ("0.2.0 only when the first intents can be used at once"), after [0076](0076-reach-without-work-and-new-links-without-the-map.md). The block is D25 of `docs/specs/2026-12-12-intent-reaches-the-file/spec.html`. Built.

## Decision

- A changed file that carries a concept and has a new arrow to a code file with no concept gives a new link. Its `to` is the path of that file, for example `환불 -> src/ledger.ts`.
- The other direction gives nothing: a file with no concept that starts to use a file of a concept, for example a new test.
- The target must be a file of a language the engine reads, and not YAML. A path in a string that points to a settings file is no new link.
- A concept that comes from the concept map counts like one from an `at` place.
- The base is compared the same way: an arrow the base already had to that file is not new.
- The pair is settled like any other. As a draft its `to` is the path, and an imported `M` block with that pair ends it. A waiting pair also ends when a spec later gives the file a concept with an `at` place; the link then comes back under the concept name unless a spec has that pair.
- A pair named by a file that is in the project is not reported as "not in the concept map". The engine looks for the file; it does not guess from the shape of the name.
- The cached list of new links is also tied to the version of `vg`, so a new engine does not show the list an older one computed.

## Why

A run from an empty project showed it: the spec named `환불` and `주문`, the branch made `환불` write to a ledger file that no spec names, and `vg new-links` printed nothing. That is the case the third first intent is about: structure that is in no spec. Under 0076 a link needed a concept on both ends, so only links between two things the specs already know were found.

Rejected: links between two files with no concept (every new import of a project that has few specs), and the direction from a file with no concept (every new test of a concept).

## Limits

- In this repository the list of this branch grows from 4 to 12. The eight more are named by a path: `project.rs`, three crate roots (`lib.rs`), `.vg/config.toml` is not among them, and the two helper files this change adds. A crate root is coarse as a name.
- The name is a path until a spec names the file. A person who renames `to` in the draft must also give the file a place (`at`) in an `M` block, or the pair keeps waiting.
- This changes what three acceptance blocks say, and an acceptance block cannot be replaced. A12 and A21 of the same spec were reworded: a project with only a map is as before only between two concepts of the map. `2026-12-10-spec-verification-ripgrep:A6` ("an import of a file outside the map does not show") stays with text that is now wrong for code files.
