# AGENTS.md

## What this repository is

The product of this repository is the `vg` engine in `engine/`, a Rust workspace. It keeps the rules and facts of a project as a knowledge graph, checks an agent's tool calls against the rules, and gives the agent the facts that relate to a prompt.

[engine/ARCHITECTURE.md](engine/ARCHITECTURE.md) is the source for how the engine works. A mismatch between that document and the code is a bug. Each decision is in [engine/docs/decisions/](engine/docs/decisions/), and what is not built is in [engine/docs/backlogs/](engine/docs/backlogs/).

`packages/` holds six Python packages that work on their own. The engine does not use them and CI does not check them. Each has its own tests: run `uv sync --all-packages --all-extras` in `packages/`, then `uv run --no-sync pytest` in a package folder. `ontology-extraction` is synced on its own.

## Boundaries

- Checking never calls a model. `vg-verify` does not depend on `vg-build` or `vg-reason`.
- Only an extraction command in `vg-build` may call a model. A person starts it, it writes proposals only, and nothing it writes takes effect before a person approves it ([0084](engine/docs/decisions/0084-document-extraction-joins-the-build-stage.md)).
- Only a rule blocks a tool call. A fact informs.
- A rule that a model extracted blocks nothing until a person approves it.
- The engine reads a Vault and never writes to it.
- An upper layer calls lower layers only: `vg-cli`, `vg-verify`, `vg-build`, `vg-reason`, `vg-store`, `vg-model`.

## Before you finish a change

Run this in `engine/`. CI runs the same command.

```sh
cargo xtask ci
```

It runs the layer check, the test weakening check, the comment check, the name check, fmt, clippy, the license check, the tests, an end to end check of the built `vg`, and checks that the generated schema files are current. `cargo xtask ci lint` and `cargo xtask ci test` run the two halves, and CI runs them as two jobs. Removing tests or assertions fails the weakening check unless the pull request body has a line `Test-Change: <reason>`. `cargo xtask install-hooks` installs the pre-commit and pre-push hooks. After a change to what the model receives, run `cargo xtask schema`.


## Code rules

The full list is under "Names" and "Code rules" in [engine/ARCHITECTURE.md](engine/ARCHITECTURE.md).

- Code carries no comments, in tests too. A name says what a thing is, and a decision record says why.
- No suffix that says nothing (`Manager`, `Helper`, `Util`, `Data`, `Info`) and no abbreviation (`cfg`, `ctx`).
- A function name starts with a verb. A yes-or-no function starts with `is_` or `has_`.
- Library crates use `thiserror` and contain no `unwrap`, `expect` or `panic!`. `unsafe` is forbidden.
- A dependency that allows only LGPL, GPL or AGPL fails the license check.

## Documents

- Engine documents are written in English, short, and in plain words.
- A change in behaviour updates `engine/ARCHITECTURE.md` in the same change. A new decision gets a file in `engine/docs/decisions/` and a row in its README.
- A check made in a real session is recorded in [engine/docs/verification.md](engine/docs/verification.md).

## Release

The steps are in [docs/PUBLISH.md](docs/PUBLISH.md). A person chooses the version and starts the `release` workflow. An agent does not tag or publish on its own.
