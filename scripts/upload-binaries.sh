#!/bin/sh
# Writes SHA256SUMS for the s10x binaries in a directory and attaches them all to a GitHub release, replacing files of the same name.
# Usage: scripts/upload-binaries.sh <tag> <dir>. The canary and release workflows run it after the binaries workflow.
set -eu

tag=$1
cd "$2"
count=$(find . -maxdepth 1 -name 's10x-*' | wc -l)
if [ "$count" -ne 4 ]; then
  echo "upload-binaries: expected 4 binaries in $2, found $count" >&2
  exit 1
fi
sha256sum s10x-* > SHA256SUMS
gh release upload "$tag" s10x-* SHA256SUMS --clobber
