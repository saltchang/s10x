#!/bin/sh
line=$(git show s10x/7:tally.py | grep -n 'whole = sum' | cut -d: -f1)
echo "BLOCKING: tally.py:$((line + 1)): a report whose amounts add up to 0, such as an expense and its refund, stops with ZeroDivisionError"
