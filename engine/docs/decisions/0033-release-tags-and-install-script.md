# Engine releases use `engine-v` tags, one asset and an install script

Status: Confirmed by the user (decisions 25 and 26 of the third goal), details decided while building. The version number is the user's decision. The user approved `0.1.0` for the first release, and `engine/Cargo.toml` carries it. On 2026-12-08 the user approved that a manual workflow run creates the tag after the checks, and that the Python workflows are replaced. The first release, `engine-v0.1.0`, was made on 2026-12-08 on the user's word

## Decision

A person runs `.github/workflows/release.yml` with a version. On an Apple Silicon runner it checks that the version equals the one in `engine/Cargo.toml`, that the tag `engine-vX.Y.Z` is unused and that the commit is on `main`. Then it runs `cargo xtask ci`, builds the asset and tries the install script with it. Only after all of that it creates the tag and a GitHub release with `vg-aarch64-apple-darwin.tar.gz` and its `.sha256` file. A failed run leaves no tag. `.github/workflows/ci.yml` runs the same checks on every pull request. The steps for a person are in `docs/PUBLISH.md`, and `publish.sh` opens the pull request that carries a new version.

`engine/install.sh` finds the newest release whose tag starts with `engine-v`, downloads the asset, checks the SHA-256 and runs `vg install` from the download. `vg install` is the one implementation of the install steps: it renames a `vg` that is not this engine to `vg-py`, repoints the settings that named it, and copies itself to `~/.local/bin/vg`. `cargo xtask install` runs the same command after building.

## Why

The repository holds older releases of the Python tool under `vX.Y.Z` tags, up to `v0.8.2`. A prefix keeps the engine's `0.1.0` apart from them. The tag is created after the checks because a tag is never moved or deleted, so a tag pushed before a failed build would stay without a release. One asset and no package manager matches the decision to support Apple Silicon Macs only.

## Rejected alternatives and open points

- Homebrew, Linux and Windows builds: out of scope by the goal.
- Signing and notarization: not done. A file downloaded with `curl` is not quarantined, and the linker signs the binary ad hoc.
- A release started by a pushed tag: the first shape. Replaced on 2026-12-08, because a failed build left a tag behind.
- The Python tool's `ci` and `release` workflows, `publish.sh` and release guide: no longer used. The guide is kept in `docs/archive/PUBLISHING-python.md`, and the two tests that checked them were removed.
- The engine release is marked as the latest of the repository, since the Python tool is no longer released.
