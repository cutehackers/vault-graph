# The merge gate checks structure, behaviour and the tests themselves

Status: Asked for by the user. Built. Auto-merge is not built.

## Decision

`cargo xtask ci` has two groups that CI runs as parallel jobs. A last job named `verify` passes only when both passed, so branch protection needs one name.

- `lint`: the layer check, the test weakening check, the comment check, the name check, fmt, clippy, the license check and the schema check.
- `test`: the tests, an end to end check of the built `vg`, and the self-check of this repository.

New checks:

- **Layer check.** `cargo metadata` gives the crate edges. A table in `xtask/src/layers.rs` lists what each crate may use. `vg-verify` may not use `vg-build` or `vg-reason`, even in dev. A crate missing from the table fails. One dev edge, `vg-build` to `vg-verify`, is allowed by name.
- **Test weakening check.** A change fails when it removes more tests or assertions than it adds, or adds `#[ignore]`. A pull request body line `Test-Change: <reason>` waives it. The check compares the working tree with the merge base.
- **End to end check.** The built `vg` reads real hook input and must deny, allow and nest as the rules say: a plain command, a quoted string, a chain, a pipe and a nested shell.
- **Hermetic tests.** Tests run with no global git config and with `--locked`. Third-party actions are pinned by commit. Every job has a time limit.
- **Timing.** Each step prints its seconds and writes them to the job summary.

## Why

The gate was one serial job that spent 90 of 97 seconds in the tests and checked no layer rule that AGENTS.md states. A timing flake in a test reached `main`. A gate that cannot reject a weakened test or a broken layer cannot let a change merge without a person reading it.

## Rejected alternatives and open points

- Auto-merge by risk tier is not built. It needs weeks of data: revert rate, escaped defects, human overrides.
- CI runs on Linux. macOS runners were not assigned, so jobs on them never started. The release asset is still built on macOS.
- Not built until the gate has run green on real pull requests: a macOS test job, a performance job, nextest, property tests, mutation testing and git hooks.
- The dev edge `vg-build` to `vg-verify` points from a lower layer to an upper one. It stays until the test that needs it moves.
