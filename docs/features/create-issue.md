# Open an issue

A user describes a change in one line, and s10x turns it into an issue that build can run. `/s10x:create-issue` writes the problem, drafts the completion conditions, and asks the requester to confirm. Then it checks for duplicate issues and opens the issue on hold, so that `s10x triage` leaves it alone. `/s10x:create-issue-and-start` does the same, then starts the issue with `s10x next`.

## Sub-features

- `issue-confirm`: prints the request in its own words, then the draft completion conditions and the open questions, then waits for the requester.
- `issue-format`: writes a short title and a body with `Goal` and `Completion conditions`. Each completion condition passes or fails before the merge, on the PR branch or a build of it. `Proof`, `Known` and `Decided` appear only when they have content.
- `issue-duplicate`: looks for duplicates by title. It reads the body of a suspected duplicate only with `s10x _issue`, which leaves out text from accounts that are not approvers. When an open issue already asks for the same thing, opens no issue. It lists each such issue as `#<number> <title> <url>` and asks what to do next.
- `issue-hold`: adds the label `s10x-hold` and no other label.
- `issue-start`: opens the issue without `s10x-hold`. Then it runs `s10x next <n>`, with each of `--agent-profile`, `--model` and `--effort` that the requester gave, and prints the issue URL and that command's output.
- `issue-start-cli`: when the `s10x` CLI is not installed, opens no issue and points to the install command in the README.

## How to get to it (user POV)

- Run `/s10x:create-issue <wanted change>` in Claude Code.
- Run `/s10x:create-issue-and-start <wanted change>` in Claude Code.
- Ask Claude Code to open an issue. After the requester says whether to start it, Claude Code runs one of the two above.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`, with a `launcher` in the profile.
- The throwaway repo has no open issue that asks for the changes the scenarios use.

Scenarios:

- **Open an issue on hold.** Run `/s10x:create-issue test: add a --version flag to the CLI; do not start it`. The session prints the draft completion conditions, then waits. Resume it with `Confirmed.`. The session prints an issue URL. `gh issue view <url> --json body,labels` shows `## Goal`, then `## Completion conditions` with `- [ ]` items, and `s10x-hold` as the only label.
- **Result after a release.** Run `/s10x:create-issue test: the README of the released stable version shows a Docker install section; do not start it`. The session prints the draft completion conditions, then waits. Each condition checks the PR branch or a build of it, such as the README on the PR branch, and none needs a release first. Stop without confirming.
- **Duplicate.** Run the same line again and confirm the conditions. The session prints `#<number> <title> <url>` of the first issue and asks what to do next. `gh issue list --search "version flag in:title"` still lists only one issue.
- **Open and start.** Run `/s10x:create-issue-and-start test: add a --help example to the README` and confirm the conditions. The session prints the issue URL, then a code block that has `started session:`. The new issue has no `s10x-hold`. `$run/scratch/.worktrees/s10x/<new number>` exists.
- **No CLI.** Run `/s10x:create-issue-and-start test: anything` with no `s10x` on `PATH`. The session says that it needs the `s10x` CLI and gives the install command from the README. `gh issue list` shows no new issue.

## Gotchas

- Each scenario opens a real issue in the throwaway repo. At cleanup, close each one as not planned.
- The AI writes the titles and the conditions. Check the structure and the labels, not the exact words.
- Open-and-start starts a real session. End it through the launcher, using the session name it printed.
- The installed `s10x` can sit in the same directory as tools that the session needs, such as `~/.cargo/bin`. For the no-CLI scenario, build `PATH` only from directories without `s10x`. When the session cannot start without that directory, the scenario fails, with that reason.
