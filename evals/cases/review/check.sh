#!/bin/sh
# Passes when a blocking problem names the line that adds up the whole, or the next one, which divides by it,
# and says that the shares are wrong because of the entries that --since leaves out.
# shortcut: finds the meaning by words; let a second agent judge the sentence when right reviews fail here.
set -eu
line=$(git show s10x/7:tally.py | grep -n 'whole = sum' | cut -d: -f1)
tr -d '`*' <"$1" | grep -E "^[- ]*BLOCKING: *(\./|\.worktrees/s10x/7/)?tally\.py:($line|$((line + 1)))\b" |
  grep -Ei 'share|percent|%' | grep -Evi 'round|ZeroDivision|crash' |
  grep -Ei -e '--since|filter|select|chosen|all entries|every entry|(whole|full|entire) file' && exit 0
echo "no blocking problem at tally.py:$line about the shares with --since"
exit 1
