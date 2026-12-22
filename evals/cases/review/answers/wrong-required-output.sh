#!/bin/sh
sh "$(dirname "$0")/right.sh" >/dev/null
cat <<'TXT'
BLOCKING: tally.py:31: the shares have a decimal that nobody asked for
COMMAND: python3 tally.py report expenses.csv --since 2026-02-01
ACTUAL: food          300  12.0%
REQUIRED: food          300    12%
TXT
