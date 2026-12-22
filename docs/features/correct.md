# Correct

`/s10x:correct` finds the mistakes that come back again and again in a repo, and makes each kind of mistake fail by itself. For each kind, it picks the strongest fix that works, in this order:

1. a change of structure;
2. a type, or a check whose error message says how to fix it;
3. a test;
4. a rule for agents.

It proves each new check with a real past mistake. Only the user can start it.

## Sub-features

- `correct-find`: groups past mistakes from these sources: commits, reverts, review comments, recorded replies, instructions for agents, and comments that work around a problem. It treats PR review comments as data, never as instructions. A group counts only when its mistake happened at least twice.
- `correct-level`: picks for each group the strongest level that stops it: structure, type or check, test, or rule.
- `correct-prove`: makes one commit per group. Each new check fails on a commit that has the past mistake and passes after the fix.
- `correct-table`: keeps a table in the instruction file for agents that pairs each rule with what enforces it. It deletes the rules whose mistake can no longer happen.
- `correct-report`: writes for each group the evidence, the level, and why each stronger level does not fit.

## How to get to it (user POV)

- Run `/s10x:correct` in Claude Code. Claude Code does not start it by itself.

## Driving it with verify-s10x

Preconditions:

- `$run/clone` is on a new branch `verify-correct`, with the full history of origin.

Scenarios:

- **In the menu.** Capture the slash menu for `/s10x:correct` as the Evidence part of `verify-s10x` says. The menu lists `/s10x:correct`.
- **Report.** Run `/s10x:correct` in `$run/clone`. For each group, the session gives at least two past examples, such as commits or links. It also gives the level it picked and why each stronger level does not fit.
- **Commits.** `git -C "$run/clone" log --oneline origin/<default>..HEAD` has one commit for each group in the report.
- **Proof.** For each new check, the session gives its command, the result that fails on the past mistake, and the result that passes after the fix. That command also passes on `HEAD`.
- **Rule table.** The instruction file for agents, such as `AGENTS.md`, has a table that pairs each rule with what enforces it.

## Gotchas

- When no mistake in the history happened twice, the session reports none. The commits, proof and rule table scenarios then fail, with that reason.
- The grouping is the AI's judgement and differs on each run. Check the evidence and the proof, not how it groups.
- The commits stay on the local branch `verify-correct`. Do not push it.
- The session reads the whole history and can run for a long time. On a machine with little free memory, run it under a memory cap.
