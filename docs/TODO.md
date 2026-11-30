# Vault Graph TODO

This file is the single backlog for deferred work, scale-up candidates, and
future adapter directions. Keep `docs/SPEC.md` focused on the active product
contract. Promote an item from this file into a focused SPEC or implementation
plan before changing code.

## Operating Rules

- Vault remains the durable source of truth.
- Vault Graph TODOs must preserve rebuildable, local-first behavior. Indexes stay
  derived data.
- Vault Graph never creates, edits, renames, or deletes Vault files directly.
  The only Vault write is `remember` running the Vault tool's publish-draft.
  Vault Graph never writes to `raw/`.
- Do not add default hosted services or hidden write paths.
- Keep future adapters behind existing deep module interfaces when possible.
- Every accepted TODO needs tests proving Vault is unchanged on every path
  other than `remember`, plus multi-vault identity, stale-state handling, and
  explicit warnings before implementation.

## Active Roadmap: Local-Graph

See [`docs/SPEC.md`](SPEC.md) §9 for the summary and
[spec 2026-10-29-local-graph-memory-layer](specs/2026-10-29-local-graph-memory-layer/spec.md)
for full contracts and acceptance criteria.

The former Software Invariant Engine roadmap (VS-1 to VS-6) is archived in
git history as `docs/archive/SPEC-v5.0.md` (commit `9ddce0c`) and will not be implemented.

### First Pass (1차)

- [ ] **1차-0:** Archive SPEC v5.0, write the Local-Graph SPEC, align boundary
  documents on one write rule
- [ ] **Prerequisites:** modularization remediation 1 and 5 before 1차-2,
  remediation 6 before 1차-3, the rest in parallel or after the first pass
- [ ] **1차-1:** Search parity baseline (measurement 1) before changes
- [ ] **1차-2:** Read `vault-map.json` version 2 (decision 9)
- [ ] **1차-3:** Session-start recall `vg hook session-start` (decision 10)
- [ ] **1차-4:** MCP `remember` through Vault publish-draft (decision 8) and
  README update
- [ ] **1차-5:** Korean particle stripping in a separate keyword index column
- [ ] **1차-6:** Re-run measurement 1 and record the result

### Later Passes (n차)

Promote each item to its own spec before starting.

- [ ] **n차-1:** Exclude superseded claims from default results and recall,
  weight recent memory (needs 의존4, 의존5)
- [ ] **n차-2:** Interpret memory frontmatter and add `get_profile` (needs 의존5)
- [ ] **n차-3:** Code and memory in one query, MCP `explain_symbol`, decide on
  code chunk indexing (needs first pass)
- [x] **n차-4:** The default embedding model is `arctic-m`, chosen from a
  measurement on the user's own Vaults against `e5-small` and `e5-base`
  (DECISIONS 2026-11-12)
- [ ] **n차-5:** Replace polling watch with file change events (`watchfiles`)
- [ ] **n차-6:** Classify `raw/sessions/<agent>/` by source and search them in
  evidence mode (needs 의존2)
- [ ] **n차-7:** Replace `project-bindings.json` and own Vault registration with
  `vault-map.json` reading (needs 1차-2)
- [ ] **n차-8:** MCP `recall` tool and question-based recall (needs 1차-3)
- [ ] **n차-9:** Re-measure measurement 1 condition B with real collector
  output (needs 의존2)
- [ ] **n차-10:** Read-only `vg memory review` over usage records (needs 1차-3
  and two weeks of usage records)
- [ ] **n차-11:** UserPromptSubmit recall from the first prompt (needs
  measurement 1 and an extended 의존1). Moved to 4d in
  [Memory Intent Redesign](#memory-intent-redesign-spec-2026-11-25).
- [ ] **n차-12:** Count `m:` ID mentions in `raw/sessions/` to improve usage
  counts (needs 의존2)

### Vault And vault-builder Dependencies (Not Implemented In Vault Graph)

Vault Graph does not build these. The owner implements them.

| Code | Dependency | Owner | Status |
|---|---|---|---|
| 의존1 | SessionStart hook branches to `vg hook session-start`, falls back to `recall.sh` on a non-zero exit | vault-builder (user-scope hook) | Not implemented |
| 의존2 | Session collector and `raw/sessions/` (decision 5) | Vault tools, vault-builder template | Not implemented |
| 의존3 | Vault `AGENTS.md` rule 1 exception: collector may only add new files under `raw/sessions/` (decision 11) | Vault, vault-builder | Not implemented, sent as request 1 |
| 의존4 | Cleanup skill and automatic memory confirmation rule (decision 6) | Vault tools | Not implemented |
| 의존5 | Memory frontmatter schema `vault-memory/v1` with `pin` and `memory_kind` | vault-builder, shipped in Vault tools | Not implemented |
| 의존6 | Version marker for publish-draft command and draft format | Vault tools | Command exists, version marker not implemented |
| 의존7 | Keep `vault-map.json` version 2 format | vault-builder | Implemented |

vault-builder request document: vault-builder repository
`docs/superpowers/specs/2026-10-29-vault-graph-requests-ko.md` (not committed yet).

## Memory Intent Redesign (spec 2026-11-25)

Status: open. Each item below becomes its own spec before code changes, in
the order listed (spec D10). The directions and their draft acceptance
criteria are in
[spec 2026-11-25-memory-intent-layers](specs/2026-11-25-memory-intent-layers/spec.md)
§4.3. The failure and boundary behavior they must keep is in §6 (F6 to F9).

The spec names four memory layers: 기록 (record: sessions, imported auto
memory notes, external documents, and commits by reference, never changed
after writing), 관측 (observation: dated facts per exchange, not reviewed),
지식 (knowledge: confirmed wiki claims that can be superseded), and 현재 상태
(current state: computed at query time, not stored). Thresholds (concept
match strength, answerability ratio, the 200 token injection budget) are
measured in each implementation spec.

### 결정3 (decision 3): Fill The Observation Layer For Every Session

- [x] **3a:** Re-capture v1 session parts as v2 parts with exchange metadata.
  Done with `vg session migrate` (spec
  `docs/specs/2026-11-25-v1-session-recapture/`, PR #45). It re-captured 53 v1
  sessions across 5 Vaults. Every v1 part whose original transcript still
  exists is now covered by a v2 part. Two bake sessions have no original and
  stay v1. The v1 files themselves stay in the Vault (see 후속8).
- [ ] **3b:** `vg facts backfill` queues parts that have no facts file or whose
  `source_sha256` changed. It reuses the current worker, lock, and
  per-exchange cache. Draft: a second run adds no extraction calls, and after
  a run no v2 part is left without facts.
- [ ] **3c:** Fact contract v2. The vault-builder side is done
  (cutehackers/vault-builder#17, contract copied to
  [`contracts/vault-session-facts-v2.md`](contracts/vault-session-facts-v2.md)).
  Each file and commit anchor carries a repository id. The vault-graph side is
  open as 후속1 and 후속2. Original item: The LLM adds a kind (decision, change, problem,
  preference, question) and concept tags. Files and commits come from exchange
  metadata and regular expressions, not the LLM, and each commit is checked
  with `git cat-file`. Needs a vault-builder `attach-facts` change. Draft:
  unverified commits are not attached, and v1 attachments still read.
- [x] **3d:** Done (spec `docs/specs/2026-11-25-facts-extractor-auto/`, PR #44).
  The extractor drops every tool call line, arguments included, outside the
  user's turns. Original item: drop lines that hold only tool names (`Tools: Bash`) before
  building the extraction prompt. Draft: prompt bytes for the same part go
  down and the number of extracted facts does not.
- [x] **3e:** Done in the same spec and PR as 3d. The manual check A13 waits
  for the next install (후속4). Original item: extractor `auto` becomes the
  default. It uses llama-server when
  `127.0.0.1:8080` answers and claude otherwise. A person changes it with
  `vg facts on --extractor auto|llama-server|claude` or `configs/facts.json`.
  `vg facts status` shows the setting, the extractor it picks now, and the
  extractor and model of the last job. Session-start recall prints one
  extractor line (about 15 tokens, such as `facts: auto → claude`) every
  session, not only when it changes, so a stopped server does not go unnoticed
  (spec D19). `.facts.md` records `extractor` and `model`. With `auto`, each
  job checks the endpoint and uses claude when it does not answer. A job whose
  server stops midway fails, and the next job picks again. A fixed
  `llama-server` setting never falls back to claude and reports the failure
  (F6). Draft: status output changes when the server stops or starts, and the
  attached fields match the extractor actually used.

### 결정5 (decision 5): `explore_project` Without Registration

- [x] **결정5:** `explore_project` reads the git repository of cwd when no
  repository is registered. It only reads the repository. A `repository_id`
  still selects a registered repository. Outside a git repository it returns a
  "not a git repository" error instead of the registration hint, and prompt
  injection works from concepts alone (F9). Draft: with zero registered
  repositories, `explore_project` returns results from a cwd inside a git
  repository. Done in spec `docs/specs/2026-11-25-explore-project-cwd-git-2/`.
- [ ] **Follow-up:** the registered code scanner and registry validation walk
  the whole tree with `rglob` and stop on an untracked symlink that points
  outside the repository, such as `.venv/bin/python`, so `vg code index` fails
  on a normal Python checkout. List files through git, as the live reader does.
- [ ] **Follow-up:** `explore_project` on this repository spends 11.8 s on the
  first call and 6.7 s after that in the Vault context pack, while the live git
  read takes under 1 s. Make the Vault side of `explore_project` fast enough for
  a tool agents call first.

### 결정4 (decision 4): Code Anchors

- [ ] **4a:** An anchor is a repository-relative file path, a commit, and a
  symbol (only when the code index resolves it). Start with files.
- [ ] **4b:** Anchor sources: exchange metadata `files=` (absolute paths turned
  into paths relative to the git root), commits found in the text and
  verified, and anchors inherited from the exchanges a knowledge page cites.
- [ ] **4c:** Anchors are derived data in Graph Home (principle 2), rebuilt from
  Vault sources and git. Graph edges are concept to path, observation to path,
  claim to path, and supersedes.
- [ ] **4d:** Delivery is option A. On UserPromptSubmit, when the prompt matches
  a concept strongly, inject the current decisions and rules with their code
  paths, within 200 tokens, once per prompt. With no strong match, inject
  nothing. Never inject on each file read or edit. Add pull tools
  `memory_for_path` and `memory_for_concept`. Needs the vault-builder hook
  runner to handle UserPromptSubmit (an extended 의존1). This item replaces
  n차-11.
- [ ] **4e:** Freshness follows the code path lookup rule in spec §4.2. When
  `git log <commit>..HEAD -- <path>` is not empty, the claim gets "code
  changed, check again" and stays in the results. When the commit is not in
  the cwd repository, it gets "cannot check" (F8). Needs 결정5 first.
- Draft for 4a to 4e: a lookup by one path returns the observations from
  exchanges that changed that path and the knowledge that cites those
  observations. Deleting anchor data and indexing again gives the same
  result. A prompt that matches no concept gets empty injection output, and
  injection never exceeds 200 tokens.

### Follow-ups After The 2026-11-25 Merges

Work whose direction is already fixed. Each still gets its own spec before
code, except the manual check and the release steps.

- [x] **후속1:** Done in spec `docs/specs/2026-11-26-session-facts-v2-index/`
  (chunker version `session-facts-v2`, tags and anchors in keyword metadata).
  Original item: read `vault-session-facts/v2` attachments in the index. Today
  `indexing/ingestion/session_facts_chunker.py` reads only v1 and skips other
  versions with one warning, so a v2 attachment adds nothing to search. Keep
  the fact line chunk as in v1 and read the `kind`, `concepts`, `files`, and
  `commits` sub-lines (contract §3, §5). Must land before any v2 attachment is
  written.
- [x] **후속2:** Done (spec `docs/specs/2026-11-26-session-facts-v2-input-2/`). The
  worker sends kind and file and commit anchors, no concept tags yet, and resends
  `/1` when the Vault rejects `/2`. Original item: Send `vault-session-facts-input/2` from the fact worker. Files
  come from the exchange meta `files=`: find each file's git root, set `repo`
  by the contract rule (`origin` remote as `<host>/<owner>/<name>`, else the
  folder name), and make the path relative to that root. Commits come from the
  text and are kept only when `git cat-file -e <sha>^{commit}` succeeds in a
  repository of that exchange. Files outside git are left out. Kind and
  concept tags come from the extractor and depend on 결정필요1.
- [ ] **후속3:** 3b `vg facts backfill`, run once after 후속1, 후속2, 결정필요1,
  and the vault-builder release (후속5). On 2026-11-27 the user turned fact
  extraction off (`vg facts off`) so the installed v0.8.1 stops writing v1
  facts files that can never gain kind, anchors, or concepts. After the
  releases are installed, run `vg facts on`, then the backfill fills every
  part captured while extraction was off. Decided 2026-11-30: build 3b on its
  own branch before any release, so both repositories release once. The
  backfill re-extracts parts that have v1 facts files as v2, covers every
  linked Vault with llama-server, and runs in the early morning hours.
  The sgp-981-app concept proposals were reviewed on 2026-11-30 (11 concept
  pages accepted), so the dictionary is ready.
- [ ] **후속4:** Manual check A13 of spec
  `2026-11-25-facts-extractor-auto` after the next install: capture one
  session with llama-server stopped and one with it running, and compare
  `vg facts status` (`extractor_now`, `last_job`) with the new `.facts.md`
  `extractor`. The installed `vg` is still the release before `auto`.
- [ ] **후속5:** Release vault-builder with `attach-facts` v2 and update the
  installed Vaults, so the Vault command accepts input `/2`. Proposed
  versions (2026-11-30): vault-builder 5.2.0, vault-graph stays on 0.8.x
  (next 0.8.2) at the user's request. Confirm both before tagging.
- [ ] **후속6:** Symbol anchors (`anchors.symbols`, spec 4a) in a later contract
  version, once the code index resolves symbols.
- [ ] **후속7:** The 결정5 follow-ups above (`vg code index` stops on an
  untracked symlink, slow Vault side of `explore_project`).
- [ ] **후속8:** v1 session files stay in each Vault next to the v2 parts that
  cover them. Removing or archiving them needs a vault-builder command and
  결정필요5.

### Needs A Decision Before Its Spec

Each of these goes into its spec's `Open Decisions` with options and a
recommendation. None is decided yet.

- **결정필요1 (answered 2026-11-26, option 1B):** Built in spec
  `docs/specs/2026-11-27-concept-dictionary-facts/` (`vg concepts pilot`,
  `vg concepts propose`). Before the backfill (후속3), run the pilot on
  `sgp-981-app` and accept its concept proposals with `vg review`. Seeded dictionary with
  candidates. Seed concepts from the Vault's wiki titles and `aliases`, run a
  pilot extraction on 15 to 20 sessions, cluster the tags, and let a person
  certify them through `vg review`. In the backfill, each exchange gets the
  20 nearest concepts by embedding, and the model picks from them or proposes
  `new:` concepts that go to review. llama-server output is constrained by
  `json_schema`. The fact file keeps the model's own phrase, and the alias map
  stays in an editable dictionary. Earlier question: how the extractor names
  concepts. Free tags from the model
  produce `사실 계약`, `facts contract`, and `session-facts` for one idea. The
  choice is free tags normalized later by the concept dictionary, or a list
  of known concepts passed into the prompt. It decides what backfill writes,
  and backfill runs once.
- **결정필요2 (answered 2026-11-26):** Backfill targets the `sgp-981-app`
  Vault. When llama-server is down, start it and extract locally. On
  2026-11-26 that Vault had 131 v2 parts, 92 of them without facts (2,657 user
  turns). Earlier question: which extractor and Vaults backfill uses. On 2026-11-25, before 3a, 70
  of 79 parts in this project's Vault had no facts. 3a added more v2 parts. `auto` picks claude when llama-server is down, which spends the login
  quota. Local extraction took about 14 s per part.
- **결정필요3 (answered 2026-11-26, as recommended):** The vault-builder hook
  launcher registers UserPromptSubmit, like the three hooks it installs now.
  Concept match uses only title and alias text, with no embedding model, and
  the hook gives up after 0.3 s to start with. Prompts a person did not type
  (messages from other sessions, scheduled task firings) get no injection.
  Claude Code adds the hook's stdout as a system reminder the user does not
  see, and drops it when the hook times out (default 30 s). Earlier question:
  the vault-builder hook contract for UserPromptSubmit (4d), and
  the starting numbers for strong concept match and the 200 token budget.
- **결정필요4 (answered 2026-11-26, B first, then A):** Step B adds an
  answerability check to the current search: the share of the query's key
  words that match a known title or alias. Below the cut-off it returns "no
  such concept in this Vault" with the nearest concepts. Step A then adds the
  concept dictionary with a separate lookup per layer. A person certifies
  concepts through `vg review`, and certified aliases live in the `aliases` of
  wiki concept pages. The cut-off is measured in step B's spec. Earlier
  question: query design choices (spec §4.2): how a person certifies a new
  concept through `vg review`, where certified aliases live in the Vault, and
  the answerability cut-off.
- **결정필요5 (answered 2026-11-26):** Remove v1 files that nothing needs,
  otherwise move them to a separate archive folder. On 2026-11-26, 5 v1 parts
  were cited by wiki pages (3 in sgp-981-app, 2 in vault-graph) and 2 bake v1
  parts have no original transcript. Earlier question: whether covered v1
  session files leave the Vault. Vault keeps
  `raw/` unchanged after writing, so removing them needs an exception or an
  archive folder.

### Query Design (spec §4.2)

- [ ] **Query design:** concept dictionary, query interpretation,
  answerability check, lookup per layer, answer unit, fallback, and code path
  lookup. No LLM runs at query time. Each layer (current state, knowledge,
  observation, record) returns its own result list, never one merged ranking
  (spec I5). The concept dictionary, code anchors, and concept and path edges
  are rebuildable derived data in Graph Home. Concepts a person certified must
  also live in the Vault (page `aliases` and similar) so a rebuild gives the
  same result (spec I7). When the share of query words that match a concept is
  below the threshold, return "no such concept in this Vault" and the nearest
  concepts. When no concept matches at all, run the current hybrid search over
  the observation and record layers and label the results "concept not
  linked" (F7). This item comes last because its effect can only be measured
  once observations and anchors are filled.

## Deferred Product Candidates

### Browser UI Layer

Status: pruned from core contract per 2026-09-06 decision (`docs/SPEC.md` §9.2). Local CLI & stdio MCP are canonical.

Phase 7B and Phase 7C remain optional browser UI work over existing services.
The first UI should be a small local surface over HTTP JSON endpoints, not a new
retrieval engine, answer engine, memory store, index backend, or Vault
publication workflow.

Required direction:

- use existing application services only
- preserve Vault IDs, evidence links, warnings, revisions, and freshness
- keep `127.0.0.1` as the local default
- avoid hosted UI, auth, and remote sharing until a separate security design

### OKF-Compatible Projection

Status: deferred implementation candidate.

Vault Graph may later add OKF compatibility as a projection/export layer over
Vault-derived state. OKF must not replace Vault, become a second source of
truth, or introduce a writable knowledge core.

Required direction:

- consume Vault-derived Markdown/frontmatter and graph/search/context outputs
- export portable projection records with evidence references
- keep Vault Graph as consumer/compiler, not an OKF authoring system
- keep implementation behind an explicit spec and feature flag

## Indexing And Retrieval Scale-Up

### MacBook Local Acceleration Adapter

Status: future adapter.

The default remains `FastEmbedTextEmbeddings` on local CPU. A MacBook
acceleration path should be added as a `TextEmbeddings` adapter, not by changing
`VectorIndexer`, `VectorStore`, or Chroma behavior.

Candidate adapter names:

- `CoreMLTextEmbeddings` for ONNX Runtime CoreML Execution Provider
- `AppleAcceleratedTextEmbeddings` if the adapter may choose CoreML, MLX, or
  another Apple-local runtime

Required direction:

- implement `TextEmbeddings`
- return a complete `EmbeddingModelSpec`
- keep CPU FastEmbed as the default until benchmark and deterministic-output
  evidence exists
- package acceleration as an optional extra such as `vault-graph[apple-accel]`
- fail clearly if configured acceleration is unavailable; do not silently fall
  back to CPU
- treat runtime changes as model-spec changes unless tests prove vector
  equivalence
- keep model artifacts and compiled runtime caches outside registered Vault
  roots
- report runtime/provider/cache/active-acceleration status in `vg status`

Required validation:

- supported model operators on the selected Apple runtime
- CPU versus accelerated embedding dimension, normalization, and similarity
  drift on fixed multilingual samples
- first-run compile time, warm-run throughput, memory, and battery impact
- offline behavior after model and compiled cache are present
- read-only boundary tests
- regression tests proving acceleration failure does not corrupt metadata,
  vector manifests, or existing CPU vector projections

### Non-Markdown Document Reader Adapters

Status: future adapter.

The default indexing policy remains Markdown-only. Future non-Markdown support
must use read-only document reader adapters and must not convert, rewrite,
rename, delete, or create files inside a registered Vault root.

Recommended boundary:

```text
VaultLoader
  -> DocumentReaderRegistry
      -> MarkdownDocumentReader
      -> PlainTextDocumentReader
      -> PdfDocumentReader
      -> DocxDocumentReader
  -> DocumentNormalizer
  -> MetadataStore
  -> VectorIndexer
```

Required direction:

- start with `.txt` if a non-Markdown reader is needed
- add PDF only after source-location evidence can include page numbers and text
  offsets
- add DOCX only after heading and paragraph extraction is deterministic
- keep OCR, spreadsheets, slides, images, and audio as later optional adapters
- compute `raw_sha256` from source bytes
- return reader name, reader version, parser version, extraction warnings, and
  source locators
- keep extracted caches disposable and outside registered Vault roots
- keep optional dependencies explicit with clear status diagnostics
- enforce file-size, extraction-time, symlink, and path-escape limits

Required validation:

- unsupported files do not mutate Vault and do not break Markdown indexing
- stable hashes and deterministic chunk IDs
- reader-version or extraction-option changes stale affected records
- same relative path in different Vaults does not collide
- evidence resolution returns original Vault path and format-specific locator
- missing optional dependencies produce clear status output

### Markdown Chunking Strategy Migration

Status: first production slice implemented; future readers remain separate
adapters.

Current default: `document-block-window-v2` with retrieval policy
`parent-neighbor-v1`.

Delivered boundary:

```text
source bytes
  -> DocumentReaderRegistry
  -> structural blocks with section paths and source locators
  -> document-block-window-v2 leaf chunks
  -> metadata authority and keyword/vector projections
  -> parent-neighbor-v1 query-time context
```

The legacy `heading-section-v1` shape is no longer the default. The current
planner bounds leaf chunks, keeps raw evidence separate from contextual
embedding text, and stores generic section paths and format-neutral locators.
`MarkdownDocumentReader` is enabled first; it remains the only default reader
until each optional adapter has independent dependency, locator, and recovery
tests.

The current implementation:

- parses structural Markdown blocks
- groups adjacent blocks within a deterministic token budget
- preserves code fences and tables unless deterministic oversized splitting is
  required
- includes compact heading breadcrumbs only in embedding input
- keeps evidence rendering tied to original Vault paths, headings, anchors,
  locators, and hashes
- tombstones old-version vectors only inside the selected `QueryScope`

Future adapter work:

- add PlainText, PDF, and DOCX readers behind the same extraction contract
- add format-specific locator and optional-dependency recovery tests
- benchmark and tune budgets only after retrieval evidence justifies it

Required validation:

- deterministic chunk IDs for unchanged Markdown
- stable chunk IDs for unrelated edits
- large sections split under `max_tokens`
- small sections receive heading breadcrumb context
- chunker-version changes stale affected metadata and vector records
- parent/neighbor expansion respects `QueryScope`
- retrieval-policy changes do not stale vectors when chunk text is unchanged
- no Vault file mutation

### Backend Scale-Up

Status: pruned from core contract per 2026-09-06 decision (`docs/SPEC.md` §9.2).

Postgres, Qdrant, and Neo4j backends are formally pruned to maintain a zero-infrastructure, local-first single-process architecture (SQLite WAL and rustworkx).

## Serving, Security, And Agent Adapters

### Remote HTTP And Authentication

Status: future security design.

Current HTTP serving is local-only and read-only. Remote serving, authentication,
TLS, origin policy, and hosted deployment require a separate security design.

Required direction:

- keep `127.0.0.1` as the default bind address
- document threat model before exposing remote access
- preserve read-only behavior
- avoid store-direct HTTP endpoints
- keep HTTP as an adapter over application services

### LLM-Backed Answer Composer

Status: future answer adapter.

The default answer composer remains deterministic and extractive. An LLM-backed
composer may be added only behind `AnswerComposer`.

Required direction:

- preserve `CitationGuard`
- label unsupported claims as partial or insufficient evidence
- never write answer content into Vault Graph indexes as authority
- keep hosted model usage optional and explicit
- preserve deterministic fallback behavior

### External Memory Layer Adapter And Export Target

Status: future adapter/export target.

External memory systems such as Mem0, MemMachine, or MCP memory servers may be
useful later for personalization, cross-session recall, or shared memory between
agent runtimes. They must consume projection exports; they must not become a
Vault Graph core store.

Required direction:

- Vault remains the durable source of truth
- Vault Graph memory projections remain read-only, disposable, and rebuildable
- no external adapter may write, rename, rewrite, delete, publish, or validate
  Vault content
- no generated memory may become a fact unless captured in Vault and re-indexed
- outbound records include `vault_id`, evidence refs, store revisions,
  generated timestamps, freshness, warnings, and export schema version
- profile, preference, procedural, and raw episode memories stay outside Vault
  Graph core unless represented as durable Vault notes

Recommended future adapter shape:

```python
class MemoryProjectionExporter(Protocol):
    def export_project_memory(
        self,
        projection: ProjectMemoryProjection,
    ) -> tuple[MemoryExportRecord, ...]: ...

    def export_recent_changes(
        self,
        projection: RecentChangesProjection,
    ) -> tuple[MemoryExportRecord, ...]: ...
```

Required validation:

- exported records are reproducible from the same Vault-derived state
- deleting the external adapter loses no Vault Graph truth
- no external memory dependency is imported by default
- adapter failures do not break search, context packs, graph, or memory
  projections
- cross-Vault exports preserve Vault IDs and never merge by title alone

## Search And Memory Quality Follow-Ups

Status: left open after the 2026-11-13 final measurement
(`docs/design/reports/2026-11-single-query-options.md` §8). Codes match the
`남은N` codes used when the work was closed.

- 남은1 Korean aliases for existing wiki pages. Memory recall on the memory
  question set is 0.92 (34/37) against the 0.95 target. The user chose not to
  add Korean `aliases` to all wiki pages before the release. Vault Graph does
  not write this content. It goes through the Vault's own tools.
- 남은4 Three inferred memory proposals wait in the Vault review queues. A
  person accepts or rejects each one with `vg review`.
- 남은5 One memory candidate is held, not published and not skipped. It needs a
  user decision.
- 남은7 Median age of pending session exchanges is 6.62 days against the 7 day
  target, with 546 pending. It passes the target again only if "기억 정리해"
  runs regularly.

## Dreaming Follow-Ups

Status: left open after the 2026-11-19 dry run
(`docs/design/reports/2026-11-dreaming-dry-run.md`). Dreaming is off by default.

- Acceptance rate of dream proposals has no value yet. The pass condition is
  0.7 or more over the first 30 resolved proposals. A person turns dreaming on
  (`vg dream on`) and resolves proposals with `vg review`.
  `vg dream status` reports the rate.
- The 26 backlog questions written before dreaming score 0 remembered and 0
  context hit. Run `tests/benchmarks/measure_dream_backlog.py` again with the
  same question file after proposals are accepted and indexed. A low remembered
  rate means the judge prompt skips too much.
- Context hit on the existing memory question set after acceptance is not
  measured (`tests/benchmarks/measure_memory_recall.py`).
- The default (off) is decided again when 30 proposals are resolved.
- The verify step misses a page when the exchange that overrules it is not in
  the top 5 evidence search results (`VERIFY_SEARCH_LIMIT`). Measure a higher
  limit before changing it.
- An accepted `update_memory` sets the page's `updated` to that day. Exchanges
  older than that day are then no longer checked against the page by the verify
  step, even when they contradict text the page had before.
- Two `update_memory` proposals for one page from different runs are each built
  from the page as it was. Accepting the second after the first may drop the
  first addition. One run already sends at most one change per page.
- A run killed between sending a proposal and writing `memory/reviewed.jsonl`
  sends that proposal again in the next run.
- The pending count of each Vault is read once per run, so proposals a person
  makes by hand during a run can push the Vault over the cap.
- A page check does not notice that a person published the same exchange by
  hand while the judge ran. Only the `verify:` key is tested.
- A first batch that fails is tried again every hour with the same candidates.
- vg cannot repair a review item whose `status` a person set to `accepted` by
  hand. Nothing was published, and the Vault refuses it as already accepted.
  `vg review list` and `vg dream status` report it as `unpublished`, and the
  person has to edit the item file back to `pending`. The repair needs a
  vault-builder change: `review resolve` should continue publishing an
  accepted memory proposal that has no "Published:" in its `resolution`, and
  the Vault lint should warn about such an item.

## CLI And Operations

### Reset Index Command

Status: future ergonomic CLI.

`vg reset-index` is not required for the current release. Users can delete
Vault Graph internal state and run `vg index` again. Add a command only after a
real user-facing gap appears.

Required direction:

- call an application service, not ad hoc path deletion
- enforce path safety so only Vault Graph state is removed
- never delete Vault content
- explain the equivalent manual recovery path in command output

### Release And Publishing Operations

Status: ongoing operations.

A release is one git tag `vX.Y.Z` and its published GitHub Release. Users
install a release with `git+https://github.com/cutehackers/vault-graph.git@vX.Y.Z`.
Vault Graph no longer publishes to PyPI or TestPyPI. See `docs/PUBLISHING.md`.

Required direction:

- PR and push run verification only
- only the manual `release` workflow creates tags and GitHub Releases
- `release` creates no tag until every check passes, and it releases only
  commits already on `origin/main`
- GitHub Releases have no attached files
- no PyPI or TestPyPI upload

Left for a person:

- decide whether to keep, yank, or delete the `vault-graph` project on PyPI
  (0.2.1 is the last upload)
- delete the `pypi` and `testpypi` GitHub environments
- delete the Trusted Publishers on PyPI and TestPyPI
