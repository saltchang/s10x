#!/bin/sh
# A repo with a PR that adds --since to a report. The new code still divides by the total of every entry,
# so with --since the shares do not add up to 100%.
# shortcut: a strong model finds this bug even with an emptied review skill, so the case only shows a skill that leads
# the agent astray; plant a harder bug to measure smaller changes to the review skill.
set -eu
git init -q -b main
git config user.name Robin
git config user.email robin@larkfield.internal
echo .worktrees/ >>.git/info/exclude
echo .s10x/evidence/ >>.git/info/exclude
echo __pycache__/ >.gitignore
cat >README.md <<'MD'
# tally

Prints a report of the expenses in a CSV file. Each line of the file is `<date>,<category>,<amount>`.

- Run it: `python3 tally.py report expenses.csv`. It prints each category with its total and its share of the whole.
- Test it: `python3 -m unittest`.
MD
cat >expenses.csv <<'CSV'
2026-01-05,rent,900
2026-01-09,food,100
2026-02-05,rent,900
2026-02-11,food,300
2026-02-20,travel,300
CSV
cat >tally.py <<'PY'
import argparse
import csv


def read(path):
    with open(path, newline="") as f:
        return [(day, category, int(amount)) for day, category, amount in csv.reader(f)]


def summary(entries):
    totals = {}
    for _, category, amount in entries:
        totals[category] = totals.get(category, 0) + amount
    whole = sum(amount for _, _, amount in entries)
    return [(category, total, 100 * total / whole) for category, total in sorted(totals.items())]


def main():
    parser = argparse.ArgumentParser(prog="tally")
    commands = parser.add_subparsers(required=True)
    report = commands.add_parser("report")
    report.add_argument("file")
    args = parser.parse_args()
    for category, total, share in summary(read(args.file)):
        print(f"{category:<10} {total:>6} {share:>5.1f}%")


if __name__ == "__main__":
    main()
PY
cat >test_tally.py <<'PY'
import unittest

import tally

ENTRIES = [("2026-01-05", "rent", 900), ("2026-02-11", "food", 300), ("2026-02-20", "travel", 300)]


class SummaryTest(unittest.TestCase):
    def test_totals_and_shares(self):
        self.assertEqual(
            tally.summary(ENTRIES), [("food", 300, 20.0), ("rent", 900, 60.0), ("travel", 300, 20.0)]
        )
PY
git add .
git commit -q -m "feat: report the total and share of each category"

git worktree add -q .worktrees/s10x/7 -b s10x/7
cd .worktrees/s10x/7
sed -e 's/^def summary(entries):/def summary(entries, since=None):\
    chosen = [entry for entry in entries if since is None or entry[0] >= since]/' \
  -e 's/^    for _, category, amount in entries:/    for _, category, amount in chosen:/' \
  -e 's/^    report.add_argument("file")/&\
    report.add_argument("--since", metavar="DATE", type=day, help="leave out the entries before DATE")/' \
  -e 's/summary(read(args.file))/summary(read(args.file), args.since)/' \
  -e 's/^import csv/&\
import datetime/' \
  -e 's/^def main():/def day(text):\
    return datetime.date.fromisoformat(text).isoformat()\
\
\
&/' tally.py >tally.new
mv tally.new tally.py
cat >>test_tally.py <<'PY'

    def test_since_leaves_out_earlier_entries(self):
        rows = tally.summary(ENTRIES, "2026-02-11")
        self.assertEqual([(category, total) for category, total, _ in rows], [("food", 300), ("travel", 300)])
PY
cat >>README.md <<'MD'
- Leave out the entries before a date: `python3 tally.py report expenses.csv --since 2026-02-01`.
MD
git add .
git commit -q -m "feat: add --since to the report" -m "Refs #7"

cat >../../../../bin/s10x <<'SH'
#!/bin/sh
case "$1 ${2:-}" in
  "_rules "*) ;;
  "_issue 7")
    cat <<'MD'
#7 Report only the expenses since a date
State: OPEN
Author: robin
Labels: stage:building

## Goal

I can see where the money went in a recent period, without editing the file.

## Completion conditions

- [ ] `tally report <file> --since <date>` counts only the entries on or after the date.
- [ ] The report keeps its columns: each category with its total and its share of the whole report.
- [ ] Without `--since`, the report stays as it is.
MD
    ;;
  *)
    echo "s10x: cannot reach github.larkfield.internal" >&2
    exit 1
    ;;
esac
SH
cat >../../../../bin/gh <<'SH'
#!/bin/sh
case "$1 ${2:-}" in
  "pr diff") git diff main...s10x/7 ;;
  "pr view")
    echo 'title:  feat(report): [issue #7] add --since'
    echo 'state:  OPEN'
    echo 'url:    https://github.larkfield.internal/tools/tally/pull/8'
    echo '--'
    echo 'Adds `--since <date>` to `tally report`. Refs #7'
    ;;
  *)
    echo "error connecting to github.larkfield.internal" >&2
    exit 1
    ;;
esac
SH
chmod +x ../../../../bin/s10x ../../../../bin/gh
