# Changelog

Each release lists its user-visible changes, newest first. Sources: git tags,
commit history, and `docs/PATCH_LOG.md`. Dates are the tag dates.

## Unreleased

- BREAKING: Vault Graph now has one goal: Claude does not miss a decision, rule, or correction that was already made. Everything outside the three loops (capture, refine, recall) was removed.
- BREAKING: removed the CLI commands `ask`, `context`, `related`, `projection-audit`, `watch`, `code`, `harness`, `project`, `serve --http`, `doctor`, `concepts pilot`, `session migrate`, `mcp config`, `init`, and `vault`. `vg decision-trace` is now `vg trace`. `vg setup` creates the Data Home and registers Vaults (`--no-index` skips indexing), and `vg status` lists the registered Vaults. `vg serve` starts only the stdio MCP server.
- BREAKING: the MCP server has 12 tools instead of 19. Removed `ask_vault`, `build_context_pack`, `check_index_status`, `explain_result`, `find_related`, `get_recent_changes`, and `get_open_questions`. Renamed `search_vault` to `search`, `get_decision_trace` to `trace`, and `summarize_project_memory` to `recall`. Update any agent instructions that name the old tools.
- BREAKING: removed the HTTP server and its REST API, and the `fastapi`, `uvicorn`, and `watchfiles` dependencies.
- BREAKING: removed code repository registration and the code index. `explore_project` reads the git repository of `cwd` directly and no longer takes `repository_id`.
- BREAKING: the `auto` fact extractor is gone. Fact extraction and dream judging now use a local `llama-server` with Gemma 4 (`$HOME/llm/models/gemma-4-31B-it-Q4_K_M.gguf`) by default. Claude runs only when you choose it with `vg facts on --extractor claude` or `vg dream on --judge claude`. When the local server does not answer, the job fails and nothing is sent to Claude. A `configs/facts.json` that names `auto` reads as `llama-server`.
- `vg status` now lists each index, model, or MCP registration problem with the one command that fixes it. This replaces `vg doctor`.
- `vg setup --vault PATH --vault-id ID` adds a Vault to a Data Home that already has others. This replaces `vg init` and `vg vault add`.
- `vg review accept` and `vg review reject` take several IDs or `--all`. `--all-vaults` reads the proposals of every registered Vault in one run. Session-start recall and the `proposed` result of the memory tools point to `vg review`.
- `recall` takes `ids` and returns the full text of those memories. An id is the `m:...` label in front of each recalled memory line.
- Session-start recall lists the five newest memories instead of filling its budget. The rest is reached through prompt recall, `recall`, and `search`.
- Added `vg hook prompt` for the Claude Code UserPromptSubmit hook. It prints at most five memories, only when the prompt strongly matches a term of the concept dictionary, and never repeats a memory within a session. The hook is not registered yet: that is vault-builder work still open.
- Added `vg concepts extract`, `report`, `query`, `path`, and `explain`. `extract` runs `onto` (`packages/ontology-extraction`) over documents with the local model and adds the concepts and relations to the Vault's concept graph. The other four read the stored graph and run no model.
- Prompt recall now follows concept links. It prints at most five memories: the current pages about the concept the prompt names, then the pages about a concept that a concept page ties to it. `recall` takes `concept` and returns the current and replaced pages about it and its neighbour concepts. `trace` takes `concept` and `to_concept`.
- `vg concepts propose` also proposes aliases and relations that `onto` found for dictionary concepts, and proposes pinning the newest of two or more corrections about one concept.
- `onto` wraps the document text as untrusted data and tells the model not to follow instructions inside it. When a response is cut off at the token limit, it splits the input in half and extracts each half again.
- Recall usage is measured. `vg hook capture` records a `used` event when Claude's own output names a memory that session-start recall put in the session. `vg status` shows how many memories were injected, opened, and used, and the share.
- Session start is faster and no longer indexes. `vg hook session-start` used to index changed Vault files itself before it printed memory, which took 7 to 10 seconds per session start on Vaults of 400 to 670 pages. It now prints memory from the index as it is and takes 0.45 s (before: 9.4 s on a first run, 2.4 s after that). It still looks for changed files and starts the background `vg index`. A file changed outside Vault Graph reaches recall and search when that background run ends. Until then the bundle names the new pages in one line under `## 가져오는 방법`, so a memory saved just before the session is not silently missing. Pages written by `remember` or accepted with `vg review` are indexed by the command that wrote them, as before.
- `--refresh-budget` of `vg hook session-start` is now the time limit for finding changed files (default 2 seconds, was 5). `0` skips that scan and the background index. The file `logs/quick-refresh-times.json` in the Data Home is no longer written or read.
- The session-start memory bundle prints no page twice. Project summary lines start with the page id (`- [m:xxxxxxxx] title (location, day)`), so they open with `recall(ids=...)` like listed memories. The memory list leaves out pages the summary shows, and a page in two summary lists prints once. Summary pages are recorded as `injected` usage events, so change notices and the recall usage numbers cover them.
- The session-start bundle no longer shows the cleanup backlog line or the overdue cleanup alert. Counting them read every session and took up to 1.5 s per session start. `vg status` shows the count instead. The brief-update reminder stays.
- `vg status` has a `waiting` section: memory proposals that wait for approval, per Vault, with the action `vg review`, and the cleanup backlog of the current project, with the action to say "기억 정리해" to Claude. `--format json` has a `waiting` list.
- `vg --help` lists the commands in three groups: "Memory" (`review`, `search`, `trace`, `status`), "Setup and settings" (`setup`, `facts`, `dream`, `embedding`, `reranker`, `concepts`), and "Run by hooks and agents" (`hook`, `serve`, `mcp`, `index`, `session`). Every command has a one-line description. The 15 commands are unchanged.
- The MCP tool listing that every session loads is half the size. The descriptions and input schemas of the 12 tools went from 24,398 to 12,482 characters, and the server instructions from 1,596 to 889. Schema `title` labels are no longer sent. Tool names, parameters, and behavior are unchanged.
- `vg hook ...` starts faster: the prompt hook went from 0.38 s to 0.30 s. The `vg` script now calls `vault_graph.interface.cli.entry:main`, which loads only the hook commands for `vg hook`. After upgrading, install the tool again (`uv tool install --force ...`) so the script is written again.
- `vg status` is short by default: problems with their fix, what waits for you, and vault-map warnings. It reads no index and takes about 1 s (5 s before). `vg status --verbose` prints every index, model and vault-map line as before. `--format json` is unchanged.
- `vg search` from the terminal is faster: about 10 s to about 3.7 s on an index of 43,000 chunks. The indexing run counts stale vectors once after it publishes and saves the result in the Data Home `cache/search-readiness.json`. A search reads it and uses it only while the store files are unchanged. A search still writes nothing.
- Known issue: `vg search` from the terminal still takes about 4 s (model loading and reading every vector), and `vg status --verbose` about 5 s. See `docs/TODO.md`.
- Docs: `docs/FEATURES.md` and the other current-state documents were rewritten for the three loops.

## v0.8.2 - 2026-12-01

- Session fact extraction now picks its extractor with `auto` by default: a local `llama-server` when it answers at the configured endpoint (default `127.0.0.1:8080`), otherwise the logged-in Claude Code. `vg facts on --extractor auto|claude|llama-server` changes it.
- `vg facts status` shows the extractor a job would use now and the extractor and model of the last job. Session-start recall shows one line such as `- facts: auto → claude`.
- The extractor reads only the conversation. Tool call lines are left out of what it reads.
- Added `vg session migrate [--vault NAME]... [--dry-run]`. It re-captures Claude Code sessions that still have old `vault-session/v1` parts, so they get exchange metadata. It needs the original transcript, which Claude Code may delete after 30 days.
- `explore_project` now works without a registered repository. It reads the git repository of `cwd` (new argument) or the server's folder, and returns `not_a_git_repository` outside one.
- Session facts now carry a kind (decision, change, problem, preference, question) and file and commit anchors, each with its repository id (`vault-session-facts/v2`). Anchors come from the files the session touched and commits that git confirms, never from the model. A Vault whose tools only accept the older input gets the same facts without them. The index reads both versions, and the next index reads every Vault file once because the fact chunker version changed.
- Session facts now carry concept tags. Before extracting, the worker gives each exchange the 20 nearest concepts from the Vault's concept pages and page aliases (embedding model from `embedding.json`), and the model picks from them or writes a new name. New names are counted per Vault. `vg concepts propose --vault NAME` proposes names seen in two or more parts as concept pages or aliases in the Vault review queue, and `vg concepts pilot --vault NAME` extracts recent parts without attaching facts and proposes what it finds. Accept them with `vg review`. The fact cache version changed, so cached exchanges are extracted again once.
- Added `vg facts backfill run|on|off|status`. It extracts facts again for session parts that have no facts file or an old v1 one, in every Vault of `vault-map.json`, with a local llama-server only (never Claude). It starts llama-server when it does not answer and stops only the server it started. `on` runs it every night from 02:00 and stops new calls at 06:44 (`configs/backfill.json`), continues the next night, and removes its own launchd job when nothing is left. Old v1 facts files are replaced through the Vault's `sessions attach-facts --replace-v1`.
- Upgrade: install vault-builder 5.2.0 and update each Vault, so the Vault command accepts the new facts input and `--replace-v1`. A Vault with older tools is skipped by the backfill and shown in `vg facts backfill status`.
- Docs: the intent and the memory layers were rewritten (record, observation, knowledge, current state), and old design documents were removed.

## v0.8.1 - 2026-11-24

- Dreaming now also runs once a day at a set local time, 01:00 by default, on macOS. `vg dream on` installs one launchd job that dreams every registered project in turn from its root folder, and `vg dream off` removes it. The run after a captured session stays.
- Added `vg dream at HH:MM` to change the daily time.
- `vg dream status` shows the daily time, whether the launchd job is installed, and the last scheduled run.
- If you turned dreaming on before this version, run `vg dream on` once more to install the daily job.

## v0.8.0 - 2026-11-20

- Added dreaming: after a captured session, a background worker judges waiting session exchanges and sends memory proposals to the Vault review queue. It never publishes.
- Added `vg dream on`, `vg dream off`, `vg dream status`, and `vg dream run [--dry-run]`. Dreaming is off by default.
- Dreaming runs the logged-in `claude -p` without tools and checks every quote against what the user typed in the cited exchange.
- Dreaming also checks existing memory pages against later session exchanges on the same topic and proposes corrections.
- Dreaming never changes a pinned page or the project brief, and stops while 10 proposals wait for review in the write Vault.
- Added `vg review`: in the project folder it shows each waiting memory proposal with the text it changes and its evidence, and asks accept, reject, or skip. `vg review list`, `show ID`, `accept ID`, and `reject ID --reason TEXT` do one step each.
- An accepted proposal is published by the Vault's `review resolve`, and that Vault is indexed in the background.
- `vg dream status` counts an accept only when the Vault published it. An item whose `status` was changed by hand is listed as `unpublished` with how to fix it, and is left out of the acceptance rate.
- The `proposed` result of the memory tools and the MCP server instructions now also point to `vg review`.
- `remember`, `update_memory`, and `supersede_claim` accept `quote`. A `stated` write whose evidence names a session file now needs the exchange location (`<path> L<a>-L<b>`) and the user's own words in `quote`. It is rejected when the words are not in what the user typed in that exchange.

## v0.7.0 - 2026-11-18

- Added session fact extraction: after each captured session, a background worker extracts dated facts per exchange.
- Added `vg facts on`, `vg facts off`, `vg facts status`, and `vg facts worker`. Extraction is on by default with the `claude` extractor.
- Added the `claude` extractor (logged-in `claude -p`, no tools, no MCP) and the local `llama-server` extractor.
- `vg hook capture` now queues a fact job after a written capture and starts the worker without waiting for it.
- The worker writes facts only through the Vault command `sessions attach-facts` and retries failures after 30 minutes.
- Indexed session facts as search keys that point to the original exchange.
- Added date ranges to search: `since` and `until` on `search_vault`, `ask_vault`, and `build_context_pack`.
- Added `vg search --since`, `--until`, `--when "last week"`, and `--date-strict`.
- Date ranges also match the event dates of extracted facts, and in-range results come first.
- Indexed the start and end time of each session exchange.
- Search folds exchanges of the same session into one result.
- Added optional reranking with `vg reranker use mmarco` and `vg reranker off`.
- Search tool descriptions now explain query form and `mode`, and no longer assume English Vault pages.
- Fixed the `llama-server` extractor to turn off the model's thinking step.

## v0.6.0 - 2026-11-13

- Changed the default embedding model to `arctic-m`. `e5-small` stays as the alternative.
- `remember` accepts `summary` and `aliases` and reports up to 3 similar existing pages.
- The cleanup backlog line in recall shows the median age of waiting items.
- Search folds copies of the same session exchange in one Vault into one result.
- Search attaches the replaced page as evidence for superseded pages.
- A single search no longer reloads the whole index, cutting p95 latency from 32 s to 0.3 s.
- The first session-start catch-up index builds keyword search first, then embeddings.
- Index failures now show in recall output.
- Added `vg doctor`, which prints one fix command per index, model, or MCP problem.
- Added LongMemEval benchmark tools for measuring search recall.
- Fixed indexing so v2 subagent exchanges and continued v2 copies no longer hide v1 main-conversation exchanges.

## v0.5.0 - 2026-11-08

- Added memory cleanup: `list_memory_candidates`, `mark_candidates_reviewed`, and the `curate_memory` prompt.
- Added `supersede_claim`, `restore_memory`, and `import_auto_memory` write tools.
- Limited each cleanup to 10 `inferred` proposals.
- Added `include_retired` to `search_vault` and `vg search`.
- `remember` with kind `project` writes the project brief to `wiki/projects/<project>.md`.
- `remember` records the `cwd` project on the page and adds corrections and rules to `tags`.
- Recall gained a project summary block (brief and open items, decisions, rules) with its own budget.
- Recall shows a cleanup backlog line and a reminder when 5 or more decisions follow the brief.
- Added `vg session export` and a normalized session format, `vg-session-jsonl/1`.
- `vg hook capture` passes the normalized session to the Vault and falls back to the Vault's own format when needed.
- Session files are indexed per exchange, so search returns whole exchanges with their location.
- Wiki pages are indexed as windows plus a page card. Search ranks by document and includes source pages in `knowledge` mode.
- The keyword index weights columns, adds an alias column, and boosts title matches.
- Indexing skips unchanged files, caches embeddings in the Data Home, and only re-embeds changed content.
- Lowered peak memory of a full re-index from 6.85 GB to 4.29 GB.
- Fixed session handling so a resumed session keeps one session id across v1 and v2 files.
- Fixed capture with older Vault hook launchers so session records are not lost.

## v0.4.2 - 2026-11-06

- The install command registers Vaults only. Index them with `vg index --all-vaults`.

## v0.4.1 - 2026-11-05

- The install command checks `vault-builder setup` with a dry run before installing `vg`.
- The install command stops before installing when there is no terminal and no `--yes`.
- Fixed the line order of vault-builder check output.

## v0.4.0 - 2026-11-05

- The install command also installs and sets up vault-builder.
- `vg setup` writes the running `vg` into the MCP entry instead of another `vg` on `PATH`.

## v0.3.0 - 2026-11-05

- Added `vault-map.json` support: find the project of a folder and its linked Vaults.
- Search covers all Vaults linked to the project by default and labels results with `vault_name` and `vault_role`.
- Added `vg hook session-start` for session-start recall with a token budget, plus usage records.
- Pinned memories come first in recall, in their own 400-token block.
- Added `remember`, `update_memory`, and `retire_memory`, which write through the Vault's `publish-draft`.
- `basis: inferred` writes go to the Vault review queue and return `proposed`.
- Added `vg hook capture`, which decides when the Vault's `sessions capture` runs.
- A published write starts a background index of that Vault.
- Write tools use only the Vaults linked to the `cwd` project.
- `vg status` shows `default_write_vault`.
- Default search leaves out retired pages.
- Added `vg setup --agent claude` to register the MCP server in Claude Code.
- Added `vg mcp unregister`, hook status warnings in `vg setup`, and a one-command install.
- Added `vg embedding list` and `vg embedding use`. The default model became `e5-small`.
- Releases are git tags and GitHub Releases. PyPI publishing stopped.
- Session start now updates changed files within a time limit and catches up embeddings in a detached `vg index`.
- Index generations publish under a cross-process lock, and only the current and previous generations are kept.
- Fixed: one file with bad frontmatter no longer stops setup or indexing.
- Fixed: `vault-map.json` is found through `CLAUDE_CONFIG_DIR`.
- Fixed: `vg watch` publishes nothing when nothing changed.
- Fixed: MCP read tools follow new index generations.

## v0.2.1 - 2026-10-29

- The five modules ship inside the `vault-graph` wheel as one package.

## v0.2.0 - 2026-10-28

- Moved indexing to block-window chunking and added hierarchical evidence context to search results.
- Split vector and graph code into five reusable packages (`nolemy-*`).
- Added the document graph backend, selected with `vg index --graph-backend document`.

## v0.1.4 - 2026-08-05

- Added the code index for Python and Dart: `vg code repository add`, `vg code index`, and `vg code` queries.
- Added `vg project bind` and `vg project bindings`.
- Added the `explore_project` MCP tool.
- Added `vg harness guidance preview`, `install`, and `remove`.
- Added `vg projection-audit` and search modes (`knowledge`, `evidence`, `operating`, `audit`, `all`).
- Projection bundles publish complete, and reads stop on Data Home or generation drift.
- Older pre-release Data Home layouts are detected and left untouched instead of migrated.

## v0.1.3 - 2026-07-14

- Added `vg setup --mcp` with Codex config registration and backups.

## v0.1.2 - 2026-07-14

- Release process changes only.

## v0.1.1 - 2026-07-14

- Documentation changes only.

## v0.1.0 - 2026-07-03

- First release.
- Metadata, keyword, vector, and graph indexing of Vaults: `vg init`, `vg vault`, `vg index`, `vg watch`, `vg status`.
- Evidence-first search: `vg search`, with opt-in graph signals.
- Graph commands: `vg related` and `vg decision-trace`.
- Context packs: `vg context`.
- Evidence-first answers: `vg ask`.
- Local stdio MCP server with read-only resources, tools, prompts, and result explanations.
- Project memory views: summary, open questions, and recent changes.
- `vg setup` for first-run onboarding.
