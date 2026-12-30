# Set up a repo

A user runs `s10x init` once in each clone before s10x can start issues there. `s10x init` checks the tools and the repo first, then lists every change it will make. It asks once and writes only after the user agrees. It never commits. It prints one command that puts the repo files it wrote on a new branch and opens a PR. `s10x doctor` checks the setup and changes nothing. `/s10x:setup` proposes and checks `lint` and `smoke` in `.s10x.toml`.

## Sub-features

- `init-preflight`: stops before any change when any of these holds:
  - a required tool is missing;
  - origin is not on GitHub;
  - the default repo of `gh` is another repo;
  - the repo's main working tree is not on the default branch, or differs from origin.
- `init-plan`: prints `s10x init makes these changes:` and one diff for each change. With no change, it prints `nothing to write`.
- `init-confirm`: asks once in the terminal. With no terminal, it writes nothing and fails. `--noconfirm` writes without asking.
- `init-config`: creates `.s10x.toml` when the repo has none. It holds the workflows found, and the `lint` and `smoke` that the setup agent proposes. The plan gives the source of each value, or the reason for leaving a key out, in English.
- `init-section`: writes or updates the `## s10x` section in `AGENTS.md`. When there is no `CLAUDE.md`, it creates a `CLAUDE.md` whose content is `@AGENTS.md`.
- `init-pre-push`: writes the git `pre-push` hook that scans each push. It keeps a hook that is already there as `pre-push.s10x-previous`, and the new hook runs it after the scan. When `core.hooksPath` is set, it writes no hook.
- `init-labels`: creates whichever of `stage:designing`, `stage:building`, `stage:shipping`, `stage:shipped` and `needs:human` is missing.
- `init-authorization`: when `~/.config/s10x/authorization.toml` does not exist, shows it as new and writes the default authorization of `s10x run`: a generic `fix` text and the line `# reply = ["gate"]`. It neither shows nor changes an existing file, also an empty one.
- `init-agent-profiles`: when the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, adds the table with one agent profile for each directory. It never changes a table that exists.
- `init-commit-line`: prints one command. The command commits the repo files written to a new branch and opens a PR.
- `doctor-checks`: prints one line for each check, marked `✓`, `✗` or `－`. Each `✗` has its fix below it. When any check fails, the command fails. The "agent profiles" check fails when the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two config directories. The "s10x on PATH" check fails when `PATH` has more than one `s10x`, and its fix gives the command that removes each one. The "pre-push hook" check fails when the `pre-push` hook that git runs does not run the scan. When `core.hooksPath` is set, its fix gives the line to add to that hook.
- `setup-check`: lists the values in `.s10x.toml` that cannot work and runs `lint`. It proposes values for the keys not set, and writes only the values the requester agrees to.

## How to get to it (user POV)

- Run `s10x init` or `s10x init --noconfirm` in a clone.
- Run `s10x doctor` in a clone. `s10x init` and `s10x update` also run it at the end.
- Run `/s10x:setup` in Claude Code. When `s10x init` creates `.s10x.toml`, it uses `/s10x:setup --propose English` as the setup agent.

## Driving it with verify-s10x

Preconditions:

- `$run/clone` is a new clone on the default branch, matches origin, and `s10x init` has not run in it.
- origin already has the five labels.
- origin has no unmerged PR that `s10x init` opened.

To restore the files written, run `git -C "$run/clone" checkout HEAD -- <file> 2>/dev/null || rm -f "$run/clone/<file>"` for each file that the `these files are not on` line lists. The command works for both tracked and untracked files.

Scenarios:

- **Doctor before init.** Run `s10x doctor`. One line is `✗ init record: s10x init has not run in this clone`, and the next line is an indented `fix: s10x init`. The last line is `s10x: <count> checks failed`. The exit code is `1`. Then run `git -C "$run/clone" config core.hooksPath "$run/hooks"` with an absolute path, then `s10x doctor`. One line is `✗ pre-push hook: core.hooksPath is set, so s10x init writes no hook`. The next line gives a line to add that has `s10x _pre-push`. Finally, run `git -C "$run/clone" config --unset core.hooksPath`.
- **No terminal.** Run `s10x init < /dev/null`. The output has `s10x init makes these changes:` and a diff of `== .git/info/exclude`. The diff has `+.worktrees/`, `+.s10x/evidence/` and `+.s10x/rules/`. Standard error ends with `s10x: no terminal, so nothing was written: run s10x init in a terminal, or run s10x init --noconfirm`. The exit code is `1`. `$run/clone/.git/info/exclude` has not changed.
- **Not on the default branch.** Run `git -C "$run/clone" switch -c verify-branch`, then run `s10x init < /dev/null`. Standard error has `s10x: the repo's main working tree is not on <default>: switch back to <default> first` and a `fix:` line with `switch`. Nothing is written. Then switch back to the default branch.
- **Write without asking.** Write a `pre-push` hook to `$run/clone/.git/hooks/pre-push` that prints `my hook`, and make it executable. Run `s10x init --noconfirm`. The plan has `== rename .git/hooks/pre-push to .git/hooks/pre-push.s10x-previous` and `== .git/hooks/pre-push (new)`. The exclude file has `.worktrees/`, `.s10x/evidence/` and `.s10x/rules/`. The doctor part of the output has `✓ init record` and `✓ pre-push hook`. `~/.config/s10x/repos` has a line with the path of `$run/clone`. Run `git -C "$run/clone" push --dry-run origin HEAD:refs/heads/verify-hook`. The output has `my hook`. Run `s10x init --noconfirm` again. The output has `nothing to write`, followed by the doctor check lines.
- **Instruction section.** Delete `$run/clone/CLAUDE.md` and the `## s10x` section of `$run/clone/AGENTS.md`. Run `s10x init --noconfirm`. The plan has `== AGENTS.md` and `== CLAUDE.md (new)`. `AGENTS.md` has a `## s10x` section whose text starts with `This repo uses s10x.`. The content of `CLAUDE.md` is `@AGENTS.md`. Then restore the files written.
- **New repo config.** Delete `$run/clone/.s10x.toml` and run `s10x init --noconfirm`. The output has the following, in order:
  - `reading the repo to propose lint and smoke (setup agent, at most 5 minutes)`;
  - `== .s10x.toml (new)`;
  - a line that starts with `these files are not on <default> yet, and s10x does not commit them:` and lists files that include `.s10x.toml`;
  - a line that starts with `cd` and has `gh pr create --fill`;
  - the doctor check lines.

  `git -C "$run/clone" log -1` shows no new commit. Do not run the printed command. Then restore the files written.
- **Agent profiles.** Save the profile to `$run/profile.toml`, then remove its `[agent_profiles]` table. Run `s10x doctor`. One line is `✗ agent profiles:` with each Claude Code config directory that has the s10x plugin, and the next line is `fix: s10x init`. Run `s10x init < /dev/null`. The diff of `== ~/.config/s10x/profile.toml` has `+[agent_profiles]` and one line for each of those directories, such as `+default = "~/.claude"`. A directory that matches `~/.claude-*` without the s10x plugin is not in either output. Restore the profile from `$run/profile.toml`.
- **Check the config.** Run `/s10x:setup` in `$run/clone`. The session lists each value that cannot work, with its key and the reason, or says that no value is unusable. It shows the result of `lint`. It proposes a value with its source for each key not set, then waits. Until the requester agrees, `git -C "$run/clone" status --short` shows no change.

## Gotchas

- `s10x init --noconfirm` also writes `launcher`, `attach` and `send` when the profile lacks them and it has a suggested value for this machine. At cleanup, delete the keys it added.
- The setup agent of `s10x init` runs the `setup` skill of the installed plugin, not the checkout's. To test the checkout's skill, run `/s10x:setup` in a session.
- When the repo lacks a label, `s10x init --noconfirm` creates it on GitHub.
- When origin has an unmerged PR that `s10x init` opened and this run would write repo files, `s10x init` stops and lists that PR. The scenario then fails, with that reason.
- The doctor checks for CI and the push webhook depend on the repo and the profile. A `✗` on a check that no scenario names is a problem of the environment, not a scenario failure.
- The agent profiles scenario needs the s10x plugin in at least two config directories. With only one, doctor passes the check, init lists no table, and the scenario fails with that reason.
- When a scenario needs a profile key to be empty or a label to be missing, and the machine already has it, the scenario fails, with that reason.
