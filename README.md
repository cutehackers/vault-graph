# vault-graph

English | [한국어](README-kr.md)

`vg` keeps the rules and facts of a project as a knowledge graph and checks Claude Code against them. It stops a tool call that breaks a rule before the call runs, and it gives Claude the facts and past decisions that relate to the prompt.

- A check calls no model. The same call always gets the same verdict, in about 0.005 seconds.
- Only a rule blocks. A rule that a model extracted blocks nothing until a person approves it.
- The rules are text files in `.vg/ontology/`. A team reviews and merges them like code.

## Install

On a Mac with Apple Silicon:

```sh
curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
```

The script downloads the newest `engine-v` release, checks its SHA-256 and installs `vg` in `~/.local/bin`. Run it again to update.

## Start

Run this at the top folder of a repository, then start Claude Code there and allow the `vg` MCP server.

```sh
vg setup
```

Say a rule in your own words, for example "Team rule: never force push to main." Claude records it, and from then on Claude Code refuses the command.

## Documents

| Document | For |
| --- | --- |
| [engine/docs/team.md](engine/docs/team.md) | A teammate who works in a repository that uses `vg` |
| [engine/docs/adopting.md](engine/docs/adopting.md) | The person who adds `vg` to a repository and maintains its rules |
| [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) | How the engine is built |
| [engine/docs/decisions/](engine/docs/decisions/) | Each decision, its reason and the rejected alternatives |
| [engine/docs/backlogs/](engine/docs/backlogs/) | What is decided and not built |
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
