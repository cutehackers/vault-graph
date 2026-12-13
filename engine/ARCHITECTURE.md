# Vault-Graph Engine Architecture

The `vg` engine (`engine/`, Rust workspace) builds a project knowledge graph (terms, kinds, facts with evidence, and rules) from documents, linked Vaults, and approved specs. During coding sessions, it injects relevant facts/decisions and enforces rules on tool calls.

- **Scope**: `engine/` is the entire engine. `packages/` holds six standalone Python packages unused by the engine ([0007](docs/decisions/0007-same-repo-new-folder.md)).
- **Source of truth**: Any mismatch between this document and the code is a bug. Rationale and rejected alternatives live in [docs/decisions/](docs/decisions/).

## Five principles

1. **Four-stage model build**: `chunk` → `extract` → `filter` → `reason`. The generative model is called twice per chunk (terms+relations, then rules), and afterward only to judge new term kinds and name term groups ([0047](docs/decisions/0047-two-requests-per-chunk-and-sentences-as-evidence.md)).
2. **Deterministic checking**: Checking never calls a model. Same input always yields the same verdict.
3. **Approval only for blockers**: User-stated items and code-verified terms publish immediately. Model-extracted rules block nothing until human-approved.
4. **Only rules block**: Facts inform and never stop a tool call ([0037](docs/decisions/0037-frame-and-facts.md)).
5. **Read-only Vault**: The Vault is human-owned. The engine only reads it and can rebuild all derived data.

## Six layers

Upper layers call lower layers only; each crate's `Cargo.toml` enforces this.

| Layer | Crate | Responsibilities | Forbidden |
| --- | --- | --- | --- |
| 6 surface | `vg-cli` | `vg` binary: CLI commands, 4 Claude Code hooks, 4 MCP tools, viewer. Delegates to lower layers. | Verdict logic |
| 5 verify | `vg-verify` | Maps tool calls to actions, validates rules in memory, looks up terms/facts/Vault pages, verifies code against approved specs (`vg verify`), orders new links for review, checks the trace shape. | Model calls, file writes |
| 4 build | `vg-build` | Chunks, extracts, filters, publishes/queues items; proposes frame; checks facts against frame; reads Vaults; handles review, corrections, and new-link answers. | Producing verdicts |
| 3 reason | `vg-reason` | Expands hidden subclass relations from published terms; reports contradictions. | Modifying originals |
| 2 store | `vg-store` | Reads/writes original files, review queue, held facts, logs, caches, and user prompt logs. | Judging content validity |
| 1 model | `vg-model` | Core types, vocabulary, and pure Turtle/SHACL renderers. | File or network I/O |

```text
vg-cli ──> vg-verify ──> vg-store ──> vg-model
   ├─────> vg-build ───> vg-reason ─> vg-model
   │           └───────> vg-store
   └─────> vg-store, vg-model
```

`vg-verify` does not depend on `vg-build` or `vg-reason`, making model calls structurally impossible in the checking path.

## Data structures (layer 1)

All types are defined once in `vg-model`. LLM JSON schemas, review queue files, and MCP tool input schemas are generated from them.

| Type | Meaning |
| --- | --- |
| `Slug` | IRI-safe identifier; strips whitespace and illegal IRI characters on construction. |
| `TermId`, `KindId`, `RelationId`, `RuleId`, `FactId`, `ActionId`, `ProposalId` | `Slug` newtypes preventing cross-ID mixups. |
| `Evidence` | Source (document path or user prompt) and exact quote. |
| `Term` | Name, aliases, optional parent term, optional kind, evidence. |
| `Kind` | Name and one-sentence description (part of frame). |
| `RelationDefinition` | Relation name plus source kind and target kind (part of frame). |
| `Triple` | Subject term, relation, object term. |
| `Fact` | Statement and evidence; relation facts also carry `Triple`. Optional: valid-from date, replaced fact ID, human confirmation flag. |
| `HeldFact` | Fact that violates the frame or whose sentence names only one term, with reason and reversed flag. |
| `Judgment` | Human decision record: timestamp, actor, action, target, details. |
| `SettledLinks` | Concept pairs whose latest new-link answer in force is implementation detail, and pairs waiting for a spec change. |
| `VaultPage` | Cached Vault note: title, type, date, status, summary, mentioned terms, and implicitly described terms. |
| `ActionDefinition` | Tool name, input field, and regex matching a tool call; named capture groups become action parameters. |
| `Rule` | Statement, target action, constraint, evidence, `blocked_example`, and `allowed_example`. |
| `Constraint` | `Never` (always block), `ParamNotIn` (block on listed values), `ParamIn` (allow only listed values). |
| `Proposal` | Review queue entry (one JSON file): rule+action, fact, kind+members, relation definition, or conflicting kind judgment. |
| `Published<T>` | Wrapper required by `vg-verify`; guarantees the item is published. |
| `ToolCall` | Pending tool invocation: tool name and JSON input. |
| `Verdict` | `Allow`, or `Deny` with violated rules. |
| `TraceLink` | Intent item, place, file, evidence line, and commit of one recorded Convergence ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)). |
| `Extraction` | Combined LLM extraction output for one chunk. |

**Creating `Published<T>`** (four paths only):
1. Human `Approval` of a `Proposal`.
2. User statement backed by a `VerifiedQuote` in recorded prompts.
3. Filter-stage code checks (`CodeVerified`).
4. Loading from original files, which store published items only (`Published::wrap_original`).

## Files (layer 2)

Originals are human-readable, git-versioned text files under `.vg/`.

```text
.vg/
  config.toml        shared config: model server URL/models, model dir, build/frame limits
  local.toml         personal: linked Vault folders
  .gitignore         ignores personal files (sessions/, cache/, .lock, local.toml, ontology/log/,
                     ontology/proposed/, ontology/held/, ontology/trace/). Starts with `*` in solo mode.
  .lock              write lock preventing concurrent overwrites
  ontology/
    format           schema version (`1`)
    .gitattributes   `*.ttl merge=union` and `*.jsonl merge=union` for conflict-free branch merges
    terms.ttl        published terms with kinds (Turtle)
    frame.ttl        kinds and relation definitions (Turtle)
    actions.ttl      action definitions (Turtle)
    rules.ttl        published rules as SHACL shapes with vg annotations (Turtle)
    facts.ttl        published facts (Turtle)
    intent/
      <spec-id>.ttl  Intent layer: blocks of one approved bake spec (Turtle)
    trace/
      <spec-id>.ttl  trace links of one spec, rebuilt from git, never committed (Turtle)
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
    answers/         cached LLM responses per chunk
    inferred.ttl     reasoner subclass expansions (safe to delete)
    built.json       document content hashes for incremental builds
    vault.json       cached Vault page nodes
    file-index       path index for pre-tool file hook (safe to delete)
    intent-places    file path → Intent items table with fingerprint (safe to delete)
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
- **URNs**: Vocabulary `urn:vg:ns:`; item namespaces `urn:vg:term:`, `kind:`, `relation:`, `action:`, `rule:`, `fact:`, `param:`.
- **Locking & atomic writes** ([0025](docs/decisions/0025-writes-are-locked-and-marked.md)): Whole-file writes acquire `.vg/.lock` (2s timeout), write a unique temp file, flush, and rename. Log lines append lock-free in a single write (symlinks refused; truncated lines skipped on read; `verdicts.jsonl` rotates to `.1` at 4 MB; allowed calls truncate long inputs to 400 chars). Engine-written Turtle blocks sit between `# vg:begin <iri>` and `# vg:end <iri>`, and rules embed JSON in `vg:definition` so hand-written Turtle is preserved.
- **Git tracking** ([0029](docs/decisions/0029-personal-files-and-union-merge.md)): Team mode commits published ontology, frame, `intent/`, `judgments.jsonl`, `.gitattributes`, `format`, and `config.toml`; everything else is personal. `ontology/trace/` is ignored in both modes ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)).
- **Format guard** ([0032](docs/decisions/0032-format-number.md)): Refuses to read if `format` exceeds supported version (`1`).
- **Query copy** ([0019](docs/decisions/0019-query-copy-in-memory.md)): Parsed into memory from originals on every run; never persisted.

## Build (layer 4)

`vg build <paths>` ingests files or folders (`.md`, `.markdown`, `.txt`; skips `target`, `node_modules`, `vendor`, and dot-folders). Unchanged files (by hash in `cache/built.json`) are skipped unless `--force`. LLM answers are cached in `cache/answers/` by `(model, instructions, text, schema)` ([0048](docs/decisions/0048-model-answers-are-saved-and-reused.md)); changed files re-chunk and only query changed chunks (`--force` re-queries all).

### Four stages per document

1. **Chunk**: Embeds paragraphs via `Embedder` (batches of 32) and splits on large semantic distance. Tables and code blocks split only if larger than `chunk_max_chars` (default 1500, [0047](docs/decisions/0047-two-requests-per-chunk-and-sentences-as-evidence.md)), at line boundaries.
2. **Extract**: Calls `ChatModel` twice per chunk—`GraphExtraction` (terms listed before relations so relations only reference named terms) then `RuleExtraction`—and merges into `Extraction`. Parse failures skip only that chunk and are reported. `ask_for_missed = true` (off by default, [0051](docs/decisions/0051-a-second-request-for-missed-relations-is-off-by-default.md)) adds a second pass for missed terms/relations.
3. **Filter**:
   - **Term merging (`TermMerger`)**: Never merges code-like names (paths, filenames, hyphen/digit names) by embedding—only when one is a path of the other (e.g., `.gitattributes` and `.vg/ontology/.gitattributes`). Never merges a name with one adding a word (`vg` vs `vg verify`) unless the longer is a capitalized proper name (`Claude` vs `Claude Code`), nor two names differing by one whole word (`vg rules edit` vs `vg rules retire`) ([0050](docs/decisions/0050-a-fact-needs-a-sentence-that-names-both-terms.md)).
   - **Evidence & schema validation**: Verifies quote presence in chunk (replacing minor word/markup diffs with exact source text). Rejects heading-only quotes and relations quoted solely from fenced code lines. If a relation's subject appears only inside a longer inline code span (e.g., `vg` in `` `vg verify` ``), promotes that code span as subject. Terms with missing/heading quotes inherit a valid relation quote naming them. Validates known subject/object terms, tool/field names, regex compilation, and constraint params matching named regex groups.
   - **Rule self-test** ([0024](docs/decisions/0024-rules-test-themselves.md)): Each rule must block `blocked_example` and allow `allowed_example` via `RuleTester` (implemented in `vg-cli` using `vg_verify::is_blocking`, keeping `vg-build` and `vg-verify` decoupled). Failing rules are dropped and reported.
4. **Publish & reason**: Passing terms publish to `terms.ttl`. Relations become facts with triples and evidence, routed to `facts.ttl` or `held/` by the frame check. Document facts whose sentence names only one term (or nests the subject inside a longer term name) are also held (confirmable in viewer). Rules and actions queue in `proposed/`. The reasoner writes subclass expansions to `cache/inferred.ttl`.

After all documents complete, `vg build` re-checks all facts, proposes kinds and relation definitions, and syncs linked Vaults.

### Model server, review, and user statements

- **Model server**: OpenAI-compatible HTTP (default `mlx-omni-server`), configured in `.vg/config.toml`. Because the server uses the JSON schema only to constrain output (the model does not see it), prompts explain every field with an example. Each request opens a fresh connection to avoid idle timeouts. If unreachable, `vg build` stops and prompts `vg models start`.
- **Rule review & edits**: Rules are reviewed individually via `vg review` or `vg_review` (showing quote, match, and live example checks). `vg review test` tests arbitrary input; `vg review edit` saves only if self-test passes. Approval writes `rules.ttl`, `actions.ttl`, and `changes.jsonl`. Published rules are modified with `vg rules edit` (self-tested) or removed with `vg rules retire` (both log to `changes.jsonl`); hand-written SHACL shapes are edited directly in `rules.ttl`.
- **User statements (`vg_state`)**: Stated facts get today's date as validity start; `replaces` retires the old fact from lookup ([0052](docs/decisions/0052-a-stated-fact-can-replace-an-old-fact.md)); `holds_with` marks two conflicting facts as both valid. Rules require `blocked_example` and a passing self-test. If the quote exists in `sessions/`, the item publishes immediately; otherwise it queues in `proposed/`.

## Frame

The frame (`frame.ttl`) defines `kinds` and `relation_definitions`; facts fill it ([0037](docs/decisions/0037-frame-and-facts.md)). It is inferred, not hand-authored. Thresholds live in `[frame]` (untuned).

- **Proposing kinds** ([0038](docs/decisions/0038-kinds-are-proposed-from-groups.md), [0058](docs/decisions/0058-a-small-set-of-terms-is-grouped-by-pairs.md)): Embeds untyped term names. For ≥ `small_set` terms (default 30), subtracts the mean vector and clusters close terms. For < `small_set`, uses pairwise clustering: takes the mean of the lower half of pair scores as baseline, rescales scores, and merges closest groups while average ≥ `cluster_threshold`. The generative model names and describes each group into a proposal. Runs at end of `vg build`, in `vg frame propose`, and in `vg doctor` when untyped terms ≥ `untyped_notice`.
- **User-named kinds** ([0046](docs/decisions/0046-a-person-can-name-a-kind-as-a-proposal.md)): Named in the viewer or via `vg_review` (`propose_kind`); enters the review list like any other proposal.
- **Judging new terms** ([0039](docs/decisions/0039-kind-judgment.md)): Embedding model finds closest kinds; generative model picks one or none. Agreement applies immediately; disagreement queues both choices for review.
- **Proposing relation definitions**: Proposed when the same relation occurs `definition_min_count` times between the same pair of kinds.
- **Checking facts** ([0041](docs/decisions/0041-facts-publish-when-they-fit-the-frame.md)): Applies when both terms have kinds and the relation has definitions. Matching `(subject_kind, object_kind)` publishes; reversed-only holds as reversed; other mismatch holds. Undefined relations (counting toward future proposals) and untyped terms publish unchecked. Frame edits re-evaluate held and unconfirmed published facts; sentence-held facts stay held.
- **Batch review** ([0040](docs/decisions/0040-batch-review-by-the-users-words.md)): Proposed kinds, relation definitions, and kind-judgment conflicts form one numbered list (3 examples per line). Concept lines come last ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): every concept of `.vg/ontology/concepts` that matches no term name or alias, shown as `concept <name>: no term matches, files <patterns>`. They are made when the list is read, not stored in `proposed/`, so a concept removed from the map or bound to a term drops out. Decided via `vg review approve --all [--except N] [--choose N=<choice>]`, or via Stop hook + `vg_review` (`approve_batch`, accepted only if Claude's words appear in the latest user prompt recorded after the list was shown). Default is approve; excepted items are rejected (an excepted concept line writes `concept_rejected` and is not asked again); unanswered lists block nothing. A choice is `<kind>` or `none` for a kind-judgment conflict, and for a concept line `term:<term>` (another spelling of that term) or `new:<kind>` (a new term of that kind). A concept line with no choice is not approved by a plain "approve" and stays in the list. A number of zero or past the list refuses the whole answer; a choice that cannot be applied fails only its own line.
- **Concept binding** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): `term:<term>` adds the concept name to that term's aliases. `new:<kind>` makes a term named after the concept with the user's words as evidence; an existing kind is set at once, an unknown kind becomes a kind proposal in the list and the term waits untyped. Both write a `bind_concept` judgment (details `concept`, `term`, `created`, `kind` for a new term, and `words`). A missing term, or a new term whose id another term has, fails that line and writes nothing. `vg review unbind <concept>` removes the alias or the made term and writes an `undo` judgment, so the concept line comes back. Binding never guesses: only the user's words or the terminal command bind a concept.
- **Judgments** ([0045](docs/decisions/0045-judgments-are-recorded.md)): Every decision appends to `judgments.jsonl`; builds skip previously rejected items.
- **Fact lifetime** ([0043](docs/decisions/0043-fact-lifetime.md), [0060](docs/decisions/0060-a-person-marks-one-fact-as-replacing-another.md)): Carries valid-from date and optional `replaces`. Builds auto-replace when a rewritten document sentence keeps the relation and one term while the old quote disappears. Manual replacement uses `vg facts replace <old> --with <new>` or viewer (`옛 사실 대신하기`), logging `replace_fact`. Self-replace, double-replace, cycles, and replacing >1 fact are forbidden. Replaced facts are excluded from lookup; orphaned quotes warn in `vg doctor` and `vg verify`.
- **Two answers (conflicts)** ([0054](docs/decisions/0054-two-documents-that-answer-differently-are-reported.md)): Two current facts with the same subject and relation but different objects of the same kind are reported (in build, `doctor`, `verify`, `diff`, hooks, `vg_lookup`) unless one document gives both or the user recorded `holds_with`. Never blocks.

## Vault pages

- Linked via `vg vault add <folder>` in `local.toml`. Cached as nodes in `cache/vault.json` (title, type, date, status, summary, mentioned terms). Re-read only on change; no fact extraction, no generative model calls, no writes to the Vault ([0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).
- **Implicit term links** ([0061](docs/decisions/0061-a-vault-page-is-linked-to-a-term-it-describes.md)): `vg vault add`, `vg vault sync`, and end of `vg build` embed terms (`name + quote`) and pages (`title + summary + first 1200 chars`), subtract the term mean vector, and link up to 2 unmentioned terms scoring ≥ `vault_pages.describe_threshold` (default 0.22, unmeasured). Links persist until terms, page, or threshold change. `session-start` reads changed pages without embeddings and preserves unchanged links; if the model server is unreachable, name links still run and skipped embeddings are reported.

## Intent layer

Holds approved bake spec designs in `ontology/intent/<spec-id>.ttl` (committed in team mode, ignored in solo mode; [0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md)) and the trace of what the record branch keeps in `ontology/trace/<spec-id>.ttl` (never committed; [0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)).

**Record branch**: `[trace] branch` in `.vg/config.toml` (written by `vg setup --branch`). When unset, the first existing ref of `origin/HEAD`, `origin/main`, `origin/master`, `main`, `master`. Step-4 links and the trace both follow it; changing it rebuilds both.

### Import and frame check

- **Input**: Reads only `bake spec export` JSON (`SpecExport` in `vg-model`, schema `docs/schema/spec-export.schema.json`): `format` (`1`), `spec_id` (`<date>-<slug>`), spec file, blocks (spec file then research files; kinds `D, I, A, F, R, X, O, M`; id, kind, title, text, source file, title line, hash, fields), and optional `work` records (`items` + `files`, keeping format `1`; [0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)).
- **Validation**: Exits 1 with field name (writing nothing) on higher format number, invalid JSON, missing fields, unknown kind, duplicate block id, invalid spec id, unknown `work` item id, missing `.vg`, or lock timeout (>2s).
- **Commands**: `vg intent check <file|->` reports without writing; `vg intent import <file|->` reports, writes `.vg/ontology/intent/<spec-id>.ttl`, and prints `wrote ...`. Both exit 0 even with report lines. Called by bake via `bake spec intent <spec-id> check|import`.
- **Frame check (M blocks)**: Checks `from`, `rel`, `to` against the frame using the fact checker. `from`/`to` match term names/aliases with `Ontology::find_named_term` (`vg-store`), the folded-name match that the new-link list and the batch concept lines also use (Lookup folds names the same way); `rel` splits camelCase (`hasRefund` → `has refund`). Reports `reversed`, `undefined between kinds`, `no relation definition`, or `unchecked` (missing term/kind/field), ending with `fits: <n>`. Creates no terms, blocks nothing, no fuzzy matching.
- **Deterministic Turtle output**: Full file rewrite. Each block becomes `urn:vg:intent:<spec-id>-<block-id>` (`vg:IntentItem`) in `# vg:begin`/`# vg:end` markers, sorted by kind (`D, I, A, F, R, X, O, M`) then number, with `vg:sourceFile`, line, hash, verbatim `at`, ordered `vg:fields`, and links (`basis`→`vg:basedOn`, `depends`→`vg:dependsOn`, `covers`→`vg:covers`, `decides`→`vg:decides`, `replaces`→`vg:supersedes`; bare id = same spec, `<spec-id>:<id>` = cross-spec). Work records follow as `urn:vg:intent:<spec-id>-work<n>` (`vg:WorkRecord`, `vg:implements`, `vg:changesFile`). No timestamps/frame/terms stored (byte-identical for same JSON). Warns on missing replaced item, removed blocks, and cross-spec links to removed blocks. Touches nothing outside `ontology/intent/`.

### Spec items on a file

The `pre-tool` file hook surfaces Intent items for an opened file ([0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)) from four sources ([0075](docs/decisions/0075-intent-reaches-the-file.md) added the fourth and changed the text):

1. **`at` field** (any block kind): Strips `#...`, `:...`, and leading `./`. Never moves on rename.
2. **Record-branch git history** (`I` and `D` blocks only): Walks first-parent commits from oldest on the record branch. Links `work` record items to files in `work.files` touched by the introducing commit, and `Implements: <spec-id>:<block-id>, ...` commit trailers to files touched by that commit (merge-brought and squash commits count; unknown ids skipped; later renames move links, deletions drop them).
3. **Trace links** (any block kind; [0074](docs/decisions/0074-trace-drift-and-long-memory.md)): the file of every trace link whose item and place the Intent layer still promises. The cell carries the link's evidence line (the first by place text when one item has several links to one file), its commit, and the other files with a link of the same item and place.

4. **Work records** (`I` and `D` blocks only): every `work` record of an intent file ties its items to its files as it stands, with no wait for the record branch. A spec with no `work` record at all ties each live `I` item to every file its items name in `at` ([0076](docs/decisions/0076-reach-without-work-and-new-links-without-the-map.md)).

- **Caching**: `cache/intent-links` stores git links, the record branch, and last processed commit; `session-start` reads incrementally (or rebuilds from the first intent commit if missing, rewritten, or on another branch). `cache/intent-places` (format 4) caches the path table fingerprinted by intent files, trace files, `cache/intent-links`, `config.toml`, default-branch refs, and the configured branch's refs (independent of `cache/file-index`). Without git/record branch, only `at` applies; a configured branch missing from git prints one stderr line.
- **Delivery**: Excludes superseded items. The first line names the file by its path from the project root, so calls made together are told apart. Order: `I`, `D`, `M`, others; inside a kind the newer spec first, then the block number. Max 5 items / 1200 chars; each item shown once per session. An item is marked as told only when its text fits (a first item that is too long is cut); the rest come at later opens and the last line is `- <n> more: vg why <path>`. At the first tool call on a file that is not `Read`, its invariants are told once more in that session. Paths normalize relative to project root (resolving symlinks on nearest existing dir). An item with an evidence line makes the hook read the opened file once (not above 1 MB); while a trimmed line equals it nothing is added, and when none does the hook adds `recorded line is no longer in this file: <line>` (max 120 chars). Before adding it, and only then, it checks what `vg verify` does not call Drift: the link's commit is not an ancestor of `HEAD` (one `git` call, skipped when no `.git` is above the project), or another file of the same item and place still has its line, or exists but cannot be read (above 1 MB, read error); in these cases, and for an opened file it cannot read, there is no mark. A broken trace file is skipped with one stderr line.

### Spec promises in the code (`vg verify`)

Post-implementation verification (also runnable in CI; [0069](docs/decisions/0069-spec-checks-read-code-with-ast-grep.md)). Reads only intent files, `.vg/ontology/concepts` (optional), `judgments.jsonl` (for new-link answers), the ontology (for the frame), trace files, and referenced code files. Runs no tests, models, or external search tools. Omitted if no intent file exists and no trace file is broken.

- **Verified commit** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): The only file `vg verify` writes is `cache/verified-commit`, one line with `HEAD`. It writes it only when no check failed and the code has not changed: `git status` shows no changed tracked file and no untracked, not-ignored file outside `.vg/`. Otherwise, or outside git, the file stays as it was. Changes under `.vg/` (judgments, terms) do not count, so binding a concept or settling links after a pass keeps the commit verified.

- **Concept map (`.vg/ontology/concepts`)**: One line per concept: `name: pattern pattern` (file path, `dir/`, `*`, `**`; no `/` matches any depth). First matching line owns a file. Project files come from `git ls-files --cached --others --exclude-standard`. Unparseable line → `Bad map line` (fail); zero-match line → `Absence` (fail).
- **Output format**: Tab-separated `<status>\t<spec-id>:<block-id>\t<file>\t<evidence>` (map lines use `concepts:<name>`; no line numbers; newlines become ` | `; no code file → intent file). Ends with `Intent layer: <n> failed, <m> unchecked`.
  - Pass: `Convergence`
  - Fail (contributes to exit code 1): `Absence`, `Invariant violation`, `Broken intent`, `Bad map line`, `Broken trace` (`Broken trace\t<spec-id>:\t<trace file>\t<problem>`, one line per shape violation or unreadable file)
  - Non-failing: `Unchecked` (cannot judge), `Divergence` (report-only)
  - Superseded items are skipped.
- **Trace section** ([0074](docs/decisions/0074-trace-drift-and-long-memory.md)): printed after the Intent section when a trace file exists. One line per Drift link: `Drift\t<spec-id>:<block-id>\t<file>\t<recorded line> (commit <7 chars>)`, plus `; <file> does not exist` for a missing file and ` | now: <line>` when the same item, place, and file converge on another line. Ends with `Trace layer: <n> links, <d> drift, <p> past, <u> unchecked`. Never adds to the failure count or exit code.
- **Four checks**:
  - **Places (`at`)**: Missing/unreadable file → `Absence`; outside project → `Unchecked`; bare file → `Convergence`; `#Symbol` checks definition of last segment after `.`/`:` (reports definition line or `<file> defines no <name>`, noting syntax errors).
  - **Design relations (`M` blocks)** ([0070](docs/decisions/0070-relations-are-checked-on-a-graph-of-resolved-imports.md), [0075](docs/decisions/0075-intent-reaches-the-file.md)): The places of a concept are the `at` places (file and last symbol segment) of the live `M` blocks where it is `from`, plus the files its concept-map line owns when the map has one; no map is needed. Over the `from` files in path order, the relation converges on the first of: a code name equal to a symbol of `to` on a line that does not define it; a resolved import of a `to` file; a resolved import of one file that uses such a name outside its imports (evidence `<import line> via <file>`); a top-level name of a `to` file (four characters or more, not defined in a `from` file) that an import target or a written path of the `from` file names, when that import or path resolves to the `to` file or to one file whose import of the `to` file names that name or is a glob ([0076](docs/decisions/0076-reach-without-work-and-new-links-without-the-map.md)). `from == to`, or a concept without a place → no line when the block has an `at`, else one `Unchecked`. Nothing found → `Absence` only when both concepts have a map line; otherwise `Unchecked` (`the places of <concept> come only from at`). Also `Unchecked`: no readable `from` file, an unresolved import in a `from` file, a `to` without a symbol that shares a file with `from`, no readable `to` file, or files git cannot list.
  - **Invariants (`I` blocks)**: Checked via covering `A` blocks' file-path `check` values (ignoring `수동:`). Parser extracts framework-marked tests: Rust attributes whose last path part is `test` or `rstest` (`#[test]`, `#[tokio::test]`); Java `@Test`/`@ParameterizedTest`/`@RepeatedTest`/`@TestFactory`/`@TestTemplate`; JS/TS `test`/`it` (+ `each`/`only`/`concurrent`, excluding `skip`); Python `test*`; Go `Test*` + `t.Run` titles; Dart `test`/`testWidgets`. A test covers the invariant in one of three ways ([0075](docs/decisions/0075-intent-reaches-the-file.md)). (a) After leading `test_`/`Test`, the name starts with the block id (`i4_<letter>`, `I4[-_ ]<letter>`, `I4<Upper>`, `<spec-slug><id>`, or chained `i3_i5_`). (b) The `evidence` field of a covering `A` block names it by its whole name for one of that block's check files (`path: name, name (...); path: ...`). (c) When that evidence names no test in those files, the name starts with the id of the `A` block (`a4_`). Unsupported language, manual-only, or (for a and c) same id across two specs in one file → `Unchecked`. Missing `A`, check file, or matching test → `Absence` (plus up to 3 candidate lines). With `--test-report <JUnit XML>`: failed → `Invariant violation`, missing/skipped → `Absence`, passed → `Convergence`; unreadable report exits 1 before checks.
  - **New links**: Compares base (`--base` or merge-base of `HEAD` with `origin/main`, `origin/master`, `main`, `master`; read via one `git cat-file --batch` process and `git ls-tree`) vs working tree for changed/untracked files that have a concept. The concepts of a file are the `from` of each live `M` block with an `at` on it, plus its map concept when the map has one ([0076](docs/decisions/0076-reach-without-work-and-new-links-without-the-map.md)). A new arrow between two files that share no concept, whose concepts are in no `M` block as a pair (either direction), and whose target concepts the base did not reach → `Divergence` (`concepts:<from> -> <to>`, once per pair, in the order of the settle list). A target code file with no concept is named by its path (`환불 -> src/ledger.ts`); a changed file with no concept gives no link, and a target that is no code file or is YAML is skipped; this also holds for a concept that comes from the map ([0077](docs/decisions/0077-a-new-link-to-a-file-outside-every-spec.md)). Pairs settled as implementation detail or waiting for a spec change print no `Divergence` line. A waiting pair named by a file ends when a spec places a concept on that file. A settled pair with a concept that has neither a map line nor an `at` place, and is no file of the project, prints `Settled link not in the concept map: <from> -> <to>`. When any count is above 0, one line follows: `New links: <n> to settle, <m> waiting for a spec change, <k> hidden as implementation detail. Settle them with vg new-links`. Missing base prints `New links not checked: <reason>`. Without git, map, relations, and new links are skipped (`Unchecked` for map and relations).
- **`CodeReader` / `AstGrepReader`**: Extracts `FileFacts` in memory (top-level/member definitions via `ast-grep-outline` + node kinds, imports/string paths, code names, test names, syntax-error flag; strings/comments excluded). Only `AstGrepReader` uses `ast-grep`; verdicts read `FileFacts` directly. Supported (default cargo features): Rust, TS, TSX, JS, Python, Go, Java, YAML, Dart. Others (Kotlin, Swift, C#, C/C++, Ruby, PHP, Scala, unknown) → `Unchecked`. Goldens: `crates/vg-verify/tests/code_facts/`. Results retain `HEAD` commit internally (not printed).
- **`import_resolve`**: Expands targets (Rust `use` trees, `super::` in inline `mod`). Resolves to project files, external, or unresolved (with reason) via three shared rules: relative path, manifest prefix→folder, longest module-file prefix. Examples: `crates/vg-verify/tests/import_resolve/`.

| Language | Prefixes | File forms | Outside |
| --- | --- | --- | --- |
| Rust | `crate::`, `self::`, `super::`, crate names in `Cargo.toml` (or default layout) | `.rs`, `/mod.rs` | `std`, `core`, `alloc`, other crates |
| TypeScript, JavaScript | `./`, `../`, `paths`/`baseUrl` in `tsconfig.json`/`jsconfig.json` (with comments, trailing commas, relative `extends`), `name` in `package.json` | extensions and `/index` | other bare names |
| Python | leading dots, project root, `src`, `pyproject.toml` folders + their `src` | `.py`, `/__init__.py` | names found in none |
| Go | `module` in `go.mod` | all non-test `.go` files in folder | other module paths |
| Java | none (package path matched under any folder) | `.java`, `*` import = folder | names found nowhere |
| Dart | `package:<name>/` → `lib/` of matching `pubspec.yaml`, relative paths | path itself | `dart:`, unknown packages |

Resolution edge rules: broken relative/project-prefix paths or unreadable manifests → unresolved. One item segment allowed after module file (`crate::refund::RefundRequest`, `shop.refund.RefundRequest`); Rust also allows `Type::Member...` (`crate::refund::Status::Done`). Java names whose first two parts match a project folder with no file → unresolved. Re-exports are not followed.

- **Reading speed**: the CLI loads one code reader per process (`code_reader.rs`), and the reader keeps the facts of a text it parsed, by language and content, up to 4096 texts. Files of a commit are read through one `git cat-file --batch` process (`git_blobs.rs`), used by new links and by the trace recorder.

### Settling new links

A person settles each new link once, in one sentence: add it to the spec, or call it an implementation detail ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)). Nothing here blocks, and `vg verify` keeps its exit code.

- **List (`list_new_link_review`, `vg-verify`)**: No model. Keys a link by its concept pair without direction (file and evidence line are shown only). Drops pairs in an approved `M` block. Groups the rest by the frame: `Not in the frame` (both concepts match a typed term and no relation definition joins the two kinds in either direction, under any name), `Frame not checked` (a concept matches no term or the term has no kind; the reason is shown, e.g. `no term is named 알림`), `In the frame`. Terms are matched by the same folded-name function as the `M` block frame check (`Ontology::find_named_term`), so binding a concept in the batch list moves its lines out of `Frame not checked`. Inside a group: by `from`, then `to`, under one `From <concept>` heading per `from` concept ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)); the `stop` hook, `vg new-links`, `vg diff`, and the viewer show the same headings. Numbers run from 1 across groups and headings. Pairs answered as implementation detail are counted, not listed. Pairs waiting for a spec change are listed without numbers until an approved `M` block has the pair.
- **Answers (`vg-build`)**: One line in `judgments.jsonl`: action `new_link_detail` or `new_link_to_spec`, target `<from> -> <to>`, details `file`, `evidence`, and `words` (the user's words in the conversation, `vg new-links settle` in the terminal, `vg review open` in the viewer; older lines have none), `by` terminal, conversation, or viewer. Undo judgments remove an answer; for a pair with several answers in force, the latest wins. Team mode commits these lines, so teammates are not asked again.
- **Numbers**: Apply only to the list last shown, kept in `cache/new-links.json` (`shown`, `shown_at`). Showing the list writes it; settling clears it. Numbers not named stay for later and write nothing. Zero, too large, or a number given both answers is refused and nothing is written.
- **Add to the spec** ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)): Writes `new_link_to_spec` and prints `draft: vg new-links draft "<from> -> <to>"` for the pair, plus a note when `rel` is empty. `vg new-links draft [pair]` prints, on stdout, a JSON array of `SpecBlock` with one `M` block per pair waiting for a spec change (only the given pair, in either direction, when one is named; a pair that is not waiting is refused). Each block has an empty `id`, title `<from> <rel> <to>` (empty while `rel` is empty, so bake writes it after `rel` is filled), and fields `from`, `rel`, `to`, `at` (the evidence file), and `by`: `사람 (vg new-links <date>: "<words>")`, or only the date for an answer without `words`. `rel` is filled only when exactly one relation definition name fits the two terms through the `M` block frame check; when it fits only reversed, `from` and `to` are swapped. vg writes no bake file and calls no bake command. Claude pipes the drafts into bake: `vg new-links draft | bake spec amend`, which adds the `M` blocks to the approved spec of the current task, records them, and imports the spec again. Once an imported `M` block has the pair, it is neither a new link nor waiting.
- **Reopen**: `vg new-links reopen "<from> -> <to>"` (either direction) writes an `undo` judgment for each answer in force of that pair, and it is asked again. A pair with no answer is refused and nothing is written.
- **Fingerprint**: `vg new-links`, the `stop` hook, `vg_review` `list`, `vg review open`, and `vg view` reuse the last links from `cache/new-links.json` when the fingerprint matches: the version of `vg`, `HEAD`, base commit, each changed file's name, size and modified time, each intent file's size and modified time, the concept map's size and modified time, and the size of `judgments.jsonl`. Only the first three write the file, and only they show numbers. The viewer lists links without numbers and settles a button by its pair, so it never changes the list the conversation answers. `vg verify` and `vg diff` always compute again and do not write `cache/new-links.json`.
- **Unmapped answers**: An answered pair whose concept has neither a line of the concept map nor an `at` place, and is no file of the project, is listed as `Settled link not in the concept map` instead of hidden or waiting. Renaming a concept therefore brings its links back as new.

### Trace (what the record branch keeps)

Records each spec item Convergence on the record branch with its evidence line and commit ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)). Needs only `vg` and `git`; calls no model and runs no tests.

- **Link**: `TraceLink` (`vg:TraceLink`): `vg:traces` (Intent item), `vg:place` (verbatim `at` or concept place), `vg:inFile`, `vg:evidenceLine`, `vg:atCommit` (40-hex hash). Key is item + place + file; IRI `urn:vg:trace:<spec-id>-<block-id>-<key hash>`. One file per spec, sorted, in `# vg:begin`/`# vg:end` blocks; no file when a spec has no links; byte-identical for the same history and intent.
- **Evidence line**: `IntentFinding.line` (trimmed definition, first test, or import line; empty for a bare file). Printed evidence is unchanged. Convergence without a line is not recorded and is counted as "without an evidence line". Concept map lines and non-Convergence verdicts are never recorded.
- **Recording** (`vg-cli` `trace.rs`, `trace_git.rs`): Checks every new first-parent commit of the record branch, oldest first, with the `vg verify` checks (no test report), reading code via `git ls-tree -r` and one `git cat-file --batch` process asked by blob id (each blob once per run). Team mode reads intent and concept map from the commit and starts at the first intent commit; solo mode reads them from the working folder and starts at the tip of its first run. Same line keeps its first commit; a new line replaces line and commit; a later non-Convergence leaves the link.
- **Restart**: `cache/trace-tip` holds commit, branch, and mode. Missing cache, non-ancestor tip, other branch, other mode, or an unreadable trace file rebuilds from the start. Shallow clones record nothing.
- **Shape** (`TRACE_SHAPES` in `vg-model`, checked by `vg-verify` `check_trace_shape`/`find_broken_links` via `RuleChecker`): exactly one of each field, non-empty strings, item IRI under `urn:vg:intent:`, 40-hex commit. Links that break it are dropped before writing and printed (`dropped ...`); a spec whose links still break it is not written. `vg verify` and `vg doctor` check every trace file.
- **Writing** (`vg-store`): whole files under `.vg/.lock`, atomic rename. Team mode adds `ontology/trace/` to `.vg/.gitignore` if missing. `cache/trace-tip` is written only after the trace files.
- **Status**: `cache/trace-lock` (one recorder at a time; a second ends at once). `cache/trace-status` holds `running` (process id), `done`, or `failed` with last commit, commit count, and error. `running` whose process is gone reads as `failed`.
- **Link states** (`vg-verify` `judge_trace_links`; [0074](docs/decisions/0074-trace-drift-and-long-memory.md)): judged against the working folder by `vg verify`, `vg doctor`, `vg trace show`, and `vg trace places`; nothing writes the trace. Decided in this order:
  1. Spec's intent file is broken → `Unchecked`.
  2. Item + place not promised by the Intent layer (replaced item, removed item, changed `at`/relation/title) → `Past`. Promised places come from the same code as the check findings (`list_promised_places`).
  3. File is absolute or has `..`, or the link's commit is not an ancestor of `HEAD` (`git merge-base --is-ancestor`, once per commit, or one `git rev-list HEAD` when the links name more than 32 commits; skipped without git) → `Unchecked`.
  4. A trimmed line of the file equals the evidence line → `Alive`; else (missing, unreadable, or no such line) → `Drift`.
  5. A `Drift` link whose item + place has an `Alive` link in another file → `Past` (evidence moved).
  Only line text is compared: no model, no code reader, no tests. Drift is a warning only and never removes a link.

## Lookup

Used by `vg_lookup` and the `prompt` hook (file-only, no model).

- **Matching**: Case-insensitive; `-`, `_`, and space fold identically. Longest match first, non-overlapping (`"vg rules retire"` does not also match `vg`).
- **Results**: Direct facts (1-hop) → 2-hop facts → triple-less facts mentioning a term (longer-matched terms first; replaced facts excluded), plus related rules and Vault pages (most links first; excludes `retired`, `superseded`, `deprecated`, `archived`, `rejected`, `draft`).
- **Noise guard** ([0049](docs/decisions/0049-a-prompt-must-name-a-term-clearly.md)): The `prompt` hook omits facts and Vault pages when a prompt matches only one term via a single lowercase English word (rules still print).

## Viewer

- **`vg view`**: Writes standalone `cache/graph.html` (no server/network) showing graph, terms, facts+evidence, held facts+reasons, frame, and new links.
- **`vg review open`**: Serves editable viewer on `127.0.0.1` (stops on Enter or 30 min idle; requires random URL token and local `Host` header). Edits write immediately to originals and `judgments.jsonl` ([0042](docs/decisions/0042-viewer-is-built.md)).
  - **Term/fact edits**: Change/propose kind, rename, merge, reject terms; confirm, reject, edit, add, replace facts.
  - **Frame edits (`틀` tab)**: Rename, describe, remove kinds or relation definitions. Renaming a kind updates its terms, relation definitions, and proposals; removing a kind untypes its terms and drops its relation definitions; renaming a relation definition renames it in all matching facts (including held). Removed frame items are not re-proposed by builds.
  - **Undo (`보정 기록`)** ([0059](docs/decisions/0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md)): Last 30 corrections stored in `cache/review.json`. Any entry can be reverted by restoring its pre-snapshot and replaying later corrections (aborts cleanly if replay fails; works across sessions unless originals changed externally).
  - **New links (`새 연결` tab)** ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)): Shows the list without numbers in its three groups (`틀에 없음`, `틀 확인 못 함`, `틀에 있음`), each with a heading row per `from` concept, with file, evidence line, and reason, then `스펙 수정 대기`, `구현 세부로 정해 숨긴 쌍` (every pair answered as detail), and `개념 지도에 없는 정한 쌍`. Each line has `스펙에 추가` and `구현 세부` (`POST /new-links` with the pair, refused with 409 when the pair is not a new link to settle now; the list the conversation answers is not touched); waiting and hidden pairs have `되돌리기` (`POST /new-links/reopen`). Answers are written `by` viewer with `words` `vg review open`. `M` block drafts of this server run show in `스펙에 더할 초안` as the JSON of `vg new-links draft "<pair>"`, with a copy button. `vg view` shows the same tab without buttons.
- Assets live in `crates/vg-cli/viewer/` (compiled into the binary; UI text is Korean).

## Verify (layer 5)

Read-only tool-call validation pipeline:

1. **Match action**: Match `actions.ttl` by tool name and regex on the target input field. Every match is judged independently; Bash `command` collapses whitespace runs and line continuations ([0063](docs/decisions/0063-every-command-of-a-line-is-judged.md)), matches only at command start unless `anywhere` ([0027](docs/decisions/0027-match-where-a-command-starts.md)), and ignores matches covered by an action exception (anchored at match start, bounded by `;`, `&`, `|` for commands; [0062](docs/decisions/0062-a-rule-has-exceptions.md)). No match → `Allow`.
2. **Build node**: Create one call node with named regex groups as properties (stripping surrounding quotes and trailing shell punctuation).
3. **Validate SHACL**: Check node against targeting shapes in `rules.ttl` via `RuleChecker`.
4. **Verdict**: Violation → `Deny` (statement, quote, source, alternative); else `Allow`.

- **Lazy loading** ([0034](docs/decisions/0034-a-check-reads-only-what-the-call-needs.md)): Always reads `actions.ttl`; compiles a regex only if its literal prefix appears in input; reads `rules.ttl` only on action match (parsing only matched blocks). Skips `terms.ttl`, `facts.ttl`, and inferred facts unless `rules.ttl` contains unmarked hand-written SHACL shapes (which trigger full-graph validation).
- **Error handling**: Invalid action regexes are skipped so other rules keep running; potentially matching calls report a failed check rather than silent `Allow`.
- **Scope**: Only defined actions are checked; actions without rules pass.

## Configuration

`.vg/config.toml` is committed and optional (every key has a default). Keys in `[frame]`, `[vault_pages]`, and `[hooks]` are documented in their sections above.

| Key | Default | Controls |
| --- | --- | --- |
| `model.base_url` | `http://127.0.0.1:10240` | Local model server URL |
| `model.chat_model`, `model.embed_model` | Qwen2.5 14B 4-bit, bge-m3 (MLX) | Generative and embedding models |
| `model.timeout_secs` | `600` | Per-request model timeout |
| `models.dir` | `~/llm/models` | Model folder passed as `HF_HUB_CACHE` |
| `models.server_command`, `models.server_args` | `mlx-omni-server`, `--port 10240` | Server launched by `vg models start` |
| `build.chunk_max_chars`, `build.chunk_min_chars` | `1500`, `300` | Chunk size bounds |
| `build.chunk_threshold` | `0.45` | Similarity threshold to start a new chunk |
| `build.merge_threshold` | `0.86` | Embedding similarity threshold to merge terms |
| `build.ask_for_missed` | `false` | Second LLM pass for missed terms/relations |
| `trace.branch` | unset (first of `origin/HEAD`, `origin/main`, `origin/master`, `main`, `master`) | Record branch for the trace and step-4 links; written by `vg setup --branch` ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)) |

Environment variables: `VG_NO_UPDATE_CHECK=1` disables release checks in `vg doctor`; `VG_RELEASES_URL` overrides the release check URL.

## Surface (layer 6)

Single binary `vg`; all commands accept `--project <folder>`. Installed via install script or `cargo xtask install` ([0023](docs/decisions/0023-engine-takes-the-name-vg.md), [0033](docs/decisions/0033-release-tags-and-install-script.md)).

### CLI commands

| Command | Does |
| --- | --- |
| `vg setup [--absolute] [--codex] [--cursor] [--branch <name>]` | Creates `.vg/ontology` and connects hooks/MCP (idempotent; preserves existing settings; aborts on invalid JSON). Writes `[trace] branch`: `--branch`, else keeps the set branch, else the first existing default ref, and prints it (or how to set one if none exists). Team mode writes `.claude/settings.json` + `.mcp.json`; solo mode writes `.claude/settings.local.json` + `claude mcp add --scope local` (prints commands if `claude` missing; warns if team hooks also exist). Works in subfolders by the same mode. `--codex` writes `.codex/hooks.json` + `.codex/config.toml` ([0056](docs/decisions/0056-setup-can-also-connect-codex.md)); `--cursor` writes 5 hooks to `.cursor/hooks.json` + `.cursor/mcp.json` ([0057](docs/decisions/0057-setup-can-also-connect-cursor.md)). Writes no ignore files in `.claude/`, `.codex/`, `.cursor/` ([0066](docs/decisions/0066-solo-mode-and-team-mode.md)). |
| `vg doctor` | Diagnoses binary, ontology, merge leftovers, rule self-tests, orphaned quotes, single-term fact sentences, stale term names, untyped terms, review queue, hooks/MCP placement, duplicate hooks, broken trace files (fail), Drift trace links (one warning: count, first 3, "The links stay"), record branch and no git (warn), trace status (warn when failed), model server, and newer releases; prints fixes. |
| `vg verify [--base <rev>] [--test-report <file>]` | Runs ontology checks from `vg doctor`, `vg diff` summary, Intent layer code verification, the trace shape check (`Broken trace` lines), and the Trace section (Drift lines and `Trace layer:` summary, warning only). Exits 1 on any failure. When nothing failed and no code outside `.vg/` changed, writes `HEAD` to `cache/verified-commit`. |
| `vg diff [--base <rev>]` | Markdown summary of added/changed/retired rules (with examples) and facts (max 20 per list, with sentence and doc), then `### New links outside the specs (<n>)` grouped by the frame and by `From <concept>`, with waiting and hidden counts (omitted when all are 0; `Not checked: <reason>` without a base). Base defaults to branch point from main. `vg verify` prints the summary without the new-link part. |
| `vg new-links` | Shows the numbered new-link list and remembers it in `cache/new-links.json` ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)). |
| `vg new-links settle [--spec <n,..>] [--detail <n,..>]` | Answers numbers of the last shown list `by` terminal. `rest` on one of the two flags takes every number not named; numbers not named otherwise stay for later. For each number added to the spec, prints the `vg new-links draft` command for its pair. |
| `vg new-links draft ["<from> -> <to>"]` | Prints the `M` block drafts of the pairs waiting for a spec change as a JSON array of `SpecBlock`, for `vg new-links draft \| bake spec amend` ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)). |
| `vg new-links reopen "<from> -> <to>"` | Takes back the answer for a pair (either direction) with `undo` judgments. |
| `vg init` | Creates `.vg/ontology`, `config.toml`, and mode-appropriate `.vg/.gitignore`. |
| `vg trace record [--background]` | Records new first-parent commits of the record branch into `ontology/trace/`; prints notices, then `recorded <n> commits of <branch>: <n> links changed, <n> without an evidence line`. Exits 1 with the reason when there is no record branch, the clone is shallow, `cache/trace-lock` is held, or writing fails. `--background` prints nothing and only updates `cache/trace-status` (run by `session-start`). |
| `vg trace status` | Prints `trace record: <running\|done\|failed>, last commit <hash>, <n> commits recorded[, error: ...]`, or `not recorded yet`. |
| `vg trace show <file\|spec-id:block-id>` | Prints the trace links of a file, or of a spec item followed by the links of every item it replaced (through `supersedes`, each item once), as `<Alive\|Drift\|Past\|Unchecked>\t<spec-id>:<block-id>\t<file>\t<recorded line> (commit <7 chars>)`. A replaced item first gets `<item> is replaced by <item>`. Without links prints `no trace links for <argument>` and exits 0. Reads only. |
| `vg why <file>[:<line>]` | Prints the invariants, decisions and design relations of a file from the path table, each with `by`, the spec file and the items it replaced ([0075](docs/decisions/0075-intent-reaches-the-file.md)). With a line: the definitions around it, the commit of `git blame`, then the relations whose `at` names one of them and the items of a spec with a trace link on that commit, then the rest. Only reads; `No approved spec item is tied to <path>` and exit 0 when there is none. |
| `vg trace places [--json]` | Prints `<concept>\t<place>\t<spec-id>:<block-id>\t<recorded line>` for every `Alive` link, sorted by concept then place; the place is the link's `file#Symbol` place or its file; files no concept owns come last under `unmapped`. `--json` prints the same rows as an array of `concept`, `place`, `item`, `evidence_line`. Reads only. |
| `vg intent check\|import <file\|->` | Validates bake spec JSON against frame; `import` writes `ontology/intent/<spec-id>.ttl` ([0067](docs/decisions/0067-intent-layer-from-a-bake-spec.md)). |
| `vg share` | Migrates solo → team: updates `.vg/.gitignore`, moves hooks/MCP to team files, lists files to commit (does not commit; requires git; idempotent). |
| `vg build <paths> [--force]` | Extracts terms, facts, and rule proposals from docs/folders, then proposes frame and syncs Vaults. |
| `vg review [list]\|test\|edit\|approve\|reject` | Manages review queue; `approve --all [--except N] [--choose N=<kind>\|N=term:<term>\|N=new:<kind>]` decides the batch of kinds, relation definitions, and concept lines. |
| `vg review unbind <concept>` | Takes back a concept binding: removes the alias or the term made for the concept, and writes an `undo` judgment. |
| `vg review open [--port] [--no-browser]` | Opens editable browser viewer. |
| `vg view [--out] [--open]` | Generates standalone HTML viewer. |
| `vg facts [list]\|held\|retire\|replace <old> --with <new>` | Lists published/held facts, retires a fact, or marks replacement. |
| `vg facts conflicts\|keep-both` | Lists conflicting answers or marks both as valid. |
| `vg frame [show]\|propose` | Shows or proposes kinds and relation definitions. |
| `vg vault add\|remove\|list\|sync` | Manages linked Vault folders and syncs pages. |
| `vg rules [list]\|test\|edit\|retire` | Lists, tests, edits (self-tested), or retires published rules. |
| `vg check --tool <name> --input <JSON>` | Evaluates one tool call and prints verdict. |
| `vg models start` | Starts configured model server with `HF_HUB_CACHE`. |
| `vg hook session-start\|prompt\|pre-tool\|stop` | Claude Code hooks. |
| `vg hook <kind> --cursor` (+ `post-tool`) | Cursor hooks (JSON I/O; emits facts and the one-time trace notice in `post-tool` since Cursor's prompt hook cannot inject text). |
| `vg mcp` | Stdio MCP server. |
| `vg install [--bin-dir]` | Hidden. Installs binary to `~/.local/bin/vg` (renames non-engine `vg` to `vg-py`). |

`vg setup` writes hook commands that invoke `vg` from `PATH` and no-op if missing, keeping team settings portable ([0028](docs/decisions/0028-shared-settings-run-vg-from-path.md)); existing `vg` hooks are replaced rather than duplicated.

### Hooks

All hooks read JSON from stdin and emit nothing unless relevant ([0030](docs/decisions/0030-quiet-by-default.md)).

| Hook | Does | Emits |
| --- | --- | --- |
| `session-start` | Prunes prompt logs >30 days old, loads ontology (surfacing broken files), reads changed Vault pages (no model), updates `cache/intent-links`, rebuilds stale `cache/file-index` and `cache/intent-places` ([0065](docs/decisions/0065-file-hook-reads-a-path-index.md), [0068](docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md)). Reads the record branch tip with `git rev-parse`; if it differs from `cache/trace-tip` and no recorder runs, starts `vg trace record --background` as a detached process (own process group, no stdio) and returns without waiting ([0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)). | Nothing, or install notice if `vg` missing from `PATH`. |
| `prompt` | Records prompt in `sessions/`; runs Lookup on prompt text. | Once after a trace recording ends: done (commit count) or failed (error) notice, marked `told` in `cache/trace-status`. If terms matched: rules, 1–2 hop facts (sentence truncated to 120 chars + doc name), and Vault pages. Max 5 each, 1200 chars total. |
| `pre-tool` | Runs Verify and logs verdict (honoring and consuming `allow-once`). On file read/write, checks `cache/file-index` (marks group told before parsing originals; rebuilds if stale/missing; [0053](docs/decisions/0053-facts-about-a-file-arrive-when-it-is-changed.md), [0065](docs/decisions/0065-file-hook-reads-a-path-index.md)) and `cache/intent-places`. | On violation: `permissionDecision: "deny"` with rule, source, alternative. On matching file: rules/facts/Vault pages (once per session per term group) and Intent items (kind, id, spec id, title, and the recorded line of a trace link; once per session per item) as `additionalContext` without a permission decision. On an allowed call: the one-time trace notice, if one is waiting, before them. |
| `stop` | Reads last prompt, call log, pending proposals, batch concept lines, and new links. New links are read only at the verified commit: `cache/verified-commit` equals `HEAD` and no code outside `.vg/` changed ([0073](docs/decisions/0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md)); a missing or unreadable record means not verified and is no error. They are skipped once shown this session and reuse the fingerprinted links in `cache/new-links.json`. | If last prompt looks like an unrecorded fact/convention correction (and no `vg` tool ran since): `decision: "block"` prompting `vg_state` (once/prompt, max 3/session; [0055](docs/decisions/0055-a-statement-claude-did-not-record-is-brought-up-once.md)). Else one `decision: "block"` with, once/session each, the batch review list (also when only concept lines wait, with how to answer them) + up to 5 other proposals, and the numbered new-link list asking Claude to get one sentence from the user and pass it to `vg_review` `settle_new_links` ([0072](docs/decisions/0072-new-links-are-settled-by-a-human-sentence.md)). The session marker `.new-links` is set only when the list is shown and has numbers, so a Stop before `vg verify` passes does not stop a later Stop in the same session from showing it. If new links fail while proposals exist, the proposals still go out with a one-time note. |

**Fail-open invariant** ([0026](docs/decisions/0026-hooks-fail-open-and-say-so.md)): Internal errors, corrupt Turtle, or newer format versions exit 0, deny nothing, and warn once per session to run `vg doctor`. Log write failure never downgrades a `Deny`.

### MCP tools

| Tool | Does |
| --- | --- |
| `vg_lookup` | Runs Lookup on text: returns matching terms, rules, 1–2 hop facts, and Vault pages. |
| `vg_state` | Publishes user-stated fact/rule (with examples and alternative) if quote is in `sessions/`; else queues in `proposed/`. Reminds Claude that teammates receive rules via PR. |
| `vg_review` | Lists, tests, edits, approves, or rejects proposals. Rule approval requires user confirmation dialog ([0021](docs/decisions/0021-approval-in-conversation.md)). `approve_batch` decides batch list via user's own words; its `choose` takes `<number>=term:<term>` or `<number>=new:<kind>` for a concept line, and the words are kept in the `bind_concept` judgment. `propose_kind` adds a user-named kind. `list` also shows the numbered new-link list and remembers it; `settle_new_links` takes `words`, `to_spec`, and `detail` numbers and writes answers `by` conversation only if `words` are in the user's latest prompt recorded after the list was shown (same check as `approve_batch`). Numbers in neither list stay for later. |
| `vg_rule` | Lists/tests published rules, adds an exception (`fix`), or grants one-time bypass (`allow_once`). Both `fix` and `allow_once` require user confirmation dialog. |

Confirmation dialogs use MCP elicitation (Claude cannot answer them). Server caps MCP protocol at `2025-11-25` (required for server-initiated requests); clients without elicitation receive a refusal naming the equivalent CLI command.

## Replaceable parts

All external boundaries sit behind traits so tests inject fakes.

| Trait | Crate | Default implementation |
| --- | --- | --- |
| `ChatModel` | `vg-build` | `HttpChatModel`: OpenAI-compatible chat with JSON schema |
| `Embedder` | `vg-build` | `HttpEmbedder`: embeddings endpoint on same server |
| `TermMerger` | `vg-build` | `EmbeddingMerger`: embedding similarity (excluding code-like names) |
| `Reasoner` | `vg-reason` | `OwlRlReasoner`: wraps `reasonable` |
| `RuleChecker` | `vg-verify` | `ShaclChecker`: wraps `rudof` SHACL crate |
| `CodeReader` | `vg-verify` | `AstGrepReader`: tree-sitter AST extraction via `ast-grep` |
| `RuleTester` | `vg-build` | `GateTester` (`vg-cli`): invokes `vg_verify::is_blocking` |

## Names

One concept, one name across code, files, CLI, viewer, and docs.

| Word | In code | Storage | Meaning (Viewer label) |
| --- | --- | --- | --- |
| term | `Term`, `TermId`, `StoredTerm` | `ontology/terms.ttl` | Named project concept (`용어`) |
| kind | `Kind`, `KindId` | `ontology/frame.ttl` | Term category with one-sentence description (`종류`) |
| relation definition | `RelationDefinition` | `ontology/frame.ttl` | Relation name with source and target kinds (`관계 정의`) |
| frame | `Ontology::{kinds, relation_definitions}` | `ontology/frame.ttl` | Kinds and relation definitions together (`틀`) |
| fact | `Fact`, `Triple` | `ontology/facts.ttl` | Triple or statement with evidence (`사실`) |
| held fact | `HeldFact` | `ontology/held/` | Fact failing frame or two-term sentence check, with reason (`보관된 사실`) |
| evidence | `Evidence` | inside each item | Quoted sentence and source (`근거 문장`) |
| rule | `Rule`, `StoredRule`, `ActionDefinition` | `ontology/rules.ttl`, `actions.ttl` | Only item that blocks tool calls |
| proposal | `Proposal`, `ProposalItem` | `ontology/proposed/` | Pending human review item |
| batch | `BatchEntry`, `list_batch_entries`, `answer_batch`, `approve_batch` (MCP action) | `cache/batch.json` | Numbered list of proposals and concept lines decided in one answer |
| concept binding | `Correction::BindConcept`, `ConceptTarget`, `UnboundConcept` | `terms.ttl` (alias or new term), `judgments.jsonl` (`bind_concept`, `concept_rejected`) | A concept of the concept map made a name of a term (`개념 묶음`) |
| new link | `NewLink`, `NewLinkReview`, `new-links` (CLI) | `cache/new-links.json` | Cross-concept code arrow (import or string path) added on the branch that no approved `M` block has (`새 연결`). Not `links`, which is spec item → file |
| new-link answer | `NewLinkAnswer`, `SettledLinks` | `judgments.jsonl` (`new_link_detail`, `new_link_to_spec`) | Implementation detail (`구현 세부`) or add to the spec (`스펙에 추가`); the latter waits (`스펙 수정 대기`) |
| judgment | `Judgment` | `ontology/judgments.jsonl` | Human decision record |
| correction | `Correction` | recorded as judgments | Viewer edit |
| Vault page | `VaultPage` | `cache/vault.json` | Cached page from linked Vault |
| trace link | `TraceLink` | `ontology/trace/` | Spec item kept by a record-branch commit, with evidence line and commit |
| record branch | `TraceConfig::branch`, `RecordBranch` | `config.toml` `[trace] branch` | Branch whose first-parent commits are recorded |

### Naming rules (`crates/`, `xtask/`, viewer)

- Names replace comments; if a name is unclear, split or rename.
- No empty suffixes (`Manager`, `Helper`, `Util`, `Data`, `Info`) or abbreviations (`cfg`, `ctx`, `Def`). Enforced by `cargo xtask names` in CI.
- Functions start with a verb (`read_config`, `list_proposals`, `find_term`, `write_fact`), including constructors/conversions/getters (`Store::make`, `TermId::parse_iri`, `Published::wrap_original`, `Store::locate_root`). Boolean functions start with `is_` or `has_`. Exceptions: fixed trait methods (`default`, `fmt`, `from`, `json_schema`), `main`, tests (named as the sentence they prove), and published MCP tool names (`vg_lookup`, `vg_review`, `vg_rule`, `vg_state`).
- One responsibility per function; make invalid states unrepresentable; delete dead code.
- Turtle vocabulary uses `vg:Term` (`urn:vg:term:`) and `vg:RelationDefinition`. Legacy `vg:Concept` files are rejected and flagged by `vg doctor` and `vg verify`.

## Code rules

- **Errors**: Library crates use `thiserror`; `anyhow` is restricted to `vg-cli` and `xtask`.
- **Safety & panics**: `unsafe` is forbidden. Library crates contain no `unwrap`, `expect`, or `panic!` (clippy-enforced; tests exempt).
- **No comments** ([0035](docs/decisions/0035-code-carries-no-comments.md)): Zero line, block, or doc comments (`///`, `//!`) in `crates/`, `xtask/`, tests, or viewer JS/CSS/HTML (`vendor/` exempt). Program-read text uses attributes (`#[arg(help = "...")]`, `#[schemars(description = "...")]`). Enforced by `cargo xtask ci`.
- **Workspace lints & licenses**: Lints live in workspace `Cargo.toml` and are inherited by all crates. `cargo deny check` forbids LGPL/GPL/AGPL-only dependencies.
- **Tasks (`cargo xtask`)**:
  - `cargo xtask ci`: comment check, name check, fmt, clippy, tests, the self-check, `cargo deny`, and schema freshness check. The self-check runs the built `vg verify` on this repository, whose `.vg/config.toml` and intent files are committed, and fails on a failed check; `Unchecked` and Drift do not fail it; without `.vg` it prints `self-check skipped: ...` ([0075](docs/decisions/0075-intent-reaches-the-file.md)).
  - `cargo xtask measure`: benchmarks check latency and file-open hook with 10,000 memories, 10,000 spec items, and 5,000 trace links (unmatched, first told with no line added for a recorded line that is still in the file, already told; [0074](docs/decisions/0074-trace-drift-and-long-memory.md)), and the whole `session-start` hook with one intent item (tip unchanged, tip moved; [0071](docs/decisions/0071-trace-layer-on-the-configured-branch.md)); fails if check > 300 ms, file median > 10 ms, or session-start median > 50 ms. A third session-start case (a real new commit, so step-4 links are read again) is printed only.
  - `cargo xtask schema`: regenerates `docs/schema/graph.schema.json` and `rules.schema.json`.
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

- Separate GLiNER-Relex term-merging process; `TermMerger` currently uses embeddings ([0014](docs/decisions/0014-decision-model-process.md)).
- Parent term judgment ([0013](docs/decisions/0013-parent-concept-staged.md)).
- Answer checking in the `stop` hook (undefined terms or out-of-range values in Claude's output).
- Partial rule checking when `actions.ttl` or `rules.ttl` is corrupt (broken `terms.ttl`/`facts.ttl` already do not block tool checks; `session-start` still reports them).
- Disk cache for the query copy ([0019](docs/decisions/0019-query-copy-in-memory.md)); only `prompt` hook and MCP tools would benefit now.
- Linux, Windows, Intel Mac builds, and Homebrew package (current release targets Apple Silicon Mac only).
- First published `engine-v*` release tag (`engine/Cargo.toml` is `0.1.0`; install line works once tagged).
- Shell AST parsing; rules match text with regexes ([0027](docs/decisions/0027-match-where-a-command-starts.md)).
- Automatic repair of merge-corrupted rule blocks (`vg doctor` reports them for manual repair).
- Shared `allow-once` log (currently personal).
- Verified live sessions with Codex CLI or Cursor (`vg setup --codex|--cursor` follow docs; unchecked by `vg doctor`).
- Loading hooks when starting Claude Code in a subfolder without local settings (workaround: run `vg setup` in subfolder).
- Empirically tuned thresholds for kind clustering, kind judgment, and Vault implicit links (defaults are from one project/model).
- bake calling `vg trace places` when it writes a spec ([backlog 0021](docs/backlogs/0021-bake-specifier-calls-vg-trace-places.md)).
- bake exporting `work` from task files and passing the test report to `vg verify` ([backlog 0022](docs/backlogs/0022-bake-exports-work-and-passes-the-test-report.md)).
- What decisions 0075 and 0076 left open: a release, work records only of verified commits, relations kept by a method call ([backlog 0023](docs/backlogs/0023-what-intent-reach-left-open.md)).
- Fuzzy matching of Intent design relations to similar term names (currently reported `unchecked`).
- Following re-exports past one file, imports made by macros, method calls and dynamic calls in `vg verify`. (The concept map `.vg/ontology/concepts` is written by hand; generating it was decided against.)
- Extracting facts from Vault pages (decided against, not postponed; [0044](docs/decisions/0044-vault-pages-are-nodes-in-the-cache.md)).
