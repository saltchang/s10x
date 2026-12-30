# Migration notes

[繁體中文](migrating.zh-TW.md)

A coding agent reads this document. `s10x update` lists the repos whose `## s10x` section is out of date, and prints a prompt. The prompt lists these repos and tells the agent to handle them by this document. `s10x init` writes only what the new version needs and deletes nothing an older version left. This document says how to clean up what an older version left.

## Rules

- Before each deletion, ask the user. Delete only after the user agrees. A deletion includes files, lines in files, labels, branches and lines in comments.
- When a step fails, stop work on this repo and tell the user the reason.
- Before you push, change an issue or change a comment, scan with gitleaks as the `Push` and `Post` sections of the `s10x:post` skill say.
- Do not merge PRs.

## Steps for each repo

`<default>` is the repo's default branch.

1. Run `git fetch origin` in the repo's main working tree. When any of these holds, stop work on this repo and tell the user:
   - The main working tree is not on `<default>`.
   - `<default>` differs from `origin/<default>`.
   - `AGENTS.md`, `CLAUDE.md` or `.s10x.toml` has uncommitted changes.
   - origin has an open PR from a branch that starts with `s10x/init-`.
2. Run `s10x init` in the main working tree, without `--noconfirm`. Without a terminal, init only prints the changes it would make and writes nothing. init ends by printing `no terminal, so nothing was written: run s10x init in a terminal, or run s10x init --noconfirm`, and exits with an error. This is the normal result of the preview.
3. Read the condition at the start of each section below, and find the sections this repo meets.
4. List for the user what changes in each repo: the changes init printed, and what the matching sections do. Wait for the user to agree.
5. Run `s10x init --noconfirm` in the main working tree.
6. When init created `.s10x.toml`, show its content to the user. The preview did not start the setup agent, so the preview has no `lint` or `smoke` from this file. When the user wants changes, change this file first.
7. init prints a line that ends with `through a new branch and PR:`. Run the command on the line after it. The command commits the files init wrote, pushes branch `s10x/init-<id>`, opens a PR and switches back to `<default>`.
8. init ends by running `s10x doctor`. When doctor has failed items, init exits with an error. The changes are already written then. In the report, list the failed items and the `fix:` commands doctor printed. Do not run those commands.
9. Run `git fetch origin`. Run `git worktree add .worktrees/s10x/init-<id> -b s10x/init-<id> origin/s10x/init-<id>`, and work in this worktree.
10. Change the repo as the matching sections say.
11. Run the repo's lint and tests. When `[build]` in `.s10x.toml` sets `lint`, run that command.
12. Commit, then push to `s10x/init-<id>`. The PR init opened carries these commits.
13. Write a short report for each repo: what changed, what was left and why.

## Move the screen design to the design stage

Follow this section when a `## s10x: build` section in `AGENTS.md` mentions a screen design, or when `AGENTS.md` sets where the Gate card links to one.

In the old version, build made a static screen design without waiting for approval. In the new version, the optional design stage makes a prototype in `prototypes/`, and the requester approves it before development. Each instruction in the repo that asks for a design now starts this stage.

1. Move the instructions that say which changes need a design to a `## s10x: design` section.
2. Delete the instructions that set the form of the screen design. [The prototypes folder](prototypes.md) describes the new form.
3. When an instruction says where to share a design, move it to `## s10x: design` as the way to share the folder that `s10x protozero build` exports.

## Remove the shape stage and OpenSpec

Follow this section when the `## s10x` section of `AGENTS.md` mentioned shape before init rewrote it.

In the old version, an issue went through the shape stage first. shape wrote the request with OpenSpec in `openspec/changes/<change>/proposal.md` on branch `s10x/<n>`. shape then posted a Gate 1 card and waited for approval. The small flow skipped Gate 1. build posted a Gate 2 card at its end.

In the new version, an issue goes through build and ship, with an optional design stage before build. The card build posts at its end is the Gate card. build reads the completion conditions from `## Completion conditions` in the issue body. Acceptance scenarios live in `docs/features/`. The first build of the new flow creates this directory.

### The `openspec/` directory

1. List the files under `openspec/`.
2. Read each spec under `openspec/specs/`. When the app still has the behaviour a user sees that a spec describes, write one line in the report: the spec's path and the behaviour it describes. Do not turn specs into feature files in `docs/features/`.
3. Run `git rm -r openspec` in the worktree.

### Text that describes the old flow

1. Run the command below in the worktree. When the repo has scripts that are not `.sh`, add their paths at the end of the command.

   ```sh
   git grep -n -i -E 'shap(e|ing)|gate ?[12]|small flow|--small|s10x-flow|proposal\.md|tasks\.md|openspec' -- '*.md' .github .claude '*.sh' ':!openspec'
   ```

2. In the report, list the file and line number of each result.
3. When a result describes the s10x flow, change it to the new flow.
4. When a result has nothing to do with s10x, such as a shape in the code, leave it unchanged. Write the reason in the report.

### `.s10x.toml`

When `.s10x.toml` has `approvers = []`, tell the user the following in the report. Do not change this file. In the old version, `approvers = []` meant no approvers. In the new version, `approvers = []` is the same as leaving it out: the repo owner approves.

### Issues in progress

These things make an old issue get stuck in the new version:

- build runs `s10x _stage <n> building` as it starts. This command does not remove `stage:shaping`.
- An issue with `stage:shaping` goes into build the first time `/s10x:next` runs. On each later run, `/s10x:next` stops because the issue has two `stage:` labels.
- An old Gate 1 card comment has the line `<!-- s10x-card stage=shape -->`, so the new version takes it as a Gate card. Replying `approve` to it runs ship. The old shape opened no PR, so ship stops.
- When branch `s10x/<n>` already has commits, build does not add completion conditions. In the old version, the completion conditions were only in `proposal.md`.

Steps:

1. List the open issues with `gh issue list --state open --limit 1000 --json number,title,labels`. In the report, note which have `stage:shaping`, `needs:human` or `s10x-flow:small`.
2. For each open issue, when `origin/s10x/<n>` exists, run `git ls-tree -r --name-only origin/s10x/<n> -- openspec`. When this branch has `proposal.md`, do the following in order:
   1. Write `## Completion conditions` of `proposal.md` as `## Completion conditions` in the issue body, each item as `- [ ]`. Write the requester's decisions in `## Decisions` as `## Decided`, each item as `- `. Keep the rest of the body. Follow the template of the `s10x:create-issue` skill.
   2. Show the new body to the user. After the user agrees, write the body to a file, scan it, then run `gh issue edit <n> --body-file <file>`.
   3. In the issue's worktree `.worktrees/s10x/<n>`, delete `openspec/`, commit with `Refs #<n>` in the message, then push to `s10x/<n>`. When this worktree does not exist, create it from `origin/s10x/<n>`. When this worktree has uncommitted changes, stop work on this issue and tell the user. When `openspec/` is not deleted, merging this branch brings `openspec/` back to `<default>`.
3. For each open issue with `stage:shaping`, run `gh issue edit <n> --remove-label stage:shaping` in the main working tree, then run `s10x _stage <n> building`. `s10x _stage` also removes `needs:human`.
4. For each open issue, find the old Gate 1 cards with `gh api --hostname <host> repos/<owner>/<repo>/issues/<n>/comments --paginate --jq '.[] | select(.body | contains("<!-- s10x-card stage=shape -->")) | .id'`. `<host>` and `<owner>/<repo>` are origin's GitHub host and repo. For each comment, do the following in order:
   1. Read the body with `gh api --hostname <host> repos/<owner>/<repo>/issues/comments/<id> --jq .body`, delete the line `<!-- s10x-card stage=shape -->`, and write the result to a file.
   2. Scan the file, then run `gh api --hostname <host> -X PATCH repos/<owner>/<repo>/issues/comments/<id> -F body=@<file>`.
5. After steps 2 to 4, `/s10x:next <n>` runs build. build goes on from the existing commits on `s10x/<n>`.
6. When no open issue has `stage:shaping`, run `gh label delete stage:shaping --yes`. Deleting the label also removes it from closed issues.
7. The new version does not read `s10x-flow:small`. Run `gh label delete s10x-flow:small --yes`.

### Prototype branches

When the old shape changed a screen, it pushed a prototype to branch `proto/<change>`.

1. List these branches with `git ls-remote --heads origin 'proto/*'`.
2. Ask the user which of them the old shape created.
3. For each branch the user names, run `git push origin --delete proto/<change>`.

### Local exclude list

The old version kept verification evidence in `openspec/changes/**/evidence/`, and added this line to the local exclude list. The new version keeps evidence in `.s10x/evidence/`, and init already added it to the list. git has no copy of these evidence files, so a deletion cannot be undone.

1. Find the local exclude list with `git rev-parse --git-path info/exclude`. When the list has no line `openspec/changes/**/evidence/`, skip this section.
2. In each worktree that `git worktree list` lists, run `git ls-files --others --ignored --exclude-standard -- openspec | git check-ignore -v --stdin`. Keep the results whose rule is `openspec/changes/**/evidence/`, and list them for the user.
3. When there are no such files, delete this line from the list.
4. When there are such files, tell the user that a deletion cannot be undone, and let the user pick one:
   - Delete these files, then delete this line from the list.
   - Move these files outside the repo, then delete this line from the list.
   - Keep the files and the line.
