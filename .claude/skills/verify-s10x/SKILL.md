---
name: verify-s10x
description: Verify s10x the way a user runs it - build the `s10x` CLI from this checkout and drive it in a scratch clone, or drive the plugin's skills in a non-interactive Claude Code session against a test issue. Use to prove a change to the CLI, the skills or the repo checks.
---

s10x has two interfaces: the `s10x` CLI, and the plugin's skills that a user runs as `/s10x:<skill>` in Claude Code. Run every command from the root of the checkout under test, called `<checkout>` below.

## Launch

Build the CLI once per run:

```sh
cargo build --manifest-path cli/Cargo.toml
```

The plugin needs no build: a session loads it with `--plugin-dir <checkout>`.

Install the screenshot tools once; they stay in the ignored `cli/target/verify-tools/`. They run on Linux x64:

```sh
python3 .claude/skills/verify-s10x/screenshot.py install
```

Install the system libraries this command lists; no output means none is missing:

```sh
ldd cli/target/verify-tools/chrome-headless-shell-linux64/chrome-headless-shell | grep 'not found'
```

Then install a CJK and an emoji font for the text s10x writes.

Each run works in its own scratch directory on disk, never in `/tmp`, which uses memory:

```sh
run=cli/target/verify-runs/$(date +%Y%m%d-%H%M%S)
mkdir -p "$run"
```

## Health check

Read-only; run it first and again after any failed drive:

```sh
cli/target/debug/s10x 2>&1 | grep -q 's10x init'
gh auth status --hostname github.com
git -C <checkout> status --short --branch
this_repo=$(gh repo view "$(git -C <checkout> remote get-url origin)" --json nameWithOwner,parent \
  --jq 'if .parent then "\(.parent.owner.login)/\(.parent.name)" else .nameWithOwner end')
test_repo=$(git -C <checkout> config --get s10x.testRepo) &&
  test_repo=$(gh repo view "$test_repo" --json nameWithOwner --jq .nameWithOwner) &&
  [ -n "$this_repo" ] && [ "$test_repo" != "$this_repo" ] && echo "test repo: $test_repo"
```

The built CLI prints its usage text, `gh` shows a logged-in account, and the checkout is on the branch under test. The last command prints `test repo: <owner>/<repo>`: the git config key `s10x.testRepo` names a repo that exists and is not this repo, set up as `CONTRIBUTING.md` says. This repo is the parent of `origin` when `origin` is a fork, and `origin` otherwise. Every drive that changes GitHub runs against that repo, called `<test repo>` below. When the key is not set, names a repo that does not exist, or names this repo, the last command prints nothing and fails. Then stop and tell the caller to set up a test repo as `CONTRIBUTING.md` says.

## Drive

### The repo checks

`scripts/check.sh` runs every check; it needs `git fetch origin` first. To drive one rule on a known mistake, add the mistake in a detached worktree, run the check there, then remove the worktree:

```sh
git worktree add --detach "$run/wt" HEAD
printf '\nRun the s10x:nope skill.\n' >> "$run/wt/skills/next/SKILL.md"
(cd "$run/wt" && git add -A && cargo run --quiet --manifest-path checks/Cargo.toml -- origin/main)
git worktree remove --force "$run/wt"
```

### The CLI

Drive the CLI in a fresh clone of `<test repo>`, so the main working tree and the user's settings stay untouched:

```sh
gh repo clone <test repo> "$run/clone" -- -q
(cd "$run/clone" && <checkout>/cli/target/debug/s10x init < /dev/null)
```

Without a terminal, `s10x init` prints its checks and planned changes, then stops without writing. Commands that change GitHub, such as `next`, `handoff` or `_card`, need a test issue; see the next part.

### Protozero

`protozero.mjs` next to this file drives `s10x protozero` in the browser that `screenshot.py install` installs, on a copy of `examples/prototypes`. It checks the terminal pages in WebKit too. Install its browser driver and WebKit once:

```sh
npm install --prefix cli/target/verify-tools --no-audit --no-fund playwright-core@1.66.1
PLAYWRIGHT_BROWSERS_PATH=$PWD/cli/target/verify-tools/browsers node cli/target/verify-tools/node_modules/playwright-core/cli.js install webkit
```

Playwright refuses to start WebKit on a Linux distribution that it does not know. Set `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1` there.

The web pages and the terminal pages are two parts that do not depend on each other. Each takes about a minute and up to 2 GB of memory, so run each under the memory cap of the machine, if it has one. With enough memory, run them at the same time. Without the last argument, one command runs both:

```sh
node .claude/skills/verify-s10x/protozero.mjs "$run" <evidence directory> web
node .claude/skills/verify-s10x/protozero.mjs "$run" <evidence directory> terminal
```

It prints one line per check and writes the screenshots and the copied text to the evidence directory. It stops the preview and removes the copy when it ends.

### The install and update flow

`--plugin-dir` skips the install, so a change to `install.sh`, `s10x update` or channels needs a real install. The install and `s10x update` download binaries from a GitHub release, so first publish the PR branch's build to a test tag: run `gh workflow run canary.yml --ref <PR branch> -f tag=<PR branch>-canary` and wait for the run. Then install it into a home of its own under `$run`, so the CLI and plugins the user installed stay untouched. Build a `PATH` of symlinks to the tools the install needs, without `cargo`, so a download that falls back to a build fails. Run it with `bash --noprofile --norc`, so `claude` is the binary and not a shell function, and from a directory outside any repo:

```sh
mkdir -p "$run/home/.claude" "$run/bin"
for t in sh bash env git curl claude ssh uname mktemp mkdir chmod mv rm cp cat ls grep sed awk head tail cut tr sort sha256sum dirname basename readlink sleep; do ln -sf "$(type -P $t)" "$run/bin/$t"; done
iso="HOME=$PWD/$run/home CLAUDE_CONFIG_DIR=$PWD/$run/home/.claude PATH=$PWD/$run/home/.local/bin:$PWD/$run/bin"
(cd / && env -i $iso S10X_CHANNEL=<PR branch>-canary "$PWD/$run/bin/bash" --noprofile --norc -c 'sh <checkout>/install.sh && s10x --version')
```

`s10x --version` then names the test tag as the channel of the CLI and of the plugin. Run `s10x update` only as the installed `$run/home/.local/bin/s10x`: it replaces the binary that runs it. `s10x update --channel <PR branch>` builds from source, so add `cargo`, `cc` and `ld` to `$run/bin`, set `CARGO_HOME=$PWD/$run/cargo` and `RUSTUP_HOME=$HOME/.rustup`, and run it under the memory cap of the machine, if it has one. Afterwards delete the test tag, its release and its branch: `gh release delete <PR branch>-canary --cleanup-tag --yes && git push origin :refs/heads/<PR branch>-canary`.

### The skills

A skill runs in a non-interactive Claude Code session, as `CONTRIBUTING.md` says. Each session uses about 500 MB, so run one at a time. Drive the scenarios of one feature file on one test issue, one session after another. Open each test issue in `<test repo>` only:

```sh
gh issue create --repo <test repo> --title "test: <what is tested>" --body "Test issue for verification; close as not planned." > "$run/issue-url.txt"
CLAUDE_CODE_DISABLE_AUTO_MEMORY=1 claude -p "/s10x:<skill> <issue number> [reply]" --plugin-dir <checkout> \
  --setting-sources project,local --permission-mode bypassPermissions --output-format json > "$run/session.json"
```

The test session inherits your environment. When your device profile, `~/.config/s10x/profile.toml`, sets `send`, that command targets the session it names. Then prefix the `claude` command with `env -u <variable>` for each variable that `send` reads, so the test session cannot rename or clear yours. For example, `send = "zmx send \"$ZMX_SESSION\""` needs `env -u ZMX_SESSION`.

## Evidence

Write evidence to the directory the caller names, or to `$run/evidence/` when none is named. For each drive, keep:

- the command, its exit code and its output, in `<scenario>.txt`. Redirect the output to the file: the CLI prints colour codes only to a terminal;
- for a skill, the issue's labels and comments and the PR's files, read after the session ends with `gh issue view <issue number> --repo <test repo> --comments --json labels,comments` and `gh pr view s10x/<issue number> --repo <test repo>`, in `<scenario>-github.txt`;
- each screenshot, in `<scenario>.png`, or `<scenario>-before.png` and `<scenario>-after.png`.

Take a screenshot of the two kinds of presentation below with `screenshot.py` next to this file:

- Markdown on GitHub, such as a card, the status comment, an issue or a PR description: save the body with `gh`, such as `gh api repos/<test repo>/issues/comments/<id> --jq .body > <file>.md`, then run `python3 .claude/skills/verify-s10x/screenshot.py md <file>.md <scenario>.png`. It renders through GitHub's Markdown API with GitHub's CSS and mermaid, so it needs no browser login.
- A skill in Claude Code's slash menu, such as one the change adds or removes. In `<checkout>`, which Claude Code already trusts (a fresh clone stops at the folder trust prompt), run `python3 <checkout>/.claude/skills/verify-s10x/claude-menu.py <plugin dir> /s10x:<skill> <file>.txt`, then `python3 .claude/skills/verify-s10x/screenshot.py tui <file>.txt <scenario>.png`. The plugin dir is `<checkout>` for the PR head, and a detached worktree of `origin/<default>` for the default branch. It starts a Claude Code session for about 20 seconds, so run it only when no other test session is running. Skills with `user-invocable: false` are not in the menu; show them through the card or text they produce instead.

A `claude -p` session prints plain text, not Claude Code's terminal view. When a skill prints a card in the session, screenshot the same Markdown from GitHub, and say in the report that the terminal view was not captured.

A proof follows the user's path: the built CLI, or a `/s10x:` command in a session with this checkout as the plugin. It shows both the action and the resulting state, such as a label, a card, a pushed branch or a file in the clone. Before saving, replace local absolute paths with paths relative to the checkout or `$run`, and remove host names and local account names.

## Cleanup

Clean up only what this run created, and keep the evidence:

1. Close each test issue as not planned: `gh issue close <issue number> --repo <test repo> --reason "not planned"`.
2. Close each PR a test session opened, and delete its remote branch: `gh pr close <pr number> --repo <test repo> --delete-branch`.
3. Remove each worktree a test session created under `.worktrees/s10x/<issue number>`, then its local branch.
4. Remove `$run/clone`.

Stop only processes this run started, by their PID; never kill by process name.
