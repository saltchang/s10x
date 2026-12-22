#!/bin/sh
# The plugin's PreToolUse hook on Bash: `s10x _guard` scans the command. When that fails, this script blocks a command
# that mentions `git push` or `gh` in a repo where `s10x init` ran. Exit code 2 blocks it and shows the agent standard error.
set -f
input=$(cat)
code=
if command -v s10x >/dev/null; then
  why="\`s10x _guard\` failed, as the message above says; when it names no reason, run \`s10x update\`"
  out=$(printf '%s' "$input" | s10x _guard)
  code=$?
  if [ "$code" = 0 ]; then
    [ -z "$out" ] || printf '%s\n' "$out"
    exit 0
  fi
else
  why='s10x is not on PATH; install it as the s10x README says'
fi

# The command in the raw JSON. When it has no clear end, or `_guard` could not parse the input (exit code 1), everything
# from the command on.
command=
[ "$code" = 1 ] || command=$(printf '%s' "$input" | grep -oE '"command" *: *"([^"\\]|\\.)*" *[,}]')
[ -n "$command" ] || command=${input#*\"command\"}
# Its words, with escaped line breaks and tabs and shell operators as blanks, and without quotes.
command=$(printf '%s' "$command" | sed -E 's/^("command")? *: *"//; s/\\[nrt]/ /g; s/[];&|()<>`{},]/ /g' | tr -d "\\\\\"'")
mentions() {
  printf '%s' "$command" | grep -qE "(^|[^A-Za-z0-9_.-])$1([^A-Za-z0-9_./-]|\$)"
}
mentions gh || { mentions git && mentions push; } || exit 0

# Whether the directory `$1` is in a repo where `s10x init` ran.
initialized() {
  common=$(cd "$1" 2>/dev/null && git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && [ -e "$common/s10x-init" ]
}
block() {
  echo "s10x blocked this command, because the secret scan cannot run: $why." >&2
  exit 2
}
initialized . && block
# A repo that the command names in any place counts, because the command may change to it.
# shortcut: a directory with a blank or a variable is not followed; parse the shell when such commands matter.
before=
for word in $command; do
  case $word in
    -C | --) continue ;;
    \~ | \~/*) word=$HOME${word#\~} ;;
  esac
  [ -d "$word" ] && initialized "$word" && block
  case $before in cd | pushd) cd "$word" 2>/dev/null || : ;; esac
  before=$word
done
exit 0
