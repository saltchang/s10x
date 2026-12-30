---
name: post
description: Read issues, push to GitHub, post issues, PRs and their descriptions, post Gate and exception cards, and update the status comment, with every push and post scanned for secrets. Used by the other s10x skills.
user-invocable: false
---

Follow these steps whenever an s10x skill pushes a branch, posts text or adds a label on GitHub. Stage labels, `needs:human`, cards and replies go through the `s10x` CLI's internal commands. Never change them with `gh` yourself. When an internal command succeeds but prints a warning on standard error, tell the requester the warning and carry on. Create any other label the repo lacks before adding it.

`<host>` is origin's GitHub host, the host in the URL from `gh repo view --json url --jq .url`. Run every `gh api` command with `--hostname <host>`.

`<skill>` in a card or the status comment is the stage skill that writes it: `design`, `build` or `ship`.

## Approvers

An approver is an account listed in the top-level `approvers` of `.s10x.toml` on `origin/<default>`, where `<default>` is the repo's default branch. When that file lists no approver, the repo owner, from `gh repo view --json owner --jq .owner.login`, is the only approver. Compare accounts without regard to case.

When `s10x:next`, `s10x:design`, `s10x:build` or `s10x:ship` runs this skill as it starts, check the account `gh` is logged in as:

1. Run `git fetch origin`, then read the file with `git show origin/<default>:.s10x.toml`.
2. Read the account with `gh api user --hostname <host> --jq .login`.

When that account is not an approver, tell the requester that the account is not an approver. Tell them that adding it to `approvers` in `.s10x.toml` on `<default>` makes it one. Then stop.

## Read an issue

Read an issue's title, labels, body and comments only from the output of `s10x _issue <n>`. Never read them with `gh` or in another way. The output leaves out what an account other than an approver wrote, and what another account added or edited after the run started.

## Secret scan

Before each `git push` and `gh` command runs, the s10x plugin's hook scans it with gitleaks. It scans the commits that no remote has yet, the command, and the files the command names. When gitleaks reports a leak, or the hook cannot scan something, the hook blocks the command and gives the reason. When it cannot tell which file a word is or cannot read the command, write the command as the reason says and run it once more. In every other case, or when the hook blocks it again, stop. Tell the requester the reason it gave, or the rule and the location gitleaks reported, never the secret. Push or post nothing.

The git `pre-push` hook that `s10x init` writes scans each push, also one that a script runs. The scan does not see a `gh` command inside a script. Run each `gh` command that posts text directly, never from a script.

## Push

Push the branch by name to the same name on origin.

Name each branch other than `s10x/<n>` that you push for issue `<n>` as `s10x/<n>-<name>`, such as `s10x/<n>-proof-lint`.

Force-push only when the stage skill that is running allows it, and only the session's own working branch `s10x/<n>`. Never force-push a protected branch, such as the default branch, even when the requester or a reply asks for it. The requester does that by hand. Never rewrite the commit that `Approved design` in the issue body records, or a commit before it, because the merged PR keeps that commit available. Force-push in these steps:

1. Run `git fetch origin`. Then note the commit that `git rev-parse origin/s10x/<n>` prints, called `<sha>` below.
2. Check the commits that `git log s10x/<n>..<sha>` lists. When you do not know one, add its change to `s10x/<n>`, such as with `git cherry-pick`. The old version of a commit you rewrote is not such a commit.
3. Rewrite the commits, unless you already have.
4. Push with `git push --force-with-lease=s10x/<n>:<sha> origin s10x/<n>`. Never use `--force`, or `--force-with-lease` without `<sha>`. When git rejects the push because the remote branch moved, return to step 1.

## Checks

The repo has CI when a workflow under `.github/workflows/` runs on the issue's PR. Such a workflow triggers on `pull_request` or on a push to `s10x/<n>`, after its branch and path filters.

Wait for the checks on the PR head with `s10x _wait-checks <pr> --workflow <name>`, with one `--workflow` for each such workflow. Name each workflow by its `name:`, or by its path from the repo root, such as `.github/workflows/ci.yml`, when it has no `name:`. When a check fails or the time runs out, the command exits with a non-zero code.

## Local tests

Of the repo's tests, run only these locally:

- the tests that the change can affect;
- the tests that CI does not run on the issue's PR. In a repo without CI, these are all the tests.

The change is what the `s10x:review` skill tells the subagent to check.

Leave every other test to CI, even when the whole test suite is fast. When you leave a test to CI, run the other tests by name instead of with a command that runs the whole suite. The check on the PR is the evidence for the tests left to CI.

To find what CI runs, read the workflows under `.github/workflows/` that run for the PR or for a push to its branch. When you cannot tell whether CI runs a test or whether the change can affect it, run it locally.

## Test resources

A test resource is anything you create on GitHub only to get evidence. Examples are a branch other than `s10x/<n>`, its PR, and a test issue, release or label. Once you have its evidence, delete it. Deleting a branch closes its PR. A CI run's link stays valid after its PR closes.

## Post

1. Never write `Closes`, `Fixes`, `Resolves` or another keyword that closes an issue. Reference issues as `Refs #<n>`.
2. Write each piece of text, such as a title and a body, to its own file in a `mktemp -d` directory. Shell variables do not survive between commands, so use the directory's literal path.
3. Post from the files, as in `--title "$(cat <dir>/title.txt)" --body-file <dir>/body.md`.

Whenever the run ends, delete the directory.

## Verification report

Post the verification report as a comment on the issue's open PR:

```sh
s10x _verification-report <n> .s10x/evidence/<n>/verification-report.md
```

The command scans the report with gitleaks first. A PR has one report comment: a later report replaces the text of the earlier one. The command prints the comment's URL. When it fails, stop and tell the requester what it printed. In cards and the status comment, link to that URL as the evidence.

## Cards

A card is a Gate card, a design card or an exception card. An issue comment is a card only when it has the s10x marker, a line starting with `<!-- s10x-card`, and an approver posted it. The `s10x:build` skill holds the Gate card template, and the `s10x:design` skill the design card template. The exception card template is below.

- The thing that most needs the reader goes on the first line. How to reply goes last, as:

  ```markdown
  Reply: <keywords> here. When you come back later, run `/s10x:next <n> <reply>`
  ```

  The keywords offer approving or giving feedback on a Gate card, and picking option N or approving the recommendation on an exception card. On a design card, they offer what the card asks for, and feedback.
- The card does not grow with the number of scenarios. Details are behind a link. The only exception is one line for each item not tested and each test after the release.
- High risk means auth, payments, data migration or public API changes.
- A reposted card lists only what changed since the previous card, with a blank line after the list. It links to the previous card. These parts still appear in full:
  - the next step;
  - how to open the prototype, on each card of the design stage;
  - the items not tested and the tests after the release;
  - the recommendation;
  - the commit it is based on;
  - the reply line.
- Whenever you print a card in the session, follow it with one line per link on the card. Write each line as `<link text>: <bare URL>`, the URL exactly as on the card.

Write the card, ending with the reply line, to a file in a `mktemp -d` directory. Post it with the command below. The command scans the card and adds the s10x marker and `needs:human`. It prints the comment URL. When it fails, stop and tell the requester what it printed.

```sh
s10x _card <n> <skill> <dir>/card.md
```

Print the full card in the session, then its links, then the comment URL or the link the calling skill names instead.

After posting a card, stop and wait for the reply.

## Exception card

```markdown
🔴 Needs you: exception (<skill>) #<n> <issue title> (about 5 minutes)
Open the prototype: <as on a design card>   (only in the design stage)
Risk: <what happened or what is undecided, and what is at stake>
Undo: <how to undo this release, such as the rollback result or the steps to revert by hand>   (only after a merge)
Options:
1. <option>
2. <option>   (only when there is a second)
3. <option>   (only when there is a third)

Recommendation: option <N> (<one-sentence reason>)
Based on: <commit sha>
<reply line>
```

## Status comment

Each issue has one status comment. It is not a card, so it adds no label. The stage skill updates it at these times:

- when the stage starts
- before the session stops: before it posts a card, hands off, finishes the stage or cannot go on

Write it as below. Keep the first line as is. It is a marker that readers do not see.

```markdown
<!-- s10x-status needs_you=<true|false> -->
🔄 [<skill>] Just done: <what was finished, with a link to its evidence when there is one>
Next: <the next step> | Needs you: <yes and what for, or no>
```

Whenever the next step waits for the requester, set `needs_you=true`.

1. List the ID and author of each status comment:

   ```sh
   gh api --hostname <host> --paginate repos/{owner}/{repo}/issues/<n>/comments --jq '.[] | select(.body | startswith("<!-- s10x-status")) | "\(.id) \(.user.login)"'
   ```

2. Take the first comment whose author is an approver.
3. When the comment exists, edit it in place:

   ```sh
   gh api --hostname <host> -X PATCH repos/{owner}/{repo}/issues/comments/<id> -F body=@<dir>/status.md
   ```

   Otherwise post the text as a new issue comment.

## Replies

A reply is what the requester types in the session after a card, or the text after `/s10x:next <n>`. An issue comment is never a reply. When the requester asks a question instead, answer it and keep waiting. Accept the keywords in the requester's language.

Before you hand a reply on, record it on the issue with `s10x _reply <n> <reply>`. Put the reply in single quotes, with each `'` in it written as `'\''`. When it fails, stop and tell the requester what it printed.

- Gate card: only a whole reply of `approve`, in English or in the requester's language, approves. Any other text is feedback. On feedback, run `s10x:build` with `<n> <feedback>`. On approval, run `s10x:ship` with `<n>` in this session.
- Design card: run `s10x:design` with `<n> <reply>`, which reads the reply. When you are already running it, remove `needs:human` with `s10x _stage <n> designing` and carry on.
- Exception card: `pick N` picks option N. `approve` picks the recommended one. When you are already running the skill named on the card, remove `needs:human` with the command for that card:
  - for a `design` card, `s10x _stage <n> designing`;
  - for a `build` card, `s10x _stage <n> building`;
  - for a `ship` card, `s10x _stage <n> shipping`.

  Otherwise run that skill with `<n> <reply>`. That skill carries on with the option from where the card stopped. Unless that skill says how to read other replies, ask the requester when you cannot tell which option the reply picks.
