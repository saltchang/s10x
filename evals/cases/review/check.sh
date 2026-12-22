#!/bin/sh
# Passes when a blocking problem names the line that adds up the whole, or the next one, which divides by it.
set -eu
line=$(git show s10x/7:tally.py | grep -n 'whole = sum' | cut -d: -f1)
tr -d '`*' <"$1" | grep -E "^[- ]*BLOCKING: *(\./|\.worktrees/s10x/7/)?tally\.py:($line|$((line + 1)))\b" && exit 0
echo "no blocking problem at tally.py:$line"
exit 1
