# Document extraction joins the build stage

Status: Confirmed by the user

## Decision

1. **Extraction moves into `vg`.** Reading a document (a spec, an ADR, a note) and drafting entities and relations from it becomes a `vg` command in the build stage (`vg-build`). Today the engine only receives proposals that another tool made (`vg_propose`, or the separate `onto` package).
2. **The principle changes in one place.** Before: the engine never calls a model. After: *checking* never calls a model. Checking means `vg-verify`, the gate, `vg_query`, the hooks, `vg verify` and `vg trace`. Extraction is an explicit command that a person starts. It may call a model. It is never run by a hook or by a check.
3. **A draft changes nothing.** Extraction writes proposals only. Nothing it produces blocks a tool call, enters a fact, or changes the graph until a person approves it in `vg review`. This keeps [0008](0008-model-drafts-person-approves.md) and [0012](0012-decision-model-in-build.md).
4. **Merging is conservative.** Two entities are merged automatically only when the folded names are equal and the kinds are equal. Any other pair is a merge candidate that waits for a person. No similarity score and no embeddings decide a merge.
5. **Scope is what can be verified.** A concept enters the graph only when it has a code anchor, is tied to a rule or an invariant, or is named in an approved `M` block. Other concepts stay in the document and, for exploration, in `onto`.
6. **The frame gets document kinds.** `frame.toml` adds `concept`, `data-structure` and `spec-document`, with the relations `uses`, `documents` and `belongs to`, so entities drawn from a document are no longer left without a kind.

## Why

- One graph and one viewer remove the confusion between `vg` and `onto`. A spec read for understanding and a spec registered as rules now meet in the same graph.
- A person approves every draft, so a wrong extraction cannot block real work.
- Exact-name, same-kind merging is deterministic. The same input gives the same graph.
- Limiting the scope to verifiable concepts keeps the hook context small and keeps `vg` a tool for what the team decided, not a general document explorer.

## Consequences

- `vg-verify` still does not depend on `vg-build` or `vg-reason` and still makes no model call. The only part of the engine that may call a model is the extraction command in `vg-build`.
- The README and `ARCHITECTURE.md` wording "zero model calls in the engine" must be read as "zero model calls in checking" once the command exists. It is not built yet ([backlog 0029](../backlogs/0029-document-extraction-command.md)).
- The `onto` package stays usable on its own. The engine still does not import it. Its `ontology.json` can be turned into proposals by the command.
