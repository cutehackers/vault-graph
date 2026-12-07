#!/bin/sh
# Installs the vault-graph engine as `vg` in ~/.local/bin.
#
#   curl -fsSL https://raw.githubusercontent.com/cutehackers/vault-graph/main/engine/install.sh | sh
#
# Run it again to update. An older Python `vg` in the same folder is kept as
# `vg-py`.
#
# Environment:
#   VG_VERSION      Version to install, for example 0.1.0. Default: the newest engine release.
#   VG_INSTALL_DIR  Folder for the binary. Default: ~/.local/bin.
#   VG_DIST         Path of a local vg-aarch64-apple-darwin.tar.gz to install
#                   instead of downloading. Its .sha256 file must lie next to it.
set -eu

REPO="cutehackers/vault-graph"
ASSET="vg-aarch64-apple-darwin.tar.gz"
TAG_PREFIX="engine-v"

fail() {
    echo "vg install: $1" >&2
    exit 1
}

[ "$(uname -s)" = "Darwin" ] && [ "$(uname -m)" = "arm64" ] ||
    fail "this release runs only on a Mac with Apple Silicon. On other machines build it from source: see engine/docs/adopting.md."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [ -n "${VG_DIST:-}" ]; then
    [ -f "$VG_DIST" ] || fail "VG_DIST names $VG_DIST, which is not a file."
    [ -f "$VG_DIST.sha256" ] || fail "$VG_DIST.sha256 is missing."
    cp "$VG_DIST" "$work/$ASSET"
    cp "$VG_DIST.sha256" "$work/$ASSET.sha256"
else
    if [ -n "${VG_VERSION:-}" ]; then
        tag="$TAG_PREFIX$VG_VERSION"
    else
        # The repository also publishes the Python tool, so "latest" is not
        # enough: take the newest release whose tag belongs to the engine.
        tag="$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=30" |
            sed -n 's/.*"tag_name": *"\('"$TAG_PREFIX"'[0-9][^"]*\)".*/\1/p' | head -n 1)"
        [ -n "$tag" ] || fail "found no engine release in https://github.com/$REPO/releases."
    fi
    base="https://github.com/$REPO/releases/download/$tag"
    echo "downloading vg ${tag#"$TAG_PREFIX"}"
    curl -fsSL -o "$work/$ASSET" "$base/$ASSET" || fail "cannot download $base/$ASSET."
    curl -fsSL -o "$work/$ASSET.sha256" "$base/$ASSET.sha256" || fail "cannot download $base/$ASSET.sha256."
fi

want="$(awk '{print $1}' "$work/$ASSET.sha256")"
have="$(shasum -a 256 "$work/$ASSET" | awk '{print $1}')"
[ -n "$want" ] && [ "$want" = "$have" ] ||
    fail "the checksum of $ASSET does not match. Nothing was installed."

tar -xzf "$work/$ASSET" -C "$work"
[ -x "$work/vg" ] || fail "$ASSET holds no vg binary."

if [ -n "${VG_INSTALL_DIR:-}" ]; then
    "$work/vg" install --bin-dir "$VG_INSTALL_DIR"
else
    "$work/vg" install
fi
