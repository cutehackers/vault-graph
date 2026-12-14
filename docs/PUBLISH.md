# Publishing vg

`vg` is the Rust engine in `engine/`. A release is one file for Apple Silicon Macs, `vg-aarch64-apple-darwin.tar.gz`, attached to a GitHub release with the tag `engine-vX.Y.Z`.

## Steps

1. Choose the version. The repository owner decides it.
2. Open the pull request that carries the version:

   ```bash
   tools/publish.sh -v X.Y.Z
   ```

   Run it from a clean `main`. It sets the version in `engine/Cargo.toml` and `engine/Cargo.lock`, pushes the branch `release-vX.Y.Z` and opens the pull request. Skip this step when `engine/Cargo.toml` already says the version, as it does for `0.1.0`.
3. Wait for the `ci` check, then merge the pull request into `main`.
4. Run the `release` workflow, in GitHub Actions or with:

   ```bash
   gh workflow run release -f version=X.Y.Z
   ```

5. Check the result on a Mac:

   ```bash
   curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
   vg --version
   ```

## What the workflows do

| Workflow | Starts when | Does |
| --- | --- | --- |
| `ci` | A pull request, or a push to `main` | Runs `cargo xtask ci` when a file under `engine/` other than a `.md` file changed. Otherwise it passes in seconds. |
| `release` | A person runs it | Checks that `ci` on `main` passed on the engine code it releases, builds the release file, installs it into an empty home folder, then creates the tag and the release. |

## What keeps a release safe

- Only the `release` workflow creates a tag. Nobody pushes one by hand.
- The tag is created after every check has passed. A failed run leaves no tag and no release.
- The run stops when the version differs from `engine/Cargo.toml`, when the tag already exists, when the commit is not on `main`, or when no passed `ci` run on `main` checked its engine code.
- A tag is never moved or deleted. A bad release is followed by a new version.
- The workflows use no secret other than the default `GITHUB_TOKEN`.

## When a run fails

Read the failed step, fix it in a new pull request and run `release` again with the same version. Nothing has to be cleaned up, because no tag exists yet.

## Trying the release file without a release

```bash
cd engine
cargo xtask dist
HOME="$(mktemp -d)" VG_DIST="$PWD/target/dist/vg-aarch64-apple-darwin.tar.gz" sh install.sh
```

## Older releases

Tags `v0.1.0` to `v0.8.2` belong to the Python tool, which is no longer released. Its code and release guide were removed from the repository and remain in the git history at the tag `v0.8.2`. The reasons for the engine's release shape are in [engine decision 0033](../engine/docs/decisions/0033-release-tags-and-install-script.md).
