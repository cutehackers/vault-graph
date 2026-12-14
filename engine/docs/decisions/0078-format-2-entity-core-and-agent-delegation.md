# 0078. Format 2 Entity core, agent delegation, and 2-section binary index

Date: 2026-12-14
Status: Confirmed by the user (Phase 0 design contract, built in Phase 1)

## Decision

The engine moves to `format 2` with four structural changes:

1. **No local model server**: `vg` never calls a chat or embedding model directly. Coding agents read documents and code and submit structured proposals through `vg_propose` (MCP) or `vg propose` (CLI). `vg` performs deterministic mechanical checks (exact quote grounding, heading and code-block rejection, `frame.toml` schema checks, and rule self-tests) and human review (`judgments.jsonl`). Local LLM pipeline modules, `ureq`, `mlx-omni-server` config, and untuned embedding thresholds are removed.
2. **Git originals in `format 2` (TOML + JSONL + JSON)**: `.vg/ontology/format` is `2`. `.gitattributes` sets `*.jsonl merge=union`. `frame.toml` holds kinds (with optional `parent`) and relation schemas (with optional `inverse` and `forbidden`). `entities.jsonl`, `facts.jsonl`, `rules.jsonl`, and `judgments.jsonl` hold line-delimited JSON records. `intent/<spec-id>.json` stores `bake spec export` JSON directly and `trace/<spec-id>.jsonl` stores trace links. `rudof_rdf`, `shacl`, `oxttl`, `oxrdf`, and `vendor/reasonable` are removed. External RDF interchange is provided by pure-string `vg export --turtle` with zero external RDF crates.
3. **Single `Entity` contract**: `Entity` replaces `Term` with six fields (`id`, `label`, `aliases`, `kinds`, `anchors`, `evidence`) plus a `merged_into` tombstone. Exact folded-name or normalized code-anchor (`file#Symbol`) matches auto-link. Trusted sources (approved specs, verified `vg_state`) publish immediately; agent proposals require human approval. Embedding-based auto-merging is forbidden. Merging entities never deletes the old ID; it writes a `merged_into` redirect so historical references stay valid.
4. **Pure Rust pre-reasoner and 2-section `cache/graph.idx`**: `vg-reason` deterministically computes kind-hierarchy transitivity, `merged_into` redirects, alias/anchor maps, inverse triples, schema violations, and contradictions in pure Rust, and compiles them into `.vg/cache/graph.idx` (`postcard` behind the `GraphIndex` trait, zero C dependencies). A 48-byte header (`VGX2`, version, fingerprint, gate/memory offsets and lengths) lets the gate seek only the `gate` section without reading `memory`. `vg-verify` evaluates rules and trace link shapes directly in pure Rust.

## Format transition

The engine is unreleased, so no `vg migrate` command is built. `vg` reads `format 2` only. Any other format version (such as `1` or `99`) returns `StoreError::UnsupportedFormat`, causing hooks to fail open with a one-time notice and `vg doctor` to report the mismatch.

## Supersedes

Supersedes the local model, Turtle/SHACL, and `reasonable` parts of decisions 0001, 0006, 0016, 0017, 0018, 0020, 0038, 0039, 0047, 0048, 0051, 0058, and 0061.
