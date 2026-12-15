# vault-graph

English | [한국어](README-kr.md)

`vg` keeps a project's ontology (entities, kinds, relation schemas, facts), rules, and design specs in one deterministic knowledge graph and connects it to your coding agent (Claude Code, Codex CLI, or Cursor). It blocks tool calls that break a rule before they run, injects the right rules, facts, and spec promises when you prompt or open a file, and verifies code against approved specs.

- **Zero model calls in the engine.** Your coding agent extracts and proposes knowledge; `vg` verifies, pre-reasons, and checks deterministically (~5 ms per tool call).
- **Only rules block.** Facts and specs inform. Agent-proposed items block nothing until a person approves them.
- **Git-native text originals.** Rules, entities, facts, schemas, and specs live in `.vg/ontology/` (`frame.toml`, `*.jsonl`, `intent/*.json`) and are reviewed and merged like code.

## One-shot install (once per machine)

Install the single `vg` binary (CLI + built-in MCP server) into `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

- **Apple Silicon Mac**: Downloads the latest `engine-v*` release binary and verifies its SHA-256 checksum.
- **Linux / Intel Mac / pre-release** (or `VG_FROM_SOURCE=1`): Automatically falls back to building and installing from source with `cargo`.
- Re-run the same command to update (or `cd engine && cargo xtask install` from a local clone).

## Start in 5 minutes

### 1. Connect each project

Run `vg setup` at the root of any repository where you want to use `vg` (Claude Code is connected by default — no `--claude` flag needed):

```sh
vg setup                         # Claude Code (default, solo mode)
vg setup --cursor                # Claude Code + Cursor
vg setup --codex                 # Claude Code + Codex CLI
vg setup --git-hooks             # Also install a non-destructive pre-push `vg verify` hook
```

`vg setup` starts in **solo mode** (personal files only; `git status` stays clean). When ready to share with your team, run `vg share` and commit `.vg/`, `.claude/settings.json`, and `.mcp.json`.

### 2. Allow the `vg` MCP server

Open Claude Code (or Cursor / Codex CLI) in the repository and allow the `vg` MCP server when prompted.

### 3. Add rules, ontology, and specs

Ask your agent to bootstrap the project graph from existing docs and code:

```text
Analyze this project's docs and code, then propose the initial vg ontology (entities, kinds, relation schemas) and team rules.
```

Or state a rule directly in your own words:

```text
Team rule: never force push to main. Open a pull request instead.
```

- **Direct user rules** take effect immediately.
- **Agent proposals** wait for your approval without interrupting your coding turns (a quiet 1-line digest appears at turn end by default; review in bulk before a PR with `vg review open` or `vg review`).
- From then on, forbidden commands are blocked before execution, and opening source or test files automatically surfaces relevant rules, facts, invariants, and acceptance criteria.

### 4. Inspect, review, and verify anytime

```sh
vg review open           # open editable browser viewer (nested schema, facts, bulk new-links, undo)
vg view --open           # open read-only standalone HTML graph viewer
vg verify                # verify rules, ontology, and specs against code
vg why path/to/file:12   # show invariants, decisions, and facts for a file or line
vg doctor                # diagnose installation, rules, hooks, and MCP setup
```

## Documents

| Document | For |
| --- | --- |
| [docs/guide/index.html](docs/guide/index.html) | Interactive 4-stage visual guide (offline HTML, Korean) |
| [engine/docs/team.md](engine/docs/team.md) | A teammate working in a repository that uses `vg` |
| [engine/docs/adopting.md](engine/docs/adopting.md) | The person who adds `vg` to a repository and maintains its ontology and rules |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | How the engine is built |
| [engine/docs/decisions/](engine/docs/decisions/) | Each decision, its reason, and the rejected alternatives |
| [engine/docs/backlogs/](engine/docs/backlogs/) | What is decided and not built yet |
| [engine/docs/verification.md](engine/docs/verification.md) | Measured times and what was checked in real sessions |
| [docs/PUBLISH.md](docs/PUBLISH.md) | How a release is made |

## Develop

The engine is a Rust workspace in `engine/`.

```sh
cd engine
cargo xtask ci
```

`cargo xtask ci` runs every check that CI runs. `cargo xtask install` builds the release binary and installs it.

## Python packages

`packages/` holds six Python packages that work on their own. The engine does not use them. Each has its own README and tests.

| Package | Does |
| --- | --- |
| [ontology-extraction](packages/ontology-extraction/) | The `onto` tool: extracts terms and relations from documents with a local model |
| [graph-search](packages/graph-search/) | Bounded traversal over a directed graph the caller supplies |
| [graph-document](packages/graph-document/) | A rebuildable graph of facts extracted from parsed documents, kept in SQLite |
| [text-embeddings](packages/text-embeddings/) | Text embedding contracts and an optional FastEmbed provider |
| [vector-search](packages/vector-search/) | A local vector store, written with Chroma and read with SQLite |
| [vector-index](packages/vector-index/) | Incremental indexing of prepared text items into a vector store |

Five of them share the uv workspace in `packages/pyproject.toml`. `ontology-extraction` has its own lock file.

```sh
cd packages
uv sync --all-packages --all-extras
cd graph-search && uv run --no-sync pytest
```

## History

Tags `v0.1.0` to `v0.8.2` are the Python tool this repository held before the engine. Its code was removed, except the six packages above, and remains in the git history at `v0.8.2`. Engine releases use `engine-vX.Y.Z` tags.

## License

[LICENSE](LICENSE)
