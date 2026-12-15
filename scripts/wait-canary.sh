#!/bin/sh
# Waits until the canary release contains a commit, then installs the canary channel with s10x update --canary.
# Usage: scripts/wait-canary.sh <commit> [minutes]. Run it in the background after a PR merges. It checks once a
# minute and gives up after 60 minutes or the given number; it then exits non-zero, as it does when the install fails.
set -eu

commit=$1
minutes=${2:-60}
tries=0
while :; do
  # The canary workflow moves the tag only after it uploads the binaries of that commit.
  if git fetch -q --force origin +refs/tags/canary:refs/tags/canary 2>/dev/null &&
    git merge-base --is-ancestor "$commit" refs/tags/canary 2>/dev/null; then
    exec s10x update --canary
  fi
  tries=$((tries + 1))
  if [ "$tries" -ge "$minutes" ]; then
    echo "wait-canary: the canary release does not contain $commit after $minutes minutes" >&2
    exit 1
  fi
  sleep 60
done
