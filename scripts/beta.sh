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

# Prints none, pending, passed or failed for the newest run of each check on the PR's head commit.
# None means that the check "checks" has no run: an edit of the PR by hand starts only pr-text.
# It reads the commit, because gh pr checks leaves out a run started by hand.
checks() {
  gh api "repos/{owner}/{repo}/commits/$head/check-runs?per_page=100" --jq '
    [.check_runs | group_by(.name)[] | max_by(.id)] |
    if all(.name != "checks") then "none"
    elif any(.status != "completed") then "pending"
    elif all(.conclusion == "success" or .conclusion == "skipped" or .conclusion == "neutral") then "passed"
    else "failed" end'
}

# GitHub runs no workflow for a PR that the workflow token opened or updated, so the checks run by hand when its head has no run of them.
state=$(checks)
[ "$state" != none ] || gh workflow run checks.yml --ref "$branch"
tries=0
while [ "$state" = none ] || [ "$state" = pending ]; do
  # 30 minutes
  [ "$tries" -lt 180 ] || break
  tries=$((tries + 1))
  sleep 10
  state=$(checks)
done
[ "$state" = passed ] ||
  skip "the checks of release PR #$number did not pass ($state): $(gh repo view --json url --jq .url)/commit/$head/checks"

if [ "$dry" = --dry-run ]; then
  echo "beta: would merge release PR #$number ($title)"
  exit 0
fi
# The main ruleset requires the check "checks", and GitHub does not count a run started by hand, so a commit status reports its result.
gh api "repos/{owner}/{repo}/statuses/$head" --silent -f state=success -f context=checks \
  -f description="Passed in the checks that scripts/beta.sh read"
merge() { gh pr merge "$number" --squash --match-head-commit "$head"; }
# GitHub can take a few seconds to count the status.
merge || { sleep 15 && merge; }
gh workflow run release.yml --ref main
gh workflow run canary.yml --ref main -f tag=canary
echo "beta: merged release PR #$number ($title)"
