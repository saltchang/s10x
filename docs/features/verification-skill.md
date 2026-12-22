# Verification skill

s10x checks each change on the running app, not only with tests. For that, a repo needs its own verification skill, `.claude/skills/verify-<app>/`. `/s10x:create-verification-skill` writes it from what the repo holds and runs it once from start to end. When the repo has no feature file yet, it also writes feature files for the app's main features. `/s10x:maintain-verification-skill` later checks that the skill still drives the app and that each feature has a feature file. It fixes only the skill. With `--unattended`, it runs on a schedule with nobody present.

## Sub-features

- `create-learn`: finds out from the repo how users use the app, how the app starts and how an agent drives it. It asks only what the repo cannot answer.
- `create-write`: writes `SKILL.md` with the repo's real commands, in Launch, Health check, Drive, Evidence and Cleanup.
- `create-features`: runs `s10x:feature-files` after writing the skill. When the repo has no feature file, that writes `docs/features/README.md` and a few feature files. When the product has no feature a user can reach yet, it writes no file and reports why.
- `create-run`: runs the new skill once from start to end, then reports the skill's path, the scenarios it drove and where the evidence is.
- `create-stop`: when the repo cannot build or start, writes no skill and says why.
- `maintain-drive`: drives one or two main scenarios for each feature file and fixes the out-of-date steps in the skill.
- `maintain-end`: ends as no change, fixed or blocked. When fixed, it opens a pull request that changes only the skill directory. It also lists where the app and the feature files disagree.
- `maintain-missing`: compares the list of feature files with the code. It reports each feature a user sees that has no feature file, with the path of its code.
- `maintain-unattended`: with `--unattended`, asks nothing. It records the findings on one open issue with the label `s10x-hold`, and later runs update that issue. Once every finding is solved, a run closes the issue. With no finding, it opens no issue. When the pull request of an earlier run is still open, an unattended run adds its fix there and opens no second one.

## How to get to it (user POV)

- Run `/s10x:create-verification-skill` in Claude Code. When the repo has no `.claude/skills/verify-*/`, build posts an exception card and also runs it after the requester agrees.
- Run `/s10x:maintain-verification-skill` in Claude Code.
- Schedule `/s10x:maintain-verification-skill --unattended` with `claude -p`, for example weekly with cron.

## Driving it with verify-s10x

Preconditions:

- `.claude/skills/verify-s10x/` and `docs/features/` are deleted in `$run/clone`, without a commit.
- The throwaway repo has a verification skill `.claude/skills/verify-<app>/` and `docs/features/`.
- For the unattended scenarios, the throwaway repo has no open issue whose body starts with `<!-- s10x-maintain-verification-skill -->`. In `$run/scratch`, `origin` is a local copy, so that the scenarios leave the throwaway repo's default branch alone. Its feature files cover every feature and match the app, and its verification skill needs no fix. Set up the copy with these commands, then fix what does not hold, commit and push:

  ```sh
  git clone --bare "$run/scratch" "$run/origin.git"
  git -C "$run/scratch" remote rename origin github
  git -C "$run/scratch" remote add origin "$(realpath "$run/origin.git")"
  git -C "$run/scratch" fetch origin
  ```

Scenarios:

- **Create.** Run `/s10x:create-verification-skill` in `$run/clone`. The frontmatter of the new `.claude/skills/verify-<app>/SKILL.md` has `name: verify-<app>`, and the content has Launch, Health check, Drive, Evidence and Cleanup. The session reports the skill's path, the scenarios it drove and the evidence directory, which holds evidence files.
- **First feature files.** In the same run, `docs/features/README.md` appears and lists each feature file. For each feature file, run `grep '^## ' docs/features/<file>.md`. It prints `## Sub-features`, `## How to get to it (user POV)`, `## Driving it with verify-<app>` and `## Gotchas`, in this order.
- **Keep feature files.** In `$run/clone`, run `find docs/features -type f -exec sha256sum {} + | sort > "$run/features-before.txt"`. Delete only the new skill directory and run `/s10x:create-verification-skill` again. Write `"$run/features-after.txt"` with the same command. `diff "$run/features-before.txt" "$run/features-after.txt"` prints nothing.
- **Maintain.** Run `/s10x:maintain-verification-skill` in `$run/scratch`. The session ends with one result: no change, fixed or blocked. With no change, `gh pr list --author @me` has no new pull request.
- **Out of date.** In a second clone of the throwaway repo, on a new branch `maintain-verification-skill-test`, change the health check in `.claude/skills/verify-<app>/SKILL.md` to one that fails. Also add a sentence to its description. Commit, push and open a pull request. Run `/s10x:maintain-verification-skill --unattended`. The session ends as fixed. It pushes the fix to that pull request and opens no second one. The pull request changes only files under `.claude/skills/verify-<app>/`.
- **Unattended, nothing found.** Run `/s10x:maintain-verification-skill --unattended` in `$run/scratch`. The session ends as no change without a question. The throwaway repo has no new issue, branch or pull request.
- **Unattended, findings.** In `$run/scratch`, add to the app a feature with no feature file, and change the expected result of the first scenario in a feature file. Commit, push to `origin` and run the same command. One new issue has the label `s10x-hold`. Its completion conditions name the feature with no file, with the path of its code, and the scenario that differs.
- **Unattended, again.** Add one more feature with no feature file, commit, push to `origin` and run the same command again. The issue of the previous scenario now also names that feature. `gh issue list --label s10x-hold` shows no second issue from the skill. Then undo the changes of this scenario and the previous one, commit, push to `origin` and run the same command once more. The issue is closed, and the throwaway repo has no new issue.

## Gotchas

- Both skills start the app and Claude Code sessions for a long time. Run one at a time.
- The AI writes the skill and the feature files. Check the structure and whether the run left evidence, not the wording.
- When the machine lacks a tool the app needs, creation stops and says why. The create and first-feature-files scenarios then fail, with that reason.
- When the throwaway repo has a feature with no feature file, the out-of-date scenario also opens a findings issue. Close it before the unattended scenarios.
- With a local `origin`, a run that fixes the verification skill cannot open its pull request.
- The out-of-date scenario pushes a branch and opens a pull request. When the throwaway repo has no verification skill, the maintain and out-of-date scenarios fail, with that reason.
