---
name: maintain-verification-skill
description: Check that a repo's verification skill still drives the app and that `docs/features/` covers each feature a user sees - run one or two main scenarios per feature file, fix only the verification skill, and end as no change, fixed or blocked. With `--unattended`, record the findings on one issue, for a run on a schedule.
argument-hint: "[--unattended]"
disable-model-invocation: true
---

Keep the repo's verification skill working as the app changes. Arguments: $ARGUMENTS

With `--unattended`, nobody is present. Ask nothing and never wait for an answer. When you cannot go on, end as blocked.

## Scope

Change only the directory of a verification skill, `.claude/skills/verify-<app>/`. Never change product code or `docs/features/`.

## Steps

1. With `--unattended`, run `git fetch origin` and work in a new worktree under `.worktrees/` of the main working tree. `<default>` is the repo's default branch. Start from `origin/<default>`. When a PR from an earlier run is open, start from its branch instead and merge `origin/<default>`. Such a PR is in the output of `gh pr list --author @me --state open`, and its branch name starts with `maintain-verification-skill-`.
2. Find the verification skill under `.claude/skills/verify-*/`. When there are several, check each one with the feature files whose `Driving it with` heading names it. When there is none, the outcome is blocked. Point to the `s10x:create-verification-skill` skill, do step 3, then go to the end.
3. Compare the list of feature files in `docs/features/` with the code. Start from what a user can reach, such as commands, pages and API routes. Record each feature that no feature file covers, with the path of its code. A feature is as the `s10x:feature-files` skill defines it. Read that definition without running the skill.
4. Launch the app and run the health check as the verification skill says. With `--unattended`, name `.s10x/evidence/maintain-verification-skill/` in the main working tree as the evidence directory.
5. For each feature file in `docs/features/`, drive one or two main scenarios. Skip a scenario that the user interface cannot reach. Unit tests cover it.
6. Sort each failure:
   - The skill's steps are out of date, such as an old launch command or selector: fix the skill, then drive the scenario again.
   - The app behaves differently from the feature file: record the scenario and what you observed for the requester. Change neither the feature file nor the skill to match.
   - The app cannot be reached: record what is missing, such as an account, a service or an operating system.
7. After each failed drive, run the health check again before the next one.
8. After the last drive, clean up as the skill says and keep the evidence.

## End

End with exactly one of these outcomes, and say which:

- No change: you drove the scenarios of step 5 and the skill needed no change. Open no branch and no PR.
- Fixed verification skill: you drove every fix again and it works. Open one PR that changes only the skill's directory, with the `s10x:post` skill. Name its branch `maintain-verification-skill-<date>`. When a PR from an earlier run is open, push to its branch instead.
- Blocked: the drive could not finish, or a fix cannot ship safely. Say what blocked it.

The findings are the scenarios where the app differed from the feature file, and the features with no feature file. List them after any outcome.

With `--unattended`, also do these steps:

1. Record the findings on one issue, as the next section says.
2. Remove the worktree and the local branch of step 1 under Steps.

## Record the findings on one issue

Run the `s10x:post` skill and follow it. Look for the open issue of an earlier run:

```sh
gh issue list --author @me --state open --limit 1000 --json number,body --jq '.[] | select(.body | startswith("<!-- s10x-maintain-verification-skill -->")) | .number'
```

- No such issue, and no finding: open no issue.
- No such issue, and at least one finding: open one with the label `s10x-hold`. Write the body as the template of the `s10x:create-issue` skill says, without running that skill. Write only `Goal` and `Completion conditions`, and name no single finding in the title or `Goal`. The body's first line is `<!-- s10x-maintain-verification-skill -->`. Each finding is one completion condition, with what you observed or the path of the code.
- Such an issue exists: read it with `s10x _issue <n>` and update its body. That output leaves out the body's first line, so write the line back. Add each new finding as a completion condition, and remove each one that this run found solved. Keep everything else in the body, and leave the labels as they are. When no completion condition is left and the issue has no `stage:` label, close it with a comment that says so.

When there is an issue, print its URL.
