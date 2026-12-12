#!/bin/sh
# Installs or updates the s10x CLI and the s10x Claude Code plugin from GitHub, at the newest stable version.
# Usage: curl -fsSL https://raw.githubusercontent.com/saltchang/s10x/main/install.sh | sh
set -eu

repo=saltchang/s10x

# Wrapped in a function so a download cut short by `curl | sh` runs nothing.
main() {
  missing=0
  need() {
    if ! command -v "$1" >/dev/null 2>&1; then
      echo "s10x install: $1 is missing; install it from $2, then run this again." >&2
      missing=1
    fi
  }
  need git https://git-scm.com/downloads
  need cargo https://www.rust-lang.org/tools/install
  need claude https://code.claude.com/docs/en/setup
  [ "$missing" -eq 0 ] || exit 1

  # The stable channel is the repo's stable branch.
  CARGO_NET_GIT_FETCH_WITH_CLI=true cargo install --locked --git "https://github.com/$repo" --branch stable s10x
  if ! claude plugin marketplace add "$repo#stable"; then
    # Claude Code adds a marketplace again only from the same source, as on another channel or an install from before channels.
    claude plugin marketplace remove s10x
    claude plugin marketplace add "$repo#stable"
  fi
  claude plugin marketplace update s10x
  claude plugin install s10x@s10x --scope user
  claude plugin update s10x@s10x --scope user

  echo "s10x install: done. Restart Claude Code to load the s10x plugin."
}

main
