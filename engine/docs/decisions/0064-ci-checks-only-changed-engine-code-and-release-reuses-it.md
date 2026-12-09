# CI checks only changed engine code, and a release reuses the check of `main`

Status: Asked for by the user on 2026-12-09: CI runs the needed checks as fast as it can, and a release does not repeat what CI did. Built. It replaces the part of [decision 0033](0033-release-tags-and-install-script.md) that has `release.yml` run `cargo xtask ci` and `ci.yml` build the asset.

## Context

- A pull request waited 4 to 7 minutes. Half of it built the release asset, which `release.yml` built again.
- A pull request that changed only documents or `packages/` ran every Rust check.
- `release.yml` ran `cargo xtask ci` on code that CI on `main` had already checked.
- The `main` ruleset requires the check `verify`, so a workflow that does not start blocks the merge.

## Decision

- The `verify` job of `ci.yml` always starts. Its first step, `.github/scripts/engine-changed.sh`, compares the change with the base of the pull request or the commit before the push. When no file under `engine/` other than a `.md` file changed, and neither `ci.yml` nor that script changed, the other steps are skipped and the job passes. When there is no commit to compare with, every check runs.
- `ci.yml` does not build the release asset or try the install script.
- A new run cancels an older run of the same pull request. Runs on `main` are not cancelled.
- `release.yml` does not run `cargo xtask ci`. `.github/scripts/engine-checked.sh` finds the last commit that changed engine code and looks for a passed push run of `ci` on that commit or on a later commit up to the release commit, whose `Check` step ran and passed. Without one the release stops.
- `release.yml` still builds the asset, installs it into an empty home folder and checks its version, because CI no longer does.

## Why

- Every later commit up to the release commit carries the same engine code, so a check on any of them is a check of the code that is released.
- The job always starts, so the required check is reported for every pull request.

## Rejected alternatives and open points

- A `paths` filter on the workflow would skip the job and leave the required check missing.
- A file outside `engine/` that changes what the checks see would not start them. No such file exists now. One that appears is added to both scripts.
