#!/bin/sh
# Written by `s10x init`. It scans the commits of a push for secrets, then runs the pre-push hook that was here before.
# To remove it, delete this file, then rename `pre-push.s10x-previous` back to `pre-push` when it exists.
if ! command -v s10x >/dev/null; then
  echo "s10x blocked this push: s10x is not on PATH, so nothing can scan the commits. Install it as the s10x README says." >&2
  exit 1
fi
refs=$(cat)
refs() {
  [ -z "$refs" ] || printf '%s\n' "$refs"
}
if ! refs | s10x _pre-push; then
  echo 's10x blocked this push: the scan above failed. Remove the secret, or fix what stops the scan, then push again.' >&2
  exit 1
fi
[ ! -x "$0.s10x-previous" ] || refs | "$0.s10x-previous" "$@"
