# 0086. Incremental code graph, proof strength, and topology audit

## Decision

1. **Zero-LLM verification boundary and two-stage responsibility split**: `vg-verify` stays strictly zero-LLM, read-only, deterministic, and adds no external crates. Initial semantic equivalence (confirming a bound test faithfully reflects a natural-language spec statement) belongs to the build/review stage (agent proposal + one-time human approval). `vg-verify` enforces that approved structural, boundary, forbidden-link, test-substance/reachability, execution-report, and AST body-drift contracts do not break. Runtime/dynamic links (HTTP, RPC, event bus, DI) are proven through Track B execution (`--test-report` / `ProofStrength::Runtime`) rather than speculative AST heuristics.
2. **Edge origin and proof strength (`vg-store`, `vg-verify`, `vg-cli`)**:
   - `VerifyConfig` adds `min_proof: ProofFloor` (`Heuristic`, `Structural`, `Semantic`, `Runtime`, default `Heuristic`), `tier1_max_hops` (default `2`, clamped `1..=4`), `max_callee_hops` (default `3`, clamped `1..=8`), `topology: bool` (default `false`), and `topology_ignore: Vec<String>`.
   - `Arrow` records `EdgeOrigin` (`StringPath < AstImport < AstReexport < ScipReference`); SCIP augmentation promotes matching `(to, evidence)` edges.
   - `IntentFinding` records `ProofStrength` (`None < Heuristic < Structural < Semantic < Runtime`). `relation_check::judge` evaluates strongest proof first (`ScipReference` → `AstImport` → `find_reached_name` → `find_reexport_chain` → bare name / `StringPath` / `find_bridge`) so bare name matching never masks stronger proof. Any `Convergence` below `min_proof` downgrades to `Unchecked` with the reason appended and `target_hash` cleared; default `heuristic` preserves existing output and exit codes verbatim, while `ProofFloor::Runtime` applies in full to Track B test-backed invariants while capping `at` / `ast_*` at `Structural` and `M` / link rules at `Structural` under `Runtime`.
3. **Persistent incremental code-facts cache and shared `CodeGraph` (`vg-store`, `vg-verify`, `vg-cli`)**:
   - `FileFacts` and its nested types implement `Serialize`/`Deserialize`. Pure-Rust `compute_sha256` (no `unsafe`) keys `SnapshotCodeReader` by `(path, language, is_package_init, sha256)` inside `.vg/cache/code-facts.idx` (`VGCF` v2 header + `CARGO_PKG_VERSION` + `postcard`). Trace drift snippet checks use non-caching `CodeReader::read_snippet_facts` so 1-line snippets never overwrite cached file entries, and corrupt or mismatched caches fall back safely to cold parsing.
   - `vg-verify` stays read-only; `vg-cli` loads and atomically persists `code-facts.idx` via `Store::read_cache_bytes` / `Store::write_cache_bytes` (ignoring write failures, bypassed with `--no-code-cache`).
   - `check_intent_with_options` builds `ImportResolver`, `ProjectReading`, and `CodeGraph` once per run and shares them across intent places, design relations, structural invariants, and test-backed invariants.
4. **Tier-differentiated multi-hop verification and unified shortest-path checks (`intent_check.rs`, `structural_check.rs`, `code_graph.rs`)**:
   - Tier 1 (AST only, `depth <= tier1_max_hops`, default 2, `visited <= 64`) traverses only same-file definitions (restricting member methods to enclosing or related-type containers at both depth 0 and depth >= 1) and `ImportResolver`/`reexports`-scoped top-level callables, blocking false Drift and `--plan` over-selection from unrelated homonyms (`parse`, `run`, `new`, `check`) or untyped method calls.
   - Tier 2 (when `ScipIndex` is present, `depth <= max_callee_hops`, default 3, `visited <= 128`) expands across `ScipIndex::list_references_in_range`, `ScipIndex::list_implementations`, and same-file helpers (at depth 0 and deeper) with a deterministic `(file, symbol)` `BTreeSet` cycle guard.
   - Both `forbid_link` and `require_link` use `CodeGraph::find_shortest_path`: `require_link` tries stronger `EdgeOrigin` floors first so a shorter `StringPath` does not mask an `AstImport`/`ScipReference` path, `forbid_link` violations report the shortest counterexample path (`via hop1 -> hop2`) and `weakest_origin`, and clean `forbid_link` passes require SCIP coverage across `from`, `to`, and all reachable intermediates to claim `Semantic`.
5. **Opt-in low-noise spec boundary topology audit (`topology_audit.rs`, `vg verify --topology`)**:
   - Enabled only via `--topology` or `[verify] topology = true`, always non-blocking (never affects exit code).
   - `UntrackedHub`: excludes spec-mapped files, test paths, `[verify] topology_ignore`, `utility`/`shared`/`model`/`error`-kind entity files, and fan-in leaves (`out_concepts == 0`, e.g., `error.rs`, `types.rs`); warns only on true bridge hubs with `in_concepts >= 1 && out_concepts >= 1 && distinct_concepts >= 3`.
   - `UndeclaredCoupling`: excludes live `M` blocks and canonicalized `judgments.jsonl` `detail` pairs (regardless of judgment direction); warns on bidirectional coupling or at least 3 distinct cross-file edges.
   - `FragmentedConcept`: runs deterministic triangle-weighted Label Propagation over `BTreeMap` adjacency in ascending `(degree, node)` order (max 20 iterations) and warns only when a concept's files are internally disconnected, split across multiple communities, and dominated by external edges pulling distinct groups toward different external concepts.

## Why

- Earlier `relation_check::judge` checked bare name use before resolved imports and SCIP references, allowing weak heuristic matches to hide stronger proof or silently pass strict audits.
- Re-parsing every AST file across multiple sub-checks and repeated `vg verify` runs wasted CPU time, especially for whole-project checks like topology audits.
- Naive multi-hop AST traversal without import scoping caused false Drift and `--plan` noise on common homonyms (`parse`, `run`), while 1-hop limits missed 2-hop helper and 3-hop SCIP trait-implementation edits.
- Naive topology hub/component checks flagged shared leaf files (`error.rs`) and healthy layered submodules; directional bridge filtering and triangle-weighted deterministic Label Propagation keep signal high and noise near zero.

## Consequences

- `vg-verify` remains pure Rust, deterministic, read-only, zero-LLM, and compliant with `xtask/src/layers.rs`; no new external crates were added (`postcard` was already in the workspace).
- Default `vg verify` behavior (`min_proof = heuristic`, `topology = false`) is 100% backward-compatible in output and exit codes.
- Repeated `vg verify --topology` runs reuse `.vg/cache/code-facts.idx` with zero re-parses and zero disk writes on unchanged code.
