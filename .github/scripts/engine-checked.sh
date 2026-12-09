#!/bin/sh
repository="$1"
head="${2:-HEAD}"
changed="$(git log -1 --format=%H "$head" -- engine ':(exclude)engine/*.md' .github/workflows/ci.yml .github/scripts/engine-changed.sh)"
if [ -z "$changed" ]; then
  echo "No commit before $head changed the engine code." >&2
  exit 1
fi
for sha in "$changed" $(git rev-list --reverse "$changed..$head"); do
  runs="$(gh api "repos/$repository/actions/workflows/ci.yml/runs?head_sha=$sha&event=push&status=success" --jq '.workflow_runs[].id')"
  for run in $runs; do
    check="$(gh api "repos/$repository/actions/runs/$run/jobs" --jq '.jobs[] | select(.name == "verify") | .steps[] | select(.name == "Check") | .conclusion')"
    if [ "$check" = "success" ]; then
      echo "CI run $run checked the engine code of $changed on $sha."
      exit 0
    fi
  done
done
echo "No CI run on main checked the engine code of $changed. Run the ci workflow on main first." >&2
exit 1
