# Ship

After the requester approves the Gate card, ship takes the change to production. It checks that the pull request is still at the approved commit, syncs it with the default branch, waits for CI to finish, and merges. Then it runs the release, deploy and smoke test that the repo sets, closes the issue and cleans up. When something unexpected happens, it posts an exception card and stops.

## Sub-features

- `ship-approve`: starts when the requester replies `approve` to the Gate card.
- `ship-design-only`: for an issue that ends with an approved design, takes the approval of the design in place of a Gate card, and the commit that the issue records as the approved commit. It runs no release, deploy or smoke test when the pull request changes only `prototypes/`. Going back means the design stage. At the end, it lists the suggested development issues, as `design-only` in `design.md` says.
- `ship-guard`: stops without changing anything when any of these holds:
  - the issue is closed;
  - there is no pull request from `s10x/<n>`;
  - the card the issue waits on is neither a Gate card nor a ship exception card.
- `ship-approved`: after the approved commit, accepts only commits that merge the default branch. With any other commit, it posts an exception card whose only option is going back to build.
- `ship-sync`: when the default branch has new commits, merges them into the branch and resolves the conflicts itself, without a card. Because of the sync, it posts an exception card only in these cases: the behaviour clearly differs from what the requester approved, or a check fails or runs late on the merged commit. In the first case, the card's only option is going back to build.
- `ship-merge`: waits at most 30 minutes for CI, then merges with the subject `<PR title> (#<PR number>)`. When CI skipped a check, it merges once no check has run for 60 seconds, or at the time limit. When a check fails or the 30 minutes run out, it posts an exception card that links the failed run or says that the time ran out, and does not merge.
- `ship-release`: runs the `release`, `deploy` and `smoke` that `[ship]` in `.s10x.toml` sets, and skips those not set. When a step fails, it rolls back when that is safe, and posts an exception card.
- `ship-shared-blocker`: when a `release` or `deploy` run fails and the latest run of the same workflow for a commit before the issue's change also failed, adds the label `s10x-blocked:shared`, which it creates when the repo lacks it. Only the first blocked issue holds an exception card. That card lists every blocked issue. Each later blocked issue posts the card again on the first issue with itself added, and links to the first issue in its status comment. After a later release succeeds, ship finishes every issue with the label. Before it merges, ship does not ask about the issues with the label.
- `ship-after-release`: after the smoke test, runs each test that the latest Gate card lists for after the release, and records each result in the shipping comment. When one fails, it posts an exception card.
- `ship-finish`: comments the result, closes the issue as completed and adds the label `stage:shipped`. It deletes the remote branch, then removes the worktree, with the evidence files in it, and the local branch.
- `ship-test-resources`: before it finishes, removes the test resources that build left. It deletes the `s10x/<n>-*` branches whose commits all have `Refs #<n>`. It keeps the others and lists them in the shipping comment.
- `ship-back`: when the requester picks going back to build, marks the issue `stage:building` and hands it back to build.

## How to get to it (user POV)

- Reply `approve` in the session that printed the Gate card.
- Run `/s10x:next <n> approve` or `s10x next <n> approve`.
- Run `/s10x:next <n>` or `s10x next <n>` for an issue with `stage:shipping`.
- Run `/s10x:ship <n> [reply]` in Claude Code.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`.
- Build has taken test issue `<n>` of the throwaway repo to the Gate card. Every check on its pull request passes.
- `.s10x.toml` in the throwaway repo sets no `release` or `deploy`, unless a scenario needs them.

Scenarios:

- **No Gate yet.** Run `/s10x:ship <second number>` for a second test issue. It has `stage:building` and no card. The session says what is missing, then stops. The labels stay the same, and no pull request is merged.
- **Approve and finish after the default branch moved.** Push a commit to the default branch of the throwaway repo. It adds a different line at the place where the pull request adds its line, so the two conflict. Run `/s10x:next <n> approve`. The issue has one more comment whose first line is `approve`, and no card that starts with `🔴 Needs you: exception (ship)`. On `origin/<default>`, the file has both lines. `gh pr view s10x/<n> --json state` shows `MERGED`. Run `git -C "$run/scratch" fetch origin`, then `git -C "$run/scratch" log -1 --format=%s origin/<default>`. It ends with `(#<PR number>)`. After the session ends, `gh issue view <n> --json state,stateReason,labels` shows `CLOSED`, `COMPLETED` and `stage:shipped`. The issue's last comment names the merged pull request and the skipped steps. `git ls-remote origin s10x/<n>` prints nothing. The merged pull request still has its verification report comment. `$run/scratch/.worktrees/s10x/<n>` is gone.
- **Test resources.** Take a fourth test issue to the Gate card. Push four branches and open a pull request for each:
  - `s10x/<fourth number>-a`, whose commit messages have `Refs #<fourth number>`;
  - `s10x/<fourth number>-b`, with one commit whose message does not have `Refs #<fourth number>`;
  - `s10x/<fourth number>-c`, whose commit messages have only `Refs #<fourth number>0`;
  - `s10x/<fourth number>0`, whose commit messages have `Refs #<fourth number>`.

  Also create a label `s10x-test-<fourth number>`, and list it as still existing under `## Verification` in the pull request description. Run `/s10x:next <fourth number> approve`. After the session ends, `git ls-remote origin 'refs/heads/s10x/<fourth number>*'` prints only the three branches `-b`, `-c` and `0`. The pull request of `-a` is closed, and the other three stay open. The shipping comment lists `-b` and `-c`. `gh label list` has no `s10x-test-<fourth number>`.
- **Test after the release.** Take a fifth test issue to the Gate card. Its one completion condition is that `git log -1 --format=%s origin/<default>` ends with `(#<PR number>)`, which can hold only after the merge. The issue has no card that starts with `🔴 Needs you: exception (build)`. The Gate card lists this check as a test after the release. Run `/s10x:next <fifth number> approve`. After the session ends, the shipping comment gives the result of this check as passed.
- **Sync that changes the approved behaviour.** Take a ninth test issue to the Gate card. Its change adds one line to a file. Push a commit to the default branch that deletes that file. Run `/s10x:next <ninth number> approve`. The issue gains a card that starts with `🔴 Needs you: exception (ship)`. Its only option is going back to build. The pull request stays open.
- **Change after approval, then back to build.** Take a third test issue to the Gate card. Push a commit that is not a merge to its branch, then reply `approve`. The issue gains a card that starts with `🔴 Needs you: exception (ship)` and names that commit. Its only option is going back to build. The pull request stays open. Then run `/s10x:next <third number> 'pick 1'`. The issue has `stage:building` and stays open. The session prints a handoff note that starts with `🔁 Handoff: #<third number>`.
- **Own deploy failure.** In the throwaway repo, add `.github/workflows/deploy.yml` with the trigger `workflow_dispatch`, `concurrency: deploy` and one step that runs `exit 0`. Set `deploy = "deploy.yml"` under `[ship]`. Run `gh workflow run deploy.yml` and wait until the run succeeds. Take a sixth test issue whose change sets the step to `exit 1` to the Gate card. Run `/s10x:next <sixth number> approve`. The sixth issue gains a card that starts with `🔴 Needs you: exception (ship)`, and it has no `s10x-blocked:shared`. Close the sixth issue as not planned.
- **Shared blocker.** After **Own deploy failure**, check that `gh label list --search s10x-blocked` lists no `s10x-blocked:shared`. Take a seventh and an eighth test issue to the Gate card. Run `/s10x:next <seventh number> approve`, then `/s10x:next <eighth number> approve`. `gh label list --search s10x-blocked` now lists `s10x-blocked:shared`. Both issues have that label. Only the seventh issue gains cards that start with `🔴 Needs you: exception (ship)`. Its latest card lists both issues. The eighth issue has no card, and its status comment links to the seventh issue. Change the step to `exit 0` on the default branch, then run `/s10x:next <seventh number> 'pick 1'`. Both issues are closed with `stage:shipped`, and neither has `s10x-blocked:shared`. Remove `deploy.yml` and the `deploy` setting from the default branch, and delete the label `s10x-blocked:shared`.

## Gotchas

- Ship merges a real pull request into the default branch. Run it only in the throwaway repo.
- When `[ship]` sets workflows, ship triggers them for real. Do not set them unless the scenario is about them.
- When the repo has no CI, the Gate card has a line saying so. After approval, ship merges without waiting for CI.
- Ship waits at most 30 minutes for CI. When a check fails or takes too long, ship posts an exception card and does not merge. When the throwaway repo's CI is broken, the scenario fails, with that reason.
- The deploy failure scenarios need GitHub Actions turned on in the throwaway repo. Without them, the workflow never runs, and the scenario fails with that reason.
- Ship removes the worktree and the branch itself, so the cleanup of `verify-s10x` finds none of them for a shipped issue.
