# 0080. Bidirectional intent feedback, Tier 1 static verification, divergence noise control, and test verification

Date: 2026-12-14
Status: Confirmed by the user. Built

## Context

After Phase 2 unified the memory query route and `PreToolUse` Bash AST gate ([0079](0079-unified-query-route-and-reasoned-bash-gate.md)), four gaps remained between the knowledge core and the Intent/verify pipeline:

1. Importing specs only wrote `ontology/intent/<spec-id>.json`: `M` blocks (`from`, `to`, `at`) did not populate or anchor `Entity` nodes in `entities.jsonl`, and projects without `bake` had no lightweight CLI/MCP way to submit or update specs. Also, `Ontology::check_against_frame` returned `Fits` when a predicate only had `forbidden` schemas and `(from_kinds, to_kinds)` did not match.
2. Static verification in `vg verify` and trace Drift checks had two blind spots: design-relation checking stopped at one re-export hop, and trace Drift treated formatting or parameter edits on living symbols/imports/tests as `Drift` because it only compared trimmed line text.
3. New-link scanning produced noisy `Divergence` alerts: sibling files of an already-connected concept triggered duplicate alerts, private helpers inside a nested module folder showed up alongside cross-concept arrows, and links forbidden by `frame.toml` were only report-only `Divergence` items instead of failing verification.
4. Test files opened in `pre-tool` did not receive their covering `A` acceptance criteria or `i<n>_`/`a<n>_` naming prefixes, JUnit 5 parameterized suffixes such as `name(int)[1]` did not strip cleanly, and name-only invariant convergence without `--test-report` looked the same as a tested pass.

## Decision

### 1. Bidirectional core feedback and lightweight intent input

- Add lightweight `IntentPutSubmission` types (`vg-model/src/intent.rs`), CLI `vg intent put` (flags or JSON), and MCP `vg_intent_put`, while keeping `SpecExport` (`bake spec export`) as a first-class input.
- On `vg intent import`, `vg intent put`, and `vg_intent_put`, run `Store::sync_entities_from_intent` to enrich existing project `Entity` `anchors` (matched by folded name or normalized anchor, never mutating `$VG_PERSONAL_DIR`) and create missing `from`/`to` `Entity` nodes with `Source::Intent` evidence, then recompile `cache/graph.idx` (`GRAPH_INDEX_LAYOUT = 3` mixed into the fingerprint). `vg intent import` keeps its existing stdout unchanged.
- Fix `Ontology::check_against_frame` to return `FrameVerdict::Unchecked` when only `forbidden` schemas exist for a predicate and do not match `(from_kinds, to_kinds)`, so `check`/`import`/`put` report `forbidden:` accurately.

### 2. Tier 1 static verification: barrel re-exports and AST-based Drift

- Extract `ReExport` entries into `FileFacts::reexports` (`pub use`, TS/JS `export ... from`, Python `__init__.py`) and include `is_package_init` in `AstGrepReader`'s cache key. Traverse multi-hop barrel re-exports in `relation_check.rs` with a `visited` `(file, symbol)` cycle guard and bounded queue (`<line> via <hop1> -> <hop2>`).
- Upgrade `trace_drift.rs` (`judge_trace_links_with_reader` and `is_trace_evidence_alive`): keep trimmed-line matching as the fast path, and only on a miss inspect the AST via `CodeReader` (`#Symbol` definitions, `I` test identifiers in `facts.tests`, and `M` import targets or referenced non-definition, non-parameter symbols; falling back to trimmed-line comparison on syntax errors or unsupported languages). In `pre-tool`, `is_line_gone` loads `AstGrepReader` lazily only when the fast trimmed-line check misses.

### 3. Three-layer Divergence noise control

- **Concept-level baseline comparison**: Aggregate `base` arrows across all files belonging to `from_concept` (cached per base file) and suppress `Divergence` when `from_concept` already reached `to_concept` or `to_file` in `base`.
- **Internal-helper boundary filter**: Collapse unmapped (`to_concepts.is_empty()`) arrows within the same nearest `pkg_root` (`Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`, or repo root) pointing to a submodule or same nested module directory (outside top-level `src`, `lib`, `app`, `tests`, `test`, `pkg`, `cmd`) into `NewLinkScan.internal` (persisted in `cache/new-links.json`), unless they violate a `forbidden` schema.
- **Forbidden link failure and priority**: Promote links matching a `forbidden = true` schema in `frame.toml` (resolved via folded name or `Ontology::find_anchored_entity` with file-part fallback) to `IntentVerdict::ForbiddenLink` (`Forbidden link` line, failing `vg verify` with exit code 1, never collapsed as `internal` or settled as `detail`, shown read-only in the viewer). Rank targets of kind `utility` or `shared` last as `FrameFit::LowPriority`.

### 4. Test verification completion

- Compile live `A` blocks' `check` file paths into `FileIntentBundle.acceptance` (`IndexedAcceptanceCriterion` + `IndexedCoveredInvariant`), `MemorySection.file_acceptance`, and `RouteSection::file_intents` (`vg-model/src/index.rs`, `vg-reason/src/bundles.rs`). Surface `acceptance` in `QueryResult` (`vg why`, `vg_query`) and inject `A` criteria + `i<n>_`/`a<n>_` naming rules in `pre-tool` when opening or creating a test file within the `<= 10 ms` `BundleReader` hot path.
- Loop `strip_report_suffix` in `invariant_check.rs` so nested JUnit 5 `@ParameterizedTest` suffixes (`name(int)[1]`) strip cleanly, and explicitly mark name-only convergence when `--test-report` is omitted as `(이름만 확인; --test-report 없음)`.

## Consequences

- Importing or putting an `M` block immediately populates `entities.jsonl` and `cache/graph.idx`, so `vg_query` and `pre-tool` hooks see the entities and their anchors without a manual `vg compile` or `vg_propose`.
- Refactors that preserve a symbol, import, or test across formatting or parameter edits no longer raise false trace `Drift`, while deleted or renamed targets still report `Drift`.
- Internal module helper splits stop flooding `vg verify` and `vg new-links`, while `forbidden` architectural imports fail `vg verify` directly.
- Opening or creating a test file gives the agent the exact `A` criterion, covered `I` blocks, and test prefixes needed to pass `vg verify --test-report` on the first run.
