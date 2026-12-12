---
name: maintain-verification-skill
description: Check that a repo's verification skill still drives the app - run one or two main scenarios per feature file in `docs/features/`, fix only the verification skill, and end as no change, fixed or blocked.
disable-model-invocation: true
---

Keep the repo's verification skill working as the app changes.

## Scope

Change only the verification skill's directory, `.claude/skills/verify-<app>/`. Never change product code or `docs/features/`.

## Steps

1. Find the verification skill under `.claude/skills/verify-*/`. When there are several, ask the requester which one. When there is none, end as blocked and point to the `s10x:create-verification-skill` skill.
2. Launch the app and run the health check as the skill says.
3. For each feature file in `docs/features/`, drive one or two main scenarios. Skip a scenario that the user interface cannot reach. Unit tests cover it.
4. Sort each failure:
   - The skill's steps are out of date, such as an old launch command or selector: fix the skill, then drive the scenario again.
   - The app behaves differently from the feature file: record the scenario and what you observed for the requester. Change neither the feature file nor the skill to match.
   - The app cannot be reached: record what is missing, such as an account, a service or an operating system.
5. After each failed drive, run the health check again before the next one.
6. After the last drive, clean up as the skill says and keep the evidence.

## End

End with exactly one of these outcomes, and say which:

- No change: you drove the scenarios of step 3 and the skill needed no change. Open no branch and no PR.
- Fixed verification skill: you drove every fix again and it works. Open one PR that changes only the skill's directory, with the `s10x:post` skill.
- Blocked: the drive could not finish, or a fix cannot ship safely. Say what blocked it.

Also list the scenarios where the app differed from the feature file.
