#!/bin/sh
base="$1"
head="${2:-HEAD}"
if [ -z "$base" ] || ! git cat-file -e "$base^{commit}" 2>/dev/null; then
  echo "No commit to compare with. Every check runs." >&2
  echo "engine=true"
  exit 0
fi
changed="$(git diff --name-only --no-renames "$base" "$head")"
printf '%s\n' "$changed" >&2
checked="$(printf '%s\n' "$changed" | grep -E '^(engine/|\.github/workflows/ci\.yml$|\.github/scripts/engine-changed\.sh$)' | grep -Ev '^engine/.*\.md$')"
if [ -n "$checked" ]; then
  echo "engine=true"
else
  echo "No engine code changed. The checks are skipped." >&2
  echo "engine=false"
fi
