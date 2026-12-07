# Engine releases use `engine-v` tags, one asset and an install script

Status: Confirmed by the user (decisions 25 and 26 of the third goal), details decided while building. The version number is the user's decision. The user approved `0.1.0` for the first release, and `engine/Cargo.toml` carries it. No tag is pushed until the user says so

## Decision

A tag `engine-vX.Y.Z` starts `.github/workflows/engine-release.yml`. It builds the binary on an Apple Silicon runner, checks that the tag equals the version in `engine/Cargo.toml`, tries the install script with the built asset, and attaches `vg-aarch64-apple-darwin.tar.gz` and its `.sha256` file to a GitHub release of the tag. A manual run of the workflow builds the same asset as a workflow artifact without a release.

`engine/install.sh` finds the newest release whose tag starts with `engine-v`, downloads the asset, checks the SHA-256 and runs `vg install` from the download. `vg install` is the one implementation of the install steps: it renames a `vg` that is not this engine to `vg-py`, repoints the settings that named it, and copies itself to `~/.local/bin/vg`. `cargo xtask install` runs the same command after building.

## Why

The repository also publishes the Python tool under `vX.Y.Z` tags, so "latest release" is not the engine. A prefix keeps both apart. One asset and no package manager matches the decision to support Apple Silicon Macs only.

## Rejected alternatives and open points

- Homebrew, Linux and Windows builds: out of scope by the goal.
- Signing and notarization: not done. A file downloaded with `curl` is not quarantined, and the linker signs the binary ad hoc.
- The release is not marked as the latest of the repository, so the Python releases keep that mark.
