# Triage

`s10x triage` checks a repo's new issues on a schedule, for example from cron. It looks at each issue that an approver opened and that is neither started nor on hold. It judges whether the issue can start, writes the judgement and its evidence as one comment, and starts the issues that can start. `--dry-run` only judges the issues named and writes nothing. `/s10x:triage <n>` gives the same judgement in Claude Code.

## Sub-features

- `triage-pick`: takes only open issues that an approver opened, with no `stage:` label, no `s10x-hold` and no `s10x-run`.
- `triage-judge`: judges whether the issue is agent-ready, blocked or a duplicate, with evidence for each. It prints `judging #<n>: <title>`.
- `triage-read`: `/s10x:triage <n>` reads issue bodies and comments only with `s10x _issue`, which leaves out text from accounts that are not approvers. It reads only the number and the title of the other issues, until a title suggests a duplicate or an issue that blocks this one.
- `triage-write`: leaves one judgement comment per issue and sets `agent-ready` or `s10x-blocked:external`. It links each issue that blocks it as a GitHub dependency.
- `triage-again`: judges an issue again only when its text changed or every issue blocking it is closed.
- `triage-start`: starts ready issues with `s10x next`, lowest number first, with the `--agent-profile`, `--model` and `--effort` given to `s10x triage`. It stops when the working sessions on this machine reach `max_sessions`, 2 by default. Only a session that `s10x triage` or a run started counts. The session of a closed issue does not count. When the profile lists at least two agent profiles and `--agent-profile` is missing, the round fails and lists the names. When the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, the round fails and says to run `s10x init`.
- `triage-lock`: runs only one round at a time on a machine.
- `triage-dry-run`: prints `#<n> <title>` and the judgement for each issue named, and changes nothing.

## How to get to it (user POV)

- Run `s10x triage [--agent-profile <name>] [--model <model>] [--effort <level>]` in a repo, by hand or on a schedule.
- Run `s10x triage --dry-run <n>...` in a repo.
- Run `/s10x:triage <n>` in Claude Code.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`, with a `launcher` in the profile.
- `gh` is signed in as an approver.
- This account opened test issue `<n>`. It asks for one clear change and has no label.

Scenarios:

- **Dry run.** Run `s10x triage --dry-run <n>`. The output starts with `#<n> <title>`, then the judgement: `can start`, `not ready:`, `blocked:` or `duplicate:`. Three lines follow, starting with `- agent-ready:`, `- blocked:` and `- duplicate:`, and each has `Evidence:`. The issue's labels and comments stay the same.
- **Wrong arguments.** `s10x triage --dry-run` and `s10x triage <n>` both exit with `2`.
- **Duplicate.** Open a second test issue with the same text and run `s10x triage --dry-run <second number>`. The judgement is `duplicate: duplicates #<n> <url>`.
- **On hold.** Add `s10x-hold` to the second issue, then run `s10x triage`. The output has no `judging #<second number>` line, and that issue has no new comment.
- **One round.** The output of the same run has `judging #<n>: <title>`. Issue `<n>` gains a comment whose first line starts with `<!-- s10x-triage digest=`. When the judgement is `can start`, the issue has `agent-ready` and the output has `started session:`.
- **Skill.** Run `/s10x:triage <n>`. The session prints the three results, each with evidence. The issue has no new comment and no new label.

## Gotchas

- A round judges every candidate issue in the repo, not only the test issue. It also starts real sessions for the issues that can start. Run it only in the throwaway repo.
- The judging agent runs the `triage` skill of the installed plugin. So the CLI scenarios test the checkout's CLI with the installed skill. To test the checkout's skill, run `/s10x:triage`.
- With no `launcher`, `s10x triage` fails and prints `the profile has no launcher, so a scheduled run cannot start sessions:`. The one-round scenario then fails, with that reason.
- When other sessions are already working on this machine, the output has `<max> sessions are working, the limit; #<n> waits for the next run`, and nothing starts. The start then fails, with that reason.
- The judgement is the AI's. Check the form and the evidence, not the wording.
