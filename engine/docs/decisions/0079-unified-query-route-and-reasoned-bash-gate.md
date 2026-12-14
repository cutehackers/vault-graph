# 0079. Unified query route and reasoning-coupled Bash AST rule gate

Date: 2026-12-14
Status: Confirmed by the user. Built

## Context

After Phase 1 introduced the `format 2` `Entity`-centric core and the `cache/graph.idx` binary snapshot ([0078](0078-format-2-entity-core-and-agent-delegation.md)), two runtime gaps remained:

1. Memory retrieval was still split across four separate code paths and three cache files (`file_index.rs` + `cache/file-index`, `intent_places.rs` + `cache/intent-places`, `lookup.rs` + `vg_lookup`, and `why.rs`). Prompts, file hooks, `vg why`, and MCP queries returned different slices of project memory.
2. The `PreToolUse` rule gate (`vg-verify/src/gate.rs`) matched Bash commands with regular expressions over raw text and only supported string constraints (`Never`, `ParamIn`, `ParamNotIn`). Quoted arguments such as `echo "a; dropdb billing-db"` could trigger false positives, and semantic rules over entity kinds or relations (for example, forbidding `dropdb` on any `production-database`) were not expressible.

## Decision

### 1. Single memory query route over a 4-section `cache/graph.idx` (`VGX2` v2)

- Upgrade `cache/graph.idx` to `VGX2` version 2 with a fixed 80-byte little-endian header pointing to four independently seekable `postcard` sections:
  1. `gate`: compact string-pooled `CompactGate` (`actions`, `rules`, `entity_id_pool`, `kind_table`, `name_pool`, `anchor_pool`, `redirects`, flat CSR `entity_kind_offsets`/`entity_kind_pool`, `entity_relations`) for O(1)/O(log N) rule checks without `BTreeMap` allocation overhead.
  2. `route`: lightweight `RouteSection` (`entity_names`, `entity_spans`, `file_entities`, `file_intents`) for fast file-open routing.
  3. `bundles`: random-access `EntityBundle` and `FileIntentBundle` blobs indexed by `(offset, len)` from `route`.
  4. `memory`: full `MemorySection` for `PromptText`, `EntityName`, `FileLine` (`vg why`), and MCP `vg_query`.
- Replace `file_index.rs`, `intent_places.rs`, `lookup.rs`, `why.rs`, `cache/file-index`, and `cache/intent-places` with a single `vg-verify::query` module (`QueryContext::{PromptText, FilePath, FileLine, EntityName}` -> `QueryResult`), and replace MCP `vg_lookup` with `vg_query`.
- `PreToolUse` file hooks open `cache/graph.idx` once via `BundleReader`, read `route`, check session deduplication marks before reading entity bundles, and never deserialize `memory`.

### 2. Reasoning-coupled `PreToolUse` gate with `tree-sitter-bash` AST

- Extend `Constraint` with `ParamIsKind { param, kinds }` and `ParamHasRelation { param, predicate, target }`.
- Parse Bash `command` inputs with `tree-sitter-bash` (enabled via the existing `ast-grep-language` dependency, avoiding duplicate `tree-sitter` versions) in `vg-verify/src/bash_ast.rs`:
  - Quoted string literals (`echo "..."`, `grep "..."`, `git commit -m "..."`) are arguments, not executed commands, eliminating false positives.
  - Wrapper prefixes (`sudo`, `env`, `VAR=x`, `command`, `exec`, `time`, `nohup`, `nice`, `timeout`), pipelines (`|`), lists (`&&`, `||`, `;`), subshells (`$(...)`, `` `...` ``), and inline shell invocations (`bash -c "..."`, `sh -c "..."`, `eval`) are recursively unwrapped and checked.
- Bind captured parameter values to canonical `EntityId`s (resolving `merged_into` redirects and code anchors) and evaluate `ParamIsKind` (against pre-reasoned transitive kind ancestors) and `ParamHasRelation` (including derived inverse relations) directly against `CompactGate` / `GateSection`.
- Pass a compiled `GateSection` into `RuleTester` so `vg_propose`, `vg_state`, `vg_review`, `vg rules edit`, `vg doctor`, and `vg verify` self-test semantic rules against the reasoned graph.

## Consequences

- `cache/file-index` and `cache/intent-places` are gone; `cache/graph.idx` is the sole compiled graph cache.
- On Apple Silicon release builds, 10,000 entities + 1,000 rules with 2-level `ParamIsKind` and `tree-sitter-bash` AST checking runs in 2.5–2.7 ms median (under the 7 ms gate), and file-open hooks with 10,000 memories + 10,000 spec items + 5,000 traces drop from ~7.0 ms to 3.2–3.4 ms median.
- `vg-verify` remains strictly read-only and independent of `vg-build` and `vg-reason`.
