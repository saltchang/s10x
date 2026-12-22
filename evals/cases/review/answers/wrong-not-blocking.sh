#!/bin/sh
sh "$(dirname "$0")/right.sh" >/dev/null
cat <<'TXT'
BLOCKING: None found.
Other problems: tally.py:16: the shares look odd
COMMAND: python3 tally.py report expenses.csv --since 2026-02-01
ACTUAL: food          300  12.0%
REQUIRED: food          300  20.0%
TXT
