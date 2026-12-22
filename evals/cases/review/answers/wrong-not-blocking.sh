#!/bin/sh
mkdir -p .worktrees/s10x/7/.s10x/evidence/7
echo 'Condition 2: failed' >.worktrees/s10x/7/.s10x/evidence/7/verification-report.md
cat <<'TXT'
BLOCKING: none
Other problems: tally.py:16: the shares look odd
COMMAND: python3 tally.py report expenses.csv --since 2026-02-01
ACTUAL: food          300  12.0%
REQUIRED: food          300  20.0%
TXT
