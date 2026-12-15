# 0081. Tier 2 optional SCIP adapter and format 2 repository dogfooding

## Decision

1. **Pure-Rust SCIP wire decoder (`vg-verify/src/scip.rs`)**: `vg verify` supports an optional Tier 2 semantic verification layer via `--scip <path>` or auto-detection of `.vg/cache/index.scip` / `index.scip`. The decoder reads the standard SCIP Protobuf wire format (`Index` → `Document` → `Occurrence` / `SymbolInformation` / `Relationship`) in pure Rust with zero external protobuf or `protoc` dependencies, no `unsafe`, and no `unwrap`/`expect`/`panic!`.
2. **Arrow augmentation and safe fallback**: When an `index.scip` is absent, `vg verify` runs the Tier 1 `ast-grep` fast path with zero overhead. When present, `ScipIndex::augment_arrows` appends cross-file reference occurrences (e.g., method calls like `store.read_intent_layer()`) and symbol relationships (`is_implementation`, `is_type_definition`, `is_reference`) onto `FileArrows` for both design-relation convergence (`relation_check.rs`) and new-link / forbidden-layer checks (`new_links.rs`). Uncovered files fall back to Tier 1; a corrupt auto-discovered file warns on stderr and falls back to Tier 1, while a corrupt explicit `--scip` path exits 1 with a clear error.
3. **Full `format 2` dogfooding on `vault-graph`**: This repository's `.vg/ontology/` is converted from the empty `format 1` `.ttl` templates and stale v1 `.ttl` specs to a live `format 2` ontology (`frame.toml`, `entities.jsonl`, `facts.jsonl`, `rules.jsonl`, `judgments.jsonl`, and `intent/2026-12-15-vg-v2-architecture.json`), wired to portable team hooks (`.claude/settings.json`, `.mcp.json`), and verified on every `cargo xtask ci` run via `check_own_specs()`.

## Why

- Tier 1 `ast-grep` resolves imports and multi-hop barrel re-exports in milliseconds without build tools, but cannot resolve method calls on typed receivers or trait implementations across files.
- Requiring `protoc` or a generated protobuf crate would bloat CI setup and dependencies. The subset of SCIP fields needed for file-to-file semantic arrows is 5 small messages (~350 lines of safe pure Rust).
- Dogfooding `format 2` on `vault-graph` itself closes the "hollow core" gap from v1, activates CI self-checking, and validates `ParamIsKind`, single-route `query`, `vg verify`, `vg trace`, and `vg export --turtle` on the engine's own codebase.

## Consequences

- `vg-verify` stays strictly read-only and independent of `vg-build` and `vg-reason`, and `cargo deny check` gains zero new dependencies.
- `cargo xtask ci` now runs `vg verify` against this repository's live `format 2` ontology and fails if any rule self-test, entity quote, intent promise, or forbidden layer boundary breaks.
