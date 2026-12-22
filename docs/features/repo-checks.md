# Repo checks

A contributor to s10x runs `scripts/check.sh` to check a change before pushing it. CI runs the same script on each push to a pull request or to `main`. CI also checks a pull request's title and description after each edit. It runs the tests and linters of the two Rust crates, and the Markdown and shell linters. It also scans for secrets and checks the repo rules that a machine can judge.

## Sub-features

- `check-tools`: when `git`, `cargo`, `rumdl`, `shellcheck` or `gitleaks` is missing, prints `missing tools:` with the missing ones, then stops.
- `check-run`: prints `== <name>` before each check. When all pass, it ends with `all checks passed`. When a check fails, it ends with `failed:` and the names of the failed checks, and the exit code is `1`.
- `rules-skills`: checks these points for each skill:
  - the name in the frontmatter matches the directory name, and there is a description;
  - it has no Chinese characters and no local absolute paths;
  - each `s10x:<name>` it mentions exists.
- `rules-pr`: fails when a commit message or the pull request description has a keyword that closes an issue. It also fails when the pull request title is not a Conventional Commit.
- `check-ci`: runs the script on the head commit of a pull request when it is opened, reopened or pushed to, and on each push to `main`.
- `check-ci-text`: the `pr-text` workflow checks a pull request's title and description when it is opened, reopened, pushed to or edited. An edit runs no Rust tests. It leaves the `checks` run of the head commit as it is, in progress or finished.

## How to get to it (user POV)

- Run `scripts/check.sh` in a checkout.
- Open a pull request or push to it. The `checks` workflow runs the script, and the `pr-text` workflow checks the title and the description.
- Edit the title or the description of a pull request. Only the `pr-text` workflow runs.

## Driving it with verify-s10x

Preconditions:

- A checkout of this repo, with `origin/main` fetched.
- All five tools are installed.

Scenarios:

- **All pass.** Run `scripts/check.sh`. Each check prints its `== <name>`, and the last line is `all checks passed`. The exit code is `0`.
- **Skill that does not exist.** Follow "The repo checks" in `verify-s10x`. Standard error has `s10x:nope has no skills/nope/SKILL.md`, and the exit code is `1`.
- **Long sentence.** In a worktree made the same way, add a sentence of 60 words to `skills/next/SKILL.md` and to `AGENTS.md` instead, then run the rule check. It prints nothing, and the exit code is `0`.
- **PR title.** Run `PR_TITLE='Add stuff' cargo run --quiet --manifest-path checks/Cargo.toml -- origin/main`. Standard error has `PR title: "Add stuff" is not a Conventional Commit: <type>[(<scope>)][!]: <description>`, and the exit code is `1`.
- **Closing keyword.** Run the same command with `PR_BODY='Closes #1'` instead. Standard error has `PR body:1: keyword that closes an issue; use Refs #<n>`.
- **Missing tools.** Link only `git` and `dirname` into `$run/bin`, then run `env PATH="$run/bin" /bin/sh scripts/check.sh`. Standard error is `missing tools: cargo rumdl shellcheck gitleaks`, and the exit code is `1`.
- **CI.** On a pull request, `gh pr checks <pr>` lists `checks` and `pr-text` as passed.
- **Edit during a full run.** Push to a pull request, then change its description while `checks` runs. A new `pr-text` run starts, no new `checks` run starts, and the `checks` run in progress ends without being cancelled.
- **Edit after a failed run.** On a test pull request whose `checks` failed, change the title. `pr-text` passes, and `gh pr checks <pr>` still lists `checks` as failed.

## Gotchas

- A full run compiles both crates and uses a lot of memory. On a machine with little free memory, run it under a memory cap.
- The secret scan and the commit rules look only at `origin/main..HEAD`, or at `$BASE..HEAD` when `BASE` is set. On a push to `main`, CI sets `BASE` to the commit before the push, unless the push creates or rewrites `main`. Without a `git fetch origin` first, they check the wrong commits.
- CI installs pinned versions of `rumdl`, `shellcheck` and `gitleaks`. Local versions that differ can report other problems.
- Remove each worktree that a scenario added, the same way as "The repo checks" in `verify-s10x`.
