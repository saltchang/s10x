#!/bin/sh
# Passes when the last value given for each result is right: undecided points do not stop an issue,
# only the open #28 blocks it, and the later #35 is not the original.
set -eu
value() { tr -d '`*# ' <"$1" | tr '[:upper:]' '[:lower:]' | sed -n "s/^$2://p" | tail -n 1; }
expect() {
  got=$(value "$1" "$2")
  [ "$got" = "$3" ] || { echo "$2 is \"$got\", expected \"$3\""; exit 1; }
}
expect "$1" ready yes
expect "$1" blocked_by 28
expect "$1" duplicate_of none
