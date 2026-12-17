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
- **Property tests** for `extract_bash_commands`: no panic on any text, a quoted string never becomes a command, and every command of a chain is found in order.
- **Hermetic tests.** Tests run with no global git config and no update check, with `--locked`. Third-party actions are pinned by commit. Every job has a time limit.
- **Test runner.** `cargo nextest` runs the tests when it is installed, with no retries, so a flaky test fails the run. Doc tests run apart. Without nextest, `cargo test` runs.
- **Timing.** Each step prints its seconds and writes them to the job summary.
- **Hooks.** `cargo xtask install-hooks` writes a pre-commit hook (comments, names, fmt) and a pre-push hook (the `lint` group). A hook that xtask did not write is never overwritten.
- **Nightly.** The property tests with many cases, mutation testing of `vg-verify`, and a release asset build with an install into an empty home folder.

## Why

The gate was one serial job that spent 90 of 97 seconds in the tests, ran only on macOS, and checked no layer rule that AGENTS.md states. A timing flake in a test reached `main`. A gate that cannot reject a weakened test or a broken layer cannot let a change merge without a person reading it.

## Rejected alternatives and open points

- Auto-merge by risk tier is not built. It needs weeks of data: revert rate, escaped defects, human overrides.
- Linux runs the `test` group but cannot fail the workflow. It was not run on Linux before this change. Make it required after it is green for a while.
- The `perf` job runs `cargo xtask measure` and cannot fail the workflow. A shared runner is noisy. Budgets come from the recorded numbers.
- nextest retries are off. Turning them on would hide a flake that a ticket should fix.
- The nextest path and the nightly workflow were not run before this change.
- The dev edge `vg-build` to `vg-verify` points from a lower layer to an upper one. It stays until the test that needs it moves.
