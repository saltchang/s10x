# Install and update

A user installs the prebuilt `s10x` CLI and the s10x Claude Code plugin with one command, without Rust, then updates both with `s10x update`. s10x has three channels: `stable`, `beta` and `canary`. Each channel is a GitHub release with binaries for Linux and macOS, on x64 and arm64, and a branch that the plugin installs from. Each push to the default branch publishes `canary`. A workflow releases `beta` on Mondays, Wednesdays and Fridays when the default branch has a `feat` or `fix` commit since the last release. A maintainer promotes a beta release to `stable`. `s10x update` stays on the current channel. `--stable`, `--beta` and `--canary` switch it. `s10x update --channel <branch>` builds the CLI of any branch from source, such as a PR branch to test. A wrong checksum or an unsupported platform stops the install before it changes anything. `s10x update` also lists the repos whose `## s10x` section in `AGENTS.md` is out of date. When such repos exist, it prints a prompt that has a coding agent update them. Last, it runs `s10x doctor` in the current repo. `s10x --version` shows which version, channel and commit of the CLI and of the plugin are installed.

## Sub-features

- `install-tools`: stops when `git`, `curl` or `claude` is missing, and prints one line for each missing tool.
- `install-run`: downloads the binary of the stable channel for the platform, checks it against the release's `SHA256SUMS`, installs it to `~/.local/bin`, and installs the plugin in user scope. Running it again updates both.
- `install-options`: `S10X_INSTALL_DIR` sets the directory of the binary. `S10X_CHANNEL` sets the channel: `beta`, `canary`, or any release tag that has binaries.
- `install-refuse`: on a wrong checksum or a platform without a binary, the install and `s10x update` exit with a non-zero code and leave the binary unchanged. On an unsupported platform, they print the `cargo install` command that builds the CLI from source.
- `update-cli`: `s10x update` downloads the newest binary of the current channel and replaces the running binary. The channel comes from the record of that binary under `~/.config/s10x/installs/`, which the install and `s10x update` write, so binaries in two directories keep their own channels. A CLI that cargo installed from `stable` or `beta` before binaries keeps that channel.
- `update-switch`: `--stable`, `--beta` and `--canary` switch the CLI and the plugin to that channel. `beta` is the release whose tag is at the head of the `beta` branch. These flags and `--channel` cannot be used together.
- `update-channel`: `s10x update --channel <branch>` builds the CLI of that branch from source with `cargo`, installs the plugin from that branch, and keeps that branch on later updates. A branch name may contain `/`.
- `update-plugin`: updates the plugin in user scope and lists the titles of the new commits. When the plugin is already the latest version, it says so. When the marketplace follows another branch than the channel, it adds the marketplace again with the channel's branch, then installs the plugin.
- `update-stale`: among the repos where `s10x init` has run, lists those whose `## s10x` section differs from the one this CLI version writes.
- `update-migrate`: when out-of-date repos exist, prints a prompt for a coding agent. The prompt lists those repos. The prompt also points to [`docs/migrating.md`](../migrating.md) in the marketplace clone. With no out-of-date repo, it prints no prompt.
- `update-path`: when `PATH` has another `s10x`, `s10x update` prints its path before the update. After the update, it prints the command that removes it, and it removes nothing. When `PATH` runs another `s10x` than the updated one, it prints both paths and asks the user to change `PATH`.
- `update-doctor`: runs `s10x doctor` in a repo where `s10x init` has run. In any other directory, it says that it skipped doctor.
- `version`: `s10x --version` and `s10x -V` print the CLI's version, channel and commit on the first line. A local build prints `not installed from a channel` instead of a channel. Under `Claude Code Plugin`, one line for each config directory gives the plugin's channel and commit, or `not installed`. The exit code is always `0`.

## How to get to it (user POV)

- Run the install command from the README: `curl -fsSL https://raw.githubusercontent.com/<owner>/<repo>/main/install.sh | sh`.
- Run `sh install.sh` in a checkout, with `S10X_CHANNEL` or `S10X_INSTALL_DIR` set or not.
- Run `s10x update`, `s10x update --stable`, `s10x update --beta`, `s10x update --canary` or `s10x update --channel <branch>` in a terminal.
- Run `s10x --version` in a terminal.

## Driving it with verify-s10x

Preconditions:

- The install and update flow part of verify-s10x has set up an isolated home under `$run`, with `git`, `curl` and `claude` on `PATH` and no `cargo`.
- A release of this repo has the binaries and `SHA256SUMS` of the build under test, with a branch of the same name. Running the canary workflow by hand on the PR branch with a test tag publishes one; `<tag>` below is that tag.
- `s10x init --noconfirm` has run in `$run/clone`, so it is in the isolated home's `~/.config/s10x/repos`.

Scenarios:

- **Missing tools.** In the checkout, run `mkdir -p "$run/bin" && ln -sf "$(command -v git)" "$run/bin/git" && env PATH="$run/bin" /bin/sh install.sh`. The exit code is `1`. Standard error has `s10x install: curl is missing; install it from https://curl.se/download.html, then run this again.` and a line in the same format for `claude`. The output has no line that `curl` or `claude` printed.
- **Install a channel.** In the isolated home, run `S10X_CHANNEL=<tag> sh install.sh`. The exit code is `0`. The last line is `s10x install: done. Restart Claude Code to load the s10x plugin.`. `~/.local/bin/s10x --version` prints `s10x CLI <version> (<tag> channel, <commit>)` on the first line, with the commit of the tag, and `- Profile ~/.claude: <tag> channel, <commit>` under `Claude Code Plugin`. Run it again with `S10X_INSTALL_DIR=<dir>`: the binary is in `<dir>`, and the output has `s10x install: add <dir> to PATH to run s10x.` when `PATH` lacks `<dir>`.
- **Wrong checksum or platform.** Put a `curl` first on `PATH` that changes each `SHA256SUMS` it downloads. `S10X_CHANNEL=<tag> sh install.sh` exits with `1` and prints `s10x install: the checksum of s10x-<target> does not match SHA256SUMS; nothing was installed`. `s10x update` exits with `1` and prints `the checksum of s10x-<target> does not match SHA256SUMS of the <tag> channel; the CLI was not updated`. With a `uname` first on `PATH` that prints `FreeBSD` and `amd64` instead, both print `there is no prebuilt s10x binary for FreeBSD amd64; build it from source with: cargo install --locked --git <repo URL> --branch <channel> s10x`. In each case, the SHA-256 of `~/.local/bin/s10x` stays the same.
- **Canary stays.** In the isolated home, run `s10x update --canary`. No `cargo` runs. The output has `installed the s10x plugin from the canary channel: restart Claude Code`. `s10x --version` names `canary channel` with the commit of the `canary` tag for the CLI and the plugin. Run `s10x update` again: `s10x --version` still names `canary channel`. Run `s10x update --stable`: it downloads from `releases/latest`, and `s10x --version` then names `stable channel`. Run `s10x update --stable --canary`: the exit code is `2`, standard error has `the argument '--stable' cannot be used with '--canary'`, and nothing is installed.
- **Any branch as the channel.** Push the branch under test, then run `s10x update --channel <branch>` in the isolated home with `cargo` on `PATH`. `cargo install` builds the CLI. `s10x --version` prints `(<branch> channel, <commit>)` on the first line, with the branch's head commit, and the same branch and commit on each plugin line.
- **Another s10x on PATH.** In the isolated home, run `mkdir -p "$run/old" && cp ~/.local/bin/s10x "$run/old/s10x"`. In `$run/clone`, run `env PATH="$run/old:$PATH" ~/.local/bin/s10x update`. The output has these lines, in order:
  - `another s10x is on PATH: <$run>/old/s10x; s10x update replaces only <home>/.local/bin/s10x`;
  - `PATH runs <$run>/old/s10x, not the updated <home>/.local/bin/s10x; put <home>/.local/bin before <$run>/old in PATH`;
  - `<$run>/old/s10x is still there; s10x update does not remove it. To remove it, run: rm <$run>/old/s10x`;
  - `✗ s10x on PATH: PATH has more than one s10x: <$run>/old/s10x, <home>/.local/bin/s10x; PATH runs the first`, then a `fix:` line with `rm <$run>/old/s10x`.

  `$run/old/s10x` still exists. Delete `$run/old`, then run `s10x doctor` in `$run/clone`. One line is `✓ s10x on PATH (<home>/.local/bin/s10x)`.
- **Out-of-date section.** Change one word in the `## s10x` section of `$run/clone/AGENTS.md`. Run `s10x update` in `$run/clone`. The output has `the ## s10x section of these repos is out of date; run s10x init in each:`, with the path of `$run/clone` on the next line. Then comes `To have a coding agent handle these repos, give it the prompt between the two --- lines:`. The prompt between the two `---` lines starts with `Read the migration notes <marketplace clone>/docs/migrating.md and follow their steps for these repos:`, followed by `- <path of $run/clone>`. The `docs/migrating.md` in the prompt exists.
- **Version of a local build.** Run `s10x --version` with the built CLI. The first line is `s10x CLI <version in cli/Cargo.toml> (<git rev-parse --short=7 HEAD>, not installed from a channel)`. Then comes an empty line and `Claude Code Plugin`. Each later line is `- Profile <config directory>: <channel> channel, <commit>`, with the first 7 characters of `gitCommitSha` in that directory's `plugins/installed_plugins.json`. `s10x -V` prints the same.

## Gotchas

- The install and `s10x update` download binaries from a GitHub release, not from the checkout. To verify a change to the CLI, publish it to a test tag with the canary workflow first. To verify a change to `install.sh`, run the checkout's script.
- The canary and beta workflows run by hand on a PR branch only after GitHub knows them. GitHub knows a workflow once it has run from any branch, or once it is on the default branch.
- `stable` downloads from the release marked as Latest, and only promote marks one. While no release is Latest, the install and `s10x update --stable` fail with `cannot download` or a `curl` error, and the canary-stays scenario fails at its last step.
- `beta` needs the `beta` branch at a release tag. The first release creates the `beta` branch.
- `s10x update` replaces the running binary. Run it only from the isolated home's `~/.local/bin/s10x`, never from `cli/target/`, or the build under test is replaced.
- The test tag, its release and its branch are test resources: delete them after the run, as verify-s10x says.
- `cargo install` compiles the CLI, which takes a few minutes and uses a lot of memory. On a machine with little free memory, run the any-branch scenario under a memory cap.
- When Claude Code has not added the s10x marketplace, `s10x update` fails with a message that has `Claude Code has no s10x marketplace:`. Run the install first.
- When every config directory prints `s10x plugin was not updated:`, `s10x update` prints no prompt for a coding agent, and the out-of-date section scenario fails. A config directory prints this line when any of these fails:
  - reading the s10x marketplace;
  - updating the s10x marketplace;
  - reading the latest commit of the marketplace clone;
  - updating the plugin.
- When the profile has an `[agent_profiles]` table, `s10x update` updates the plugin in each directory and prints `config directory <dir>:` before each one.
- `s10x --version` lists the config directories of `[agent_profiles]` in the profile. Without that table, it lists only the current config directory, `$CLAUDE_CONFIG_DIR` or `~/.claude`.
- After the out-of-date section scenario, restore `$run/clone/AGENTS.md`.
- The other `s10x` scenario prints paths with symlinks resolved. When `$run` or the isolated home is under a symlink, the printed paths differ from the ones written in the scenario.
- When `PATH` outside the scenario already has another `s10x`, the other `s10x` scenario prints that one too, and the last step fails.
