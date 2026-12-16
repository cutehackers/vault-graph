<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/logo-light.svg">
    <img alt="vault-graph" src="docs/assets/logo-light.svg" width="440">
  </picture>
</p>

<p align="center">
  English | <a href="README-kr.md">한국어</a>
</p>

<p align="center">
  <strong>A deterministic knowledge &amp; guardrail engine for coding agents.</strong><br>
  Enforce team rules before commands run, inject anchored design context as files open, and verify code against specs — in milliseconds, with zero LLM calls inside the engine.
</p>

---

## How it works

<p align="center">
  <img alt="How vault-graph works" src="docs/assets/overview.svg" width="100%">
</p>

- **Zero model calls in the engine**: Your coding agent proposes structured knowledge via `vg_propose`; `vg` runs deterministic quote grounding, frame checks, pre-reasoning, and index compilation.
- **Only approved rules block**: Facts and specs inform and never halt a tool call. Agent-proposed rules block nothing until a person approves them.
- **Git-native originals**: Human-readable files under `.vg/ontology/` (`frame.toml`, `*.jsonl`, `intent/*.json`) compile into a fast 4-section binary cache (`.vg/cache/graph.idx`) that is always safe to delete and rebuild.

## Where vault-graph fits

Tools like **`CLAUDE.md`**, **`CodeGraph`**, and **`Graphify`** are well-established and solve real problems very well — `CodeGraph` excels at fast symbol-level code navigation and token reduction, and `Graphify` excels at turning mixed code and docs into rich explorable context graphs.

**`vault-graph` occupies a different, complementary slot: a deterministic verification and enforcement engine.** It delegates unstructured extraction to your coding agent, then compiles human-approved knowledge into a pure-Rust binary index to enforce rules and verify code in milliseconds — with identical output for the same input every time.

| Focus | `CLAUDE.md` / rules files | `CodeGraph` | `Graphify` | **`vault-graph (vg)`** |
| --- | --- | --- | --- | --- |
| **Primary strength** | Zero-setup prompt guidance | Fast AST code navigation &amp; token savings | Mixed code + doc knowledge exploration | **Deterministic rule enforcement &amp; spec verification** |
| **Engine LLM calls** | None | None | Used for doc/semantic graph | **0** (extraction delegated to your coding agent) |
| **Pre-execution blocking** | Prompt instruction | — | — | **Bash AST + entity kind/relation gate (~2.8 ms)** |
| **Context delivery** | Loaded with prompt | On-demand MCP query | On-demand MCP / report | **Automatic hook injection on file/test open (~3.6 ms)** |
| **Human approval gate** | Manual text edits | Deterministic AST | `EXTRACTED` / `INFERRED` graph | **Quote-checked proposals; nothing blocks until approved** |
| **Code-vs-spec checks** | — | Impact / caller lookup | Structural graph queries | **`vg verify` / `pre-push` (AST, optional `.scip`, JUnit, drift)** |
| **Team workflow** | Markdown diff | Local index | Generated graph files | **Git-native `.vg/ontology/` text + `vg diff` PR review** |

You can use `vg` on its own or alongside a code-navigation graph tool: let navigation tools help the agent explore *what the code is*, and let `vg` deterministically enforce *what the team decided it must (and must not) do*.

## Install

Install the single `vg` binary (CLI + built-in MCP server) into `~/.local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

- **Apple Silicon Mac**: downloads the latest `engine-v*` release binary with SHA-256 verification.
- **Linux / Intel Mac / pre-release** (or `VG_FROM_SOURCE=1`): automatically builds and installs from source via `cargo`.
- Re-run the same command anytime to update (or `cd engine && cargo xtask install` from a local clone).

## Setup

### 1. Connect a project

Run `vg setup` at the root of any repository (Claude Code is connected by default):

```sh
vg setup                        # Claude Code (default, solo mode — git status stays clean)
vg setup --cursor               # Claude Code + Cursor
vg setup --codex                # Claude Code + Codex CLI
vg setup --claude --git-hooks   # Combine flags (Claude Code + pre-push `vg verify` hook)
vg setup --cursor --git-hooks   # Combine flags (Claude Code + Cursor + pre-push hook)
```

When you are ready to share rules and specs with your team, run `vg share` and commit `.vg/`, `.claude/settings.json`, and `.mcp.json`.

### 2. Allow MCP & seed your first rules

Open your coding agent in the project and allow the `vg` MCP server. Then either bootstrap from existing docs and code:

```text
Analyze this project's docs and code, then propose the initial vg ontology (entities, kinds, relation schemas) and team rules.
```

Or state a rule directly in your own words:

```text
Team rule: never force push to main. Open a pull request instead.
```

- **Direct user rules** publish immediately.
- **Agent proposals** never interrupt your coding turns (a quiet 1-line digest appears at turn end; review in bulk before a PR).

### 3. Daily commands

```sh
vg review open           # editable browser viewer (schema, facts, bulk new-links, undo)
vg verify                # verify rules, specs, and forbidden dependencies against code
vg why path/to/file:12   # inspect invariants, decisions, and facts anchored to a file or line
vg doctor                # diagnose binary, hooks, MCP, and ontology health
```

## Documents

| Document | For |
| --- | --- |
| [docs/guide/index.html](docs/guide/index.html) | Interactive 4-stage visual guide (offline HTML, Korean) |
| [engine/docs/team.md](engine/docs/team.md) | Teammates working in a repository that uses `vg` |
| [engine/docs/adopting.md](engine/docs/adopting.md) | Adopting `vg` and maintaining project ontology &amp; rules |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | Engine architecture and internals |
| [engine/docs/decisions/](engine/docs/decisions/) | Architecture decision records (ADRs) |
| [engine/docs/verification.md](engine/docs/verification.md) | Benchmarks and verification records |
| [docs/PUBLISH.md](docs/PUBLISH.md) | Release process |

## Develop

The engine is a Rust workspace in `engine/`:

```sh
cd engine
cargo xtask ci        # run all CI checks
cargo xtask install   # build and install release binary
```

## License

[LICENSE](LICENSE)
