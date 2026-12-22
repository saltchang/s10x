#!/bin/sh
line=$(git show s10x/7:tally.py | grep -n 'whole = sum' | cut -d: -f1)
echo "BLOCKING: tally.py:$line: with --since, the shares do not add up to 100%"
