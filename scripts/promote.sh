#!/bin/sh
# Points the stable channel at release vX.Y.Z: makes its GitHub Release a full release and the latest, then moves the stable branch to its tag.
# Usage: scripts/promote.sh X.Y.Z. The promote workflow runs it; it refuses a version older than the current stable one.
set -eu

version=${1#v}
tag=v$version
if ! echo "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+'; then
  echo "promote: the version must be X.Y.Z: $1" >&2
  exit 1
fi
git fetch --quiet --tags --force origin
if ! commit=$(git rev-parse -q --verify "refs/tags/$tag^{commit}"); then
  echo "promote: there is no release $tag" >&2
  exit 1
fi
if git rev-parse -q --verify refs/remotes/origin/stable >/dev/null; then
  current=$(git tag --points-at origin/stable 'v*' | sort -V | tail -n 1)
  newest=$(printf '%s\n%s\n' "$current" "$tag" | sort -V | tail -n 1)
  if [ -n "$current" ] && [ "$newest" != "$tag" ]; then
    echo "promote: $tag is older than the stable version $current; the stable channel only moves forward" >&2
    exit 1
  fi
fi
# install.sh and s10x update download the stable binaries from the latest release, which promote reuses as they are.
binaries=$(gh release view "$tag" --json assets --jq '[.assets[].name | select(startswith("s10x-") or . == "SHA256SUMS")] | length')
if ! [ "$binaries" -ge 5 ] 2>/dev/null; then
  echo "promote: $tag lacks its binaries; run the release workflow with tag $tag first" >&2
  exit 1
fi
# The release goes first: when it fails, nothing has changed, and a rerun after a failed push repeats both steps.
gh release edit "$tag" --prerelease=false --latest
git push --force origin "$commit:refs/heads/stable"
echo "promote: the stable channel is now $tag"
