# 0029. Document extraction command in vg-build

- Status: Open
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
- The user chooses the first model backend (the agent through `vg_propose`, a local model, or both) before this is built.

## Where it is written

- [0084](../decisions/0084-document-extraction-joins-the-build-stage.md)
- [vg-build](../../crates/vg-build)

## Notes

`vg_query` text search does not index intent blocks. Fix it or write the limit down in the same work.
