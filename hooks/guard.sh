#!/bin/sh
# The plugin's PreToolUse hook on Bash: `s10x _guard` scans the command. When that fails, this script blocks a command
# that mentions `git push` or `gh` in a repo where `s10x init` ran. Exit code 2 blocks it and shows the agent standard error.
input=$(cat)
if command -v s10x >/dev/null; then
  why="\`s10x _guard\` failed, as the message above says; when it names no reason, run \`s10x update\`"
  if out=$(printf '%s' "$input" | s10x _guard); then
    [ -z "$out" ] || printf '%s\n' "$out"
    exit 0
  fi
else
  why='s10x is not on PATH; install it as the s10x README says'
fi

# The raw JSON from the command on, with its escaped line breaks and tabs as blanks.
command=$(printf '%s' "${input#*\"command\"}" | sed 's/\\[nrt]/ /g')
mentions() {
  printf '%s' "$command" | grep -qE "(^|[^A-Za-z0-9_.-])$1([^A-Za-z0-9_./-]|\$)"
}
mentions gh || { mentions git && mentions push; } || exit 0

# Whether the current directory is in a repo where `s10x init` ran.
initialized() {
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && [ -e "$common/s10x-init" ]
}
block() {
  echo "s10x blocked this command, because the secret scan cannot run: $why." >&2
  exit 2
}
initialized && block
# shortcut: a directory in quotes or with a blank is not followed; parse the shell when such commands matter.
for dir in $(printf '%s' "$command" | grep -oE '(cd|pushd|-C) +[^] ;&|()"\\]+' | sed -E 's/^[^ ]+ +//'); do
  case $dir in \~ | \~/*) dir=$HOME${dir#\~} ;; esac
  cd "$dir" 2>/dev/null && initialized && block
done
exit 0
