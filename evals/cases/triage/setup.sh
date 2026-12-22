#!/bin/sh
# A small repo that has the CSV import, but not yet the config file that the issue needs.
set -eu
git init -q -b main
cat >README.md <<'MD'
# tally

Adds up the expenses in a CSV file. Run `python3 tally.py import <file>`.
MD
cat >tally.py <<'PY'
import csv
import sys


def read(path):
    with open(path, newline="") as f:
        return [(day, category, int(amount)) for day, category, amount in csv.reader(f)]


if __name__ == "__main__":
    print(sum(amount for _, _, amount in read(sys.argv[2])))
PY
git add .
git -c user.name=Robin -c user.email=robin@larkfield.internal commit -q -m "feat: import expenses from CSV"
