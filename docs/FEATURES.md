# Vault Graph Features

Status: Active feature contract

Vault Graph has one goal: Claude does not miss a decision, rule, or correction
that was already made, so the user does not make the same correction twice.

Every feature belongs to one of three loops:

1. **Capture**: sessions and stated facts go into the Vault.
2. **Refine**: proposals are made from captured sessions, and a person accepts
   or rejects them.
3. **Recall**: the right memory reaches Claude at session start, on a prompt
   that names a known concept, or when Claude asks.

The concept dictionary supports the Refine and Recall loops. The operating
commands install, index, and diagnose.

"Data Home" below is `$HOME/.vault-graph` unless you pass `--graph-home`. For
storage contracts and the write boundary, see [SPEC.md](SPEC.md). For install
steps, see [INSTALL.md](INSTALL.md).

## How Vault Graph Finds Your Vaults

vault-builder owns `vault-map.json`. Vault Graph reads it and never writes it.
The path is `--vault-map` when given, else `$VAULT_GRAPH_VAULT_MAP`, else
`$CLAUDE_CONFIG_DIR/vault-builder/vault-map.json` when `CLAUDE_CONFIG_DIR` is
set, else `$HOME/.claude/vault-builder/vault-map.json`.

The file lists:

1. Each Vault with its folder and `role`, for example `personal` or `project`.
   Search results carry the Vault name and role.
2. Each project with the Vaults linked to it and an optional
   `default_write_vault`.
3. An optional `sharable` flag per Vault. A Vault linked to two or more projects
   without `sharable` is treated as not sharable, and session start prints a
   notice.

To find the project of a folder, Vault Graph compares, in order, the main
worktree root, the normalized `origin` remote, and the folder name. The first
step with exactly one match decides. Recall, the MCP tools, and `vg search`
without a Vault option use the Vaults linked to that project. Outside a project
they use the active registered Vault.

A Vault must also be registered in the Data Home (`vg setup`)
before Vault Graph indexes or searches it. `vg review` is the exception: it
also reads linked Vaults that are not registered.

## Surface At A Glance

| Loop | CLI | MCP |
| --- | --- | --- |
| Capture | `vg hook capture`, `vg session export` | `remember`, `update_memory`, `retire_memory`, `supersede_claim`, `restore_memory`, `import_auto_memory` |
| Refine | `vg review`, `vg dream on\|off\|at\|status\|run`, `vg facts on\|off\|status\|worker\|backfill` | `list_memory_candidates`, `mark_candidates_reviewed`, prompt `curate_memory` |
| Recall | `vg hook session-start`, `vg hook prompt`, `vg search`, `vg trace` | `recall`, `search`, `explore_project`, `trace` |
| Concept dictionary | `vg concepts propose\|extract\|report\|query\|path\|explain` | - |
| Operating | `vg setup`, `vg index`, `vg status`, `vg serve --mcp`, `vg mcp register\|unregister`, `vg embedding list\|use`, `vg reranker use\|off` | resources `vault://...` |

The MCP server has 12 tools: `search`, `trace`, `recall`, `explore_project`,
`list_memory_candidates`, `mark_candidates_reviewed`, `remember`,
`update_memory`, `retire_memory`, `import_auto_memory`, `supersede_claim`, and
`restore_memory`. The full argument lists are in the tool descriptions the
server sends to the agent (`src/vault_graph/interface/mcp/mcp_tools.py` and
`mcp_memory_tools.py`).

## Capture

### Session capture

- **What it does**: hands the finished or compacted session to the Vault hook
  launcher, which writes the transcript into the Vault.
- **When it runs**: automatically, from the PreCompact and SessionEnd hooks that
  vault-builder installs.
- **Command**: `vg hook capture`. `--timeout` stops the launcher after the given
  seconds (default 20).
- **Reads and writes**: reads the hook's `transcript_path` and converts it to
  the `vg-session-jsonl/1` format
  ([contract](contracts/vg-session-jsonl-v1.md)) in a temporary folder. Then it
  runs `vault_hooks.py capture --direct --normalized <file>` from the
  `vault-map.json` folder. The Vault tool chooses the Vault and writes the file.
  When conversion fails or the Vault tool is older, it runs `capture --direct`
  and the Vault writes its own format. vg does not index after capture.

Exit code 3 means the launcher was missing, failed, or ran out of time.

After a capture, the same command also does three things in the Data Home:

1. It queues a fact extraction job when fact extraction is on (see
   [Session fact extraction](#session-fact-extraction)).
2. It starts a dream worker when dreaming is on (see [Dreaming](#dreaming)).
3. It records which memories from session-start recall Claude used in that
   session (see [Recall usage](#recall-usage)).

### Session export

- **What it does**: copies agent session files and writes normalized session
  files to a folder outside every Vault.
- **When it runs**: when you run it. When `configs/session-export.json` in the
  Data Home names a folder, `vg hook capture` also exports each captured
  session there.
- **Command**: `vg session export --agent claude-code --out PATH` with
  `--session ID`, `--since DATE`, or `--all`. `--no-raw` skips the byte-for-byte
  copy of the source files. `--recapture` asks the Vault launcher to write each
  exported session again as v2 parts. Only `claude-code` has an adapter;
  `--agent codex` ends with an error.
- **Reads and writes**: reads the Claude Code transcripts. Writes only under
  `--out`. The command refuses a folder inside a registered or mapped Vault.

### Memory writes

- **What it does**: adds, changes, retires, or restores memory pages in a Vault.
- **When it runs**: when the agent calls one of these MCP tools.
- **Tools**:

  | Tool | Effect |
  | --- | --- |
  | `remember` | Adds a new page: `decision` (`wiki/decisions/`), `system` (`wiki/systems/`), or the one `project` brief (`wiki/projects/<project>.md`). `pin` puts it first in recall. |
  | `update_memory` | Replaces the body of an existing page. |
  | `retire_memory` | Marks a page retired. The file stays. `replaced_by` names the page that replaces it. |
  | `supersede_claim` | Replaces one row of a page's claim table. The old row stays, marked superseded. |
  | `restore_memory` | Makes a retired, deprecated, or superseded page current again. |
  | `import_auto_memory` | Copies one Claude Code auto-memory note into the Vault under `raw/imports/claude-memory/` with the Vault's `import-source`. The note itself is not changed. |

- **Reads and writes**: every write runs a Vault command. vg never edits a Vault
  file.

All tools except `import_auto_memory` require `basis`:

1. `stated`: the user said the fact. The Vault's `publish-draft` validates it.
   The result is `published` or `rejected`.
2. `inferred`: the agent concluded it. Nothing is published. The Vault's
   `review propose` puts it in the Vault review queue (`scratch/review/`), and
   the result is `proposed` with a `review_path`. A person accepts it with
   `vg review` in the project folder. A proposal is not in recall or search
   until then.

`remember`, `update_memory`, and `supersede_claim` take an optional `quote`.
When `basis` is `stated` and the evidence names a session file
(`raw/sessions/...md`), `quote` is required: the user's own words, copied
exactly from the exchange. The evidence must name the exchange with its line
range (`<path> L<a>-L<b>`). The tool checks that the words are in what the user
typed there and returns `rejected` when they are not, or when the line range is
missing. A prompt given to a subagent never counts as the user's words.

The target Vault must be linked to the `cwd` project. A new page goes to the
`vault` argument, else the project's `default_write_vault`, else the only linked
Vault. When none of these decides, the result is `vault_required` with the
candidate names, and nothing is written.

After a write returns `published`, the MCP server indexes that Vault in the
background, so the page reaches search and recall. The tool result does not
wait for it. If the run cannot start, the result message asks you to run
`vg index`.

## Refine

### Reviewing memory proposals

`vg review` is the only way to accept or reject a proposal. Every proposal goes
through it, whoever made it: an `inferred` memory write, a dream run, or
`vg concepts propose`.

- **When it runs**: only when a person runs it. No MCP tool, hook, or
  background worker accepts or rejects a proposal.
- **Command**:
  1. `vg review` shows each waiting proposal with its Vault, target page,
     summary, the text it changes, and its evidence, then asks accept, reject,
     skip, or quit. It asks only in a terminal. Anywhere else it prints the
     list.
  2. `vg review list` lists the waiting proposals, accepts that were never
     published, and how many other review items wait.
  3. `vg review show ID` shows one proposal.
  4. `vg review accept ID...` accepts one or more proposals.
     `vg review accept --all` accepts every waiting proposal the command reads.
  5. `vg review reject ID... --reason TEXT` and
     `vg review reject --all --reason TEXT` reject the same way. `--reason` is
     required. Nothing is published.
- **Which Vaults**: the Vaults linked to the project folder (`--cwd`, default
  the current folder). `--all-vaults` reads every Vault registered in the Data
  Home in one run. `--vault NAME` picks the Vault when the same ID is in two
  linked Vaults.
- **Reads and writes**: it reads the Vault review queue (`scratch/review/`).
  Accept and reject run the Vault's `review resolve`. vg never edits a Vault
  file. After an accept the Vault publishes the page, and vg indexes that Vault
  in the background.
- **Limits**: it handles memory proposals only. The proposal text cannot be
  edited here: reject it and propose again. vg cannot stop an agent that types
  `vg review accept` in a shell. If you set an item's `status` to `accepted`
  by hand, nothing is published. Set `status` back to `pending` and
  `resolution` to an empty value in the item file, then accept it with
  `vg review`.

### Memory cleanup

- **What it does**: lists what should be saved, merged, or retired, so the agent
  can clean up memory with the user.
- **When it runs**: when the user asks to clean up memory. `vg status` shows
  how many notes and session exchanges wait (see
  [Operating Commands](#operating-commands)). Session-start recall does not
  count them. The `curate_memory` MCP prompt gives the agent the steps.
- **Tools**: `list_memory_candidates` returns candidates: `l1_note` (an
  auto-memory note no Vault keeps yet), `session_exchange` (a session exchange
  no page cites), `merge`, `retire`, and `brief`. Each call starts a new cleanup
  and allows at most 10 `inferred` proposals until the next call.
  `mark_candidates_reviewed` records candidates the user chose to skip.
- **Reads and writes**: candidates come from the index, usage records, and the
  Claude Code auto-memory folder. Skipped and handled candidates go to
  `memory/reviewed.jsonl` in the Data Home. Neither tool writes to a Vault. The
  memory write tools make the actual changes.

### Dreaming

- **What it does**: reads session exchanges that no memory page cites yet and
  proposes memories for a person to review. It also checks existing pages
  against later exchanges on the same topic and proposes corrections. It never
  publishes anything.
- **When it runs**: it is off by default. When it is on, it runs in two ways.
  - After a capture that writes a session, a background worker runs for that
    project when all of these hold:
    1. Dreaming is on (`vg dream on`).
    2. The project's last run was more than 24 hours ago.
    3. The write Vault has fewer than 10 memory proposals waiting for review.
    4. At least 20 exchanges were never judged, or their median age is over 7
       days.
  - Once a day at `run_at` local time (default 01:00), on macOS only. One
    launchd job runs every project in `vault-map.json` whose root folder
    exists, one at a time, from that root folder. This run skips condition 2
    and keeps 1, 3 and 4. If another dream run holds the lock, it waits up to
    30 minutes, then skips that project. A project that fails is logged and the
    next one still runs.
- **Command**: `vg dream on` and `vg dream off` switch it. On macOS `on` also
  installs the daily launchd job and `off` removes it. `vg dream at HH:MM` sets
  the daily time. `vg dream status` shows the settings, the judge and its
  model, whether the daily job is installed, the last run of each project, and
  how many dream proposals were accepted, rejected, or still wait.
  `vg dream run --cwd PATH` does one run by hand, and `--dry-run` judges
  without sending anything.
- **How it judges**: see [Models](#models).
- **What the code checks before sending a proposal**:
  1. The quote is in what the user typed in that exchange.
  2. A page to change was shown for that exchange, is current, is not pinned,
     and is not the project brief.
  3. An update only adds text to a page that `remember` wrote, and keeps its
     earlier evidence lines.
  4. A claim to replace is in the page.
  5. The page did not change after the judge read it, and one run changes a
     page at most once.
- **Reads and writes**: every proposal goes through the Vault's
  `review propose` with `basis` `inferred`, at most 10 per run. Settings are in
  `configs/dream.json`, runs in `logs/dream-runs.jsonl`, the daily run's output
  in `logs/dream-schedule.log`, and exchanges judged without a proposal in
  `dream/judged.jsonl`, all in the Data Home. The daily job is one plist in
  `$HOME/Library/LaunchAgents` named `io.vault-graph.dream.<hash>.plist`.

### Session fact extraction

- **What it does**: reads each captured session, extracts short facts with dates
  from each exchange, and stores them next to the session in the Vault. Search
  uses these facts to find the original exchange.
- **When it runs**: automatically after each capture that writes a session, in
  a background worker. It is on by default.
- **Command**:
  1. `vg facts on` turns it on. `--extractor llama-server|claude` picks the
     extractor. Without it the saved one is kept, else `llama-server`.
  2. `vg facts off` turns it off and keeps the chosen extractor.
  3. `vg facts status` shows whether it is on, the extractor, the job queue,
     and recorded failures.
  4. `vg facts worker` processes the queue by hand. Only one worker runs at a
     time.
  5. `vg facts backfill run` extracts facts for every Vault session part that
     has none or only v1 facts. It starts `llama-server` when it does not
     answer and stops it after. `--dry-run` lists the targets.
     `vg facts backfill on` installs a nightly job, `off` removes it, and
     `status` shows the job, the window, and the parts left per Vault.
- **Extractor in recall**: session-start recall shows one line every session,
  such as `- facts: llama-server` or `- facts: llama-server (not answering)`.
- **Reads and writes**: settings in `configs/facts.json`, jobs in
  `facts/queue/`, results cached per exchange in `facts/cache/`, and failures
  in `logs/facts-failures.json`, all in the Data Home. The Vault command
  `sessions attach-facts` writes the facts into the Vault
  ([v2 contract](contracts/vault-session-facts-v2.md),
  [v1 contract](contracts/vault-session-facts-v1.md)). vg writes no Vault file.

The extractor reads only the conversation. Tool call lines outside the user's
turns are left out. A failed job stays in the queue. Extractor and Vault
command failures retry after 30 minutes. A job the Vault rejects is removed.

### Models

Dream judging and fact extraction run a model. Nothing else in Vault Graph
does. Search, indexing, and recall call no language model.

1. **Default: a local model.** Both use a local `llama-server` at
   `http://127.0.0.1:8080` with Gemma 4
   (`$HOME/llm/models/gemma-4-31B-it-Q4_K_M.gguf`). `endpoint` and `model` in
   `configs/facts.json` and `configs/dream.json` change them. No API key is
   sent.
2. **Claude, only when you choose it.** `vg facts on --extractor claude` and
   `vg dream on --judge claude` run the logged-in Claude Code as `claude -p`
   with no tools and no MCP servers. It uses your login, not
   `ANTHROPIC_API_KEY`. The vault-graph hooks do nothing inside that child
   session.
3. **No automatic switch.** When the local server does not answer, the job or
   run fails and is tried again later. Nothing is sent to Claude. The `auto`
   extractor no longer exists. A settings file that still names `auto` reads as
   `llama-server`.
4. **No Claude API path.** No command sends a document or a session to the
   Claude API.

## Recall

### Session-start recall

- **What it does**: prints a short Markdown memory bundle for the current
  project, which Claude Code adds to the session.
- **When it runs**: automatically, from the SessionStart hook that vault-builder
  installs.
- **Command**: `vg hook session-start`. It reads the hook JSON on stdin.
  `--max-tokens` sets the token budget (default 1,500). The 9,000 character
  limit always applies. `--refresh-budget` sets how many seconds it may spend
  looking for changed files (default 2). `0` skips that scan and the
  background index.
- **Reads and writes**: reads `vault-map.json`, the index metadata of the
  linked Vaults, and the Vault files it compares with the index. It does not
  index, does not run a search, and does not load embeddings. It writes usage
  records and logs in the Data Home. It writes nothing in a Vault.

The bundle has these blocks, in order:

1. Pinned memories: current pages with `pin: true` from every linked Vault, in
   their own 400-token budget.
2. Project summary: the start of the project brief
   (`wiki/projects/<project>.md`) and the open items, decisions, and rules, in
   their own 500-token budget. Each page line starts with the page's id:
   `- [m:xxxxxxxx] title (location, day)`. A page that belongs to two of the
   lists is printed once.
3. Memory list: the five newest pages that the blocks above do not show. Each
   line starts with an id (`m:...`).
4. Change notices. They cover the pinned, summary, and listed pages.
5. How to open a page (pass the ids to the MCP tool `recall`), how many
   proposals wait for `vg review`, a brief-update reminder, the fact extractor
   line, and Vaults whose index keeps failing.

No page is printed twice in one bundle. The pages of the project summary are
recorded as `injected` usage events, like the pinned and listed pages (see
[Recall usage](#recall-usage)).

The hook never indexes. It prints memory from the index as it is, so it takes
about half a second (measured 0.45 s). It only looks for changed files of the
linked Vaults and then starts one detached `vg index` that brings them in,
with embeddings, after the hook ends. Only one such process runs at a time. A
file changed outside Vault Graph, such as a page you edited by hand or a saved
session, reaches recall and search when that background run ends. Until then
the bundle names the new pages in one line under `## 가져오는 방법`. A page
written by `remember` or accepted with `vg review` is indexed by the command
that wrote it. Exit code 3 means recall is not possible, for example because
the index is missing.

### Prompt recall

- **What it does**: when a prompt names a concept of the concept dictionary of
  a linked Vault, prints what is already decided about it before Claude
  answers: the current pages about that concept, then the concept page, then
  the current pages about a concept that a concept page ties to it. See
  [Concept links](#concept-links). Relations that only `onto` found are not
  followed until a person accepts them.
- **When it runs**: from the Claude Code UserPromptSubmit hook. **This hook is
  not registered yet.** Registering it is vault-builder work that is still
  open. Until then the command runs only when you call it by hand.
- **Command**: `vg hook prompt`. It reads the hook JSON on stdin.
- **Rules**: it prints nothing unless the match is strong: one long or
  multi-word term, or two different terms of the same page. It prints at most
  five memories for one prompt. A memory already put in this session, by
  session start or an earlier prompt, is not printed again. The command always
  exits 0, so it never blocks a prompt.
- **Reads and writes**: reads the metadata index, the Vault pages, and the
  usage records. It uses no embedding model. It appends usage records in the
  Data Home.

### Lookup tools

| MCP tool | CLI | Returns |
| --- | --- | --- |
| `recall` | - | Without `ids`: the project summary (current state, decisions, open questions, constraints, next priorities). With `ids`: the full text of the memories named. An id is the `m:...` label that session-start recall and prompt recall print. |
| `search` | `vg search` | Ranked pages with line ranges. `mode` is `knowledge` (default), `evidence`, `operating`, `audit`, or `all`. `include_retired` shows retired pages. |
| `explore_project` | - | For a coding task: code from the git repository of `cwd`, and the decisions, rules, and past work from the Vaults linked to it. |
| `trace` | `vg trace` | What led to a decision or topic and what it replaced. |

These tools read the index in the Data Home and write nothing to a Vault.

- `search` accepts `since` and `until` (YYYY-MM-DD). Results in that range come
  first. `vg search` also accepts `--when "last week"` and `--date-strict`.
  Session transcripts are evidence, so search them with `mode="evidence"`.
- `explore_project` reads the repository directly. Git lists the files,
  `git grep` picks candidates for the task's words, and only those Python and
  Dart files are parsed in memory. Nothing is registered and nothing is written
  to the repository or the Data Home. `project_path` wins over `cwd`. Outside a
  git repository it returns `not_a_git_repository`.
- Every tool takes `cwd`, the project folder. `scope` with `vault_ids` or
  `all_vaults` overrides the project's Vaults on `search`, `trace`, and
  `recall`. The CLI uses `--vault-id` and `--all-vaults`.
- Graph signals are opt-in on search: `include_graph` or `--include-graph`.

### Recall usage

Vault Graph records whether recalled memories were used, so the effect of
recall can be measured.

- Session-start recall and prompt recall record one `injected` event per
  memory they print.
- Opening a page through `recall` with `ids` or through an MCP page resource
  records `fetched`.
- `vg hook capture` reads the session transcript and records `used` when
  Claude's own output names a recalled memory by its id, its page path, or the
  file name of its page. Text that entered the session from outside never
  counts.
- `vg status` prints one line: sessions, injected, fetched, used, and the share
  of injected memories that a session opened or used.

The records are in `usage/` in the Data Home. They never change search ranking
or the order of recall.

## Concept Dictionary

The concept dictionary of a Vault is the set of names and aliases of its wiki
pages. Prompt recall matches prompts against it, and fact extraction tags facts
with it.

| Command | What it does | Model |
| --- | --- | --- |
| `vg concepts propose --vault NAME` | Proposes new concepts and aliases from phrases seen in at least `--min-parts` session parts (default 2). The proposals go to `vg review`. | none |
| `vg concepts extract PATH... --vault NAME` | Reads documents or folders of Markdown documents with `onto`, and adds the concepts and relations it finds to the Vault's concept graph. Concepts the dictionary does not have yet go to the new phrase list. | local |
| `vg concepts report --vault NAME` | Summarizes the concept graph: sizes, most connected concepts, gaps. | none |
| `vg concepts query TERM --vault NAME` | Lists the concepts whose name contains TERM, with their pages and relations. | none |
| `vg concepts path FROM TO --vault NAME` | Shows the shortest chain of relations between two concepts. | none |
| `vg concepts explain NAME --vault NAME` | Shows one concept: its names, page, and every relation with the quote that states it. | none |

### Concept links

Recall follows two kinds of lines, both read from the Vault pages with no model.

- A page is **about** a concept when the concept is one of the page's own
  aliases, the page lists it under `concepts`, the page links to the concept
  page, or the page title, summary or body names it. A body mention counts only
  for the names of a `type: concept` page.
- Two concepts are **related** when a concept page names the other under
  `related` or links to it. Concept pages change only through review, so a
  person approved each such line.

`vg concepts propose` also sends three kinds of proposals to `vg review`, each
once: an alias that `onto` found in a document for a dictionary concept, a
relation that `onto` found between two dictionary concepts (added to
`related`), and a pin for the newest of two or more current corrections or
rules about one concept. The last one is the signal that the same thing was
corrected again.

The MCP tool `recall` with `concept` returns the current pages about a concept,
the replaced ones, its neighbour concepts and the sizes of the graph. `trace`
with `concept` and `to_concept` returns the relations and the shortest chain
between two concepts.

`extract` writes nothing to the Vault. Run `vg concepts propose` to turn new
phrases into proposals, then `vg review` to accept them. The concept graph is
one JSON file per Vault under `concepts/graphs/` in the Data Home.

`extract` runs `onto`, the tool in `packages/ontology-extraction`
([README](../packages/ontology-extraction/README.md)). Install it first:
`uv tool install ./packages/ontology-extraction`. About `onto`:

1. It uses only a local `llama-server`. `--model` and `--base-url` are passed
   through.
2. It wraps the document text as untrusted data and tells the model not to
   follow instructions inside it.
3. When a response is cut off at the token limit, it splits the input in half
   and extracts each half again.
4. `--include-review` also keeps the items `onto` marked for review, not only
   the ones it accepted.

## Operating Commands

| Command | What it does |
| --- | --- |
| `vg setup` | Registers every Vault in `vault-map.json` (or one with `--vault`), creates the Data Home, indexes, and with `--mcp` registers the MCP server for `--agent claude` or `codex`. `--no-index` skips indexing. `--dry-run` writes nothing. |
| `vg index` | Builds or refreshes the index. `--vault-id ID`, `--all-vaults`, `--full`, `--dry-run`, `--no-vector`, `--graph-backend`. Only changed files are read unless `--full`. |
| `vg status` | Reports Vaults, index freshness, backend health, the project's default write Vault, and the recall usage line. `--format json`. It also lists each index, model, or MCP registration problem with the one command that fixes it, and what waits for you (below). |
| `vg serve --mcp` | Starts the local stdio MCP server. Agent MCP configs written by `vg mcp register` run this command. |
| `vg mcp register`, `vg mcp unregister` | Adds or removes the `vault-graph` server in an agent MCP config file. |
| `vg embedding list`, `vg embedding use NAME` | Shows or selects the embedding model. `use` downloads it if missing. |
| `vg reranker use`, `vg reranker off` | Turns the cross-encoder reranker on or off. `use` downloads the model if missing. |

Indexing never changes Vault files. An index run that fails in the vector or
graph step ends with a nonzero exit and keeps the completed earlier steps.

`vg --help` lists the 15 commands in three groups, each with a one-line
description:

1. Memory: `review`, `search`, `trace`, `status`.
2. Setup and settings: `setup`, `facts`, `dream`, `embedding`, `reranker`,
   `concepts`.
3. Run by hooks and agents: `hook`, `serve`, `mcp`, `index`, `session`.

`vg status` is short by default: the recall usage line, the problems with
their fix, the `waiting` section, and vault-map warnings. It reads no index.
`vg status --verbose` adds every index, model and vault-map detail line, and
takes a few seconds on a large Vault.

The `waiting` section comes after the problems. It has two kinds of
lines:

1. `review`: one line per Vault with memory proposals that wait for approval.
   The action is `vg review`.
2. `cleanup`: the notes and session exchanges of the current folder's project
   that wait for memory cleanup. The action is to say "기억 정리해" to Claude.
   This count has a 3 second limit. Over it, the line says the count was
   skipped.

```text
waiting: 2
  review: my-vault 7 proposals. Run `vg review`.
  cleanup: 4 notes, 480 session exchanges. Say "기억 정리해" to Claude.
```

With `--format json` the same items are in the `waiting` list, each with
`kind`, `vault_id`, `count`, and `action`.

## MCP Resources And Prompts

The server exposes read-only resources:

```text
vault://{vault_id}/documents/{path}
vault://{vault_id}/pages/{path}
vault://{vault_id}/sources/{id}
vault://{vault_id}/concepts/{name}
vault://{vault_id}/decisions/{id}
vault://{vault_id}/issues/{id}
vault://{vault_id}/timeline/recent
vault://{vault_id}/context/current
vault://{vault_id}/graph/entities/{id}
```

It has one prompt, `curate_memory`: the steps for a memory cleanup with
`list_memory_candidates` and the memory write tools.

Treat all output as working context. Durable changes go through the Vault's own
commands.

## Context Pack Shape

A context pack is the internal structure `explore_project` uses to collect
Vault evidence inside a token budget. No command or tool returns a pack on its
own. `tests/test_context_pack_docs_contract.py` compares the top-level fields
below with the code. The nested shapes are in [SPEC.md](SPEC.md) §7.

Minimum JSON shape:

```json
{
  "context_pack_schema_version": "context-pack-v1",
  "pack_id": "sha256-of-canonical-pack-identity",
  "goal": "Implement GraphRAG MVP",
  "scope": {},
  "vaults": [],
  "vault_revisions": [],
  "backend": {},
  "retrieval_policy_version": "retrieval-policy-v1",
  "budget": {},
  "store_revisions": [],
  "generated_at": "2026-06-04T00:00:00+09:00",
  "current_state": [],
  "relevant_pages": [],
  "relevant_sources": [],
  "decisions": [],
  "constraints": [],
  "open_questions": [],
  "warnings": [],
  "evidence": []
}
```

## What Was Removed

These are no longer part of Vault Graph. Older documents and logs may still
name them.

- CLI: `ask`, `context`, `related`, `projection-audit`, `watch`, `code`,
  `harness`, `project`, `serve --http`, `concepts pilot`, `session migrate`,
  `mcp config`, `init`, and `vault`. `decision-trace` is now `trace`. `vg setup`
  creates the Data Home and registers Vaults, and `vg status` lists them.
- MCP tools: `ask_vault`, `build_context_pack`, `check_index_status`,
  `explain_result`, `find_related`, `get_recent_changes`, and
  `get_open_questions`. `search_vault` is now `search`,
  `get_decision_trace` is now `trace`, and `summarize_project_memory` is now
  `recall`.
- The HTTP server and its REST API.
- Code repository registration and the code index. `explore_project` reads the
  git repository of `cwd` directly.
- The `auto` fact extractor.

## Guarantees

- Vault Graph never edits a Vault file. Every Vault change runs a Vault
  command.
- An inferred fact is published only after a person accepts it with
  `vg review`.
- Search, indexing, and recall run on this computer and call no language
  model.
- No document or session is sent to Claude unless you chose the `claude`
  extractor or judge.
- Indexes can be deleted and rebuilt from the Vaults.
