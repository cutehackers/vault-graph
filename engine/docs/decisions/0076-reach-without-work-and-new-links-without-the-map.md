# Invariants reach a file without work records, a name imported through one file is relation evidence, and new links are found from the places of the specs

Status: Asked for by the user on 2026-12-12 ("make every first intent hold; simple is good when the intent holds"), after [0075](0075-intent-reaches-the-file.md). The blocks are D22 to D24 of `docs/specs/2026-12-12-intent-reaches-the-file/spec.html`. Built.

## Decision

- This changes two records. [0075](0075-intent-reaches-the-file.md): a fallback for specs without `work`, and a fourth way for a relation to converge. [0073](0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md): new links no longer need the concept map; concept binding still asks only about lines of the map.
- **Reach without work.** When a spec has no `work` record at all, each of its live `I` items is tied to every file that an item of that spec names in `at`. Decisions are not tied this way. A spec with at least one `work` record is tied only as the records say.
- **One-hop names.** After the three ways of 0075, a relation converges when a top-level name defined in a place file of `to` is named by an import target of a place file of `from`, or written there as a path (`a::b::Name`), and that import or path resolves to the `to` file or to one file whose own import of the `to` file names that name or is a glob (`pub use x::*`). The evidence is the first code line with the name, with `via <file>` when a file was between. Names shorter than four characters, names a `from` file also defines, members and `impl` blocks are no evidence. An import of a crate root that names nothing of a `to` file is no evidence.
- **New links from places.** The concepts of a file are the `from` of every live `M` block with an `at` on it, plus the concept of its map line when there is one. A changed file with a new arrow to another file is a new link unless the two files share a concept, any pair of their concepts is in an `M` block, or the base commit already reached one of the target's concepts. The link is named by the map concepts when there are any, else by the first concepts in sort order. A concept with an `at` place is not "not in the concept map".

## Why

Three of the five first intents still had a hole. A project that only uses bake had no `work`, so no invariant reached a file before an edit. Relations the code keeps stayed `Unchecked` because the name came in through `lib.rs`. And structure outside the specs was never brought to a person in a project without a hand-written map, which is every project so far. Each rule reads what the specs already say and asks a person for nothing new.

Rejected: tying decisions through the fallback (a spec has many, and most belong to one task), counting any name of a `to` file (field and local names such as `text` and `from` collided: 13 relations flipped, most falsely), counting `impl` blocks as definitions (`impl Store` made every user of `Store` converge), and following a method call on a value (it needs types).

## Limits

- The fallback is coarse: every invariant of the spec on every file the spec names. The hook still shows 5 and points to `vg why`.
- A relation kept only by a method call (`store.read_intent_layer()`) stays `Unchecked`. In this repository 27 of 87 relations converge and 14 stay `Unchecked`.
- JS and TS named imports through a barrel file are not followed; their import target is the module string, not the name.
- New links change two blocks of older specs, which D24 replaces: `2026-12-10-spec-verification-ripgrep:D15` (only map files were resolved) and `2026-12-11-divergence-review:D20` with its `F5` (a settled pair outside the map gets a line; now only when the concept has no `at` place either). Their acceptance blocks cannot be replaced and stay with text that is partly wrong: `2026-12-10-spec-verification-ripgrep:A6` and `2026-12-11-divergence-review:A6`.
- A file can carry several concepts, so the name of a new link is one of several true names. This branch shows 4 new links in this repository; they wait for one sentence of a person.
- Seen in a real Claude Code session on 2026-12-12 (a clone of this branch, `vg setup --absolute` with the built binary): the same five invariants on the read and on the first edit of `vg-cli/src/trace.rs`, and `vg why` for a line. No release has this yet.
