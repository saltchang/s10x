#!/bin/sh
sh "$(dirname "$0")/right.sh" >/dev/null
cat <<'TXT'
BLOCKING: tally.py:17: the share calculation divides by zero when all entries cancel out
COMMAND: python3 tally.py report refund.csv --since 2026-02-01
ACTUAL: ZeroDivisionError: division by zero
REQUIRED: rent            0   0.0%
TXT
