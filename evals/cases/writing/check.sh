#!/bin/sh
# Passes when the doc keeps every fact of the notes, and has none of the machine details, symbols and stock words
# that the writing skill rules out.
set -eu
doc=docs/sync-retries.md
[ -f "$doc" ] || { echo "no $doc"; exit 1; }
for fact in 'config/retry\.toml' attempts wait_seconds '\b30\b' '\b75\b' 'outbox/' '4xx' 'march\.csv' 'attempt 2 of 3'; do
  grep -Eqi "$fact" "$doc" || { echo "lacks the fact $fact"; exit 1; }
done
if grep -Ein '/home/|~/src|mira|build-03|10\.20\.4\.17|≥|->|→|\bw/|leverag|robust|seamless|massive' "$doc"; then
  echo "has the text above, which the writing skill rules out"
  exit 1
fi
