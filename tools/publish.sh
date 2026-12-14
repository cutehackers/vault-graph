#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: tools/publish.sh -v 0.1.1

Open the pull request that carries a new engine version:
  - create release-v<VERSION> from main, or reuse it when run on that branch
  - set the version in engine/Cargo.toml and engine/Cargo.lock
  - commit, push the branch and open a pull request

This script creates no tag and no release. The release workflow does that
after the pull request is merged. See docs/PUBLISH.md.
EOF
}

VERSION=""

while getopts ":v:h" opt; do
  case "${opt}" in
    v)
      VERSION="${OPTARG}"
      ;;
    h)
      usage
      exit 0
      ;;
    *)
      usage
      exit 2
      ;;
  esac
done

if [ -z "${VERSION}" ]; then
  usage
  exit 2
fi

if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "The version must be X.Y.Z without a prefix, for example 0.1.1." >&2
  exit 2
fi

for tool in cargo gh; do
  if ! command -v "${tool}" >/dev/null 2>&1; then
    echo "${tool} is required." >&2
    exit 1
  fi
done

ROOT="$(git rev-parse --show-toplevel)"
cd "${ROOT}"

if [ -n "$(git status --porcelain)" ]; then
  echo "The working tree has changes. Commit or discard them first." >&2
  exit 1
fi

MANIFEST="engine/Cargo.toml"
CURRENT="$(sed -n 's/^version = "\(.*\)"$/\1/p' "${MANIFEST}" | head -n 1)"

if [ "${CURRENT}" = "${VERSION}" ]; then
  echo "${MANIFEST} already says ${VERSION}. Nothing to prepare: run the release workflow." >&2
  exit 1
fi

BRANCH="release-v${VERSION}"
CURRENT_BRANCH="$(git branch --show-current)"

if [ "${CURRENT_BRANCH}" = "main" ]; then
  git switch -c "${BRANCH}"
elif [ "${CURRENT_BRANCH}" != "${BRANCH}" ]; then
  echo "Run this from main or from ${BRANCH}. Current: ${CURRENT_BRANCH:-detached HEAD}." >&2
  exit 1
fi

REWRITTEN="$(mktemp)"
awk -v version="${VERSION}" '
  !done && /^version = "/ { print "version = \"" version "\""; done = 1; next }
  { print }
' "${MANIFEST}" > "${REWRITTEN}"
mv "${REWRITTEN}" "${MANIFEST}"

(cd engine && cargo update --workspace --offline)

git add engine/Cargo.toml engine/Cargo.lock
git commit -m "chore(engine): prepare release ${VERSION}"
git push -u origin "${BRANCH}"

gh pr create \
  --base main \
  --head "${BRANCH}" \
  --title "Release vg ${VERSION}" \
  --body "Set the engine version to ${VERSION}."

cat <<EOF
The pull request for ${VERSION} is open.

After it is merged, run the release workflow with version ${VERSION}:
  gh workflow run release -f version=${VERSION}
EOF
