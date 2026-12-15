# Install and update

A user installs the stable channel of the `s10x` CLI and the s10x Claude Code plugin with one command, then updates both with `s10x update`. `s10x update --beta` switches to the beta channel. `s10x update --channel <branch>` installs from any branch, such as a PR branch to test. When a required tool is missing, the install stops before it changes anything. `s10x update` also lists the repos whose `## s10x` section in `AGENTS.md` is out of date. When such repos exist, it prints a prompt that has a coding agent update them. Last, it runs `s10x doctor` in the current repo. `s10x --version` shows which version, channel and commit of the CLI and of the plugin are installed.

## Sub-features

- `install-tools`: stops when `git`, `cargo` or `claude` is missing, and prints one line for each missing tool.
- `install-run`: installs the CLI from the stable channel on GitHub and installs the plugin in user scope. Running it again updates both.
- `update-cli`: installs the latest CLI of the stable channel from the source of the s10x marketplace in Claude Code.
- `update-beta`: `s10x update --beta` installs the latest CLI and plugin of the beta channel. When the marketplace follows a channel other than the one to install, it adds the marketplace again with the channel to install, then installs the plugin.
- `update-channel`: `s10x update --channel <branch>` installs the latest CLI and plugin of that branch, in the same way as `update-beta`. A branch name may contain `/`. With `--beta` too, it exits with a non-zero code and says that the two flags cannot be used together. `s10x update --help` lists `--channel`.
- `update-plugin`: updates the plugin in user scope and lists the titles of the new commits. When the plugin is already the latest version, it says so.
- `update-stale`: among the repos where `s10x init` has run, lists those whose `## s10x` section differs from the one this CLI version writes.
- `update-migrate`: when out-of-date repos exist, prints a prompt for a coding agent. The prompt lists those repos. The prompt also points to [`docs/migrating.md`](../migrating.md) in the marketplace clone. With no out-of-date repo, it prints no prompt.
- `update-doctor`: runs `s10x doctor` in a repo where `s10x init` has run. In any other directory, it says that it skipped doctor.
- `version`: `s10x --version` and `s10x -V` print the CLI's version, channel and commit on the first line. A local build prints `not installed from a channel` instead of a channel. Under `Claude Code Plugin`, one line for each config directory gives the plugin's channel and commit, or `not installed`. The exit code is always `0`.

## How to get to it (user POV)

- Run the install command from the README: `curl -fsSL https://raw.githubusercontent.com/<owner>/<repo>/main/install.sh | sh`.
- Run `sh install.sh` in a checkout.
- Run `s10x update`, `s10x update --beta` or `s10x update --channel <branch>` in a terminal.
- Run `s10x --version` in a terminal.

## Driving it with verify-s10x

Preconditions:

- This machine allows replacing the installed `s10x` CLI and the s10x plugin in user scope.
- `s10x init --noconfirm` has run in `$run/clone`, so it is in `~/.config/s10x/repos`.
- `$HOME/s10x-verify-outside` is an empty directory that this run created, outside any git repo.

Scenarios:

- **Missing tools.** In the checkout, run `mkdir -p "$run/bin" && ln -sf "$(command -v git)" "$run/bin/git" && env PATH="$run/bin" /bin/sh install.sh`. The exit code is `1`. Standard error has `s10x install: cargo is missing; install it from https://www.rust-lang.org/tools/install, then run this again.` and a line in the same format for `claude`. The output has no line that `cargo` or `claude` printed.
- **Install.** In the checkout, run `sh install.sh`. The exit code is `0`. The last line is `s10x install: done. Restart Claude Code to load the s10x plugin.`. `claude plugin list --json` lists `s10x@s10x` with scope `user`.
- **Install again.** Run `sh install.sh` again. The exit code is `0` and the last line is the same.
- **Out-of-date section.** Change one word in the `## s10x` section of `$run/clone/AGENTS.md`. Run `s10x update` in `$run/clone`. The output has `the ## s10x section of these repos is out of date; run s10x init in each:`, with the path of `$run/clone` on the next line. The output also has one of these:
  - `the s10x plugin is up to date (<commit>)`;
  - `the s10x plugin has a new version: <old> -> <new>`, followed by `updated the s10x plugin: restart Claude Code`.

  Then comes `To have a coding agent handle these repos, give it the prompt between the two --- lines:`. The prompt between the two `---` lines starts with `Read the migration notes <marketplace clone>/docs/migrating.md and follow their steps for these repos:`, followed by `- <path of $run/clone>`. The `docs/migrating.md` in the prompt exists.
- **Beta channel.** Run `s10x update --beta`. The output has `installed the s10x plugin from the beta channel: restart Claude Code`. The `s10x` entry of `claude plugin marketplace list --json` has `"ref": "beta"`. Run `s10x update` again. The output has `installed the s10x plugin from the stable channel`, and the `ref` of that entry becomes `stable`.
- **Version of a local build.** Run `s10x --version` with the built CLI. The first line is `s10x CLI <version in cli/Cargo.toml> (<git rev-parse --short=7 HEAD>, not installed from a channel)`. Then comes an empty line and `Claude Code Plugin`. Each later line is `- Profile <config directory>: <channel> channel, <commit>`, with the first 7 characters of `gitCommitSha` in that directory's `plugins/installed_plugins.json`. `s10x -V` prints the same.
- **Version after an update.** After the beta channel scenario, run `command -v s10x` to find the installed CLI, then run it with `--version`. The first line ends with `(stable channel, <commit>)`, with the commit of origin's `stable` branch.
- **Any branch as the channel.** Push the branch under test, then install it in an isolated home as the install and update flow part of verify-s10x says. `s10x --version` there prints `(<branch> channel, <commit>)` on the first line, with the branch's head commit, and the same branch and commit on each plugin line. The CLI and plugin outside the isolated home stay the same.
- **Channel with beta.** Run `s10x update --channel x --beta`. The exit code is `2`, and standard error has `the argument '--channel <BRANCH>' cannot be used with '--beta'`. Nothing is installed.
- **Outside a repo.** Run `s10x update` in `$HOME/s10x-verify-outside`. The output has `skipped s10x doctor: s10x init has not run in the current directory's repo`. When the CLI and the plugin both update, the exit code is `0`. Then delete the directory with `rmdir "$HOME/s10x-verify-outside"`.

## Gotchas

- Both entry points install the CLI and the plugin from a branch on GitHub, not from the checkout. Only `--channel` can install the branch under test, once it is pushed. To verify a change in the checkout, install the channel's version first, then run the checkout's script or program.
- Install and `s10x update` fail while the repo has no `stable` branch. The first promote creates it. The first release creates the `beta` branch.
- After `s10x update` installs the CLI, it runs the remaining steps with the first `s10x` on `PATH`. When the built CLI comes first, those steps run the checkout's code.
- `cargo install` compiles the CLI, which takes a few minutes and uses a lot of memory. On a machine with little free memory, run it under a memory cap.
- When this machine does not allow replacing the installed CLI and plugin, the install and update scenarios fail, with that reason.
- When Claude Code has not added the s10x marketplace, `s10x update` fails with a message that has `Claude Code has no s10x marketplace:`. Run the install first.
- When every config directory prints `s10x plugin was not updated:`, `s10x update` prints no prompt for a coding agent, and the out-of-date section scenario fails. A config directory prints this line when any of these fails:
  - reading the s10x marketplace;
  - updating the s10x marketplace;
  - reading the latest commit of the marketplace clone;
  - updating the plugin.
- When the profile has an `[agent_profiles]` table, `s10x update` updates the plugin in each directory and prints `config directory <dir>:` before each one.
- `s10x --version` lists the config directories of `[agent_profiles]` in the profile. Without that table, it lists only the current config directory, `$CLAUDE_CONFIG_DIR` or `~/.claude`.
- `$run` is inside the checkout's git repo, so the outside-a-repo scenario cannot run in `$run`.
- After the out-of-date section scenario, restore `$run/clone/AGENTS.md`.
