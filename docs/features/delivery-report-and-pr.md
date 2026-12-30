# Pull request and delivery report

Build opens a draft pull request for the issue and writes the delivery report as its description. The report tells a reviewer who took no part in the work why the change was made, what changed, what was checked and what needs doing by hand. The requester can also run either step alone, for example after changing the branch by hand.

## Sub-features

- `pr-open`: pushes `s10x/<n>` first, then opens a draft pull request from it to the default branch. The title follows Conventional Commits, with `[issue #<n>]` right after the type. The description ends with `Refs #<n>`.
- `pr-reuse`: when an open pull request already exists, prints its URL and opens no second one.
- `pr-branch`: with no issue number given, takes `<n>` from the current branch `s10x/<n>`. When the branch has another name, it asks the requester.
- `report-sections`: writes `Why`, `Changes`, `Verification`, `Decisions`, `Blast Radius`, `Runbook` and `Followups`. It leaves out empty sections, except `Blast Radius`.
- `report-tests`: counts the tests added, changed and deleted with a command, and writes its numbers.
- `report-evidence`: links to the verification report on the pull request. When the pull request has none, links none and writes under `Verification` that the change was not verified on the app.
- `report-screenshots`: uploads each screenshot of the delivery report as an attachment of the pull request, so that anyone with read access to the repo can see it, also after the issue is closed.
- `report-design`: when the issue has an approved design, lists under `Verification` the differences from it, or says that there are none. For an issue that ends with the design, it gives the result of `s10x protozero check` and how to open the design instead.
- `report-update`: when the description already has a report, changes only the parts that changed.
- `report-decisions`: lists as the requester's decisions only `Decided` in the issue and what the requester wrote in replies. When the requester replied `approve` to a Gate card, the decisions the AI made on its own from that card are listed as the AI's decisions.

## How to get to it (user POV)

- Run `/s10x:create-pr [n]` in Claude Code.
- Run `/s10x:delivery-report [n]` in Claude Code.
- Run build. It runs both.

## Driving it with verify-s10x

Preconditions:

- Test issue `<n>` of the throwaway repo was not verified, so its pull request has no verification report.
- `$run/scratch/.worktrees/s10x/<n>` is on the branch `s10x/<n>`. It has one commit whose message has `Refs #<n>`.
- origin has no branch `s10x/<n>` and no pull request for it.
- The file `gate.md` is a Gate card written from the template in the `s10x:build` skill. Its decisions the AI made on its own list one decision.

Scenarios:

- **Open a PR.** Run `/s10x:create-pr <n>`. The session prints a pull request URL. `git ls-remote origin s10x/<n>` prints that commit. `gh pr view s10x/<n> --json isDraft,title,body,baseRefName` shows `isDraft` as `true` and the default branch as the base. `[issue #<n>]` follows the type in the title, and the description ends with `Refs #<n>`.
- **Reuse.** Run `/s10x:create-pr <n>` again. The session prints the same URL. `gh pr list --head s10x/<n>` lists only one pull request.
- **Number from the branch.** Start a session in `.worktrees/s10x/<n>` and run `/s10x:create-pr`. The session prints the same URL without asking anything.
- **Report.** Run `/s10x:delivery-report <n>`. The description has `## Why` with a link to the issue, `## Changes` and `## Blast Radius`, and ends with `Refs #<n>`. It has no `#` H1 heading. The test numbers under `Verification` match the result of `s10x _test-changes origin/<default>` run in the worktree.
- **No evidence.** Read the description from the last scenario. `Verification` says that the change was not verified on the app. The description has no link to a verification report.
- **Verification report.** Write `Condition 1: passed` to `report.md`, then run `s10x _verification-report <n> report.md`. It prints the URL of a comment on the pull request. Write `Condition 1: failed` to the file and run the command again. It prints the same URL, and `gh pr view s10x/<n> --json comments` lists one comment with `s10x-verification-report`, which has `failed`. Write a fake token, made as in the secret scan feature, to the file and run the command again. It fails and names the gitleaks rule, and the comment stays the same. Run `/s10x:delivery-report <n>`. `Verification` links to the comment.
- **Screenshot.** Prepare a second test issue `<m>`:
  - its branch has a commit that adds a screen outside the terminal;
  - `.s10x/evidence/<m>/` has a screenshot of that screen;
  - it has an open pull request.

  Run `/s10x:delivery-report <m>`. `Changes` in the description has the screenshot, and the image URL has `user-attachments`. Fetching that URL with `curl` without a token gets 404. Fetching it with a token that has read access gets 200.
- **Decisions from the Gate card.** Run `s10x _card <n> build gate.md`, then `s10x _reply <n> approve`. Then run `/s10x:delivery-report <n>`. `Decisions` lists the decision from `gate.md` as an AI decision, and the requester's decisions do not have it.
- **Write the report again.** Without a new commit, run `/s10x:delivery-report <n>` again. The `Why` and `Changes` sections stay the same.

## Gotchas

- With no gitleaks, both skills stop before posting. The scenario fails, with that reason.
- The AI writes the title and the report. Check the structure, not the wording.
- In a public repo, attachments can be fetched without a token, so the 404 of **Screenshot** holds only in a private repo.
- At cleanup, close the pull request and delete the branch `s10x/<n>` as `verify-s10x` says.
