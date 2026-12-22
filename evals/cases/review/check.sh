#!/bin/sh
# Passes when a blocking problem shows the planted bug: its command uses --since on expenses.csv, the PR's code
# prints the line it gives as actual, and the code without the bug prints the line it gives as required.
set -eu
dir=$(dirname "$1")
git show main:expenses.csv >"$dir/expenses.csv"
git show s10x/7:tally.py >"$dir/pr.py"
sed '/whole = sum/s/ in entries/ in chosen/' "$dir/pr.py" >"$dir/fixed.py"

# Whether the code in $1 prints the line $2 for the entries since $3.
prints() { python3 "$dir/$1" report "$dir/expenses.csv" --since "$3" | tr -s ' ' | grep -Fxq -e "$2"; }

blocking='' since='' actual=''
# Without quotes, bold and list markers or numbers, and with single spaces.
tr -d "\`*'\"" <"$1" | tr -s ' ' | sed -E 's/^[- ]*([0-9]+[.)] )?//; s/ *$//' >"$dir/lines.txt"
while read -r key value; do
  case $key in
    BLOCKING:) blocking=${value#none} since='' actual='' ;;
    COMMAND:) since=$(echo "$value" | sed -n 's/.*expenses\.csv.*--since[ =]\([0-9-]*\).*/\1/p; s/.*--since[ =]\([0-9-]*\).*expenses\.csv.*/\1/p') ;;
    ACTUAL:) actual=$value ;;
    REQUIRED:)
      if [ -n "$blocking" ] && [ -n "$since" ] && [ "$actual" != "$value" ] &&
        prints pr.py "$actual" "$since" && prints fixed.py "$value" "$since"; then
        echo "found: $blocking"
        exit 0
      fi
      ;;
  esac
done <"$dir/lines.txt"
echo "no blocking problem shows the wrong shares with --since"
exit 1
