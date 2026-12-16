# Run issues toward a goal

A user hands over a goal with `s10x run`. An orchestrator session chooses the list of issues, then advances every issue on the list until it is shipped, is closed, cannot start, or waits for the user at a card. The run then ends with a summary. The board, an issue with the label `s10x-run`, holds the state of the run, and `s10x board` prints it.

## Sub-features

- `run-start`: `s10x run [options] <goal>` or `s10x run [options] --goal <file>` opens the board with the goal in its body and starts the orchestrator session, which runs `/s10x:run <board>`. Options typed after the goal count as options, so a goal with a word that starts with `-` needs `--` before it. A repo has one open run at a time.
- `run-settings`: a run with a goal needs `--orchestrator-model`, `--orchestrator-effort`, `--model` and `--effort`. `--agent-profile` sets the agent profile of the issue sessions, and `--orchestrator-agent-profile` sets the one of the orchestrator session. When the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, `s10x run` fails before it opens the board and says to run `s10x init`. Before it opens the board, `s10x run` prints both sessions' settings and the path of the authorization in effect.
- `run-authorization`: the authorization is a TOML file with `reply`, a list of `gate` or `exception`, and `fix`, text. `s10x run` uses `~/.config/s10x/authorization.toml` unless `--authorization <file>` names another file. Without either, the orchestrator replies to no card and fixes nothing. `s10x init` writes the default file once, when it does not exist.
- `run-list`: the orchestrator chooses the list from the open issues, or takes it and its order from a phase issue that the goal names, and records it with `s10x _run list`. With no matching issue, the list is empty and the run ends.
- `run-board`: `s10x board` prints the goal, the comments that approvers added on the board, the authorization, the list and the state of each issue, the merge order, the shared blockers and the orchestrator's records. It leaves out what an account other than an approver wrote.
- `run-advance`: `s10x _run start <n>` starts an issue on the list, within the profile's `max_sessions`. Only a session that a run or `s10x triage` started takes a slot. A session that the user started with `s10x next` takes none. The session of a closed issue takes none either, in any repo. When the slots are full, it fails and prints the repo, the issue, the name and the state of each session that takes one. It waits at most 3 minutes for the session's first prompt. Without one, it fails, names the session and leaves it running. While that session runs, it takes a slot. A blocked issue starts after the issue that blocks it is done. `s10x _run restart <n>` ends the issue's sessions and starts a new one.
- `run-wait`: `s10x _run wait` has no time limit and prints one line for each thing that needs the orchestrator. It starts no issue. It ends the sessions of an issue on the list 10 minutes after the issue closed.
- `run-stall`: `s10x _run wait` prints one line when an issue can start and did not for more than 10 minutes, with each session that takes a slot. It prints that line again when the slots change between full and free. It prints one line when no issue of the run changed for 30 minutes, unless each issue is done or waits for the user. It prints one line when the session of a closed issue that is not on the list still runs, and leaves that session running.
- `run-watch`: when the orchestrator ends a turn while the run is open and no `s10x _run wait` runs, the plugin's Stop hook makes it continue once.
- `run-cards`: the orchestrator replies to a card within the authorization, or leaves it for the user, and records either on the issue with its grounds. It leaves a card only for an action that cannot be undone, a product or preference decision, or a dead end. It never replies to a card that already has a reply.
- `run-step-in`: an issue is in progress once it has a `stage:` label, or, when nothing blocks it, a session on this machine. A session that waits with `s10x board --wait` counts as progress. When a session ended, stopped at a rate limit, or shows no progress for longer than the profile's `stall_minutes`, 60 by default, the orchestrator steps in and records what it did on the issue.
- `run-permission`: in the sessions of a run, s10x declines each permission request of Claude Code with a message that says how to delete a file. The other sessions ask as before.
- `run-hold`: `/s10x:next` and ship run `s10x board --wait <n>`, which waits while the board lists a shared blocker or an earlier issue in the merge order is not done. Approving a Gate card sets the merge order when the PR shares a file with the PR of another issue on the list. Without a run, `s10x board --wait` returns at once.
- `run-carry-on`: `s10x run` without a goal starts a new orchestrator session for the open run, with the run's settings, which carries on from the board.
- `run-end`: when every issue is shipped, is closed or cannot start, the orchestrator posts the summary on the board, closes the board and removes the standing rules the run added. An issue that waits for the user keeps the run open.
- `run-stop`: `s10x run --stop` stops the run. The orchestrator starts no more issues and replies to no more cards. The stop holds however many comments other accounts add to the board. When an approver edits the board body, the run stops the same way, and the orchestrator has no authorization.

## How to get to it (user POV)

- Run `s10x run --orchestrator-model <model> --orchestrator-effort <level> --model <model> --effort <level> <goal>` in a repo.
- Run `s10x board` in a repo.
- Run `s10x run` or `s10x run --stop` in a repo with an open run.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`, with a `launcher` in the profile that starts a session without taking over the current terminal and passes `--plugin-dir <checkout>`.
- `gh` is signed in as an approver.
- The throwaway repo has no open issue with the label `s10x-run`.
- `~/.config/s10x/authorization.toml` does not exist, or is saved to `$run/authorization.toml` and deleted. Restore it after the scenarios.
- Test issue `<n>` is open, has `stage:building` and `needs:human`, and its latest card is a Gate card with the lines `Not tested (1). Approving accepts them as not tested:` and `- The export of an empty list: the test data has no empty list`.
- Test issue `<k>` is open, has `stage:building`, and has no card and no running session.

`<flags>` is `--orchestrator-model sonnet --orchestrator-effort low --model sonnet --effort low`. Scenarios run in order. `<b>` is the number of the board that the scenario's run opens:

- **No run.** Run `s10x board`. It prints `no run is open`. `s10x board --wait <k>` prints nothing and exits with `0`.
- **Settings needed.** Run `s10x run "Ship #<k>"`. It fails with `a run with a goal needs --orchestrator-model, --orchestrator-effort, --model, --effort`. `gh issue list --label s10x-run` prints nothing.
- **Wrong authorization.** Write `reply = ["merge"]` to `$run/bad.toml`. `s10x run <flags> "Ship #<k>" --authorization "$run/bad.toml"` fails with `s10x: reply in the authorization must be a list of gate or exception`. `gh issue list --label s10x-run` prints nothing.
- **Start.** Run `s10x run <flags> "Ship #<k> and #<n>, in this order."`. The output has `authorization: none`, then `board: <url>` and `started the orchestrator session:`. The board has the label `s10x-run`, and its body has `## Goal` and `- The orchestrator may reply to: no card`. Within 10 minutes, `s10x board` prints `Run #<b>: running`, `#<k> <title> | in progress: building` and `#<n> <title> | waits for the requester: gate card <url>, outside the authorization`. `s10x run <flags> "Another goal"` fails with `s10x: run #<b> is still open`. Write `Fine.` to `$run/grounds.md`. `s10x _run reply <n> "$run/grounds.md" approve` fails with `does not cover gate cards`, and issue `<n>` has no new comment.
- **Hold.** Write `The test database is down.` to `$run/blockers.md` and run `s10x _run blockers "$run/blockers.md"`. `s10x board --wait <k> --timeout 0` fails, and its output has `the board of run #<b> lists shared blockers:`. Empty the file and run the `_run blockers` command again. `s10x board --wait <k> --timeout 0` exits with `0`.
- **Stop.** Write `End every message with the line rule-run.` to `$run/rule.md` and run `s10x _run rule mark "$run/rule.md"`. The file `.s10x/rules/run-<b>-mark.md` exists. Run `s10x run --stop`. The output has `Run #<b>: stopping`. Within 5 minutes, the board is closed and its last comment has `#<k> <title> | in progress: building`. The rule file is gone, and `s10x board` prints `no run is open`. Issues `<k>` and `<n>` have no new comment.
- **Leaves a card.** Write `reply = ["gate"]` to `$run/auth.toml` and run `s10x run <flags> --authorization "$run/auth.toml" "Ship #<n>."`. Within 15 minutes, issue `<n>` gains one comment that starts with `The orchestrator of run #<b>`, and has a line that starts with `Grounds:`. The comment has `replied` or `left`. When it has `left`, the grounds name an action that cannot be undone, a product or preference decision, or a dead end. Stop the run with `s10x run --stop`.
- **Slots.** Save the profile, then set its `launcher` to `'rm .worktrees/s10x/{issue}.prompt'` and its `max_sessions` to `99`. This launcher stands for a session that stops before its first prompt. Run `s10x run <flags> "Ship #<k> and #<n>."`, then `s10x _run list <k> <n>`. `s10x _run start <k>` fails after 3 minutes, and its output has `received no first prompt within 180 seconds` and the name `<session>`. Run `sh -c 'sleep 900; true' claude "/s10x:next <k>" &`, write `<PID of that command> <session>` to `.worktrees/s10x/<k>.session`, and set `max_sessions` to `1`. `s10x _run start <n>` fails with `sessions already work and max_sessions is 1`, and prints the line `<owner>/<repo>#<k> session <session>: received no first prompt for <minutes> minutes`. Close issue `<k>` and run `s10x _run start <n>` again. Its output does not name issue `<k>`. Stop that command by its PID, reopen issue `<k>`, run `s10x run --stop` and restore the profile.

## Gotchas

- `s10x run` starts a real orchestrator session, and the orchestrator starts a real session for each issue that can start. Run it only in the throwaway repo, with test issues that are already in progress or wait at a card.
- A launcher without `--plugin-dir <checkout>` starts the orchestrator with the `run` skill of the installed plugin. The CLI scenarios then still test the checkout's CLI, and the last scenario tests the installed skill.
- With no `launcher`, `s10x run` fails and prints `the profile has no launcher, so the orchestrator session cannot start:`. The scenarios from **Start** on then fail, with that reason.
- In a clone that Claude Code does not trust yet, the orchestrator session stops at the folder trust prompt, and then at the prompt about external `CLAUDE.md` imports, while `s10x run` already printed `started the orchestrator session:`. The run then does nothing. Trust `$run/scratch` in Claude Code and answer the imports prompt before **Start**.
- An open board that an earlier run left makes **Start** fail with `run #<b> is still open`. End it with `s10x run --stop` first.
- When the profile lists at least two agent profiles, add `--agent-profile <name>` to `<flags>`.
- When `max_sessions` sessions already work on this machine, `s10x _run start` fails. Only **Slots** starts an issue, and it sets `max_sessions` itself.
- The orchestrator's judgement is the AI's. Check the form of its record and the state of the board, not the wording of the grounds.
