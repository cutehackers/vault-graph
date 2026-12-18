# 0029. Document extraction command in vg-build

- Status: Done
- Area: Build
- Added: 2026-12-17
- Closed by:

## What is missing

[0084](../decisions/0084-document-extraction-joins-the-build-stage.md) puts document extraction in `vg-build`. No command does it yet. A spec is read by another tool, or by the agent, and handed over as `vg_propose` input. A concept drawn from a document is not merged with an entity that already has the same name.

## Why it matters

`vg` and `onto` give two graphs with different identifiers. The same concept (`vg-verify`) shows as two nodes, and the user must know which tool to use.

## Done when

- A `vg` command reads a document and writes proposals with a source line for each entity and relation. It changes nothing in the graph before `vg review` approves it.
- An extracted entity whose folded name and kind equal those of an existing entity is merged. Every other close pair is listed as a merge candidate.
- Only concepts with a code anchor, a rule or invariant tie, or an approved `M` block are proposed. The rest are counted and not listed.
- `vg-verify` and the hooks still make no model call. A test or the dependency check holds this.
- `vg view` shows the entities of one source (a spec) as a filter of the single graph.
- The `ontology.json` that `onto` writes can be turned into the same proposals, so an earlier `onto` run is not lost.
- The user chooses the first model backend (the agent through `vg_propose`, a local model, or both) before this is built.

## Where it is written

- [0084](../decisions/0084-document-extraction-joins-the-build-stage.md)
- [extract.rs](../../crates/vg-build/src/extract.rs)
- [extract_http.rs](../../crates/vg-build/src/extract_http.rs)
- [review.rs](../../crates/vg-build/src/review.rs)
- [commands.rs](../../crates/vg-cli/src/commands.rs)
- [viewer.rs](../../crates/vg-cli/src/viewer.rs)
- [query.rs](../../crates/vg-verify/src/query.rs)
- [extract.rs (tests)](../../crates/vg-build/tests/extract.rs)

## Notes

- 2026-12-18: Implemented `vg extract` (`--from-proposals`, `--from-onto`, and local `http://` OpenAI-compatible server via `std::net::TcpStream`), `vg view --source`, and live `MemorySection.intents` matching in `vg_query` while preserving the single-word noise guard (`0049`). `Closed by` awaits the final commit hash.

Outside this item, to be added when they are needed: re-extracting only the parts of a document whose hash changed, merging `onto` corrections with `judgments.jsonl`, and linking extracted entities to Vault pages.
