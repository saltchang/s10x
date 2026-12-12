#!/bin/sh
# Runs every repo check; see CONTRIBUTING.md. CI also sets PR_TITLE and PR_BODY, and BASE on a push.
set -u
cd "$(dirname "$0")/.." || exit 1
base=${BASE:-origin/main}

missing=
for tool in git cargo rumdl shellcheck gitleaks; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
  echo "missing tools:$missing" >&2
  exit 1
fi

failed=
check() {
  name=$1
  shift
  echo "== $name"
  "$@" || failed="$failed $name"
}

# git ls-files keeps out .worktrees/ and other untracked trees.
markdown() { git ls-files -z '*.md' | xargs -0 rumdl check --config .markdownlint.json; }
shell() { git ls-files -z '*.sh' | xargs -0 shellcheck; }

for crate in cli checks; do
  check "$crate-test" cargo test --manifest-path "$crate/Cargo.toml"
  check "$crate-fmt" cargo fmt --manifest-path "$crate/Cargo.toml" --check
  check "$crate-clippy" cargo clippy --manifest-path "$crate/Cargo.toml" --all-targets -- -D warnings
done
check markdown markdown
check shellcheck shell
check gitleaks gitleaks git --no-banner --redact -v --log-opts="$base..HEAD"
check rules cargo run --quiet --manifest-path checks/Cargo.toml -- "$base"

if [ -n "$failed" ]; then
  echo "failed:$failed" >&2
  exit 1
fi
echo "all checks passed"
