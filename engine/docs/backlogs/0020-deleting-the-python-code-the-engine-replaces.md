# 0020. Deleting the Python code the engine replaces

- Status: Done
- Area: Cleanup
- Added: 2026-12-08
- Closed by: [pull request 55](https://github.com/cutehackers/vault-graph/pull/55)

## What was missing

The Python packages the engine replaces were still in the repository.

## Why it matters

Two implementations of one thing invite changes in the wrong one.

## Done when

The user names what is replaced, and that code and its tests are removed in commits of their own.

## Where it is written

- [decision 0007](../decisions/0007-same-repo-new-folder.md)

## Notes

- 2026-12-08: the user had everything outside `engine/` that the engine does not use removed: `src/`, `tests/`, `packages/`, `pyproject.toml`, `uv.lock`, `scripts/`, `configs/` and the Python documents under `docs/`. The root `README.md`, `AGENTS.md` and `CHANGELOG.md` were rewritten for the engine. The installed `onto` tool was built from `packages/ontology-extraction`, which is gone with the rest.
