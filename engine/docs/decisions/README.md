# Decision records

One file per decision. Numbers follow the decision document (artifact). 0003 was merged into 0006. Numbers from 0018 on were decided while building the engine.

This folder is the reference. The decision document (artifact) was moved here on 2026-12-07 and is no longer followed.

| File | Decision | Status |
| --- | --- | --- |
| [0000](0000-existing-work-is-reference.md) | Existing work is reference only | Confirmed by the user |
| [0001](0001-extraction-model-and-runtime.md) | The extraction model is Qwen 2.5 on MLX | Confirmed by the user |
| [0002](0002-block-only-written-rules.md) | Block only actions that violate a written rule | Confirmed by the user |
| [0004](0004-rust-single-binary.md) | The engine is written from scratch in Rust as one binary | Confirmed by the user |
| [0005](0005-originals-are-text-files.md) | Originals are text files and the query copy is rebuildable | Confirmed by the user |
| [0006](0006-reasoner-reasonable.md) | The reasoner is reasonable | Confirmed by the user |
| [0007](0007-same-repo-new-folder.md) | Build in a new folder of the same repository and delete Python as it is replaced | Confirmed by the user |
| [0008](0008-model-drafts-person-approves.md) | The model drafts rules and a person approves them | Confirmed by the user |
| [0009](0009-one-per-project-plus-personal.md) | One ontology per project plus one personal ontology | Confirmed by the user |
| [0010](0010-viewer.md) | Reuse the current viewer and read it as a single file | Confirmed by the user. Built ([0042](0042-viewer-is-built.md)) |
| [0011](0011-publish-without-approval-scope.md) | What the user stated and what passes code checks is published without approval | Confirmed by the user |
| [0012](0012-decision-model-in-build.md) | Decision models belong to the build stage | Confirmed by the user |
| [0013](0013-parent-concept-staged.md) | Parent concept judgment is introduced in stages | Confirmed by the user. Not built yet |
| [0014](0014-decision-model-process.md) | GLiNER-Relex runs as a separate process at build time only | Confirmed by the user. Not built yet |
| [0015](0015-accept-mpl.md) | MPL 2.0 libraries are accepted | Confirmed by the user |
| [0016](0016-mlx-scope.md) | The generative model and embeddings run on one MLX server | Confirmed by the user |
| [0017](0017-model-folder.md) | Models live in one folder and the engine configuration points to it | Confirmed by the user |
| [0018](0018-patched-reasonable.md) | reasonable is used as a vendored copy with a one-line patch | Confirmed by the user |
| [0019](0019-query-copy-in-memory.md) | The query copy is built in memory on every run | In use today. The user decided to add a disk cache. Not built yet |
| [0020](0020-rule-shape.md) | A rule is an action definition plus one of three constraints, rendered as SHACL | Decided while building the engine |
| [0021](0021-approval-in-conversation.md) | The engine asks the user to confirm approvals in a dialog of its own | Confirmed by the user |
| [0022](0022-proposals-are-json.md) | A pending proposal is one JSON file | Decided while building the engine |
| [0023](0023-engine-takes-the-name-vg.md) | The engine takes the name `vg` and the Python tool becomes `vg-py` | Confirmed by the user |
| [0024](0024-rules-test-themselves.md) | A rule carries examples and must pass its own test | Decided while building the engine |
| [0025](0025-writes-are-locked-and-marked.md) | Writes take a lock, replace files whole, and mark each item | Decided while building the engine |
| [0026](0026-hooks-fail-open-and-say-so.md) | A hook that cannot check lets the call pass and tells the user | Decided while building the engine |
| [0027](0027-match-where-a-command-starts.md) | A Bash rule matches only where a command starts | Decided while building the engine |
| [0028](0028-shared-settings-run-vg-from-path.md) | Shared settings run `vg` from PATH and do nothing without it | Confirmed by the user |
| [0029](0029-personal-files-and-union-merge.md) | Logs and waiting proposals are personal, and rule files merge by union | Decided while building the engine. Needs the user's confirmation |
| [0030](0030-quiet-by-default.md) | The engine is silent unless a rule is involved, and asks once per session | Decided while building the engine |
| [0031](0031-fix-and-allow-once-need-the-users-words.md) | A wrong block is repaired in the conversation: fix and allow once | Decided while building the engine |
| [0032](0032-format-number.md) | The ontology folder carries a format number | Decided while building the engine |
| [0033](0033-release-tags-and-install-script.md) | Engine releases use `engine-v` tags, one asset and an install script | Confirmed by the user. The user approved `0.1.0` for the first release, and on 2026-12-08 a manual workflow run that creates the tag after the checks. `engine-v0.1.0` is released |
| [0034](0034-a-check-reads-only-what-the-call-needs.md) | A check reads only what the call needs | Decided while building the engine, after the performance and safety review |
| [0035](0035-code-carries-no-comments.md) | Code carries no comments | Confirmed by the user |
| [0036](0036-names.md) | One thing has one name, and names follow fixed rules | Confirmed by the user |
| [0037](0037-frame-and-facts.md) | The knowledge graph is a frame and the facts that fill it | Confirmed by the user |
| [0038](0038-kinds-are-proposed-from-groups.md) | Kinds are proposed from groups of similar terms | Confirmed by the user. The thresholds are not tuned |
| [0039](0039-kind-judgment.md) | A new term gets a kind when two models agree | Confirmed by the user. The threshold is not tuned |
| [0040](0040-batch-review-by-the-users-words.md) | Kinds and relation definitions are approved as one list, with the user's words | Confirmed by the user |
| [0041](0041-facts-publish-when-they-fit-the-frame.md) | A fact is published when it fits the frame, and held when it does not | Confirmed by the user |
| [0042](0042-viewer-is-built.md) | The viewer is built: one file to read, a short-lived process to correct | Confirmed by the user. Built. Changed by 0059 |
| [0043](0043-fact-lifetime.md) | A fact has a start date, can be replaced, and is reported when its sentence is gone | Confirmed by the user |
| [0044](0044-vault-pages-are-nodes-in-the-cache.md) | A Vault page is one node, read into the cache and never written | Confirmed by the user |
| [0045](0045-judgments-are-recorded.md) | Every judgment a person makes is recorded | Confirmed by the user |
| [0046](0046-a-person-can-name-a-kind-as-a-proposal.md) | A person can name a kind, and it enters the review list as a proposal | Confirmed by the user |
| [0047](0047-two-requests-per-chunk-and-sentences-as-evidence.md) | A chunk is asked twice, chunks are smaller, and evidence is a sentence of the document | Decided while building, confirmed by the user |
| [0048](0048-model-answers-are-saved-and-reused.md) | Model answers are saved and reused for unchanged text | Decided while building |
| [0049](0049-a-prompt-must-name-a-term-clearly.md) | The longest name is matched first, and one plain word does not make the prompt hook speak | Decided while building, confirmed by the user |
| [0050](0050-a-fact-needs-a-sentence-that-names-both-terms.md) | A fact is held when its sentence names one term only, and two names written as code are not merged | Decided while building, confirmed by the user |
| [0051](0051-a-second-request-for-missed-relations-is-off-by-default.md) | A second request per chunk for missed relations exists and is off by default | Decided while building, confirmed by the user |
| [0052](0052-a-stated-fact-can-replace-an-old-fact.md) | A fact the user states in the conversation can replace an old fact | Decided while building, confirmed by the user |
| [0053](0053-facts-about-a-file-arrive-when-it-is-changed.md) | Facts and decisions about a named part arrive when Claude reads or changes one of its files | Decided while building, confirmed by the user |
| [0054](0054-two-documents-that-answer-differently-are-reported.md) | Two documents that give different answers for the same thing are reported, and the user chooses or keeps both | Decided while building, confirmed by the user |
| [0055](0055-a-statement-claude-did-not-record-is-brought-up-once.md) | A correction or team convention in the user's prompt that Claude did not record is brought up once when the turn ends | Decided while building, confirmed by the user |
| [0056](0056-setup-can-also-connect-codex.md) | `vg setup --codex` writes the same hooks and the MCP server for Codex CLI | Confirmed by the user |
| [0057](0057-setup-can-also-connect-cursor.md) | `vg setup --cursor` writes hooks and the MCP server for Cursor, and the hooks answer in Cursor's format | Asked for by the user. Not run in Cursor |
| [0058](0058-a-small-set-of-terms-is-grouped-by-pairs.md) | Fewer than 30 terms are grouped by comparing every pair, so the largest group is proposed as a kind | Asked for by the user. Built |
| [0059](0059-the-viewer-edits-the-frame-and-takes-any-correction-back.md) | The viewer renames, describes and removes kinds and relation definitions, and takes back any correction, also one of an earlier review | Asked for by the user. Built |
| [0060](0060-a-person-marks-one-fact-as-replacing-another.md) | `vg facts replace` and the viewer record that one fact replaces another | Asked for by the user. Built |
| [0061](0061-a-vault-page-is-linked-to-a-term-it-describes.md) | A Vault page is linked to a term it describes without naming it, by embeddings with the mean of the terms removed | Asked for by the user. Built. The threshold is not measured |
| [0062](0062-a-rule-has-exceptions.md) | A rule has short exceptions next to its pattern, and a wrong block is fixed by adding one | Approved by the user. Built |
| [0063](0063-every-command-of-a-line-is-judged.md) | Every command of a line is judged on its own, blanks do not matter, and "allow once" works before the call was tried | Asked for by the user. Built |
| [0064](0064-ci-checks-only-changed-engine-code-and-release-reuses-it.md) | CI checks only changed engine code, and a release reuses the check of `main` instead of running it again | Asked for by the user. Built |
| [0065](0065-file-hook-reads-a-path-index.md) | The file hook reads a path index in the cache and parses only what the path names | Asked for by the user. Built |
| [0066](0066-solo-mode-and-team-mode.md) | A project is in solo mode until git tracks its ontology, and `vg share` moves it to team mode | Asked for by the user. Built |
| [0067](0067-intent-layer-from-a-bake-spec.md) | The Intent layer is read from a bake spec as JSON, one file per spec, and design relations that do not fit the frame are reported | Asked for by the user. Built |
| [0068](0068-spec-items-reach-the-file-that-implements-them.md) | Spec items reach the file that implements them, through `at` and links seen on the default branch from work records and `Implements:` lines, kept only in the cache | Asked for by the user. Built |
| [0069](0069-spec-checks-read-code-with-ast-grep.md) | `vg verify` checks the promises of approved specs in the code, reading code with ast-grep pinned to `=0.51.3` and moved in one pull request | Asked for by the user. Built |
| [0070](0070-relations-are-checked-on-a-graph-of-resolved-imports.md) | Design relations are checked on a graph of the files that imports point to, compared with the spec through the concept map, and names are never compared | Asked for by the user. Built |
| [0071](0071-trace-layer-on-the-configured-branch.md) | The trace records the spec items that the record branch keeps, each with its evidence line and commit, rebuilt from git by every teammate and never committed, and `vg verify` fails on a broken trace file | Asked for by the user. Built |
| [0072](0072-new-links-are-settled-by-a-human-sentence.md) | New links outside the specs are settled once by the user's sentence as implementation detail or "add to the spec", recorded in `judgments.jsonl`, and "add to the spec" edits the approved spec of the change | Asked for by the user. Built. Changed by 0073 |
| [0073](0073-concepts-bind-to-terms-and-new-links-wait-for-verify.md) | A concept that matches no term is a line of the batch list and is bound to a term by the user's sentence, the Stop hook asks about new links only at the commit `vg verify` passed, and "add to the spec" is a JSON `M` block draft piped to `bake spec amend` | Asked for by the user. Built |
| [0074](0074-trace-drift-and-long-memory.md) | A trace link whose line left the code is a Drift warning in `vg verify` and `vg doctor`, never removed; the file hook hands over the recorded line, and `vg trace show` and `vg trace places` read the trace | Asked for by the user. Built |
| [0075](0075-intent-reaches-the-file.md) | Work records are places of the path table, an invariant is found through the evidence of its criteria, relations are judged by the places the specs name without a concept map, `vg why` answers for a file or a line, and CI runs `vg verify` on this repository | Asked for by the user. Built |
| [0076](0076-reach-without-work-and-new-links-without-the-map.md) | A spec without work records ties its invariants to every file it names, a name imported through one file is relation evidence, and new links are found from the places of the specs without a concept map | Asked for by the user. Built |
| [0077](0077-a-new-link-to-a-file-outside-every-spec.md) | A spec concept's new arrow to a code file outside every spec is a new link named by the file path; the other direction and files that are no code give nothing | Asked for by the user. Built |
| [0078](0078-format-2-entity-core-and-agent-delegation.md) | Format 2 Entity core, agent-delegated `vg_propose`, pure Rust pre-reasoner and direct rule evaluator, 2-section `cache/graph.idx`, and `vg export --turtle` | Confirmed by the user. Built |
| [0079](0079-unified-query-route-and-reasoned-bash-gate.md) | Unified `query(QueryContext)` route (`vg_query`) over 4-section `VGX2` v2 `cache/graph.idx`, `tree-sitter-bash` AST parsing, and `ParamIsKind`/`ParamHasRelation` entity-bound rule gate | Confirmed by the user. Built |
| [0080](0080-bidirectional-intent-tier1-verify-and-noise-control.md) | Bidirectional core feedback (`vg intent put` / `vg_intent_put`), multi-hop barrel re-exports, AST-based trace Drift, 3-layer Divergence noise control, and test-file acceptance hook + JUnit 5 completion | Confirmed by the user. Built |
| [0081](0081-tier2-scip-adapter-and-format2-dogfooding.md) | Tier 2 optional pure-Rust SCIP (`index.scip`) semantic arrow adapter (`vg verify --scip`) and full `format 2` dogfooding of this repository | Confirmed by the user. Built |
| [0082](0082-approval-fatigue-reduction-and-pr-batch-workflow.md) | Risk-tiered opt-in auto-publish (`[review]`), non-blocking `stop_mode = "digest"` default, `NewLinkPolicy` + viewer group bulk-settle, and `vg setup --git-hooks` | Confirmed by the user. Built |
| [0083](0083-non-intrusive-invariant-verification-and-two-track-proof.md) | Non-intrusive `A.check`/`vg:<I>` binding, AST test substance + target reachability, Track A `I.verify` structural checks, `TraceLink.target_hash` body drift, and `vg verify --plan` | Asked for by the user. Built |
| [0085](0085-the-merge-gate-checks-structure-behaviour-and-tests-themselves.md) | The merge gate runs `lint` and `test` groups in parallel behind one `verify` job, adds a layer check, a test weakening check, an end to end check and hermetic tests | Asked for by the user. Built. Auto-merge is not built |
| [0084](0084-document-extraction-joins-the-build-stage.md) | Document extraction joins the build stage: checking never calls a model, extraction may, drafts need approval, exact-name same-kind merge, verifiable scope, document kinds in the frame | Confirmed by the user. Not built ([backlog 0029](../backlogs/0029-document-extraction-command.md)) |
| [0086](0086-incremental-code-graph-proof-strength-and-topology-audit.md) | Proof strength floors (`--min-proof`), persistent incremental `code-facts.idx` cache and shared `CodeGraph`, tier-differentiated multi-hop target hashing, and opt-in low-noise `--topology` boundary audit | Asked for by the user. Built |
