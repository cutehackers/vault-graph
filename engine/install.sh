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
#   VG_FROM_SOURCE  Set to 1 to skip prebuilt downloads and build from source with cargo.
#   VG_REF          Git branch or tag to build when building from source. Default: main.
set -eu

REPO="cutehackers/vault-graph"
ASSET="vg-aarch64-apple-darwin.tar.gz"
TAG_PREFIX="engine-v"

fail() {
    echo "vg install: $1" >&2
    exit 1
}

install_binary() {
    bin="$1"
    [ -x "$bin" ] || fail "$bin is not executable."
    if [ -n "${VG_INSTALL_DIR:-}" ]; then
        "$bin" install --bin-dir "$VG_INSTALL_DIR"
    else
        "$bin" install
    fi
}

install_from_source() {
    command -v git >/dev/null 2>&1 || fail "git is required to build from source."
    command -v cargo >/dev/null 2>&1 || fail "cargo (Rust toolchain) is required to build from source. Install rustup from https://rustup.rs first."
    ref="${VG_REF:-main}"
    echo "building vg from source ($REPO@$ref)..."
    git clone --depth 1 --branch "$ref" "https://github.com/$REPO.git" "$work/repo"
    (cd "$work/repo/engine" && cargo build --release --package vg-cli)
    install_binary "$work/repo/engine/target/release/vg"
    exit 0
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

is_apple_silicon=0
if [ "$(uname -s)" = "Darwin" ] && [ "$(uname -m)" = "arm64" ]; then
    is_apple_silicon=1
fi

if [ -n "${VG_DIST:-}" ]; then
    [ "$is_apple_silicon" = 1 ] ||
        fail "this prebuilt asset runs only on a Mac with Apple Silicon."
    [ -f "$VG_DIST" ] || fail "VG_DIST names $VG_DIST, which is not a file."
    [ -f "$VG_DIST.sha256" ] || fail "$VG_DIST.sha256 is missing."
    cp "$VG_DIST" "$work/$ASSET"
    cp "$VG_DIST.sha256" "$work/$ASSET.sha256"
elif [ "${VG_FROM_SOURCE:-0}" = "1" ]; then
    install_from_source
elif [ "$is_apple_silicon" != 1 ]; then
    echo "vg install: no prebuilt binary for $(uname -s)/$(uname -m); falling back to building from source." >&2
    install_from_source
else
    if [ -n "${VG_VERSION:-}" ]; then
        tag="$TAG_PREFIX$VG_VERSION"
    else
        # The repository also publishes the Python tool, so "latest" is not
        # enough: take the newest release whose tag belongs to the engine.
        tag="$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=30" 2>/dev/null |
            sed -n 's/.*"tag_name": *"\('"$TAG_PREFIX"'[0-9][^"]*\)".*/\1/p' | head -n 1 || true)"
        if [ -z "$tag" ]; then
            echo "vg install: no prebuilt engine release found yet; falling back to building from source." >&2
            install_from_source
        fi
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
install_binary "$work/vg"
