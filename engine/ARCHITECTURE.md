# Vault-Graph Engine Architecture

The `vg` engine (`engine/`, Rust workspace) builds a project knowledge graph (entities, kinds, relation schemas, facts with evidence, intents, traces, and rules) from agent proposals, user statements, linked Vaults, and approved specs. During coding sessions, it injects relevant facts/decisions and enforces rules on tool calls without calling any model directly.

- **Scope**: `engine/` is the entire engine. `packages/` holds six standalone Python packages unused by the engine ([0007](docs/decisions/0007-same-repo-new-folder.md)).
- **Source of truth**: Any mismatch between this document and the code is a bug. Rationale and rejected alternatives live in [docs/decisions/](docs/decisions/).

## Five principles

1. **Checking never calls a model; extraction is build-only**: Checking (`vg-verify`, hooks, `vg_query`, `vg verify`, `vg trace`) runs pure deterministic Rust checks and never calls a model. Coding agents can submit proposals via `vg_propose` / `vg propose`, and a person can run `vg extract` in `vg-build` (from a local model server, `onto`, or proposals) to queue draft proposals for review ([0078](docs/decisions/0078-format-2-entity-core-and-agent-delegation.md), [0084](docs/decisions/0084-document-extraction-joins-the-build-stage.md)).
2. **Deterministic checking**: Checking never calls a model. Same input always yields the same verdict.
3. **Human approval for proposals and blockers**: Trusted user statements (`vg_state` with verified quote) and approved specs publish immediately. Agent-proposed items and rules require human approval (`judgments.jsonl`); rules block nothing until approved.
4. **Only rules block**: Facts inform and never stop a tool call ([0037](docs/decisions/0037-frame-and-facts.md)).
5. **Read-only Vault**: The Vault is human-owned. The engine only reads it and can rebuild all derived caches.

## Six layers

Upper layers call lower layers only; each crate's `Cargo.toml` enforces this.

| Layer | Crate | Responsibilities | Forbidden |
| --- | --- | --- | --- |
| 6 surface | `vg-cli` | `vg` binary: CLI commands, 4 Claude Code hooks, 6 MCP tools, viewer. Delegates to lower layers. | Verdict logic |
| 5 verify | `vg-verify` | Evaluates rules directly in pure Rust (`tree-sitter-bash` AST + `CompactGate`/`GateSection` entity binding for `ParamIsKind`/`ParamHasRelation`), serves the unified `query(QueryContext)` route over `cache/graph.idx` (`BundleReader` for file hooks, `GateSection`+`MemorySection` for prompts/`vg why`/`vg_query`), verifies code against approved specs (`vg verify`), orders new links for review, validates trace link shapes. | Model calls, file writes |
| 4 build | `vg-build` | Validates agent proposals (`vg_propose`), extracts document proposals (`vg extract`, `convert_onto_json`, `DocumentExtractor`) with verifiable-scope filtering and conservative exact-name+kind merging, handles user statements (`vg_state`), checks facts against `frame.toml`, self-tests rules against a reasoned `GateSection`, syncs Vaults deterministically, handles review, corrections (with `merged_into` tombstones), and new-link answers. | Producing verdicts |
| 3 reason | `vg-reason` | Pure Rust deterministic pre-reasoner: resolves `merged_into` redirects, expands kind hierarchy transitivity, derives inverse triples, detects schema violations and contradictions, and compiles the 4-section `VGX2` (`GRAPH_INDEX_LAYOUT = 3`) `cache/graph.idx` (`gate`, `route`, `bundles`, `memory`). | Modifying originals |
| 2 store | `vg-store` | Reads/writes original ontology files (`frame.toml`, `*.jsonl`, `intent/*.json`, `trace/*.jsonl`), review queue, held facts, logs, caches, user prompt logs, and the `GraphIndex` (`BinaryGraphIndex`) binary snapshot. | Judging content validity |
| 1 model | `vg-model` | Core types (`Entity`, `Kind`, `RelationSchema`, `Fact`, `Rule`, `ProposalSubmission`, `GateSection`, `MemorySection`), JSON schemas, and pure-string `export_turtle`. | File or network I/O |

```text
vg-cli ──> vg-verify ──> vg-store ──> vg-model
   ├─────> vg-build ───> vg-reason ─> vg-store ──> vg-model
   ├─────> vg-reason ──> vg-store ──> vg-model
   └─────> vg-store, vg-model
```

`vg-verify` does not depend on `vg-build` or `vg-reason`, keeping verification strictly read-only and deterministic.

## Data structures (layer 1)

All types are defined once in `vg-model`. Proposal JSON schemas, spec export schemas, review queue files, and MCP tool input schemas are generated from them.

| Type | Meaning |
| --- | --- |
| `Slug` | IRI-safe identifier; strips whitespace and illegal IRI characters on construction. |
| `EntityId`, `KindId`, `RelationId`, `RuleId`, `FactId`, `ActionId`, `ProposalId`, `IntentId` | `Slug` newtypes preventing cross-ID mixups. |
| `Evidence` | Source (document path, user prompt session, or intent spec) and exact quote. |
| `Entity` | Six core fields (`id`, `label`, `aliases`, `kinds`, `anchors`, `evidence`) plus `merged_into: Option<EntityId>` tombstone. |
| `Kind` | Name, one-sentence description, and optional `parent: Option<KindId>` (part of `frame.toml`). |
| `RelationSchema` | Predicate, `from` kind, `to` kind, optional `inverse`, `forbidden` flag, and description (part of `frame.toml`). |
| `Triple` | Subject `EntityId`, predicate, object `EntityId`. |
| `Fact` | Statement and evidence; relation facts also carry `Triple`. Optional: valid-from date, replaced fact ID, human confirmation flag. |
| `HeldFact` | Fact that violates `frame.toml` or whose sentence names only one entity, with reason and reversed flag. |
| `Judgment` | Human decision record: timestamp, actor, action, target, details. |
| `SettledLinks` | Concept pairs whose latest new-link answer in force is implementation detail, and pairs waiting for a spec change. |
| `VaultPage` | Cached Vault note: title, type, date, status, summary, mentioned `EntityId`s (deterministic name matching only). |
| `ActionDefinition` | Tool name, input field, regex matching a tool call (named capture groups become parameters), `anywhere` flag, and exceptions. |
| `Rule` / `RuleRecord` | Statement, target action, constraint, evidence, basis (`UserStated`, `AgentProposed`, `SpecApproved`), `blocked_example`, `allowed_example`, `also_allowed`, `alternative`. `RuleRecord` pairs `ActionDefinition` and `Rule` per line in `rules.jsonl`. |
| `Constraint` | `Never` (always block), `ParamNotIn` (block on listed values), `ParamIn` (allow only listed values), `ParamIsKind` (block when parameter resolves to an entity of any listed kind, including inferred ancestors), `ParamHasRelation` (block when parameter resolves to an entity with the named relation to a target entity, including derived inverses). |
| `Proposal` / `ProposalItem` | Review queue entry (one JSON file): `Entity`, `Kind`, `RelationSchema`, `Fact`, `Rule`, or `Merge`. |
| `ProposalSubmission` | Structured agent proposal payload for `vg_propose` / `vg propose` (`docs/schema/proposal.schema.json`). |
| `CompactGate`, `GateSection`, `RouteSection`, `EntityBundle`, `FileIntentBundle`, `IndexedAcceptanceCriterion`, `IndexedCoveredInvariant`, `MemorySection`, `CompiledGraph` | Pre-reasoned 4-section binary index payload for `cache/graph.idx` with `InferenceReport`, `InferredTriple`, `SchemaViolation`, and `Contradiction`. |
| `Published<T>` | Wrapper required by `vg-verify`; guarantees the item is published. |
| `ToolCall` | Pending tool invocation: tool name and JSON input. |
| `Verdict` | `Allow`, or `Deny` with violated rules. |
| `TraceLink` | Intent item, place, file, evidence line, commit, and optional `target_hash` (`I.at` AST body hash) of one recorded Convergence ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md), [0083](docs/decisions/0083-non-intrusive-invariant-verification-and-two-track-proof.md)). |

**Creating `Published<T>`** (four paths only):
1. Human `Approval` of a `Proposal`.
2. User statement backed by a `VerifiedQuote` in recorded prompts.
3. Mechanical filter verification (`CodeVerified`).
4. Loading from original files, which store published items only (`Published::wrap_original`).

## Files (layer 2)

Originals are human-readable, git-versioned text files under `.vg/` ([0078](docs/decisions/0078-format-2-entity-core-and-agent-delegation.md)).

```text
.vg/
  config.toml        shared config: `[hooks]`, `[trace]`, `[review]`, `[new_links]`, and `[verify]` settings
  local.toml         personal: linked Vault folders
  .gitignore         ignores personal files (sessions/, cache/, .lock, local.toml, ontology/log/,
                     ontology/proposed/, ontology/held/, ontology/trace/). Starts with `*` in solo mode.
  .lock              write lock preventing concurrent overwrites
  ontology/
    format           schema version (`2`)
    .gitattributes   `*.jsonl merge=union` for conflict-free branch merges
    frame.toml       kinds (with optional `parent`) and relation schemas (`inverse`, `forbidden`)
    entities.jsonl   published entities (6 fields + `merged_into` tombstone), one JSON object per line
    facts.jsonl      published facts (one JSON object per line)
    rules.jsonl      published `RuleRecord` (`action` + `rule`), one JSON object per line
    intent/
      <spec-id>.json Intent layer: normalized `SpecExport` JSON per spec (via `bake spec export` or `vg intent put` / `vg_intent_put`)
    trace/
      <spec-id>.jsonl trace links of one spec, rebuilt from git, never committed
    judgments.jsonl  append-only human decisions
    proposed/        review queue (<id>.json per item)
    held/            held facts (<id>.json per fact with reason)
    log/
      verdicts.jsonl append-only check verdicts
      changes.jsonl  append-only publish/approve/reject log
  sessions/
    <session_id>.jsonl           recorded user prompts
    <session_id>.asked, .problem, .new-links
                                 per-session deduplication markers
    allow-once.json              single-use user overrides
  cache/
    graph.idx        4-section compiled binary snapshot (`VGX2` 80B LE header + `gate` (`CompactGate`) + `route` (`RouteSection`) + `bundles` (random-access `EntityBundle`/`FileIntentBundle`) + `memory` (`MemorySection`) via `postcard`; safe to delete, auto-recompiled)
    code-facts.idx   persistent incremental `FileFacts` snapshot (`VGCF` header + version + `postcard`, keyed by path, language, `is_package_init`, and pure-Rust SHA-256; written by `vg-cli`, safe to delete)
    vault.json       cached Vault page nodes
    intent-links     git-derived Intent item → file links; head line `vg-intent-links 2 <branch> <tip>`
                     (safe to delete)
    trace-tip        last recorded commit, record branch, and mode (safe to delete; rebuilds the trace)
    trace-status     recorder state: running (with process id), done, or failed; last commit, count,
                     error, told mark
    trace-lock       held by the running trace recorder
    review.json      last 30 viewer corrections with pre-change file snapshots
    batch.json       last shown batch review list (proposal ids and `concept:<name>` keys)
    new-links.json   last numbered new-link list, its time, and the last new links with their
                     fingerprint (safe to delete; the list is shown again)
    verified-commit  `HEAD` of the last `vg verify` that passed with no changed code outside
                     `.vg/` (safe to delete; the `stop` hook then waits for the next pass)
    graph.html       standalone viewer output from `vg view`
```

- **Personal ontology**: Same layout in `$VG_PERSONAL_DIR` (default `$HOME/.vg/ontology`); loaded alongside the project ontology during checks.
- **Solo vs. team mode** ([0066](docs/decisions/0066-solo-mode-and-team-mode.md)): Solo when git does not track `.vg/ontology` (or outside git); otherwise team. `vg init` and `vg setup` write `.vg/.gitignore` for the mode; `vg share` migrates solo → team.
- **URNs (for `vg export --turtle` and IRIs)**: Vocabulary `urn:vg:ns:`; item namespaces `urn:vg:entity:`, `kind:`, `relation:`, `action:`, `rule:`, `fact:`, `param:`, `intent:`, `trace:`.
- **Locking & atomic writes** ([0025](docs/decisions/0025-writes-are-locked-and-marked.md)): Whole-file writes acquire `.vg/.lock` (2s timeout), write a unique temp file, flush, and rename. Log lines append lock-free in a single write (symlinks refused; truncated lines skipped on read; `verdicts.jsonl` rotates to `.1` at 4 MB; allowed calls truncate long inputs to 400 chars).
- **Git tracking** ([0029](docs/decisions/0029-personal-files-and-union-merge.md)): Team mode commits published ontology (`frame.toml`, `entities.jsonl`, `facts.jsonl`, `rules.jsonl`), `intent/`, `judgments.jsonl`, `.gitattributes`, `format`, and `config.toml`; everything else is personal. `ontology/trace/` is ignored in both modes ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)).
- **Format guard** ([0032](docs/decisions/0032-format-number.md), [0078](docs/decisions/0078-format-2-entity-core-and-agent-delegation.md)): Reads only schema version `2` (stored in `.vg/ontology/format`). Any other version returns `StoreError::UnsupportedFormat` (hooks fail open with a one-time notice; `vg doctor` reports the mismatch).
- **Compiled 4-section index (`cache/graph.idx`)** ([0079](docs/decisions/0079-unified-query-route-and-reasoned-bash-gate.md), [0080](docs/decisions/0080-bidirectional-intent-tier1-verify-and-noise-control.md)): Fixed 80-byte little-endian header (`magic = "VGX2"`, `version = 2`, `fingerprint`, `gate_offset/len`, `route_offset/len`, `bundles_offset/len`, `memory_offset/len`; `GRAPH_INDEX_LAYOUT = 3` mixed into the fingerprint) followed by `postcard`-serialized `CompactGate` (`gate`), `RouteSection` (`route`), random-access `EntityBundle`/`FileIntentBundle` blobs (`bundles`), and `MemorySection` (`memory`). Fingerprint covers originals, personal ontology, `judgments.jsonl`, intent files, trace files, `cache/vault.json`, `cache/intent-links`, `config.toml`, `GRAPH_INDEX_LAYOUT`, and git record-branch ref metadata. Accessed through `GraphIndex` / `BinaryGraphIndex` / `BundleReader`: `PreToolUse` rule checking seeks only `gate`, file-open hooks seek only `route` plus matched `bundles` (never reading `memory`), and prompts/`vg why`/`vg_query` read `gate` + `memory`. Derived cache: automatically recompiled if missing or stale.

## Agent proposals, pre-reasoning, and review (layers 3 & 4)

The engine runs no local model server. Coding agents extract structured knowledge from documents and code and submit it through `vg_propose` (MCP) or `vg propose <file|->` (CLI) using `ProposalSubmission` (`docs/schema/proposal.schema.json`).

### Mechanical verification (`vg-build::propose`)

1. **Quote grounding**: Verifies that every entity, fact, and rule `quote` exists verbatim (whitespace/case folded) in `source_path` under the project root. Rejects section headings and (for facts/rules) quotes inside fenced code blocks.
2. **Exact linking & deduplication**: Entities match existing active entities by exact folded name (`id`/`label`/`aliases`) or normalized code anchor (`file#Symbol`). No embedding-based auto-merging exists. Previously rejected items (from `judgments.jsonl`) are skipped.
3. **Frame checks**: Facts referencing known entities are checked against `frame.toml` (taking kind ancestors, `forbidden`, and direction into account). Reversed, forbidden, or mismatched facts are rejected or held with the exact reason.
4. **Rule self-test** ([0024](docs/decisions/0024-rules-test-themselves.md)): Each rule must compile its regex, reference a valid named capture group (when parameterized), block `blocked_example`, and allow `allowed_example` via `RuleTester` (`GateTester` in `vg-cli` using `vg_verify::is_blocking`).
5. **Review queue, risk-tiered auto-publish & approval**: Blocking and schema-mutating proposals (`Rule`, `RelationSchema`, `Kind`, `Merge`) always queue in `proposed/`. When `[review] auto_publish_grounded_entities = true` or `auto_publish_fitting_facts = true` is enabled in `.vg/config.toml` ([0082](docs/decisions/0082-approval-fatigue-reduction-and-pr-batch-workflow.md)), quote-grounded `Entity` proposals (with already-published kinds) and `FrameVerdict::Fits` triple `Fact` proposals (between already-published entities) publish immediately as `confirmed = false`, log `auto_published`, and recompile `cache/graph.idx` for post-hoc opt-out review in `vg diff` / `vg review open`. Approving queued proposals writes the originals (`frame.toml`, `entities.jsonl`, `facts.jsonl`, `rules.jsonl`), appends to `judgments.jsonl` and `changes.jsonl`, and recompiles `cache/graph.idx`. Merging entities (`Merge` proposal or viewer merge) sets `merged_into` on the source entity tombstone instead of deleting it, folds aliases/kinds/anchors into the target, and preserves historical fact entity IDs resolved through `merged_into` redirects.

### Pre-reasoning (`vg-reason`)

Pure Rust `GraphReasoner` (`Reasoner` trait) compiles the loaded store into `CompiledGraph` and writes `cache/graph.idx`:

- Resolves `merged_into` redirect chains (with cycle detection) into `GateSection::redirects`.
- Computes transitive kind-parent closure (`kind_ancestors`, with cycle detection) and expanded `entity_kinds`.
- Builds O(1) lookup tables (`name_to_entity`, `anchor_to_entity`) pointing to canonical `EntityId`s.
- Derives inverse triples for `RelationSchema::inverse` (`MemorySection::inferred_triples` and `GateSection::entity_relations`).
- Reports `SchemaViolation`s (domain/range mismatch, reversed, forbidden) and `Contradiction`s (conflicting same-kind answers and kind/redirect cycles) in `InferenceReport`.

### User statements (`vg_state`)

Trusted user statements can record a `Fact`, `Rule`, or `Entity`:

- Facts get today's date as `valid_from`; `replaces` retires the old fact from lookup ([0052](docs/decisions/0052-a-stated-fact-can-replace-an-old-fact.md)); `holds_with` marks two conflicting facts as both valid.
- Entities auto-link on exact name/anchor match or create a new `Entity` immediately when the quote is verified in `sessions/`.
- Rules require `blocked_example` and a passing self-test. If the quote exists in `sessions/`, the item publishes immediately and recompiles `cache/graph.idx`; otherwise it queues in `proposed/`.

## Frame

The frame (`frame.toml`) defines `kinds` (with optional `parent` hierarchy) and `relations` (`RelationSchema` with `from`, `to`, optional `inverse`, and `forbidden` flag; [0037](docs/decisions/0037-frame-and-facts.md), [0078](docs/decisions/0078-format-2-entity-core-and-agent-delegation.md)).

- **Proposing kinds and relation schemas**: Submitted by coding agents via `vg_propose` / `vg propose`, or named by the user in the viewer or via `vg_review` (`propose_kind`, [0046](docs/decisions/0046-a-person-can-name-a-kind-as-a-proposal.md)).
- **Checking facts** ([0041](docs/decisions/0041-facts-publish-when-they-fit-the-frame.md)): Applies when both entities have kinds (expanded through `parent` ancestors) and the predicate has schemas in `frame.toml`. Forbidden schemas reject; matching `(subject_kind, object_kind)` fits; reversed-only holds as reversed; other mismatch holds. Undefined relations and untyped entities publish unchecked. Frame edits re-evaluate held and unconfirmed published facts; sentence-held facts stay held.
- **Batch review** ([0040](docs/decisions/0040-batch-review-by-the-users-words.md)): Proposed kinds and relation schemas form one numbered list (3 examples per line). Concept lines come last ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): every concept of `.vg/ontology/concepts` that matches no entity name or alias, shown as `concept <name>: no entity matches, files <patterns>`. Decided via `vg review approve --all [--except N] [--choose N=<choice>]`, or via Stop hook + `vg_review` (`approve_batch`, accepted only if the user's words appear in the latest prompt recorded after the list was shown). A choice for a concept line is `entity:<entity>` (or alias `term:<entity>`) or `new:<kind>`.
- **Concept binding** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): `entity:<entity>` adds the concept name to that entity's aliases. `new:<kind>` creates an entity named after the concept with the user's words as evidence; an existing kind is set at once, an unknown kind becomes a kind proposal in the list and the entity waits untyped. `vg review unbind <concept>` removes the alias or created entity and writes an `undo` judgment.
- **Judgments** ([0045](docs/decisions/0045-judgments-are-recorded.md)): Every decision appends to `judgments.jsonl`.
- **Fact lifetime** ([0043](docs/decisions/0043-fact-lifetime.md), [0060](docs/decisions/0060-a-person-marks-one-fact-as-replacing-another.md)): Carries `valid_from` date and optional `supersedes`. Manual replacement uses `vg facts replace <old> --with <new>` or viewer (`이전 사실 대체`), logging `replace_fact`. Replaced facts are excluded from lookup; orphaned quotes warn in `vg doctor` and `vg verify`.
- **Two answers (conflicts)** ([0054](docs/decisions/0054-two-documents-that-answer-differently-are-reported.md)): Two current facts with the same subject and predicate but different objects of the same kind are reported unless one document gives both or the user recorded `holds_with`. Never blocks.

## Vault pages

- Linked via `vg vault add <folder>` in `local.toml`. Cached as nodes in `cache/vault.json` (title, type, date, status, summary, mentioned `EntityId`s). Re-read only on change; deterministic name matching only (no embeddings, no generative model calls, no writes to the Vault; [0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).

## Intent layer

Holds approved bake spec designs in `ontology/intent/<spec-id>.json` (committed in team mode, ignored in solo mode; [0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md), [0078](docs/decisions/0078-format-2-entity-core-and-agent-delegation.md)) and the trace of what the record branch keeps in `ontology/trace/<spec-id>.jsonl` (never committed; [0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)).

**Record branch**: `[trace] branch` in `.vg/config.toml` (written by `vg setup --branch`). When unset, the first existing ref of `origin/HEAD`, `origin/main`, `origin/master`, `main`, `master`. Step-4 links and the trace both follow it; changing it rebuilds both.

### Import and frame check

- **Input**: Accepts either `bake spec export` JSON (`SpecExport` in `vg-model`, schema `docs/schema/spec-export.schema.json`: `format` `1`, `spec` `<date>-<slug>`, spec file, blocks of kinds `D, I, A, F, R, X, O, M`, and optional `work` records; [0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)) or lightweight `IntentPutSubmission` input (`vg intent put` flags / JSON or MCP `vg_intent_put`, [0080](docs/decisions/0080-bidirectional-intent-tier1-verify-and-noise-control.md)).
- **Validation**: Exits 1 with field name (writing nothing) on higher format number, invalid JSON, missing fields, unknown kind, duplicate block id, invalid spec id, unknown `work` item id, missing `.vg`, or lock timeout (>2s).
- **Commands**: `vg intent check <file|->` reports without writing; `vg intent import <file|->` reports, writes `.vg/ontology/intent/<spec-id>.json`, syncs entities, recompiles `cache/graph.idx`, and prints `<check_report>` + `wrote ...`; `vg intent put [<file|->] [flags]` and MCP `vg_intent_put` upsert blocks by id into `<spec-id>.json` (preserving untouched blocks and `work`), run the same sync and index compile, and print entity-sync and compile summary lines too. All valid calls exit 0 even with relation report lines.
- **Bidirectional core feedback**: `vg intent import`, `vg intent put`, and `vg_intent_put` call `Store::sync_entities_from_intent` on `M` blocks (`from`/`to`) and `at` places: matching project `Entity` nodes (by folded name or anchor, following `merged_into`, never touching `$VG_PERSONAL_DIR`) gain missing normalized inside-project `at` anchors on `from`, and missing `from`/`to` concepts create `Entity` nodes with `Source::Intent` evidence (and normalized inside-project `at` anchors for `from`, or file-path `to` anchors). Then `vg_reason::compile_store` recompiles `cache/graph.idx` (`GRAPH_INDEX_LAYOUT = 3`) so `vg_query` and file hooks see the new/enriched entities immediately.
- **Frame check (M blocks)**: Checks `from`, `rel`, `to` against `frame.toml` using `Ontology::check_against_frame`. `from`/`to` match entity names/aliases with `Ontology::find_named_entity` (`vg-store`), folding names identically to Lookup; `rel` splits camelCase (`hasRefund` → `has refund`). When a predicate has only `forbidden` schemas and `(from_kinds, to_kinds)` does not match, `check_against_frame` returns `FrameVerdict::Unchecked` (not `Fits`). `check`/`import`/`put` report `forbidden:`, `reversed:`, `undefined between kinds:`, `no relation schema:`, or `unchecked:` (missing entity/kind/field), ending with `fits: <n>`.
- **Deterministic JSON output**: Full file rewrite with blocks sorted by kind (`D, I, A, F, R, X, O, M`) then number, pretty-printed identically for the same logical spec. Warns on missing replaced item, removed blocks, and cross-spec links to removed blocks. Touches only `ontology/intent/`, `ontology/entities.jsonl` (only when changed), and `cache/graph.idx`.

### Spec items on a file

The `pre-tool` file hook surfaces Intent items for an opened file ([0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)) from four sources ([0075](docs/decisions/0075-intent-reaches-the-file.md) added the fourth and changed the text):

1. **`at` field** (any block kind): Strips `#...`, `:...`, and leading `./`. Never moves on rename.
2. **Record-branch git history** (`I` and `D` blocks only): Walks first-parent commits from oldest on the record branch. Links `work` record items to files in `work.files` touched by the introducing commit, and `Implements: <spec-id>:<block-id>, ...` commit trailers to files touched by that commit (merge-brought and squash commits count; unknown ids skipped; later renames move links, deletions drop them).
3. **Trace links** (any block kind; [0074](docs/decisions/0074-trace-drift-and-long-memory.md)): the file of every trace link whose item and place the Intent layer still promises. The cell carries the link's evidence line (the first by place text when one item has several links to one file), its commit, and the other files with a link of the same item and place.

4. **Work records** (`I` and `D` blocks only): every `work` record of an intent file ties its items to its files as it stands, with no wait for the record branch. A spec with no `work` record at all ties each live `I` item to every file its items name in `at` ([0076](docs/decisions/0076-reach-without-work-and-new-links-without-the-map.md)).

- **Caching**: `cache/intent-links` stores git links, the record branch, and last processed commit; `session-start` reads incrementally (or rebuilds from the first intent commit if missing, rewritten, or on another branch). Intent places, trace-enriched `place` fields, and `A` block `check` file acceptance criteria (`FileIntentBundle.acceptance`, `MemorySection.file_acceptance`, and `RouteSection::file_intents` as the sorted union of both path sets) are compiled into `cache/graph.idx` (fingerprinted by intent files, trace files, `cache/intent-links`, `config.toml`, `GRAPH_INDEX_LAYOUT`, and git branch refs). Without git/record branch, only `at` and `work` apply; a configured branch missing from git prints one stderr line.
- **Delivery**: Excludes superseded items. The first line names the file by its path from the project root, so calls made together are told apart. Order: `I`, `D`, `M`, others; inside a kind the newer spec first, then the block number. Max 5 items / 1200 chars; each item shown once per session. An item is marked as told only when its text fits (a first item that is too long is cut); the rest come at later opens and the last line is `- <n> more: vg why <path>`. At the first tool call on a file that is not `Read`, its invariants and acceptance criteria are told once more in that session. When opening or creating a test file listed in a live `A` block's `check` field, `pre-tool` also injects `FileIntentBundle.acceptance` (`IndexedAcceptanceCriterion`: `A` id/title, `IndexedCoveredInvariant` `I` id/title, and `path#test_name` / `// vg:<I>` binding guidance) within the `<= 10 ms` `BundleReader` hot path without reading `MemorySection`. Paths normalize relative to project root (resolving symlinks on nearest existing dir). An item with an evidence line makes the hook read the opened file once (not above 1 MB); while a trimmed line equals it nothing is added. When no trimmed line matches, `is_line_gone` lazily loads `AstGrepReader` and calls `vg_verify::is_trace_evidence_alive` before marking `recorded line is no longer in this file: <line>` (max 120 chars). Only if AST check also misses does it check what `vg verify` does not call Drift: the link's commit is not an ancestor of `HEAD` (one `git` call, skipped when no `.git` is above the project), or another file of the same item and place still has its line, or exists but cannot be read (above 1 MB, read error); in these cases, and for an opened file it cannot read, there is no mark. A broken trace file is skipped with one stderr line.

### Spec promises in the code (`vg verify`)

Post-implementation verification (also runnable in CI; [0069](docs/decisions/0069-spec-checks-read-code-with-ast-grep.md), [0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)). Reads only intent files, `.vg/ontology/concepts` (optional), `judgments.jsonl` (for new-link answers), the ontology (for the frame), trace files, and referenced code files. Runs no tests, models, or external search tools. Omitted if no intent file exists and no trace file is broken.

- **Verification responsibility boundary**: `vg-verify` is strictly zero-LLM, read-only, deterministic, and adds no external crates. It proves structural, boundary, forbidden-link, test-substance/reachability, execution-report, and AST body-drift contracts between approved specs (`M`, `I`, `A`, `at`, `verify`) and code. Initial semantic equivalence (whether a bound test faithfully captures a natural-language spec statement) belongs outside `vg-verify` in the build/review stage (agent proposal + one-time human approval), and runtime/dynamic links (HTTP, RPC, event bus, DI) are proven via Track B test execution (`--test-report` / `ProofStrength::Runtime`) rather than speculative AST guessing.
- **Verified commit and code-facts cache** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md), [0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)): `vg-verify` writes nothing. `vg-cli` writes `cache/verified-commit` (one line with `HEAD`) only when no check failed and no file outside `.vg/` changed, and persists the incremental `FileFacts` cache in `cache/code-facts.idx` (via `Store::read_cache_bytes` / `write_cache_bytes`, ignored on write failure and bypassed with `--no-code-cache`).
- **Edge origin and proof strength** ([0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)): Graph edges carry `EdgeOrigin` (`StringPath < AstImport < AstReexport < ScipReference`; SCIP augmentation promotes matching `(to, evidence)` edges). Every `IntentFinding` carries `ProofStrength` (`None < Heuristic < Structural < Semantic < Runtime`). `--min-proof <level>` (or `[verify] min_proof`, default `heuristic`) downgrades any `Convergence` whose `proof < min_proof` to `Unchecked` with the reason appended and `target_hash` cleared, keeping default output and exit codes unchanged; `ProofFloor::Runtime` applies in full to Track B test-backed invariants while `at` places / `ast_forbid` / `ast_require` cap at `Structural` and `M` / link rules cap at `Structural` under `Runtime` (and `Semantic` under `Semantic`).
- **Concept map (`.vg/ontology/concepts`)**: One line per concept: `name: pattern pattern` (file path, `dir/`, `*`, `**`; no `/` matches any depth). First matching line owns a file. Project files come from `git ls-files --cached --others --exclude-standard`. Unparseable line → `Bad map line` (fail); zero-match line → `Absence` (fail).
- **Output format**: Tab-separated `<status>\t<spec-id>:<block-id>\t<file>\t<evidence>` (map lines use `concepts:<name>`; no line numbers; newlines become ` | `; no code file → intent file). Ends with `Intent layer: <n> failed, <m> unchecked`.
  - Pass: `Convergence`
  - Fail (contributes to exit code 1): `Absence`, `Invariant violation`, `Forbidden link` (`IntentVerdict::ForbiddenLink`), `Broken intent`, `Bad map line`, `Broken trace` (`Broken trace\t<spec-id>:\t<trace file>\t<problem>`, one line per shape violation or unreadable file), `Stale report` (when `[verify] fail_on_stale_report = true`)
  - Non-failing: `Unchecked` (cannot judge, or below `--min-proof`), `Divergence` (report-only)
  - Superseded items are skipped.
- **Topology audit (`--topology` or `[verify] topology = true`)** ([0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)): Opt-in, pure-Rust, deterministic, non-blocking (never affects exit code) audit (`audit_topology` in `topology_audit.rs`) printed after the Intent section:
  - **Untracked bridge hub (`Untracked hub`)**: Flags non-test code files outside every spec concept (excluding `utility`/`shared`/`model`/`error`-kind entities, test paths, `[verify] topology_ignore`, and fan-in leaves with `out_concepts == 0` such as `error.rs` or `types.rs`) only when `in_concepts >= 1 && out_concepts >= 1 && distinct_concepts >= 3`.
  - **Undeclared concept coupling (`Undeclared coupling`)**: Flags concept pairs absent from live `M` blocks and `judgments.jsonl` `detail` settlements when bidirectional edges or at least 3 distinct cross-file edges exist.
  - **Fragmented concept (`Fragmented concept`)**: Runs deterministic triangle-weighted Label Propagation over `BTreeMap` adjacency in ascending `(degree, node)` order (max 20 iterations) and flags a concept only when its files are internally disconnected, split across multiple communities, and dominated by external edges pulling distinct components toward different external concepts.
- **Trace section** ([0074](docs/decisions/0074-trace-drift-and-long-memory.md)): printed after the Intent (and optional Topology) section when a trace file exists. One line per Drift link: `Drift\t<spec-id>:<block-id>\t<file>\t<recorded line> (commit <7 chars>)`, plus `; <file> does not exist` for a missing file and ` | now: <line>` when the same item, place, and file converge on another line. Ends with `Trace layer: <n> links, <d> drift, <p> past, <u> unchecked`. Never adds to the failure count or exit code.
- **Four checks (sharing one `ImportResolver`, one `ProjectReading`, and one `CodeGraph` per `check_intent_with_options` run)**:
  - **Places (`at`)**: Missing/unreadable file → `Absence`; outside project → `Unchecked`; bare file or `#Symbol` AST definition → `Convergence` (`ProofStrength::Structural`); missing `#Symbol` reports `<file> defines no <name>` (noting syntax errors).
  - **Design relations (`M` blocks)** ([0070](docs/decisions/0070-relations-are-checked-on-a-graph-of-resolved-imports.md), [0075](docs/decisions/0075-intent-reaches-the-file.md), [0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)): The places of a concept are the `at` places (file and last symbol segment) of the live `M` blocks where it is `from`, plus the files its concept-map line owns when the map has one; no map is needed. `relation_check::judge` evaluates strongest proof first so a bare name match never masks stronger evidence: (1) `ScipReference` arrow (`Semantic`), (2) `AstImport` arrow (`Structural`, preferring an in-file symbol use line when present), (3) `find_reached_name` inline path or imported/re-exported top-level name (`Structural`), (4) multi-hop barrel `find_reexport_chain` (`Structural`), (5) bare name use (`Heuristic`), (6) `StringPath` arrow (`Heuristic`), and (7) one-hop `find_bridge` (`Heuristic`, `<import line> via <file>`). `from == to`, or a concept without a place → no line when the block has an `at`, else one `Unchecked`. Nothing found → `Absence` only when both concepts have a map line; otherwise `Unchecked` (`the places of <concept> come only from at`). Also `Unchecked`: no readable `from` file, an unresolved import in a `from` file, a `to` without a symbol that shares a file with `from`, no readable `to` file, or files git cannot list.
  - **Invariants (`I` blocks)**: Supports two verification tracks ([0083](docs/decisions/0083-non-intrusive-invariant-verification-and-two-track-proof.md)) without LLM calls or coverage instrumentation:
    - **Track A (Structural rules in `I.verify`)**: `LightSpecBlock.verify` / `IntentEntry.verifies` (`structural_check.rs`) verifies `ast_forbid: <pattern>`, `ast_require: <pattern>`, `forbid_link: <from> -> <to>`, and `require_link: <from> -> <to>` directly on project files and the shared `CodeGraph` (`AstGrepReader` + `ImportResolver` + optional `ScipIndex`) without test files. Both `forbid_link` and `require_link` use `CodeGraph::find_shortest_path` (with cycle/hop bounds); `require_link` tries higher `EdgeOrigin` floors first so a shorter `StringPath` does not mask an `AstImport`/`ScipReference` path, `forbid_link` violations report the shortest counterexample path (`via hop1 -> hop2`) and `weakest_origin` (and clean `forbid_link` passes claim `Semantic` only when `from`, `to`, and all reachable intermediate nodes are SCIP-covered), while `ast_forbid` on Rust files skips inline `#[cfg(test)]` / `#![cfg(test)]` blocks (except `#[cfg(not(test))]`).
    - **Track B (Test-backed invariants via `A.check`)**: Checks covering `A` blocks' `check` values (ignoring `수동:`). Parser extracts `TestFact` (`line`, `end_line`, `name`, `is_skipped`, `has_assertion`, `statement_count`, `called_names`, `tags`) and `Definition` (`end_line`, `has_assertion`, `body_hash`, `called_names`). Bindings resolve in priority order: (1) explicit `path#test_name` in `A.check`, (2) adjacent comment tags `// vg:I<n>` or `// vg:<spec>:I<n>`, (3) legacy `A.evidence` names or `i<n>_`/`a<n>_` prefixes. Assertion presence and `I.at` target reachability propagate 1-hop across same-file helpers and resolved 1-hop imported test helper modules (including Rust `mod <name>;` declarations), honoring `[verify] extra_assertions` in `.vg/config.toml`. Skipped tests yield `Absence`; empty tests (`statement_count == 0`), assertionless tests, and constant-trivial assertions (`assert!(true)`, `assert_eq!(1, 1)`, `expect(true).toBe(true)`) fail with `InvariantViolation`. When `I.at` names an implementation file or symbol, Tier 1 reachability scopes symbol/namespace calls to each resolved import binding (including `reexports` BFS, `ProofStrength::Structural`) and Tier 2 uses `ScipIndex::has_reference_in_range` (`ProofStrength::Semantic`); unreachable tests report `Unchecked`. Unsupported language, manual-only, or shared ambiguous ids across specs → `Unchecked`. Missing `A`, check file, or matching test → `Absence`. Without `--test-report`, static convergence prints `(정적 검증: 단언문·대상도달 확인; --test-report 없음)` while keeping the raw trimmed source line in `finding.line`. With `--test-report <JUnit XML>`: checks report freshness against watched `I.at` and `A.check` files (warning by default, or failing with `Stale report` when `[verify] fail_on_stale_report = true`); `strip_report_suffix` loops to strip nested suffixes (such as JUnit 5 `@ParameterizedTest` `name(int)[1]`) before `fold_name`; failed → `Invariant violation`, missing/skipped → `Absence`, passed → `Convergence` (`ProofStrength::Runtime`); unreadable report exits 1 before checks.
  - **New links**: Compares base (`--base` or merge-base of `HEAD` with `origin/main`, `origin/master`, `main`, `master`; read via one `git cat-file --batch` process and `git ls-tree`) vs working tree for changed/untracked files that have a concept (`scan_new_links_with_scope` returning `NewLinkScan { links, internal }`). The concepts of a file are the `from` of each live `M` block with an `at` on it, plus its map concept when the map has one ([0076](docs/decisions/0076-reach-without-work-and-new-links-without-the-map.md)). Three noise-control layers apply ([0080](docs/decisions/0080-bidirectional-intent-tier1-verify-and-noise-control.md)):
    1. **Concept-level baseline comparison**: For each `from_concept` on `now`, aggregates base arrows across all `base` files of `from_concept` (cached per base file); if any base file of `from_concept` already reached `to_concept` or `to_file`, suppresses `Divergence`.
    2. **Internal-helper boundary filter**: Unmapped (`to_concepts.is_empty()`) arrows inside the same nearest `pkg_root` (`Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`, else repo root) that point to a submodule of `from_file` or share the same nested module directory (outside top-level `src`, `lib`, `app`, `tests`, `test`, `pkg`, `cmd`) collapse into `NewLinkScan.internal` (deduplicated `(from_concept, to_file)` pairs), unless they trigger a `forbidden` schema.
    3. **Forbidden escalation and priority**: Before `internal` collapse and before `detail` hiding, arrows whose `(from, to)` entities (via folded name or `Ontology::find_anchored_entity` with file-part fallback) match a `forbidden = true` schema in `frame.toml` emit `Forbidden link` (`IntentVerdict::ForbiddenLink`, failing `vg verify` with exit code 1) and are never settled as `detail` or collapsed as `internal`. Other new links between files that share no concept, whose concepts are in no `M` block as a pair (either direction), and whose target concepts the base did not reach → `Divergence` (`concepts:<from> -> <to>`, once per pair, in the order of the settle list; targets of kind `utility` or `shared` sort last as `FrameFit::LowPriority`). A target code file with no concept is named by its path (`환불 -> src/ledger.ts`); a changed file with no concept gives no link, and a target that is no code file or is YAML is skipped; this also holds for a concept that comes from the map ([0077](docs/decisions/0077-a-new-link-to-a-file-outside-every-spec.md)). Pairs settled as implementation detail or waiting for a spec change print no `Divergence` line. A waiting pair named by a file ends when a spec places a concept on that file. A settled pair with a concept that has neither a map line nor an `at` place, and is no file of the project, prints `Settled link not in the concept map: <from> -> <to>`. When any count is above 0, one line follows: `New links: <n> to settle, <m> waiting for a spec change, <k> hidden as implementation detail[, <i> internal]. Settle them with vg new-links`. Missing base prints `New links not checked: <reason>`. Without git, map, relations, and new links are skipped (`Unchecked` for map and relations).
- **`CodeReader` / `AstGrepReader` + Tier 2 `ScipIndex`**: `AstGrepReader` extracts `FileFacts` in memory (top-level/member definitions with `end_line`, `has_assertion`, `body_hash`, `called_names` via `ast-grep-outline` + node kinds, imports/string paths, `reexports` for Rust `pub use`, TS/JS `export ... from`, and Python `__init__.py`, code names, `TestFact` test summaries + comment tags, syntax-error flag; strings/comments excluded). Only `AstGrepReader` uses `ast-grep`; verdicts read `FileFacts` directly. Cache key includes `is_package_init` (`__init__.py`) alongside language, length, and source hash. Supported (default cargo features): Rust, TS, TSX, JS, Python, Go, Java, YAML, Dart. Others (Kotlin, Swift, C#, C/C++, Ruby, PHP, Scala, unknown) → `Unchecked`. Goldens: `crates/vg-verify/tests/code_facts/`. Results retain `HEAD` commit internally (not printed). Optionally, when `--scip <path>` is passed or `.vg/cache/index.scip` / `index.scip` exists at the project root, `ScipIndex` (`vg-verify/src/scip.rs`, pure-Rust Protobuf wire decoder with zero external dependencies; [0081](docs/decisions/0081-tier2-scip-adapter-and-format2-dogfooding.md)) augments `FileArrows` with cross-file reference occurrences (method calls, type references), checks `ScipIndex::has_reference_in_range` for invariant target reachability, and resolves `SymbolInformation.relationships` (`is_implementation`, `is_type_definition`, `is_reference`) for `relation_check`, `structural_check`, and `new_links` (including `Forbidden link` escalation). Uncovered files and unreadable auto-discovered SCIP files fall back safely to Tier 1; a corrupt explicit `--scip` path exits 1.
- **`import_resolve`**: Expands targets (Rust `use` trees, `super::` in inline `mod`). Resolves to project files, external, or unresolved (with reason) via three shared rules: relative path, manifest prefix→folder, longest module-file prefix. Examples: `crates/vg-verify/tests/import_resolve/`.

| Language | Prefixes | File forms | Outside |
| --- | --- | --- | --- |
| Rust | `crate::`, `self::`, `super::`, crate names in `Cargo.toml` (or default layout) | `.rs`, `/mod.rs` | `std`, `core`, `alloc`, other crates |
| TypeScript, JavaScript | `./`, `../`, `paths`/`baseUrl` in `tsconfig.json`/`jsconfig.json` (with comments, trailing commas, relative `extends`), `name` in `package.json` | extensions and `/index` | other bare names |
| Python | leading dots, project root, `src`, `pyproject.toml` folders + their `src` | `.py`, `/__init__.py` | names found in none |
| Go | `module` in `go.mod` | all non-test `.go` files in folder | other module paths |
| Java | none (package path matched under any folder) | `.java`, `*` import = folder | names found nowhere |
| Dart | `package:<name>/` → `lib/` of matching `pubspec.yaml`, relative paths | path itself | `dart:`, unknown packages |

Resolution edge rules: broken relative/project-prefix paths or unreadable manifests → unresolved. One item segment allowed after module file (`crate::refund::RefundRequest`, `shop.refund.RefundRequest`); Rust also allows `Type::Member...` (`crate::refund::Status::Done`). Java names whose first two parts match a project folder with no file → unresolved. `import_resolve` resolves direct import targets without following re-exports; `relation_check` follows extracted `reexports` across barrel files.

- **Reading speed**: the CLI loads one `AstGrepReader` per process (`code_reader.rs`, memoizing up to 4096 texts in memory) and wraps it in `SnapshotCodeReader` backed by `.vg/cache/code-facts.idx` (`VGCF` v2 header + `CARGO_PKG_VERSION` + `postcard`, keyed by `(path, language, is_package_init, sha256)` via pure-Rust `compute_sha256`; single-line trace evidence checks use non-caching `read_snippet_facts` so snippets never overwrite file cache entries; corrupt or version-mismatched caches fall back cleanly to cold parsing; bypassed via `--no-code-cache`). `check_intent_with_options` builds `ImportResolver`, `ProjectReading`, and `CodeGraph` once per run. Files of a commit are read through one `git cat-file --batch` process (`git_blobs.rs`), used by new links and by the trace recorder.

### Settling new links

A person settles each new link once, in one sentence: add it to the spec, or call it an implementation detail ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)). Nothing here blocks, and `vg verify` keeps its exit code.

- **List (`list_new_link_review` / `list_new_link_review_with_scope`, `vg-verify`)**: No model. Forbidden links (`from`/`to` matching a `frame.toml` `forbidden` schema, resolved by folded name or `Ontology::find_anchored_entity`) move into `review.forbidden` without settle numbers. Drops pairs in an approved `M` block, and keys remaining links by concept pair without direction (file and evidence line are shown only). Groups the rest by the frame (`FrameFit`): `Not in the frame` (`Outside`: both concepts match a typed entity and no non-forbidden relation schema joins the two kinds in either direction, under any name), `Frame not checked` (`Unchecked`: a concept matches no entity or the entity has no kind; the reason is shown, e.g. `no entity is named 알림`), `In the frame` (`Inside`), and `Low priority (utility/shared)` (`LowPriority`: target resolves to an entity of kind `utility` or `shared`). Entities are matched by the same folded-name function as the `M` block frame check (`Ontology::find_named_entity`), so binding a concept in the batch list moves its lines out of `Frame not checked`. Inside a group: by `from`, then `to`, under one `From <concept>` heading per `from` concept ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)); the `stop` hook, `vg new-links`, `vg diff`, and the viewer show the same headings. Numbers run from 1 across groups and headings. Pairs answered as implementation detail are counted, not listed (`hidden`), and collapsed internal helper pairs are counted (`internal`, persisted in `cache/new-links.json`). Pairs waiting for a spec change are listed without numbers until an approved `M` block has the pair.
- **Answers (`vg-build`)**: One line in `judgments.jsonl`: action `new_link_detail` or `new_link_to_spec`, target `<from> -> <to>`, details `file`, `evidence`, and `words` (the user's words in the conversation, `vg new-links settle` in the terminal, `vg review open` in the viewer; older lines have none), `by` terminal, conversation, or viewer. Undo judgments remove an answer; for a pair with several answers in force, the latest wins. Team mode commits these lines, so teammates are not asked again.
- **Numbers**: Apply only to the list last shown, kept in `cache/new-links.json` (`shown`, `shown_at`). Showing the list writes it; settling clears it. Numbers not named stay for later and write nothing. Zero, too large, or a number given both answers is refused and nothing is written.
- **Add to the spec** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): Writes `new_link_to_spec` and prints `draft: vg new-links draft "<from> -> <to>"` for the pair, plus a note when `rel` is empty. `vg new-links draft [pair]` prints, on stdout, a JSON array of `SpecBlock` with one `M` block per pair waiting for a spec change (only the given pair, in either direction, when one is named; a pair that is not waiting is refused). Each block has an empty `id`, title `<from> <rel> <to>` (empty while `rel` is empty, so bake writes it after `rel` is filled), and fields `from`, `rel`, `to`, `at` (the evidence file), and `by`: `사람 (vg new-links <date>: "<words>")`, or only the date for an answer without `words`. `rel` is filled only when exactly one relation definition name fits the two terms through the `M` block frame check; when it fits only reversed, `from` and `to` are swapped. vg writes no bake file and calls no bake command. Claude pipes the drafts into bake: `vg new-links draft | bake spec amend`, which adds the `M` blocks to the approved spec of the current task, records them, and imports the spec again. Once an imported `M` block has the pair, it is neither a new link nor waiting.
- **Reopen**: `vg new-links reopen "<from> -> <to>"` (either direction) writes an `undo` judgment for each answer in force of that pair, and it is asked again. A pair with no answer is refused and nothing is written.
- **Fingerprint**: `vg new-links`, the `stop` hook, `vg_review` `list`, `vg review open`, and `vg view` reuse the last links from `cache/new-links.json` when the fingerprint matches: the version of `vg`, `HEAD`, base commit, each changed file's name, size and modified time, each intent file's size and modified time, the concept map's size and modified time, and the size of `judgments.jsonl`. Only the first three write the file, and only they show numbers. The viewer lists links without numbers and settles a button by its pair, so it never changes the list the conversation answers. `vg verify` and `vg diff` always compute again and do not write `cache/new-links.json`.
- **Unmapped answers**: An answered pair whose concept has neither a line of the concept map nor an `at` place, and is no file of the project, is listed as `Settled link not in the concept map` instead of hidden or waiting. Renaming a concept therefore brings its links back as new.

### Trace (what the record branch keeps)

Records each spec item Convergence on the record branch with its evidence line and commit ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)). Needs only `vg` and `git`; calls no model and runs no tests.

- **Link**: `TraceLink` (one JSON line per link in `trace/<spec-id>.jsonl`): `item` (IntentId), `place` (verbatim `at` or concept place), `file`, `evidence_line`, `commit` (40-hex hash), and optional `target_hash` (`#[serde(default, skip_serializing_if = "String::is_empty")]`, canonicalized AST body hash of `I.at` symbol definitions plus tier-differentiated multi-hop callees: Tier 1 AST follows same-file definitions and `ImportResolver`/`reexports`-scoped callable definitions up to `[verify] tier1_max_hops` default 2, range `1..=4`, `visited <= 64`, blocking unrelated homonyms; Tier 2 SCIP follows `list_references_in_range` and `list_implementations` up to `[verify] max_callee_hops` default 3, range `1..=8`, `visited <= 128`, with cycle guards, encoded as `<t1>` or `<t1>+<full>` so Tier 1 recordings compare cleanly even when SCIP is loaded later). Sorted and deduplicated; no file when a spec has no links; byte-identical for the same history and intent.
- **Evidence line**: `IntentFinding.line` (trimmed definition, first test, or import line; empty for a bare file). Printed evidence is unchanged. Convergence without a line is not recorded and is counted as "without an evidence line". Concept map lines and non-Convergence verdicts are never recorded.
- **Recording** (`vg-cli` `trace.rs`, `trace_git.rs`): Checks every new first-parent commit of the record branch, oldest first, with the `vg verify` checks (no test report), reading code via `git ls-tree -r` and one `git cat-file --batch` process asked by blob id (each blob once per run). Team mode reads intent and concept map from the commit and starts at the first intent commit; solo mode reads them from the working folder and starts at the tip of its first run. Same line keeps its first commit; a new line replaces line and commit; a later non-Convergence leaves the link.
- **Restart**: `cache/trace-tip` holds commit, branch, and mode. Missing cache, non-ancestor tip, other branch, other mode, or an unreadable trace file rebuilds from the start. Shallow clones record nothing.
- **Shape** (`vg_model::validate_trace_link`, checked by `vg-verify` `check_trace_shape`/`find_broken_links`): valid JSONL, non-empty `item`, `place`, `file`, `evidence_line`, and 40 lowercase hex `commit`. Links that break it are dropped before writing and printed (`dropped ...`); a spec whose links still break it is not written. `vg verify` and `vg doctor` check every trace file.
- **Writing** (`vg-store`): whole files under `.vg/.lock`, atomic rename. Team mode adds `ontology/trace/` to `.vg/.gitignore` if missing. `cache/trace-tip` is written only after the trace files.
- **Status**: `cache/trace-lock` (one recorder at a time; a second ends at once). `cache/trace-status` holds `running` (process id), `done`, or `failed` with last commit, commit count, and error. `running` whose process is gone reads as `failed`.
- **Link states** (`vg-verify` `judge_trace_links` / `judge_trace_links_with_reader` / `judge_trace_links_with_options`; [0074](docs/decisions/0074-trace-drift-and-long-memory.md), [0080](docs/decisions/0080-bidirectional-intent-tier1-verify-and-noise-control.md)): judged against the working folder by `vg verify`, `vg doctor`, `vg trace show`, and `vg trace places`; nothing writes the trace. Decided in this order:
  1. Spec's intent file is broken → `Unchecked`.
  2. Item + place not promised by the Intent layer (replaced item, removed item, changed `at`/relation/title) → `Past`. Promised places come from the same code as the check findings (`list_promised_places`).
  3. File is absolute or has `..`, or the link's commit is not an ancestor of `HEAD` (`git merge-base --is-ancestor`, once per commit, or one `git rev-list HEAD` when the links name more than 32 commits; skipped without git) → `Unchecked`.
  4. A trimmed line of the file equals the evidence line → check `target_hash`; else (when file is readable) AST Drift judgment via `CodeReader` (`#Symbol` checks `facts.definitions`; `I` invariant checks active non-skipped tests in `facts.tests`; `M` design relation checks import targets in `facts.links` or referenced non-definition, non-parameter symbols in `facts.code_names`); on syntax error, unsupported language, or bare file, falls back to trimmed line check (`Drift`); missing/unreadable → `Drift`. Whenever `link.target_hash` is non-empty and the `I.at` target signature (including tier-differentiated multi-hop callees, split `impl` blocks, and SCIP references/implementations when recorded with SCIP) differs from `link.target_hash`, the link transitions to `Drift` even if the evidence line in the test file still matches.
  5. A `Drift` link whose item + place has an `Alive` link in another file → `Past` (evidence moved).
  Calls no model and runs no tests. Drift is a warning only and never removes a link.

## Unified query route

Used by the `prompt` hook, `pre-tool` file hook, `vg why`, and MCP `vg_query` (`vg-verify::query`, [0079](docs/decisions/0079-unified-query-route-and-reasoned-bash-gate.md)).

- **Contexts (`QueryContext`)**: `PromptText { text }`, `FilePath { path, is_write }`, `FileLine { path, line, definitions, commit }`, and `EntityName { name }`.
- **Matching**: Case-insensitive; `-`, `_`, and space fold identically; `merged_into` redirects resolve to canonical `EntityId`s; code anchors match normalized file paths. Longest match first, non-overlapping.
- **Results (`QueryResult`)**: Single priority pipeline returning entities (with expanded kinds), rules, approved spec items (`I`, `D`, `M`, others — partitioned into `near_intents` and `intents` for `FileLine`, and also matched directly against live `MemorySection.intents` by `spec`, block, title, or `M` concepts for `PromptText`), acceptance criteria (`acceptance`: `IndexedAcceptanceCriterion` with covered `I` blocks and `path#test_name` / `// vg:<I>` binding guidance, from `FileIntentBundle.acceptance` for file hooks and `MemorySection.file_acceptance` for `FilePath`/`FileLine`), direct (1-hop) and 2-hop facts (excluding replaced facts), inferred triples, schema violations, contradictions, and current Vault pages (excluding `retired`, `superseded`, `deprecated`, `archived`, `rejected`, `draft`).
- **Noise guard** ([0049](docs/decisions/0049-a-prompt-must-name-a-term-clearly.md)): The `prompt` hook omits facts, intents, conflicts, and Vault pages when a prompt matches only one entity via a single lowercase English word (rules still print).
- **Fast file-open path**: `pre-tool` opens `cache/graph.idx` via `BundleReader`, reads only `RouteSection` (which indexes the sorted union of `file_intent_shown` and `file_acceptance` paths so test files listed only in `A` block `check` fields are found directly), checks session deduplication marks before reading any `EntityBundle`, and reads only matched entity/intent/acceptance bundles from `bundles` without deserializing `MemorySection`.

## Viewer

- **`vg view [--source <path>]`**: Writes standalone `cache/graph.html` (no server/network) showing graph, terms, facts+evidence, held facts+reasons, frame, and new links. With `--source <path>`, initializes the document filter on the single graph to entities and facts tied to that source.
- **`vg review open`**: Serves editable viewer on `127.0.0.1` (stops on Enter or 30 min idle; requires random URL token and local `Host` header). Edits write immediately to originals and `judgments.jsonl` ([0042](docs/decisions/0042-viewer-is-built.md)).
  - **Term/fact edits**: Change/propose kind, rename, merge, reject entities; inspect aliases and code anchors; confirm, reject, edit, add, replace facts.
  - **Schema view & edits (`스키마` tab)**: Displays a collapsible C4-style nested type-hierarchy view with a dynamic SVG arrow overlay (filterable by all/allowed/forbidden/hidden; clicking a type highlights its direct and ancestor-inherited relations) above hierarchy-indented type (`타입`) and relation-rule (`관계 규칙`) editing tables with forbidden badges and inverse relation chips; rename, describe, remove kinds or relation schemas. Renaming a kind updates its entities, relation schemas, and proposals; removing a kind untypes its entities and drops its relation schemas; renaming a relation schema renames it in all matching facts (including held). Removed frame items are not re-proposed.
  - **Undo (`수정 기록`)** ([0059](docs/decisions/0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)): Last 30 corrections stored in `cache/review.json`. Any entry can be reverted by restoring its pre-snapshot and replaying later corrections (aborts cleanly if replay fails; works across sessions unless originals changed externally).
  - **New links (`새 연결` tab)** ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md), [0082](docs/decisions/0082-approval-fatigue-reduction-and-pr-batch-workflow.md)): Shows the list without numbers in up to four groups (`스키마에 없음`, `스키마 미확인`, `스키마에 있음`, `유틸리티 / 공유 (저우선순위)`), each with a heading row per `from` concept, with file, evidence line, and reason, then read-only `금지된 연결 (스키마 위반)` (no settle/reopen buttons), `스펙 수정 대기`, `구현 세부로 정해 숨긴 쌍` (every pair answered as detail), and `개념 지도에 없는 정한 쌍`. Each settleable line has `스펙에 추가` and `구현 세부` (`POST /new-links` with the pair, refused with 409 when the pair is not a new link to settle now; the list the conversation answers is not touched), and each non-forbidden group header has `이 그룹 모두 구현 세부` (`POST /new-links/group` settling all lines in that group as `detail`); waiting and hidden pairs have `되돌리기` (`POST /new-links/reopen`). Answers are written `by` viewer with `words` `vg review open` (or `vg review open (group)`). `M` block drafts of this server run show in `스펙에 더할 초안` as the JSON of `vg new-links draft "<pair>"`, with a copy button. `vg view` shows the same tab without buttons.
- Assets live in `crates/vg-cli/viewer/` (compiled into the binary; UI text is Korean).

## Verify (layer 5)

Read-only tool-call validation pipeline (pure Rust direct evaluator + `tree-sitter-bash` AST, [0079](docs/decisions/0079-unified-query-route-and-reasoned-bash-gate.md)):

1. **Load gate**: Fast-path seeks and deserializes only `CompactGate` from `cache/graph.idx` when its fingerprint matches the originals (never reading `MemorySection`). On cache miss or stale index, `vg-cli` compiles `cache/graph.idx` via `vg_reason::compile_store` before evaluating; direct `vg-verify::Gate::check_project` falls back to `rules.jsonl` (or full `Ontology` when a rule uses `ParamIsKind`/`ParamHasRelation`).
2. **Match action**: Match `ActionDefinition` by tool name and regex on the target input field. For `Bash` `command` with `!anywhere`, `bash_ast.rs` parses the command with `tree-sitter-bash` (via `ast-grep-language/tree-sitter-bash`) to extract every executed simple command and `argv` — ignoring quoted string arguments (`echo`, `grep`, `git commit -m`), unwrapping `sudo`/`env`/`VAR=x`/`command`/`exec`/`time`/`nohup`/`nice`/`timeout`, splitting pipelines/lists/subshells/`$(...)`/`` `...` ``, and recursively parsing `bash -c`/`sh -c`/`eval` inline scripts — and matches patterns and exceptions anchored at each extracted command start ([0062](docs/decisions/0062-a-rule-has-exceptions.md), [0063](docs/decisions/0063-every-command-of-a-line-is-judged.md)). Non-Bash tools and `anywhere` rules match on the normalized field text. No match → `Allow`.
3. **Evaluate constraint**: Extract named regex groups and evaluate `Never`, `ParamNotIn`, `ParamIn`, `ParamIsKind`, or `ParamHasRelation` directly in pure Rust. `ParamIsKind` and `ParamHasRelation` bind the captured value to a canonical `EntityId` via folded name, `merged_into` redirect, or code anchor and check pre-reasoned kind ancestors / relation edges (including inverses) in O(1)/O(log N).
4. **Verdict**: Violation → `Deny` (statement, quote, source, alternative); else `Allow`.

- **Error handling**: Invalid action regexes are skipped so other rules keep running; potentially matching calls report a failed check rather than silent `Allow`.
- **Scope**: Only defined actions are checked; actions without rules pass.

## Configuration

`.vg/config.toml` is committed and optional (every key has a default).

| Key | Default | Controls |
| --- | --- | --- |
| `hooks.remind_to_record` | `true` | Stop-hook reminder for unrecorded user corrections or conventions (active in `stop_mode = "block"`) |
| `hooks.stop_mode` | `"digest"` | Stop-hook behavior: `"digest"` (non-blocking 1-line `systemMessage` summary), `"block"` (interactive per-turn prompt), or `"off"` ([0082](docs/decisions/0082-approval-fatigue-reduction-and-pr-batch-workflow.md)) |
| `review.auto_publish_grounded_entities` | `false` | Opt-in immediate publish for quote-grounded `Entity` proposals using published kinds (`Rule`, `Kind`, `RelationSchema`, `Merge` always queue) |
| `review.auto_publish_fitting_facts` | `false` | Opt-in immediate publish (`confirmed = false`) for quote-grounded triple `Fact` proposals matching `FrameVerdict::Fits` between published entities |
| `new_links.auto_detail_low_priority` | `true` | Automatically hide non-forbidden `utility`/`shared` new links as detail (`forbidden` links still fail `vg verify`) |
| `new_links.auto_detail_inside_frame` | `false` | Opt-in automatic hiding of non-forbidden `FrameFit::Inside` new links as detail |
| `trace.branch` | unset (first of `origin/HEAD`, `origin/main`, `origin/master`, `main`, `master`) | Record branch for the trace and step-4 links; written by `vg setup --branch` ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)) |
| `verify.extra_assertions` | `[]` | Custom assertion function/macro names recognized when verifying test substance (`vg-verify`) |
| `verify.fail_on_stale_report` | `false` | When `true`, fail (`exit 1`) instead of warning if `--test-report` is older than watched `I.at` or `A.check` files |
| `verify.min_proof` | `"heuristic"` | Minimum `ProofFloor` (`heuristic`, `structural`, `semantic`, `runtime`) required for `Convergence`; weaker convergences downgrade to `Unchecked` ([0086](docs/decisions/0086-incremental-code-graph-proof-strength-and-topology-audit.md)) |
| `verify.tier1_max_hops` | `2` (`1..=4`) | Maximum AST multi-hop depth for scoped Tier 1 callee hashing (`visited <= 64`) |
| `verify.max_callee_hops` | `3` (`1..=8`) | Maximum SCIP multi-hop depth for Tier 2 callee and trait-implementation hashing (`visited <= 128`) |
| `verify.topology` | `false` | Opt-in switch to run the non-blocking spec boundary topology audit during `vg verify` |
| `verify.topology_ignore` | `[]` | Glob patterns of files excluded from `Untracked hub` topology warnings |

Environment variables: `VG_NO_UPDATE_CHECK=1` disables release checks in `vg doctor`; `VG_RELEASES_URL` overrides the release check URL.

## Surface (layer 6)

Single binary `vg`; all commands accept `--project <folder>`. Installed via install script or `cargo xtask install` ([0023](docs/decisions/0023-engine-takes-the-name-vg.md), [0033](docs/decisions/0033-release-tags-and-install-script.md)).

### CLI commands

| Command | Does |
| --- | --- |
| `vg setup [--absolute] [--claude] [--codex] [--cursor] [--branch <name>] [--git-hooks]` | Creates `.vg/ontology` and connects hooks/MCP (idempotent; preserves existing settings; aborts on invalid JSON; `--claude` is accepted explicitly and enabled by default). Writes `[trace] branch`: `--branch`, else keeps the set branch, else the first existing default ref, and prints it (or how to set one if none exists). `--git-hooks` installs an idempotent, non-destructive `pre-push` hook running `vg verify` ([0082](docs/decisions/0082-approval-fatigue-reduction-and-pr-batch-workflow.md)). Team mode writes `.claude/settings.json` + `.mcp.json`; solo mode writes `.claude/settings.local.json` + `claude mcp add --scope local` (prints commands if `claude` missing; warns if team hooks also exist). Works in subfolders by the same mode. `--codex` writes `.codex/hooks.json` + `.codex/config.toml` ([0056](docs/decisions/0056-setup-can-also-connect-codex.md)); `--cursor` writes 5 hooks to `.cursor/hooks.json` + `.cursor/mcp.json` ([0057](docs/decisions/0057-setup-can-also-connect-cursor.md)). Writes no ignore files in `.claude/`, `.codex/`, `.cursor/` ([0066](docs/decisions/0066-solo-mode-and-team-mode.md)). |
| `vg doctor` | Diagnoses binary, ontology schema version and files, merge leftovers, rule self-tests, orphaned quotes, single-entity fact sentences, untyped entities, review queue, hooks/MCP placement, duplicate hooks, broken trace files (fail), Drift trace links (one warning: count, first 3, "The links stay"), record branch and no git (warn), trace status (warn when failed), configuration, and newer releases; prints fixes. |
| `vg verify [--base <rev>] [--test-report <file>] [--scip <file>] [--plan] [--min-proof <level>] [--topology] [--no-code-cache]` | Runs ontology checks from `vg doctor`, `vg diff` summary, Intent layer code verification (Track A structural rules + Track B test substance/reachability with `ProofStrength` / `--min-proof` floor, persistent incremental `cache/code-facts.idx` unless `--no-code-cache`, auto-detecting `.vg/cache/index.scip` or `index.scip` when `--scip` is omitted, plus `--test-report` freshness check), optional non-blocking `--topology` boundary audit, the trace shape check (`Broken trace` lines), and the Trace section (Drift lines including tier-differentiated multi-hop `target_hash` body drift and `Trace layer:` summary, warning only). `--plan` prints only bound `path#test_name` invariant tests whose `I.at` target (including tier-differentiated multi-hop callees, split `impl` blocks, and SCIP references/implementations) changed since `base` (or `HEAD`) and exits 0. Exits 1 on any failure. When nothing failed and no code outside `.vg/` changed, writes `HEAD` to `cache/verified-commit`. |
| `vg diff [--base <rev>]` | Markdown summary of added/changed/retired rules (with examples) and facts (max 20 per list, with sentence and doc), then `### New links outside the specs (<n>)` grouped by the frame and by `From <concept>`, with waiting and hidden counts (omitted when all are 0; `Not checked: <reason>` without a base). Base defaults to branch point from main. `vg verify` prints the summary without the new-link part. |
| `vg new-links` | Shows the numbered new-link list and remembers it in `cache/new-links.json` ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)). |
| `vg new-links settle [--spec <n,..>] [--detail <n,..>]` | Answers numbers of the last shown list `by` terminal. `rest` on one of the two flags takes every number not named; numbers not named otherwise stay for later. For each number added to the spec, prints the `vg new-links draft` command for its pair. |
| `vg new-links draft ["<from> -> <to>"]` | Prints the `M` block drafts of the pairs waiting for a spec change as a JSON array of `SpecBlock`, for `vg new-links draft \| bake spec amend` ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)). |
| `vg new-links reopen "<from> -> <to>"` | Takes back the answer for a pair (either direction) with `undo` judgments. |
| `vg init` | Creates `.vg/ontology`, `config.toml`, and mode-appropriate `.vg/.gitignore`. |
| `vg propose <file\|->` | Submits structured agent proposals (`ProposalSubmission` JSON) for mechanical verification (quote grounding, schema checks, rule self-test) and queues valid items for review. |
| `vg extract [doc] [--from-onto <file>] [--from-proposals <file\|->] [--base-url <url>] [--model <name>]` | Extracts verifiable concepts and relations from a document (via local OpenAI-compatible HTTP model server, `onto` `ontology.json`, or `ProposalSubmission` JSON), filters to verifiable scope, merges only exact folded-name + same-kind entities, lists close pairs as `Merge` candidates, and queues proposals only without mutating the published graph ([0084](docs/decisions/0084-document-extraction-joins-the-build-stage.md)). |
| `vg compile` | Runs the deterministic pre-reasoner and compiles `.vg/cache/graph.idx`, reporting inferred kinds, inverse triples, schema violations, and contradictions. |
| `vg export --turtle` | Exports the ontology and pre-reasoned triples as pure Turtle text with zero external RDF crates. |
| `vg trace record [--background]` | Records new first-parent commits of the record branch into `ontology/trace/`; prints notices, then `recorded <n> commits of <branch>: <n> links changed, <n> without an evidence line`. Exits 1 with the reason when there is no record branch, the clone is shallow, `cache/trace-lock` is held, or writing fails. `--background` prints nothing and only updates `cache/trace-status` (run by `session-start`). |
| `vg trace status` | Prints `trace record: <running\|done\|failed>, last commit <hash>, <n> commits recorded[, error: ...]`, or `not recorded yet`. |
| `vg trace show <file\|spec-id:block-id>` | Prints the trace links of a file, or of a spec item followed by the links of every item it replaced (through `supersedes`, each item once), as `<Alive\|Drift\|Past\|Unchecked>\t<spec-id>:<block-id>\t<file>\t<recorded line> (commit <7 chars>)`. A replaced item first gets `<item> is replaced by <item>`. Without links prints `no trace links for <argument>` and exits 0. Reads only. |
| `vg why <file>[:<line>]` | Runs the unified query route (`FileLine` / `FilePath`) read-only over `cache/graph.idx` (compiling in memory on miss): prints invariants, decisions, design relations (each with `by`, spec `source`, and `replaces`), acceptance criteria (`A` blocks, covered `I` blocks, and non-intrusive `path#test_name` / `// vg:<I>` binding guidance), plus related rules, facts, conflicts, and Vault pages. With a line: enclosing definitions, `git blame` commit, and near-line promises first. Only reads; `No approved spec item is tied to <path>` and exit 0 when empty. |
| `vg trace places [--json]` | Prints `<concept>\t<place>\t<spec-id>:<block-id>\t<recorded line>` for every `Alive` link, sorted by concept then place; the place is the link's `file#Symbol` place or its file; files no concept owns come last under `unmapped`. `--json` prints the same rows as an array of `concept`, `place`, `item`, `evidence_line`. Reads only. |
| `vg intent check\|import <file\|->` | Validates bake spec JSON against `frame.toml`; `import` writes `ontology/intent/<spec-id>.json`, syncs entities from `M` blocks, and recompiles `cache/graph.idx` ([0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md), [0080](docs/decisions/0080-bidirectional-intent-tier1-verify-and-noise-control.md)). |
| `vg intent put [<file\|->] [--spec ...] [--kind ...] [--verify <rule>]` | Creates or upserts lightweight spec blocks (`IntentPutSubmission` JSON, `SpecExport` JSON, or CLI flags, including Track A `--verify` structural rules) in `ontology/intent/<spec-id>.json`, reports `M`-block frame checks, creates/enriches entities in `entities.jsonl`, and recompiles `cache/graph.idx`. |
| `vg share` | Migrates solo → team: updates `.vg/.gitignore`, moves hooks/MCP to team files, lists files to commit (does not commit; requires git; idempotent). |
| `vg review [list]\|test\|edit\|approve\|reject` | Manages review queue; `approve --all [--except N] [--choose N=entity:<entity>\|N=new:<kind>]` decides the batch of kinds, relation schemas, and concept lines. |
| `vg review unbind <concept>` | Takes back a concept binding: removes the alias or the entity made for the concept, and writes an `undo` judgment. |
| `vg review open [--port] [--no-browser]` | Opens editable browser viewer. |
| `vg view [--out] [--open] [--source <path>]` | Generates standalone HTML viewer (optionally pre-filtered to one source document on the single graph). |
| `vg facts [list]\|held\|retire\|replace <old> --with <new>` | Lists published/held facts, retires a fact, or marks replacement. |
| `vg facts conflicts\|keep-both` | Lists conflicting answers or marks both as valid. |
| `vg frame [show]` | Shows kinds (with parent hierarchy) and relation schemas (`inverse`, `forbidden`). |
| `vg vault add\|remove\|list\|sync` | Manages linked Vault folders and syncs pages deterministically. |
| `vg rules [list]\|test\|edit\|retire` | Lists, tests, edits (self-tested), or retires published rules. |
| `vg check --tool <name> --input <JSON>` | Evaluates one tool call and prints verdict. |
| `vg hook session-start\|prompt\|pre-tool\|stop` | Claude Code hooks. |
| `vg hook <kind> --cursor` (+ `post-tool`) | Cursor hooks (JSON I/O; emits facts and the one-time trace notice in `post-tool` since Cursor's prompt hook cannot inject text). |
| `vg mcp` | Stdio MCP server. |
| `vg install [--bin-dir]` | Hidden. Installs binary to `~/.local/bin/vg` (renames non-engine `vg` to `vg-py`). |

`vg setup` writes hook commands that invoke `vg` from `PATH` and no-op if missing, keeping team settings portable ([0028](docs/decisions/0028-shared-settings-run-vg-from-path.md)); existing `vg` hooks are replaced rather than duplicated.

### Hooks

All hooks read JSON from stdin and emit nothing unless relevant ([0030](docs/decisions/0030-quiet-by-default.md)).

| Hook | Does | Emits |
| --- | --- | --- |
| `session-start` | Prunes prompt logs >30 days old, loads ontology (surfacing broken files or unsupported format), reads changed Vault pages (no model), updates `cache/intent-links`, and ensures `cache/graph.idx` is current ([0079](docs/decisions/0079-unified-query-route-and-reasoned-bash-gate.md)). Reads the record branch tip with `git rev-parse`; if it differs from `cache/trace-tip` and no recorder runs, starts `vg trace record --background` as a detached process (own process group, no stdio) and returns without waiting ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)). | Nothing, or install notice if `vg` missing from `PATH`. |
| `prompt` | Records prompt in `sessions/`; runs unified `query(PromptText)` over `cache/graph.idx`. | Once after a trace recording ends: done (commit count) or failed (error) notice, marked `told` in `cache/trace-status`. If entities matched: rules, spec intents, 1–2 hop facts (sentence truncated to 120 chars + doc name), conflicts, and Vault pages. Max 5 each, 1200 chars total. |
| `pre-tool` | Runs Verify (`CompactGate` from `cache/graph.idx` + `tree-sitter-bash` AST) and logs verdict (honoring and consuming `allow-once`). On file read/write, queries `cache/graph.idx` via `BundleReader` (`route` + matched `bundles`, marking entity group told before reading entity bundles; recompiles if stale/missing; [0053](docs/decisions/0053-facts-about-a-file-arrive-when-it-is-changed.md), [0079](docs/decisions/0079-unified-query-route-and-reasoned-bash-gate.md)). When checking trace evidence lines, only misses fall back to lazy `AstGrepReader` AST judgment (`is_trace_evidence_alive`). | On violation: `permissionDecision: "deny"` with rule, source, alternative. On matching file: rules/facts/conflicts/Vault pages (once per session per entity group), Intent items (kind, id, spec id, title, and the recorded line of a trace link; once per session per item, invariants re-told on first edit), and acceptance criteria for `A` check test files (`A` id/title, covered `I` id/title, `path#test_name` or `// vg:<I>` binding guidance; re-told on first edit) as `additionalContext` without a permission decision. On an allowed call: the one-time trace notice, if one is waiting, before them. |
| `stop` | Reads `hooks.stop_mode` (`"digest"` default, `"block"`, `"off"`), pending proposals, batch concept lines, and verified-commit new links ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md), [0082](docs/decisions/0082-approval-fatigue-reduction-and-pr-batch-workflow.md)). | In `"off"`: emits nothing. In `"digest"` (default): never blocks; emits a single non-blocking `systemMessage` count for Claude Code (or `{}` for Cursor) pointing to `vg review open` / `vg diff`. In `"block"`: if last prompt looks like an unrecorded fact/convention correction (and no `vg` tool ran since): `decision: "block"` prompting `vg_state` (once/prompt, max 3/session; [0055](docs/decisions/0055-a-statement-claude-did-not-record-is-brought-up-once.md)); else one `decision: "block"` with, once/session each, the batch review list + up to 5 other proposals, and the numbered new-link list. |

**Fail-open invariant** ([0026](docs/decisions/0026-hooks-fail-open-and-say-so.md)): Internal errors, corrupt JSONL/TOML, or unsupported format versions (`format != 2`) exit 0, deny nothing, and warn once per session to run `vg doctor`. Log write failure never downgrades a `Deny`.

### MCP tools

| Tool | Does |
| --- | --- |
| `vg_query` | Unified memory query over `cache/graph.idx`: takes `text`, `entity`, or `file` (with optional `line`) and returns matching entities (with inferred kinds), rules, approved spec items (`I`, `D`, `M`), acceptance criteria (`A` blocks and covered `I` blocks), 1–2 hop facts, inferred triples, schema violations, conflicts, and Vault pages. |
| `vg_intent_put` | Creates or upserts lightweight spec blocks (`IntentPutSubmission`) directly in `.vg/ontology/intent/<spec>.json` without running `bake`, reports `M`-block frame checks, auto-creates or anchor-enriches entities in `entities.jsonl`, and recompiles `.vg/cache/graph.idx`. |
| `vg_propose` | Submits structured agent proposals (`entities`, `kinds`, `relations`, `facts`, `rules`, `merges`), runs mechanical quote/schema/self-test verification, and queues valid items for human review. |
| `vg_state` | Publishes user-stated fact, rule (with examples and alternative), or entity if quote is in `sessions/`; else queues in `proposed/`. Reminds Claude that teammates receive rules via PR. |
| `vg_review` | Lists, tests, edits, approves, or rejects proposals. Single-item approval requires user confirmation dialog ([0021](docs/decisions/0021-approval-in-conversation.md)). `approve_batch` decides batch list via user's own words; its `choose` takes `<number>=entity:<entity>` (or `term:<entity>`) or `<number>=new:<kind>` for a concept line. `propose_kind` adds a user-named kind (with optional `parent`). `list` also shows the numbered new-link list and remembers it; `settle_new_links` records answers with the user's words. |
| `vg_rule` | Lists/tests published rules, adds an exception (`fix`), or grants one-time bypass (`allow_once`). Both `fix` and `allow_once` require user confirmation dialog. |

Confirmation dialogs use MCP elicitation (Claude cannot answer them). Server caps MCP protocol at `2025-11-25` (required for server-initiated requests); clients without elicitation receive a refusal naming the equivalent CLI command.

## Replaceable parts

All internal boundaries sit behind traits so implementations can evolve without changing callers.

| Trait | Crate | Default implementation |
| --- | --- | --- |
| `GraphIndex` | `vg-store` | `BinaryGraphIndex`: 80-byte `VGX2` header + 4-section `postcard` snapshot (`cache/graph.idx`) |
| `Reasoner` | `vg-reason` | `GraphReasoner`: pure Rust transitive kinds, redirects, inverse triples, schema/contradiction checks |
| `CodeReader` | `vg-verify` | `AstGrepReader`: tree-sitter AST extraction via `ast-grep` |
| `RuleTester` | `vg-build` | `GateTester` (`vg-cli`): invokes `vg_verify::is_blocking` |
| `DocumentExtractor` | `vg-build` | `LocalModelExtractor`: pure-std HTTP/1.1 client for local OpenAI-compatible servers |

## Names

One concept, one name across code, files, CLI, viewer, and docs.

| Word | In code | Storage | Meaning (Viewer label) |
| --- | --- | --- | --- |
| entity | `Entity`, `EntityId` | `ontology/entities.jsonl` | Unified project node with 6 fields + `merged_into` tombstone (`개체`) |
| kind | `Kind`, `KindId` | `ontology/frame.toml` | Entity category with description and optional `parent` (`타입`) |
| relation schema | `RelationSchema` | `ontology/frame.toml` | Relation predicate with `from`/`to` kinds, optional `inverse`, and `forbidden` flag (`관계 규칙`) |
| frame | `Frame`, `Ontology::{kinds, relation_schemas}` | `ontology/frame.toml` | Kinds and relation schemas together (`스키마`) |
| fact | `Fact`, `Triple` | `ontology/facts.jsonl` | Triple or statement with evidence (`사실`) |
| held fact | `HeldFact` | `ontology/held/` | Fact failing frame or two-entity sentence check, with reason (`보류`) |
| evidence | `Evidence` | inside each item | Quoted sentence and source (`근거 문장`) |
| rule | `Rule`, `RuleRecord`, `ActionDefinition` | `ontology/rules.jsonl` | Only item that blocks tool calls |
| proposal | `Proposal`, `ProposalItem`, `ProposalSubmission` | `ontology/proposed/` | Pending human review item |
| batch | `BatchEntry`, `list_batch_entries`, `answer_batch`, `approve_batch` (MCP action) | `cache/batch.json` | Numbered list of proposals and concept lines decided in one answer |
| concept binding | `Correction::BindConcept`, `ConceptTarget`, `UnboundConcept` | `entities.jsonl` (alias or new entity), `judgments.jsonl` (`bind_concept`, `concept_rejected`) | A concept of the concept map made a name of an entity (`개념 묶음`) |
| new link | `NewLink`, `NewLinkReview`, `new-links` (CLI) | `cache/new-links.json` | Cross-concept code arrow (import or string path) added on the branch that no approved `M` block has (`새 연결`). Not `links`, which is spec item → file |
| new-link answer | `NewLinkAnswer`, `SettledLinks` | `judgments.jsonl` (`new_link_detail`, `new_link_to_spec`) | Implementation detail (`구현 세부`) or add to the spec (`스펙에 추가`); the latter waits (`스펙 수정 대기`) |
| judgment | `Judgment` | `ontology/judgments.jsonl` | Human decision record |
| correction | `Correction` | recorded as judgments | Viewer edit |
| Vault page | `VaultPage` | `cache/vault.json` | Cached page from linked Vault |
| trace link | `TraceLink` | `ontology/trace/<spec-id>.jsonl` | Spec item kept by a record-branch commit, with evidence line and commit |
| record branch | `TraceConfig::branch`, `RecordBranch` | `config.toml` `[trace] branch` | Branch whose first-parent commits are recorded |

### Naming rules (`crates/`, `xtask/`, viewer)

- Names replace comments; if a name is unclear, split or rename.
- No empty suffixes (`Manager`, `Helper`, `Util`, `Data`, `Info`) or abbreviations (`cfg`, `ctx`, `Def`). Enforced by `cargo xtask names` in CI.
- Functions start with a verb (`read_config`, `list_proposals`, `find_entity`, `write_fact`), including constructors/conversions/getters (`Store::open`, `EntityId::parse_iri`, `Published::wrap_original`, `Store::locate_root`). Boolean functions start with `is_` or `has_`. Exceptions: fixed trait methods (`default`, `fmt`, `from`, `json_schema`), `main`, tests (named as the sentence they prove), and published MCP tool names (`vg_query`, `vg_propose`, `vg_review`, `vg_rule`, `vg_state`, `vg_intent_put`).
- One responsibility per function; make invalid states unrepresentable; delete dead code.

## Code rules

- **Errors**: Library crates use `thiserror`; `anyhow` is restricted to `vg-cli` and `xtask`.
- **Safety & panics**: `unsafe` is forbidden. Library crates contain no `unwrap`, `expect`, or `panic!` (clippy-enforced; tests exempt).
- **No comments** ([0035](docs/decisions/0035-code-carries-no-comments.md)): Zero line, block, or doc comments (`///`, `//!`) in `crates/`, `xtask/`, tests, or viewer JS/CSS/HTML. Program-read text uses attributes (`#[arg(help = "...")]`, `#[schemars(description = "...")]`). Enforced by `cargo xtask ci`.
- **Workspace lints & licenses**: Lints live in workspace `Cargo.toml` and are inherited by all crates. `cargo deny check` forbids LGPL/GPL/AGPL-only dependencies.
- **Tasks (`cargo xtask`)**:
  - `cargo xtask ci`: comment check, name check, fmt, clippy, tests, the self-check, `cargo deny`, and schema freshness check. The self-check runs `vg verify` on this repository when `.vg/ontology/format` is `2`; without `.vg` or on an older format it prints `self-check skipped: ...` ([0075](docs/decisions/0075-intent-reaches-the-file.md)).
  - `cargo xtask measure`: benchmarks check latency (200 rules + 10,000 entities / 1,000 rules with 2-level `ParamIsKind` and `tree-sitter-bash` AST), file-open hook (10,000 memories, 10,000 spec items, 5,000 trace links), and `session-start`; fails if 10k/1k gate median > 7 ms, any check > 300 ms, file median > 10 ms, or session-start median > 50 ms.
  - `cargo xtask schema`: regenerates `docs/schema/proposal.schema.json` and `docs/schema/spec-export.schema.json`.
  - `cargo xtask install`: builds release binary and installs `vg`.
  - `cargo xtask dist`: packages release archive and checksum in `target/dist`.
- **CI & release** ([0064](docs/decisions/0064-ci-checks-only-changed-engine-code-and-release-reuses-it.md)): `.github/workflows/ci.yml` runs `cargo xtask ci` on PRs and `main` pushes touching engine code. `release.yml` (manual) verifies CI passed on `main`, builds the asset, tests the install script, and tags `engine-vX.Y.Z` (see [../docs/PUBLISH.md](../docs/PUBLISH.md)).

## Measurements and verification

- Measured timings & Claude Code session checks: [docs/verification.md](docs/verification.md)
- Teammate guide: [docs/team.md](docs/team.md)
- Adoption guide: [docs/adopting.md](docs/adopting.md)
- Manual interactive checklist: [docs/checklist.md](docs/checklist.md)

## Not built yet

Decided but unimplemented (details in [docs/backlogs/](docs/backlogs/)):

- Answer checking in the `stop` hook (undefined entities or out-of-range values in Claude's output).
- Partial rule checking when `rules.jsonl` has a corrupt line (broken `entities.jsonl`/`facts.jsonl` already do not block string-constraint tool checks; `session-start` still reports them).
- Linux, Windows, Intel Mac builds, and Homebrew package (current release targets Apple Silicon Mac only).
- First published `engine-v*` release tag (`engine/Cargo.toml` is `0.1.0`; install line works once tagged).
- Automatic repair of merge-corrupted rule blocks (`vg doctor` reports them for manual repair).
- Shared `allow-once` log (currently personal).
- Verified live sessions with Codex CLI or Cursor (`vg setup --codex|--cursor` follow docs; unchecked by `vg doctor`).
- Loading hooks when starting Claude Code in a subfolder without local settings (workaround: run `vg setup` in subfolder).
- bake calling `vg trace places` when it writes a spec ([backlog 0021](docs/backlogs/0021-bake-specifier-calls-vg-trace-places.md)).
- bake exporting `work` from task files and passing the test report to `vg verify` ([backlog 0022](docs/backlogs/0022-bake-exports-work-and-passes-the-test-report.md)).
- What decisions 0075 and 0076 left open: a release, work records only of verified commits, relations kept by a method call ([backlog 0023](docs/backlogs/0023-what-intent-reach-left-open.md)).
- Fuzzy matching of Intent design relations to similar term names (currently reported `unchecked`).
- Imports made by macros and dynamic calls in `vg verify` (method calls and trait implementations are covered by Tier 2 optional `.scip`; the concept map `.vg/ontology/concepts` is written by hand; generating it was decided against).
- Extracting facts from Vault pages (decided against, not postponed; [0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).
