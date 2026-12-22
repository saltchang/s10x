---
name: delivery-report
description: Write the delivery report for an s10x issue and make it the PR description, with the test changes counted by a command. Used by build. The requester can run it by hand.
argument-hint: "[issue number]"
---

Write the delivery report for issue $ARGUMENTS and make it the description of the open PR from `s10x/<n>`, where `<n>` is the issue number. Without an argument, take `<n>` from the current branch `s10x/<n>`, or else ask the requester. Work in the worktree `.worktrees/s10x/<n>` of the repo's main working tree, after `git fetch origin`. `<default>` is the repo's default branch. Run the `s10x:writing` skill and follow it. Explain each technical term where it first appears. Never use an unexplained term as a title.

The reader is an engineer who did not take part in the build and may not know its code names, decisions or earlier discussions. From the main text alone, in about two minutes, they can tell:

- why the change is made
- what changed, and how each changed presentation looks before and after
- what was verified
- what else the change affects
- what someone must do by hand so that merging, releasing or deploying does not break anything

When the PR description already holds a report, update only the parts that changed since it was written, and keep the rest.

## Template

The PR title is the report's title. Therefore the report has no `#` heading. Leave out each empty section and list, except Blast Radius.

```markdown
## Why

## Changes

## Verification

## Decisions

The requester's decisions:

The AI's decisions:

## Blast Radius

## Runbook

## Followups

Refs #<n>
```

- **Why**: one or two sentences on the problem the issue solves, with a link to the issue.
- **Changes**: what merging changes in the project, like a changelog. Write one sentence per item, starting with a verb such as "adds", "fixes", "changes" or "removes". When the item changes a feature file under `docs/features/`, the sentence starts with that file's name without `.md`, in backticks, followed by the verb. Write `(new)` after the name of a file the PR adds, and `(removed)` after one it removes. A flow is code that runs steps in order, such as a script, a command, a request handler or a pipeline. When the PR adds, changes or removes at least two steps of one flow, write those changes as one item. Under that item, add a small mermaid flowchart. A node is a step, a function, a key piece of logic or a feature. Give each node one of these classes and keep the legend:

  ```mermaid
  flowchart TD
    a[Existing step]:::existing --> b[Affected step]:::changed --> c[New step]:::added
    b -.-> d[Removed step]:::removed
    subgraph legend[Legend]
      direction LR
      l1[Existing]:::existing ~~~ l2[Affected]:::changed ~~~ l3[New]:::added ~~~ l4[Removed]:::removed
    end
    classDef existing fill:#ffffff,stroke:#57606a,color:#1f2328
    classDef changed fill:#fff3b0,stroke:#9a6700,color:#1f2328
    classDef added fill:#d1f7c4,stroke:#1a7f37,color:#1f2328
    classDef removed fill:#ffffff,stroke:#8b0000,stroke-width:2px,stroke-dasharray:5 5,color:#1f2328
  ```

  The item's sentence then only summarises the change. Leave out of the text what the flowchart shows.

  Under each item, show each presentation it adds, changes or removes, from `.s10x/evidence/<n>/`. Presentation is as the `s10x:review` skill defines it. Put screenshots in a table with a before and an after column. A new presentation has only the after column. Write each screenshot as `![<alt text>](.s10x/evidence/<n>/<file>)`, also one the report already shows. When `.s10x/evidence/<n>/design.png` exists, show it once, in a design column of the first table that shows a screen. When the verification report links to a CI artifact for the screenshots, download the artifact to a `mktemp -d` directory. Show only the screenshots a reader needs to see each change, and link to the artifact for the rest. Write their paths in that directory in place of `.s10x/evidence/<n>/<file>`. Delete the directory after you update the PR. For evidence saved as text, such as terminal output, quote the actual output before and after instead. When an item adds, changes or removes no presentation, write no line about it.

  End each item with one line of proof: the test, CI run or command that shows it works, with a link to the CI run or the verification report.
- **Verification**: a few lines, in this order:
  - each test or lint command you ran and its result, with a link to the CI run when there is one;
  - the tests that the verification report leaves to CI, with a link to the CI run on the PR head as their evidence. Until that run passes, write that their result is pending;
  - when the PR branch's `.s10x.toml` sets no `lint` under `[build]`, that lint was skipped;
  - how many completion conditions and scenarios passed the verification on the app, with a link to the verification report;
  - each one not tested, with the reason;
  - each test resource, as the `s10x:post` skill defines it, with its state: closed, deleted, or still there with the reason;
  - when the code changed after the evidence was captured, the commit the evidence was captured at;
  - the test changes. Run `s10x _test-changes origin/<default>` in the worktree. When all three numbers are 0, write that there are no test changes. Otherwise, write the command's numbers in words, without changing them.
- **Decisions**: two lists. Give each decision one sentence with its reason.
  - The requester's decisions: take them from `Decided` in the issue body and from what the requester wrote in replies to the cards. A Gate card's `approve` decides nothing, so the decisions on that card stay under the AI's decisions.
  - The AI's decisions: decisions made during the build without the requester that they may want to overturn. Take them from the commit messages on the branch. Include those `s10x:create-verification-skill` returned. Include alternatives you rejected that a reviewer would otherwise ask about. Include each problem outside the issue's scope that the review reported and Followups does not list. When an existing process handles it, its reason names that process.
- **Blast Radius**: what the change affects beyond the diff, such as callers, features, APIs and production data. Say what you checked to be sure they still work. Name what breaks in user flows, features, APIs or production data, or write that nothing breaks.
- **Runbook**: each step someone must do by hand before, during or after merge, release or deploy, without which something breaks. Leave out steps the s10x flow does itself and steps whose omission breaks nothing.
- **Followups**:
  - each `shortcut:` comment the PR adds, with its file and line;
  - when the requester chose to leave lint errors that the default branch also reports, each file they are in;
  - each problem outside the issue's scope that the review reported and that meets both of these, with where it is:
    - The problem happens on the normal path of real use, not only in a test setup.
    - No existing process already handles it. An existing process is a step that s10x or the repo, such as its CI, runs.

## Update the PR

Run `s10x _verification-report <n>` for the link of the verification report, a comment on the PR. When the PR has no verification report, the command says so. Then link none, and write in Verification that the change was not verified on the app.

Run the `s10x:post` skill and set the PR description to the report with `gh pr edit`, run in the worktree, with `--attach <path>` for each screenshot, the path exactly as in the report. When it exits with a code other than 0, stop and tell the requester what it printed.
