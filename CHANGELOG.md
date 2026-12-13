# Changelog

Each engine release lists its user-visible changes, newest first. The tag of a release is `engine-vX.Y.Z`.

## Unreleased

- Approved specs reach the code. `vg intent import` reads the blocks of a bake spec into `.vg/ontology/intent/`, and bake runs it when a spec is approved. Nothing in this list calls a model, and nothing blocks.
- Before Claude reads or changes a file, the hook hands it the approved spec items of that file, invariants and decisions first, at most five. The text names the file, so files written together are told apart. An item is tied to a file by the `at` of its block, by the files of its work record, and by the history of the record branch. A spec without work records ties its invariants to every file it names.
- `vg why <file>[:<line>]` shows the spec items of a file or a line: the definition around the line, the commit that brought it, and each item with who decided it and where its spec is.
- `vg new-links` lists the links a branch adds that no spec has, and the end of an answer in Claude Code asks for one sentence about them: part of the spec, or an implementation detail. A link is found from the places the specs name, with no concept map, and a spec concept that starts to use a code file outside every spec is listed with the path of that file. `vg new-links draft | bake spec amend` adds the chosen ones to the spec.
- `vg trace record` keeps, for each commit of the record branch, the line and the commit that show a promise held. It starts by itself after the branch moves. When a recorded line leaves the code, `vg verify` and `vg doctor` print a `Drift` warning and the file hook says so.
- `vg verify` judges design relations from the places the specs name, so `.vg/ontology/concepts` is optional. A relation also converges on a name imported through one file, with `via <file>` in the evidence.
- `vg verify`, `vg new-links` and `vg trace record` read the files of a commit through one `git` process instead of one per file.
- `vg verify` checks the promises of imported specs against the code and prints an Intent layer section: each line names the result, the spec block, the file and one line of code as evidence. A missing definition, a missing link between two concepts of `.vg/ontology/concepts`, a failed invariant test, or a map line that cannot be read fails the run, so a repository that already runs `vg verify` in CI can see new failures. `--test-report` reads a JUnit XML report. The code is read with ast-grep for Rust, TypeScript, JavaScript, Python, Go, Java, YAML and Dart. A link between two concepts counts only when an import or a path in a string points to a file of the other concept, so a name that another module or a library also defines does not pass.
- The Python tool was removed from the repository: its code, tests, settings and documents. The six packages in `packages/` stay, and five of them now share the uv workspace in `packages/pyproject.toml`. The tool remains in the git history at the tag `v0.8.2`.

## 0.1.0 (2026-12-08)

The first release of the engine, a single binary `vg` for Apple Silicon Macs.

- `vg setup` connects a repository to Claude Code: four hooks and the `vg` MCP server.
- A tool call that breaks a published rule is stopped before it runs. A check calls no model and takes about 0.005 seconds.
- Claude records, reviews and fixes rules through MCP tools. Approving a rule, changing a rule and letting one blocked call run once each ask the person in a Claude Code dialog.
- A rule can have exceptions, and every command of a command line is judged on its own.
- `vg build` builds terms, facts and rules from documents with a local model server. `vg view` writes the graph as one HTML file.
- `vg vault` links a Vault for reading. The engine never writes to a Vault.

## Before the engine

Tags `v0.1.0` to `v0.8.2` are releases of the Python tool. Their notes are on the GitHub release pages.
