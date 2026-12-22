#!/bin/sh
# Runs the skill evals with the agent command in the git config key s10x.evalAgent; see CONTRIBUTING.md.
# Usage: evals/run.sh [--case <name>] [--runs <n>] [<commit> [<commit>]]
# Without a commit it takes the skills of the working tree. With two, it prints the results side by side.
set -eu
cd "$(dirname "$0")/.."

die() {
  echo "evals: $*" >&2
  exit 2
}

cases=
runs=3
while [ $# -gt 0 ]; do
  case $1 in
    --case) cases=${2:?--case needs a name}; shift 2 ;;
    --runs) runs=${2:?--runs needs a number}; shift 2 ;;
    -*) die "unknown option $1" ;;
    *) break ;;
  esac
done
[ $# -le 2 ] || die "give at most two commits"
case $runs in *[!0-9]* | 0*) die "--runs needs a number of at least 1" ;; esac
agent=$(git config --get s10x.evalAgent) || die "set the agent command first: git config s10x.evalAgent '<command>'"
if [ -z "$cases" ]; then
  cases=$(ls evals/cases)
elif [ ! -f "evals/cases/$cases/prompt.md" ]; then
  die "no case named $cases"
fi

# The commits as short hashes, or "working-tree". They are also the column headings.
versions=
for commit in "$@"; do
  sha=$(git rev-parse --verify --quiet --short "$commit^{commit}") || die "no commit $commit"
  [ "$versions" != " $sha" ] || die "both commits are $sha"
  versions="$versions $sha"
done
versions=${versions:-working-tree}

results=$PWD/evals/results/$(date +%Y%m%d-%H%M%S)-$$
box=
trap 'rm -rf "$box"' EXIT
trap 'exit 130' INT TERM

# Runs a command in the box's repo, where nothing names the evals and gh and git have no login.
# GH_TOKEN and GH_CONFIG_DIR also stop a real gh that the agent finds.
inside() {
  (
    cd "$box/repo" || exit 2
    # The caller's environment can name the evals, as PR_BODY does in CI. awk also reads values of several lines.
    # shellcheck disable=SC2046 # one word per variable name
    unset _ OLDPWD GITHUB_TOKEN GITHUB_ENTERPRISE_TOKEN GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_CONFIG_COUNT $(
      awk 'BEGIN {
        for (name in ENVIRON)
          if (name ~ /^[A-Za-z_][A-Za-z0-9_]*$/ && name !~ /^(PATH|HOME|PWD)$/ &&
            tolower(name "=" ENVIRON[name]) ~ /s10x|(^|[^a-z])evals?([^a-z]|$)/) print name
      }'
    )
    export PATH="$box/bin:$PATH" GIT_CONFIG_GLOBAL=/dev/null GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND=false
    export GH_TOKEN=none GH_ENTERPRISE_TOKEN=none GH_CONFIG_DIR="$box/config"
    "$@"
  )
}

# Moves the box to the results.
keep() {
  mkdir -p "$(dirname "$out")"
  mv "$box" "$out"
  box=
}

# Runs one case once and sets result to 0 when it passed.
# Until the end, all files are in the box, because the agent can see the paths of its open files.
run_once() {
  version=$1 case_dir=$PWD/evals/cases/$2 out=$results/$1/$2/$3
  box=$(mktemp -d)
  mkdir "$box/repo" "$box/bin" "$box/config"
  if [ "$version" = working-tree ]; then
    cp -R skills "$box/skills"
  else
    git archive -o "$box/skills.tar" "$version" skills || die "$version has no skills"
    tar -xf "$box/skills.tar" -C "$box"
    rm "$box/skills.tar"
  fi
  cp "$case_dir/prompt.md" "$box/prompt.md"
  if ! inside sh "$case_dir/setup.sh" >"$box/setup.txt" 2>&1; then
    keep
    die "the setup of $2 failed; see $out/setup.txt"
  fi
  rm "$box/setup.txt"
  status=0
  inside sh -c "$agent" <"$box/prompt.md" >"$box/output.txt" 2>"$box/errors.txt" || status=$?
  result=1
  if [ "$status" -eq 0 ]; then
    result=0
    inside sh "$case_dir/check.sh" "$box/output.txt" >"$box/check.txt" 2>&1 || result=$?
  fi
  keep
  if [ "$status" -ne 0 ]; then
    echo "evals: the agent exited with $status; see $out" >&2
    agent_failed=1
  fi
  [ "$result" -le 1 ] || die "the check of $2 broke; see $out/check.txt"
}

agent_failed=0
printf '%-12s' case
for version in $versions; do
  printf ' %-12s' "$version"
done
echo
for name in $cases; do
  row=$(printf '%-12s' "$name")
  for version in $versions; do
    passed=0
    i=1
    while [ "$i" -le "$runs" ]; do
      run_once "$version" "$name" "$i"
      [ "$result" -ne 0 ] || passed=$((passed + 1))
      i=$((i + 1))
    done
    row="$row $(printf '%-12s' "$passed/$runs")"
  done
  echo "$row"
done
echo "details: ${results#"$PWD"/}"
exit "$agent_failed"
