# 0083. Non-intrusive invariant verification and two-track proof

## Decision

1. **Non-intrusive invariant binding (`invariant_check.rs`, `hooks.rs`)**: Bound tests are resolved in three priorities: explicit `path#test_name` in covering `A.check` fields (Priority 1), adjacent test comments `// vg:I<n>` or `// vg:<spec>:I<n>` (Priority 2), and legacy `A.evidence` names or `i<n>_`/`a<n>_` prefixes (Priority 3). The test-file open hook (`hooks.rs`) recommends `path#test_name` or `// vg:<I>` instead of requiring test name prefixes.
2. **AST test substance and fake test blocking (`code_facts`, `invariant_check.rs`, `config.rs`)**: `FileFacts.tests` stores `TestFact` (`line`, `end_line`, `name`, `is_skipped`, `has_assertion`, `statement_count`, `called_names`, `tags`) and `Definition` stores `end_line`, `has_assertion`, `body_hash`, and `called_names`, enabling 1-hop same-file assertion propagation and configurable custom assertion names under `[verify] extra_assertions` in `.vg/config.toml`. Skipped tests yield `Absence`; empty tests, assertionless tests, and constant-trivial assertions (`assert!(true)`, `assert_eq!(1, 1)`, `expect(true).toBe(true)`) fail with `InvariantViolation`.
3. **Static target reachability (`scip.rs`, `invariant_check.rs`, `intent_check.rs`)**: When `I.at` names an implementation file or symbol, bound tests (including 1-hop helpers) must statically reach that target via Tier 1 (`ImportResolver` + `reexports` BFS and call names) or Tier 2 (`ScipIndex::has_reference_in_range`); unreachable bound tests report `Unchecked`. When `--test-report` is omitted, static convergence prints `(정적 검증: 단언문·대상도달 확인; --test-report 없음)`.
4. **Track A structural invariants (`vg-model`, `vg-store`, `structural_check.rs`, `vg-cli`)**: `LightSpecBlock.verify` and `IntentEntry.verifies` (plus `vg intent put --verify`) express direct code-level rules (`ast_forbid:`, `ast_require:`, `forbid_link: A -> B`, `require_link: A -> B`) checked directly against the codebase using `ast-grep-core`, `ImportResolver`, and optional `ScipIndex` without requiring test files.
5. **Implementation AST body drift and targeted test planning (`vg-model/src/trace.rs`, `trace_drift.rs`, `vg verify --plan`)**: `TraceLink` adds optional `target_hash` (`#[serde(default, skip_serializing_if = "String::is_empty")]`) recording the canonicalized AST body hash of `I.at` symbols so `judge_trace_links_with_reader` reports `TraceState::Drift` when implementation logic changes even if the bound test line stays untouched. `vg verify --plan [--base <rev>]` (`list_impacted_tests`) outputs only `path#test_name` entries whose `I.at` targets changed since base.

## Why

- Requiring `i<n>_`/`a<n>_` prefixes polluted application test suites while passing empty or assertionless placeholder tests and missing target reachability.
- Architectural rules (`unsafe` bans, forbidden cross-module dependencies) are proved more directly and cheaply on code/import graphs than through dummy unit tests.
- Hashing `I.at` implementation bodies closes the silent-drift gap where test names remained intact while underlying invariant logic changed, without adding LLM calls, external test runners, or coverage instrumentation.

## Consequences

- `vg-verify` remains pure Rust, deterministic, read-only, and zero-LLM; no new external crate was added.
- Legacy `SPEC_EXPORT_FORMAT = 1`, `A.evidence`, `i<n>_`/`a<n>_` prefixes, and existing `TraceLink` JSONL files without `target_hash` remain backward-compatible.
- `engine/docs/schema/spec-export.schema.json` (`SpecExport`) remains unchanged and backward-compatible (`SPEC_EXPORT_FORMAT = 1`) because `SpecBlock.fields` stores `verify` as standard key-value entries, while `vg intent put` / `IntentPutSubmission` accepts the typed `LightSpecBlock.verify` array.
