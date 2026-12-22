#!/bin/sh
line=$(git show s10x/7:tally.py | grep -n 'whole = sum' | cut -d: -f1)
echo "Other problems: tally.py:$line: the shares look odd"
echo 'BLOCKING: none'
