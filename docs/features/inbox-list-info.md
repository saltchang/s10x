# Issue lists

Three commands show how issues are going without opening GitHub. `s10x list` lists the repo's issues by state. `s10x info <n>` shows the details of one issue. `s10x inbox` covers every repo where `s10x init` has run. It lists the items that wait for the requester and the items in progress, and can push the waiting items as notifications. `/s10x:list` and `/s10x:info` run the first two commands in Claude Code.

## Sub-features

- `list-status`: prints one line for each open issue, with an icon, the number, the state and the title, and the URL on the next line. The state is `designing`, `building`, `shipping` or `new`. When a card waits, `waiting for you` follows the state.
- `list-filter`: keeps only the states that `--status` or the letters of `-s` name. The letters are `d` designing, `b` building, `i` shipping, `w` waiting, `n` new and `c` closed. Closed adds the last 30 closed issues.
- `info-detail`: prints the issue's title, URL, stage, status comment, worktree, pull request, the card waiting for a reply, and the attach command of a running session that s10x started.
- `inbox-waiting`: lists under `Waiting for you (<count>)` the issues that wait for you, and the new issues that triage judged not ready to start. An issue waits for you when any of these holds:
  - a card waits for a reply;
  - the status comment says that the requester is needed;
  - it is stuck.
- `inbox-run`: lists under `Waiting for you` the board of an open run whose latest orchestrator session on this machine has ended, with the stage `run` and the board's URL.
- `inbox-doing`: lists the other started issues under `In progress (<count>)`, with their status comments.
- `inbox-push`: sends each new waiting item once to the webhook that `push_webhook_file` in the profile names.
- `skill-print`: `/s10x:list` and `/s10x:info` print the CLI's output as is in a code block. With no CLI, they say so and stop.

## How to get to it (user POV)

- Run `s10x list [--status <status>,... | -s <letters>]` in a repo.
- Run `s10x info <n>` in a repo.
- Run `s10x inbox [--push]` anywhere.
- Run `/s10x:list [...]` or `/s10x:info <n>` in Claude Code.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`.
- Test issue `<n>` has `stage:building`, set by `s10x _stage <n> building`. It has a card posted by `s10x _card <n> build <file>`.
- The profile has no `push_webhook_file`.
- Test issue `<b>` is open and has the label `s10x-run`. `.worktrees/s10x/<b>.session` in the clone holds the line `999999 r-<b>-a`, and no process with the ID `999999` runs.

Scenarios:

- **List.** Run `s10x list`. The output has the line `🟡 #<n> building waiting for you <title>`, with the issue's URL on the next line.
- **Filter.** `s10x list --status waiting` has the line for `<n>`. `s10x list -s n` does not have it. `s10x list -s x` exits with `2`, and standard error has `unknown status: x`.
- **Design stage.** Run `s10x _stage <d> designing` for another open test issue `<d>`. `s10x list -s d` has the line `🎨 #<d> designing <title>`. `s10x info <d>` has `stage: designing`. `s10x inbox` lists `<d>` with `designing`.
- **Details.** Run `s10x info <n>`. The output starts with `#<n> <title>`, then the URL, then `stage: building`. It has the line `card waiting for a reply:` followed by the card's first line, with the card's URL on the next line.
- **Inbox.** Run `s10x inbox`. The output starts with `Waiting for you (`. Below it is the line `<owner>/<repo> #<n> <title> | building | card waits for your reply | waited <time>`. After the waiting items comes a line that starts with `In progress (`.
- **Ended orchestrator.** Run `s10x inbox`. Under `Waiting for you` is the line `<owner>/<repo> #<b> <title> | run | the orchestrator session ended while the run is open | waited <time>`, with the board's URL on the next line. Close issue `<b>` and run `s10x inbox` again. The output has no line for `#<b>`.
- **Push with no webhook.** Run `s10x inbox --push`. The output is the same as in the last scenario. Standard error ends with `s10x: push notifications are not set: set push_webhook_file in the profile to the file that holds the webhook URL`, and the exit code is `1`.
- **Skills.** Run `/s10x:list`, then `/s10x:info <n>`. Each session prints the same lines as the CLI command, in a code block.

## Gotchas

- `s10x board` and `s10x _run` commands read the board of **Ended orchestrator** as an open run until the scenario closes it. Run that scenario after the scenarios of `run.md`, or without an open run.
- `s10x inbox` reads every repo in `~/.config/s10x/repos`, including repos outside the test. Keep only the throwaway repo's lines in the evidence.
- When `push_webhook_file` is set, `s10x inbox --push` sends real notifications and records them in the local state directory. Test the push only without this setting. Otherwise the scenario fails, with that reason.
- When the list has a repo that no longer exists, `s10x inbox` prints `cannot read <dir>:` and exits with `1`.
- An issue is stuck when nothing has happened on it for more than `stale_hours`, 2 hours by default. Its reason is then `stuck`.
- `s10x list` adds colour only in a terminal without `NO_COLOR`. Saved output has no colour codes.
