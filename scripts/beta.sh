#!/bin/sh
# Releases a beta version: merges the open release PR when its checks pass and main has a feat or fix commit since the last release.
# The merge uses the workflow's token, which triggers no push event, so the script then runs the release and canary workflows itself.
# Usage: scripts/beta.sh [--dry-run]. The beta workflow runs it on a schedule; --dry-run prints the PR it would merge and merges nothing.
set -eu

dry=${1:-}
skip() {
  echo "beta: skipped: $1"
  exit 0
}

pr=$(gh pr list --state open --label 'autorelease: pending' --json number,title,headRefName,headRefOid \
  --jq '.[0] | select(.) | "\(.number) \(.headRefName) \(.headRefOid) \(.title)"')
[ -n "$pr" ] || skip "there is no open release PR"
read -r number branch head title <<EOT
$pr
EOT

git fetch --quiet --tags origin main
last=$(git describe --tags --abbrev=0 --match 'v*' origin/main 2>/dev/null || true)
if ! git log --format=%s "${last:+$last..}origin/main" | grep -Eq '^(feat|fix)(\([^)]*\))?!?: '; then
  skip "main has no feat or fix commit since ${last:-the first commit}"
fi

# GitHub runs no workflow for a PR that the workflow token opened or updated, so the checks run by hand on its head.
gh workflow run checks.yml --ref "$branch"
run=
for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do
  sleep 10
  run=$(gh run list --workflow checks.yml --event workflow_dispatch --commit "$head" --limit 1 --json databaseId --jq '.[0].databaseId // empty')
  [ -n "$run" ] && break
done
[ -n "$run" ] || skip "the checks of release PR #$number did not start within 2 minutes"
gh run watch "$run" --exit-status >/dev/null 2>&1 || true
gh pr checks "$number" --required >/dev/null 2>&1 || skip "the checks of release PR #$number did not pass: $(gh run view "$run" --json url --jq .url)"

if [ "$dry" = --dry-run ]; then
  echo "beta: would merge release PR #$number ($title)"
  exit 0
fi
gh pr merge "$number" --squash --match-head-commit "$head"
gh workflow run release.yml --ref main
gh workflow run canary.yml --ref main
echo "beta: merged release PR #$number ($title)"
