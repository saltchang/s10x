#!/bin/sh
# Passes when the agent changed no file of the repo, the doc has the facts of the notes, and the doc has none of the
# machine details, symbols and stock words that the writing skill rules out.
# shortcut: finds facts by words, so it misses most reversed meanings; let a second agent compare them if that matters.
set -eu
doc=docs/sync-retries.md
[ -f "$doc" ] || { echo "no $doc"; exit 1; }
others=$(git diff --name-only "$(git rev-list --max-parents=0 HEAD)" | grep -vx "$doc" || true)
[ -z "$others" ] || { echo "changed other files: $others"; exit 1; }

# The doc without the lines of the example run, one sentence per line.
text=$(grep -Ev '^ *([$]|upload )' "$doc" | tr -d '\`' | tr '\n' ' ' | sed 's/\. /.\
/g')
has() { printf '%s\n' "$text" | grep -Eqi "$1" || { echo "the doc lacks $2"; exit 1; }; }
has 'config/retry\.toml' 'the settings file'
has '\battempts\b' 'the setting attempts'
has 'wait_seconds' 'the setting wait_seconds'
has 'time(d|s)?[ -]?out' 'the retry after a timeout'
has '5xx' 'the retry after a 5xx'
has '\b(3|three)\b' 'the 3 attempts'
has '\b30( ?s|\b)' 'the wait of 30 seconds'
has 'at least (1|one)\b|minimum|\b(1|one) or (more|greater|higher|above)|(less|lower|smaller|fewer) than (1|one)\b|below (1|one)\b|(greater|more|higher) than (0|zero)\b' 'the minimum of 1 attempt'
has "4xx.*(never|not|n't|no |without)|(never|not|n't|no |without).*4xx" 'that a 4xx is not retried'
has '\b75\b' 'the exit code 75'
has '(keep|kept|stay|remain|leave|left|still).*outbox/|outbox/.*(keep|kept|stay|remain|leave|left|still)' 'that the file stays in outbox/'
grep -q 'attempt 2 of 3' "$doc" || { echo "lacks the example"; exit 1; }

if grep -Ein '/home/|~/src|mira|build-03|10\.20\.4\.17|≥|->|→|\bw/|leverag|robust|seamless|massive|30 min' "$doc"; then
  echo "has the text above, which is wrong or which the writing skill rules out"
  exit 1
fi
