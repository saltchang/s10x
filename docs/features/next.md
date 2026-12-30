# Run an issue

A user starts or continues an issue by running `s10x next <n>` in a terminal or `/s10x:next <n>` in Claude Code. `s10x next` prepares the issue's worktree and starts a Claude Code session there that runs `/s10x:next <n>`. `/s10x:next` runs the skill of the stage the issue is in. When a session's context gets cluttered, `/s10x:handoff` hands the work to a new session with a clear context. After the issue is closed, `s10x next` ends its sessions and removes what is safe to delete.

## Sub-features

- `next-start`: creates or reuses the worktree `.worktrees/s10x/<n>` and the branch `s10x/<n>` from the latest default branch. Then it starts the session through the profile's `launcher`. With no `launcher`, it starts the session in the current terminal.
- `next-init`: starts nothing in a clone where `s10x init` has not run.
- `next-approver`: when the issue's author is not an approver, starts nothing and says why.
- `next-one-session`: refuses to start a second session while the issue's session is running and the issue is not waiting for a reply. The issue's session can also be one that the user opened and typed `/s10x:next <n>` in.
- `next-reply`: with a reply while the issue waits for one, records the reply on the issue, starts a new session with the reply, then ends the issue's other running sessions on this machine. With a `launcher`, the other sessions keep running when the new session does not start. Without one, they end before the new session starts. It never ends the session that runs the command, or one that the user opened. With no `launcher` and no terminal, it fails before it records the reply.
- `next-model`: remembers `--model` and `--effort` for the issue on this machine and prints them.
- `next-agent-profile`: starts Claude Code with the config directory of the agent profile that `--agent-profile` names in `[agent_profiles]` of the profile, and remembers it for the issue. When the profile lists one agent profile, it uses that one without the option. When it lists at least two and the issue remembers none, the command fails without the option and lists the names. When the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, `s10x next` and `s10x handoff` start nothing, name the directories and say to run `s10x init`. A session whose config directory is `~/.claude` runs Claude Code without `CLAUDE_CONFIG_DIR`.
- `next-attach`: when the profile has `attach`, attaches the terminal to the new session. With no terminal, it prints the attach command.
- `next-stage`: runs `design` when the issue has `stage:designing`, or has no stage and `## Design questions` in its body. It runs `ship` when the issue has `stage:shipping`, and `build` in every other case.
- `next-closed`: after the issue is closed, ends its sessions, except one that the user opened and typed `/s10x:next <n>` in. When it is safe to delete them, it removes the worktree and the local branch. It leaves the other items for `/s10x:next` to judge.
- `next-default`: on every run, fast-forwards the default branch of the repo's main working tree without switching branches.
- `session-name`: names the session `<repo>-<n>-<state>`. The state is `designing`, `building`, `shipping`, `WAIT-design`, `WAIT-gate`, `WAIT-exception` or `closed`.
- `handoff`: commits and pushes the work, starts a new session that takes over, and prints a handoff note.

## How to get to it (user POV)

- Run `s10x next [--agent-profile <name>] [--model <model>] [--effort <level>] <n> [reply]` in a terminal.
- Run `/s10x:next <n> [reply]` in Claude Code.
- Run `/s10x:handoff <n>` in Claude Code. It runs `s10x handoff <n>`. A user can also run `s10x handoff <n>` directly in the session's terminal.
- Let Claude Code compact the session's context. The plugin then reminds the session to hand off after the current step.

## Driving it with verify-s10x

Preconditions:

- The profile has a `launcher` that starts a session without taking over the current terminal, such as the one `s10x init` suggests for zmx.
- Test issue `<n>` is open and has no stage label, and `$run/scratch` has no worktree for it.
- `$run/fresh` is another new clone of the throwaway repo, where `s10x init` has not run.

Scenarios:

- **Not set up.** Run `s10x next <n>` in `$run/fresh`. Standard error is `s10x: s10x init has not run in this clone: run s10x init in the repo first`. The exit code is `1`. `$run/fresh` has no `.worktrees/s10x/<n>`.
- **Not opened by an approver.** Switch to a non-approver with `gh auth switch --user <other account>`, open test issue `<m>`, then switch back to the approver. Run `s10x next <m>`. Standard error has `#<m> was opened by <other account>, who is not an approver, so s10x does not run it`. The exit code is `1`. `$run/scratch` has no `.worktrees/s10x/<m>`. Then close issue `<m>`.
- **Not a number.** Run `s10x next abc`. The exit code is `2`. Standard error has `the issue number must be a number: abc`.
- **Start.** Run `s10x next <n>`. The output has `started session: <repo>-<n>-<stamp>`. When the profile has `attach`, the output also has the attach command. The output has `worktree:` followed by the path of `.worktrees/s10x/<n>`. `git -C "$run/scratch/.worktrees/s10x/<n>" branch --show-current` prints `s10x/<n>`. The session's display name is `<repo>-<n>-building`.
- **One session only.** While that session runs, run `s10x next <n>` again. Standard error has `s10x: #<n> already has a running session: <repo>-<n>-<stamp>` and a `worktree:` line. The exit code is `1`.
- **Reply ends the old session.** While the session of `<n>` runs, post a card: write `Test card` to `$run/card.md` and run `s10x _card <n> build $run/card.md`. Run `s10x next <n> 'Say why the export is not tested.'`. The output has `ended session: <repo>-<n>-<stamp>` with the name of the old session, and `started session:` with another name. The `claude` process of the old session is gone. The new session starts with `/s10x:next <n> Say why the export is not tested.`.
- **Model and effort.** End the session, then run `s10x next --model <model> --effort low <n>`. `model: <model>` and `effort: low` come before `started session:`. Then run `s10x next --effort huge <n>`. The exit code is `2`, and standard error lists `low, medium, high, xhigh, max`.
- **Agent profile.** End the session. Save the profile to `$run/profile.toml`, then add `[agent_profiles]` with `a = "~/.claude"` and `b = "~/.claude"` to it. Delete `$run/scratch/.worktrees/s10x/<n>.model`. Run `s10x next <n>`. Standard error has `name one with --agent-profile: a, b`. The exit code is `1`. Run `CLAUDE_CONFIG_DIR=/nowhere s10x next --agent-profile a <n>`. The session starts, and `ps eww` for its `claude` process shows no `CLAUDE_CONFIG_DIR`. End the session. Remove the `[agent_profiles]` table and run `s10x next <n>` again. Standard error names each config directory and has `fix: s10x init`. The exit code is `1`. Restore the profile from `$run/profile.toml`.
- **Handoff.** Run `/s10x:handoff <n>` in the issue's session. The session prints a handoff note that starts with `🔁 Handoff: #<n>` and has `Done:` and `Next:` lines. With a `launcher`, the note has `New session: <repo>-<n>-<stamp>`. When `s10x handoff` fails, the note ends with `Run /clear, then paste:` and `/s10x:next <n>`. The commits that origin did not have appear on `origin/s10x/<n>`.
- **Issue closed.** End every session of the issue, then close it with `gh issue close <n> --reason "not planned"`. Run `s10x next <n>`. The output has `issue #<n> is closed; this machine is cleaned up`. `$run/scratch` no longer has `.worktrees/s10x/<n>` or the branch `s10x/<n>`. Run it again. The output has `issue #<n> is closed; this machine has no worktree, branch or session for it`.

## Gotchas

- `s10x next` starts a real Claude Code session that runs the issue's stage. Once a scenario has its evidence, end the session through the launcher, using the session name it printed.
- The session runs the plugin that the launcher's `claude` loads. Unless the `launcher` adds `--plugin-dir <checkout>`, that is the installed plugin. To test the checkout's skills, use a `/s10x:<skill>` session.
- With no `launcher` and no terminal, `s10x next` fails with `s10x: no terminal, so Claude Code does not start:` and starts nothing. Scenarios that start a session then fail, with that reason.
- The last step of the agent profile scenario needs the s10x plugin in at least two config directories, such as `~/.claude` and `~/.claude-work`. With only one, `s10x next` starts a session, and the scenario fails with that reason.
- With no second `gh` account that is not an approver, the not-opened-by-an-approver scenario fails, with that reason.
- `--model` and `--effort` go before the issue number. Text after the issue number is the reply.
- When the issue is closed, these items stay:
  - a worktree with uncommitted or untracked files;
  - a branch with commits that origin does not have.

  The output is then `issue #<n> is closed; kept <items> for /s10x:next <n> to judge`, and it starts `/s10x:next <n>`, which asks the requester about each item.
- Every run fetches origin and fast-forwards the default branch of `$run/scratch`. When the default branch has uncommitted changes, it prints `skipped updating <default>:` and goes on.
