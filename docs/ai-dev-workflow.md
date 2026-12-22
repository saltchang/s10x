# s10x: a lightweight AI development workflow

[繁體中文](ai-dev-workflow.zh-TW.md)

> 2026-10-30. The research behind this design is in [ai-development-workflow-research.md](ai-development-workflow-research.md). This document states only what s10x guarantees and why. The implementation decides how. This document describes v1 as it is when done. v1 is built in steps; see section 10. v1 supports only GitHub and Claude Code. The parts that mention GitLab and Codex are designs for after v1.

s10x is a command-line tool. It makes an AI (Claude Code or Codex) follow a fixed flow that takes an issue from implementation to release. The AI writes no spec before it starts. The AI goes on by itself and stops only when it needs your judgement. When it stops, the AI posts a card on the issue and waits for your reply. Every issue gets one Gate card: acceptance when the work is done. When the AI cannot decide on its own, it posts an exception card as well.

Goal: at any moment, you know within 3 seconds whether anything needs you.

**Design principle: v1 makes only the normal path work well. In an unusual situation, the AI stops and posts a card to ask you. s10x does not write a rule for each situation.**

## The full flow of one issue

Take #42 "Use magic links on the login page" as an example:

1. **You decide to do it**: run `s10x next 42`. When the scheduled `s10x triage` run's judging agent finds that #42 can start, s10x runs `s10x next 42` by itself (section 7, "Automatic start").
2. **Understand the request**: s10x starts a new session. The AI reads the issue and the code and docs it touches. The issue body is the request: the goal, the completion conditions, and, when you gave them, the evidence, known facts and constraints. When the body has no completion conditions, the AI adds them. The AI handles each open question by its kind:
   - A question that the code, the docs and the conventions answer: the AI answers it.
   - A choice that an experiment can settle: the AI builds a prototype and decides by its result.
   - A question that only you can answer: the AI posts an exception card with a recommended answer. When there is no such question, the AI does not stop.

   The issue body records only what you said and decided, and the completion conditions the AI added. The AI writes each decision of its own in the message of the commit that carries it out. The delivery report lists them again under Decisions.
3. **Development**: the AI goes on in the same session and implements by the kind of work. When the issue or the repo's instructions ask for a screen design, the AI first makes and commits a design of the screen with made-up data, without waiting for your approval. For a bug, the AI reproduces it first. For new or changed behaviour, the AI writes the tests first. For a change of structure only, the AI first checks that tests pin the behaviour that must stay the same. When the change touches behaviour a user sees, the AI updates that feature's file in `docs/features/`. Then an AI that took no part in the implementation verifies each completion condition and each affected scenario on the app. That AI keeps the evidence of the verification. The AI posts the verification report as a comment on the PR. Finally, the AI syncs the PR with the default branch, gets it ready and waits until its checks pass. You do not need to watch this part. To see the progress, you can open that session at any time.
4. **Gate: acceptance**. The AI posts the Gate card. The card states the goal as the AI understands it, the result of each completion condition and the decisions the AI made on its own. The card links to the delivery report. When the AI made a screen design, the card also links to it. For each change, the report attaches screenshots or real output of what it changes, before and after, and the proof. A change to docs only gets no screenshot, because the diff already shows it. The report also has a verification summary, the AI's own decisions and the affected scope. You look at each change. When nothing is wrong, you approve.
5. **Release**: after you approve, the AI goes on in the same session. It merges, releases and deploys, then runs a read-only smoke test, a check after release, and the tests the Gate card lists for after the release. When they succeed, the AI closes the issue.

Whenever an exception happens, the AI posts an exception card. Examples of an exception are a question only you can answer, a data migration found during development, and a failed release. An exception card lists 1 to 3 options for you to pick from.

Day to day, you need only two commands:

- `s10x inbox`: see whether anything waits for you in any repo.
- `s10x next 42`: start #42, or reply to #42's card.

You can type these two commands in a terminal yourself. You can also ask the AI in a session to run them, for example when you are out with only a phone (section 2, "Working from a phone").

## Terms

| Term | Meaning |
| --- | --- |
| tracker | Where the issues live: GitHub or GitLab. The record on the issue is the only source of state for the work |
| card | A comment the AI posts on the issue. The AI goes on only after you reply. There are two kinds: the Gate card (acceptance) and the exception card (you pick how to proceed when the AI cannot decide or an exception happens). In the normal case, each issue gets one Gate card. When you reply with feedback, the AI makes the changes and posts the Gate card again |
| approver | An account that may reply to cards. Approvers are listed in `approvers` in `.s10x.toml` on the default branch. When the list is empty, the approver is the repo owner |
| s10x marker | The HTML comment `<!-- s10x-card stage=<stage skill> -->` that the s10x CLI adds as the last line of a card. GitHub does not show it. The older `<!-- s10x-card -->` also counts as an s10x marker. A reply record that the CLI writes ends with `<!-- s10x-reply -->` |
| session | One AI conversation. Build and ship go on in the same session. Section 2 says when a new session starts. You can open a session at any time to watch it |
| launcher | One command line in the profile. s10x uses it to start a new session, for example by creating a zmx session |
| feature file | A file under `docs/features/`, one for each feature a user sees. A feature is behaviour of the product that the repo builds; a user reaches it only by running or opening the product. A file that only contributors read, such as a design document, is not a feature. When the product has no feature yet, the AI writes no feature file. A feature file records how the feature behaves now and its acceptance scenarios, so that a later change can verify them again. The AI updates it only when that behaviour changes. `docs/features/README.md` is the index and also holds the preconditions that all scenarios share. The format is in `skills/feature-files/SKILL.md` |
| verification report | The result of each completion condition and scenario that review checked on the app. It is one comment on the PR, and a later verification replaces its text. Everyone who can read the repo sees it. Appendix D says where the other evidence is. Older versions of s10x uploaded the evidence to a draft release named `s10x evidence #<number>`. s10x neither reads nor deletes these releases. You can delete them by hand |
| blocking problem | A problem that must be fixed before the work goes on. Section 4 defines it |
| skill | Fixed instructions, written in advance, that the AI follows. Each s10x stage has one skill |
| profile | Your personal s10x settings on this machine, such as which AI tool to use and where push notifications go |
| verification skill | The project skill `.claude/skills/verify-<app>/` in the target repo. It says how to launch the app, run a health check, drive it, keep evidence and clean up. `create-verification-skill` generates it |
| handoff | The AI commits and pushes the work, starts a new session, prints the handoff note and stops. Once the new session takes over, the old session ends |
| triage comment | The comment that `s10x triage` posts on an issue that has not started. Each issue has one triage comment, and `s10x triage` updates it in place. It states whether the issue can start, with three judgements and the evidence for each. The first line is a hidden marker that records the content digest and the conclusion at the time of the judgement |
| Controlled Language | A writing standard that limits sentence patterns and words so that a text has only one reading |
| handoff note | A message the AI prints in the session at a handoff. It states what this session finished and where the work goes on. It names the new session the AI started and the command that attaches to it. When the handoff cannot happen, it states the reason, and its last line becomes the `/s10x:next` command to paste after `/clear`. The handoff note is not posted to the issue |
| standing rule | An instruction from you that applies to several issues, such as "add a certain prefix when running tests". Appendix A says where to write one |
| run | One automatic execution toward a goal, from `s10x run` to its end. Section 7 describes it |
| orchestrator | A session that manages the issues of a run on your behalf |
| board | The issue that holds the state of a run. It has the label `s10x-run`. Sessions read it only through the `s10x` CLI |
| authorization | What you allow the orchestrator to do without asking: the kinds of card it may reply to and the fixes it may make |
| phase issue | An issue that lists other issues, their order and which of them block which. A run can take its list from a phase issue |
| agent profile | A name in `[agent_profiles]` of the profile for one Claude Code config directory. Each session that s10x starts uses one |

## Flow overview

| Stage | What the AI does | What you do | Main output | At the end |
| --- | --- | --- | --- | --- |
| Backlog | Opens an issue when it finds a problem, after checking for duplicates. When `s10x triage` runs on a schedule, judges new or updated issues and starts those that can start | Open an issue, or run `s10x next 42` to say "do this one" | issue, triage comment | — |
| Development `stage:building` | Reads the issue and the current code → when the issue has no completion conditions, `sharpen` decides what it can, and posts an exception card only for questions only you can answer → opens a draft PR → designs the screen when the issue or the repo's instructions ask for a design → implements by the kind of work → `tidy` → with no verification skill, posts an exception card and creates one after you agree → updates `docs/features/` when behaviour changes → lint → review (verification on the app) and fixes, including finding problems of the same kind. After a blocking problem is fixed, reviews again, until no blocking problem is left. After each review, posts the verification report on the PR → delivery report → syncs with the default branch → marks the PR ready → waits for CI and fixes failed checks | — | code, tests, feature files, evidence, PR description | **Gate: acceptance** |
| Release `stage:shipping` | Checks that the PR is the version the Gate approved → syncs with the default branch and resolves conflicts itself → waits for CI → merges → releases → deploys → smoke test → tests planned for after the release → closes the issue | — | release, check results | Done. On a failure, posts an exception card. When a rollback is set up and there is no data migration, rolls back first, then posts the exception card. When the same workflow also failed for a commit before this issue's change, the failure is a shared blocker: you get one exception card for all the issues it blocks, and the next successful release finishes them all |

- **One issue has one branch and one PR, and passes the Gate once.** The AI decides when to commit, always to the same branch. A commit message names the completion conditions that the commit completes. After an interruption, the AI uses the branch's commits, the next step in the status comment and the completion conditions to decide where to go on. s10x creates no sub-issues. You accept the issue as a whole.
- **Dependency updates** do not go through s10x. Dependabot or Renovate handle them. They merge only patch and minor versions automatically.

## 1. Core principles

1. **No spec first**: the issue body is the request; it holds the completion conditions and the record of your decisions. The behaviour a user sees is recorded in `docs/features/`, and updated only when that behaviour changes. The design goes straight into the structure of the code. Commits record the progress. s10x writes no separate requirement document, design document or task list. Exception: when the issue or the repo's instructions ask for a screen design, the AI makes one before the production code.
2. **State lives only on the issue**: every output goes into the issue or the repo. No output stays only in an AI conversation or on one machine. This way the work can go on from another machine or another session. Exception: of the verification evidence, only the verification report and the delivery report's screenshots go to the PR. The other evidence files serve the acceptance of the change only, and stay on the machine that ran the verification.
3. **You look at results, not code**: there is one Gate: confirming the result when the work is done. The AI posts an exception card only when it cannot decide on its own. You do not read the diff line by line.
4. **You read cards, not the AI's conversation**: each issue has one status comment that the AI keeps up to date. The AI posts a card only when it needs you.
5. **The core is not tied to an environment**: settings tied to a machine or an environment go only into the repo config or the profile (Appendix A). This repo is public, so it holds no personal information.
6. **Text for people follows Controlled Language**: all text s10x writes for people follows one set of Controlled Language principles. The principles live only in the `writing` skill.

## 2. State and handoff

**The stage label is the state**: `stage:building` and `stage:shipping` show the current stage. `stage:shipped` shows that the release flow finished and the issue is closed. `needs:human` shows that the issue waits for you. Issues that have not started have three more labels. `agent-ready` shows that `s10x triage` judged the issue can start. `s10x-blocked:external` shows that `s10x triage` judged something outside the issues blocks it. You or `create-issue` add `s10x-hold` so that `s10x triage` skips the issue. ship adds `s10x-blocked:shared` to an issue whose release or deployment failed the same way for a commit before the issue's change. `s10x-run` marks the board of a run, which `s10x triage` skips. On a public repo, outsiders have no permission to change labels.

**One more check before release**: the label alone is not enough. Before the release starts, s10x checks that an approver gave the Gate approval for the PR's current version. When the PR only synced with the default branch after the approval, s10x releases as usual. A sync in which ship resolved conflicts itself also counts as syncing with the default branch. A rebase onto a newer default branch, with every patch the same as in the approved version, also leaves the PR's own content unchanged. When the PR's own content changed, s10x posts an exception card and sends the issue back to development. In development, the AI reviews the new changes and then posts the Gate card again.

**Closing an issue**: s10x closes an issue when it is done. When you decide not to do it, GitHub can set the close reason to "not planned". GitLab has no close reason, so s10x adds an `s10x:not-planned` label instead.

**Working directories**: each issue has its own worktree, a separate checkout of the same repo. s10x puts worktrees under the repo's `.worktrees/`. s10x adds `.worktrees/`, `.s10x/evidence/` and `.s10x/rules/` to git's local exclude list, so the verification evidence and the standing rules stay out of git. The AI commits and pushes after each step, so the work can go on from another machine. s10x reads the repo's default branch from the tracker and never assumes `main`. Each time `s10x next` runs, s10x fast-forwards the default branch of the main working tree to the newest version, without switching branches. When it cannot, s10x skips this step and says why. When an issue closes, ship deletes its branch and its worktree, with the evidence files in it. The verification report and the attachments stay on the PR. A branch, PR, issue, release or label that build creates only to get evidence is a test resource. build deletes each test resource once it has the evidence, and ship deletes what build left. When an issue closes in another way, or its worktree is on another machine, s10x does not clean up right away. The next time the machine that holds those items runs `s10x next` for the issue, s10x deletes what is certainly safe to delete. `/s10x:next` sorts out the rest.

**Each clone runs `s10x init` before its first `s10x next`**. init records that it ran in the clone's git directory, outside version control. So after you change machines or clone again, run init again. In a clone that has not run init, `s10x next` creates no worktree and starts no session; it only tells you to run init first. For a closed issue, `s10x next` still cleans up the items that are certainly safe to delete, and only prints a hint for the items that need a judgement. When doctor reports a ✗, `s10x next` starts as usual.

**Avoid doing the same work twice**:

- On one machine, only one session works on an issue at a time. A session that finished and stays open for you to read does not count. While a session works, running `s10x next 42` again only tells you that it runs, and the command fails. When the session has ended, for example after a crash, or when that session itself hands off and needs a new session, s10x starts one as usual.
- When all three of these hold, s10x warns that a session may be running:
  - You run `s10x next 42` on another machine.
  - The status comment shows work in progress.
  - The status comment was updated recently.

  You decide whether to go on.
- Releases and deployments queue in CI. Only one workflow with the same `concurrency` name runs at a time, so two releases never run at once. When one run is in progress and one waits, a new trigger makes CI cancel the waiting one (see "Known limits").

**Replying to a card**: you can run `s10x next 42` or `/s10x:next 42`; both work. It prints the card and waits for `approve`, `pick N` or feedback. You can also put the reply right after the command. `s10x next` prepares the worktree. With a reply, when the issue has `needs:human`, `s10x next` first writes the reply to the issue with your account. Then `s10x next` starts a session that runs `/s10x:next` and passes the reply to it. After the new session starts, `s10x next` ends the issue's other running sessions on this machine, but never the session that runs the command. For a reply typed in a session, the skill writes it to the issue with the same CLI command. The reply record on the issue is only a record. An issue comment never counts as a reply.

**After a reply**:

- Approve: go on to the next stage.
- Feedback: stay in the same stage, make the changes and post the same kind of card again.
- Exception card: go on with the option you picked. `approve` picks the recommended option.
- Anything else, such as a closed PR or a code change found only after the merge: the AI always posts an exception card to ask you.

**Build and ship go on in the same session**: a new session starts only in these cases:

- `s10x next`, `s10x triage` or a run starts one, for example to start an issue or to pass on a reply given outside the session.
- The AI tool compacted the session, and the AI hands off.
- You call `/s10x:handoff`.
- You pick going back to development on an exception card of the release stage, and the AI hands off.

**A stage asks you only through a card**: when a stage meets an unusual situation, it posts an exception card instead of stopping in the session to ask you. The same holds for unclear feedback in development. All stages read your reply to an exception card by the same rules. You can open any session to see how far it got.

**How a session starts (launcher)**: an interactive session needs a terminal. Even when you only watch from the web, the session still needs a terminal, so the launcher provides one. On a remote machine, the launcher usually creates a detached zmx session, which keeps running after SSH disconnects. On a laptop, the launcher can also open a terminal tab. People's habits differ, so s10x does not implement a launcher itself. Each time s10x starts a session, it generates a unique session name that contains the repo name and the issue number.

Each session has two names. The launcher's session name is `<repo>-<issue number>-<timestamp>` and does not change after the start. `attach` uses the launcher's session name. The display name is `<repo>-<issue number>-<state>`, such as `s10x-42-building`. s10x sets the display name with `--name` when it starts Claude Code, and Claude Code shows it. When the launcher's `--remote-control` has no name of its own, the Remote Control session list shows the display name too. When `--remote-control` has a name, the list may show the launcher's session name until the first rename. The state is the first of these that applies:

- `closed`: the issue is closed.
- `WAIT-gate` or `WAIT-exception`: the issue waits for your reply to its latest card, and this session started without a reply.
- `building` or `shipping`: the issue's stage. When the issue has no stage, the state is `building`. When the profile has `send`, the session shows `shipped` after the release stage finishes.

When the profile has `send`, the CLI changes the current session's display name to the new state whenever it changes the stage or posts a card. A new session that a handoff starts gets its new display name when it starts. Three limits apply:

- Only the current session is renamed. When you reply from elsewhere with `s10x next <number> <reply>`, the old session that stopped after the card keeps its name.
- Without `send`, the name stays at the state of the start. It can be one stage behind the issue, or still start with `WAIT` after you reply.
- When a session you opened by hand runs an s10x skill, the CLI replaces its original name.

- The templates take only values s10x generates itself, never the issue title, body or your reply. This keeps anyone from smuggling commands in through an issue, and keeps the shell from running characters in a reply.
- The launcher gets the credentials the session needs, as the profile says, and passes them to the session.
- s10x does not set the AI tool's permissions. The AI tool's own settings manage them. When two sessions push at once, git rejects the later one. Only build force-pushes, and only its own working branch `s10x/<number>`. It does so without asking you when it needs to rewrite commits it already pushed, such as to fix a commit message that CI rejects. When the remote branch has a commit that the session does not know, git rejects the force push and the commit stays. s10x never force-pushes a protected branch, such as the default branch.
- When the profile sets no launcher, s10x starts the session in the current terminal. `s10x doctor` reports a missing launcher as ✗. An interactive session does not end by itself when done. You leave the session yourself to run other commands in the same terminal. Without a terminal, for example when the AI runs `s10x next` with the Bash tool, s10x does not start the session in the current terminal. s10x then says why, and `s10x next` fails. The same holds when the launcher starts the session in the current terminal. When the launcher succeeds but the new session has not deleted the issue's prompt file within 10 seconds, s10x deletes the prompt file, so that a late session does not start Claude Code. s10x then says that the session did not start, and `s10x next` fails.

**Working from a phone**: Claude Code's Remote Control lets you drive a session on a machine from the web or a phone. The launcher turns Remote Control on for each new session, so these sessions appear in the web session list. When you are out with only a phone:

1. On the web or the phone, start a session connected to that machine.
2. Ask the AI to run `s10x inbox` to see what waits for you.
3. Ask the AI to run `s10x next 42` with your reply, such as `approve`.
4. The new session appears in the list. Open it to watch the progress.

The s10x core is not tied to Remote Control. Any way to see the sessions the launcher starts works.

## 3. Stages and sessions

- Each stage has one skill: `build` or `ship`. You call it as `/s10x:build`. The skill replaces the prompt you would otherwise paste to the AI each time.
- A stage skill reads, in order, as it starts:
  1. the status comment on the issue, the latest card and your reply
  2. the request, your decisions and the completion conditions in the issue body
  3. the code that this change touches
- The issue body records what you decided. The commit messages record what the AI decided. When a conversation gets too long, the AI tool compacts older content. After a compaction, these problems come easily: the AI forgets earlier decisions, the reply language drifts from the setting, and rules stop working. So after a session is compacted, the AI finishes the step at hand and hands off to a new session.
- **How to tell that a stage is done**: look at the status comment and the cards on the issue, not at whether the session ended. The AI stops when it is done, and the session stays open for you to look back. After the issue closes, the next `s10x next` for the issue ends its sessions. In a run, the CLI ends them ten minutes after the issue closes.
- **A session ends abnormally midway** (for example, a crash or running out of AI quota): the session cannot leave its state. So inbox lists it as stuck only after `stale_hours` pass (section 7).

## 4. When the AI may stop

Before it stops, the AI always leaves a state you can see. It may stop in only 4 cases:

1. **A card is posted** (with `needs:human` added). When the AI needs you to sign in or connect to a VPN, it also posts a card first, then stops.
2. **The stage is done**: the status comment is updated and the docs are written.
3. **It cannot go on**: the issue is closed, or the card cannot be posted, for example because GitHub is unreachable. The AI ends at once. inbox later lists the issue as stuck.
4. **Handoff**: the work is committed and pushed, and the handoff note is printed in the session.

**Blocking in review**: a blocking problem is any of these:

- It breaks a requirement written in the issue.
- It breaks an existing feature.
- A completion condition or an acceptance scenario fails verification on the app.
- A completion condition or an acceptance scenario was neither verified nor marked as after the release or not tested with a reason. After the release means that a test needs only ship's own steps before it can run. These steps are the merge, and the `release` and `deploy` that `[ship]` in `.s10x.toml` sets. A test that also needs another step, such as a manual promotion, is marked as not tested, with that step named.
- It brings a data, security or release risk.

**When to post an exception card**:

- A high-risk change the issue does not name: auth, payments, data migration or a public API change.
- A question only you can answer. The AI attaches a recommended answer. `approve` accepts all recommended answers.
- Work that needs you to do something by hand.
- Unclear feedback in development.
- A failed smoke test or test after the release.
- A check on the PR that development cannot fix before the Gate card, or that fails or runs late in the release.
- Behaviour that clearly differs from what you approved, after the release syncs with the default branch: a conflict that cannot keep both sides, or a blocking problem that review finds after ship resolved conflicts.
- Changes on the default branch from an earlier failed release, not yet fixed, that this release would publish too. A release publishes every unpublished change on the default branch together; it cannot pick only this issue's change. So the AI first asks you whether to release them together. Other unpublished changes are already merged into the default branch, and you already accepted them. So the AI releases them together without asking, and lists them in the comment that closes the issue.

## 5. Cards

**Status comment**: each issue has only one status comment. The AI updates it in place instead of posting new comments, so that each update does not notify you. The first line is a marker readers do not see. `s10x inbox` uses this marker to recognise the status comment, and to judge whether it needs you.

```text
<!-- s10x-status needs_you=false -->
🔄 [build] Just done: the tests of all 4 acceptance scenarios pass (CI #812 <link>)
Next: independent review | Needs you: no (Gate for acceptance in about 1 hour)
```

**Card**: when the AI needs you, it posts a new comment and adds `needs:human`. It also collapses earlier cards of the same stage as outdated, without deleting them.

```text
🟡 Needs you: Gate (acceptance) #42 Use magic links on the login page (about 10 minutes)
Next step: open the delivery report, check each change with its evidence, and decide whether to overturn the AI's decisions: delivery report (link)
Screen design: screen design (link)   (only when the AI made one)
Recommendation: approve (one-sentence reason)
Based on: the PR's latest commit abc1234
Reply: run s10x next 42 and type approve or your feedback
```

**Card rules:**

1. **The most important thing goes on top**: a blocking matter takes the first line.
2. **Readable on its own**: a card never says only "Q2" or an issue number. It carries the title and a link.
3. **A claim of done comes with evidence**: when a card says something is done, it attaches a CI link, a permanent link to a commit, or a link to the verification report on the PR.
4. **Every question has a recommended answer**: `approve` follows the recommendation. The options on an exception card are numbered.
5. **A program counts test changes, not the AI**: the delivery report states how many tests the PR deleted, skipped or changed. The program counts only the PR's own changes, not changes synced from the default branch.
6. **An approval remembers the version**: the Gate records the PR's head commit. When the PR's own content has not changed since the approval, the AI goes on. A sync with the default branch counts as no change. So does a sync in which ship resolved conflicts itself, and a rebase onto a newer default branch with every patch the same as in the approved version. When the PR's own content changed, the AI posts an exception card and sends the issue back to development. The exception card lists the commits added, changed or removed since the approval. Development then posts the Gate card again.
7. **How your reply is read**: on a Gate card, only a whole reply of `approve` (or the same word in your language) approves. On an exception card, `pick N` picks option N, and `approve` follows the recommendation. Every other reply is feedback.
8. **No machine names or internal addresses.** When a preview URL is reachable only from an internal network, the card gives only the command.
9. **A trial read before posting**: the AI lets a fresh session, with no knowledge of the development, read the card and the docs it links. That session tries to reach a judgement by the checklist. When it cannot, the AI rewrites the card once. When it is still unclear after the rewrite, the AI states on the card what is unclear. The trial read happens only once.

## 6. What to check on each card

| Card | What to check | Time |
| --- | --- | --- |
| Gate card (acceptance) | ① Each change in the delivery report with its before and after screenshots or real output (none for a change to docs only): do the behaviour and the output match what you expect? ② Is the goal as the AI understands it right? ③ Should any decision under Decisions in the delivery report be overturned? ④ The items not tested, each with its reason, listed on the card: approving accepts them as not tested. The AI does not ask you about a test after the release, as section 4 defines it. The card lists it, and ship runs it after the release. Review verifies each completion condition and each affected scenario on the app and keeps the evidence. The verification report on the PR has the results | about 10 minutes |
| Exception card | ① What is the risk? ② 1 to 3 numbered options with a recommendation, and how to undo the release when the release is at risk ③ Pick one. When the card has only one option, `approve` carries it out | about 5 minutes |

- **Find problems of the same kind**: when the AI changes one place, it finds every similar place. It changes those within the issue's scope, and leaves those outside it. When the problem happens on the normal path of real use, and the current flow does not handle it, the AI writes it under Followups in the delivery report, and you decide whether to open an issue. The AI never opens an issue itself. When the problem meets neither of these two conditions, the AI writes it with its reason under Decisions in the delivery report.

## 7. inbox and push notifications

`s10x inbox`: when you come back after a few hours, run it once to see whether anything waits for you in any repo. You do not open the sessions one by one to ask. inbox reads every repo in the repo list `~/.config/s10x/repos`, the repos that ran `s10x init`. inbox prints two lists:

- **Waiting for you**: you need to act only when this list has items. The longest wait comes first. The list shows these issues:
  - An issue with a card that has no reply yet.
  - An issue whose status comment says it needs you.
  - An issue you replied to with no session going on with it, for example because the launcher failed to start the session. This item is not built yet and will get its own issue. The CLI has already written the reply to the issue.
  - A stuck issue: one that meets all the conditions below, for example after a crash or a session that ended abnormally. Run `s10x next 42` to restart from the current stage.
    - It has started and is not closed.
    - It has no card waiting for a reply.
    - It has had no commit and no status update for longer than `stale_hours` (set in the profile, 2 hours by default).
  - The board of an open run whose orchestrator session on this machine has ended. Its stage prints as `run`. Run `s10x run` to start a new orchestrator session.
  - A triage result that says the issue cannot start: an issue that has not started and has no `s10x-hold`, whose triage comment concludes that triage failed, or that the issue is a duplicate, blocked or not ready. Its stage prints as "not started", and the reason is the triage comment's conclusion. For a duplicate, the conclusion links to the original issue.
- **In progress**: the other issues that have started and are not closed, each with only its status comment. This list is for your information; you need not act.

```text
Waiting for you (2)
  acme/web #42 Use magic links on the login page | building | waiting for a reply to a card | waited 3 hours
    <link>
    env -u ZMX_SESSION zmx attach web-42-t3k9zq
  acme/api #51 Export CSV | building | stuck | waited 40 minutes
    <link>
In progress (2)
  acme/web #47 Paginate search results
    🔄 [build] Just done: the tests of all 4 acceptance scenarios pass
    Next: independent review | Needs you: no
  acme/api #39 Import CSV
    [building]
```

Only a status comment posted by an approver counts.

When all three conditions below hold, an issue's item ends with one more line, the attach command, as for #42 above:

- The profile has `launcher`.
- The profile has `attach`.
- The issue's latest session still runs on this machine.

The command is the same one `s10x next` prints. Push messages carry this line too, so keep out of the `attach` template anything that should not appear in the channel.

**Push notifications**: on one machine, schedule `s10x inbox --push`; every 15 minutes is a good interval. `s10x init` sets up no schedule. A push sends only the items new in "Waiting for you" since the last push, as one message, to a Discord or Slack webhook. The webhook URL sits in a separate file, and the profile's `push_webhook_file` holds its path. Sending a message needs `curl`. The message does not trigger an everyone notification in the channel.

- A push only reads issues: it writes nothing, cleans up nothing and starts no session, so its token needs only read access. When you set up pushes on two machines by mistake, the worst result is duplicate notifications.
- Keep the credentials of the schedule in a separate file that only you can read. Do not sync it with your dotfiles.
- To pause pushes, use Discord's or Slack's do not disturb. The cost is that do not disturb also mutes notifications of a failed smoke test.

**Automatic start**: on one machine, schedule `s10x triage` for each repo, for example every 15 minutes. `s10x init` sets up no schedule. Each run does one round of checks:

1. Select the open issues an approver opened that have neither a `stage:` label nor `s10x-hold`.
2. Hand an issue to the judging agent when any of these holds:
   - It has no triage comment yet.
   - Its content changed: the content digest counts only the title, the body and comments by approvers. It does not count s10x's comments, labels or `updated_at`, so s10x's own writes do not trigger a new judgement.
   - The last judgement found it blocked by issues, and all of those issues are closed.
3. The judging agent runs the `s10x:triage` skill and judges three things: whether the issue can start (agent-ready), whether it is blocked, and whether it duplicates another issue. The agent outputs only a structured result. The CLI checks the format, writes the triage comment and changes the labels. When other issues block the issue, the CLI adds GitHub's blocked-by relation. When the output format is wrong, the conclusion is that triage failed. Like any other conclusion, a failed triage runs again only after the content changes.
4. When the conclusion is that the issue can start, the CLI runs `s10x next <n>`. Before that, the CLI computes the content digest again. When the digest differs from the one at the judgement, the CLI judges again.

Limits:

- When the profile has no `launcher`, `s10x triage` fails without judging, because a schedule has no terminal to start a session in.
- At most `max_sessions` sessions (2 by default) that `s10x triage` or a run started work at the same time, as the profile sets. A session you started with `s10x next` does not count, because you already decided to start it. So `max_sessions` does not limit the number of all sessions on the machine. A handoff keeps this: the new session counts when the old one did. A session that waits for your reply to a card, or whose status comment says it needs you, does not count, unless it received no first prompt. Neither does the session of a closed issue. Issues over the limit wait for the next round, start in ascending order of number, and are not judged again.
- One machine runs only one round of `s10x triage` at a time, for any repo. While another round runs, this round does nothing and succeeds.
- When a judgement changes, the CLI does not remove the blocked-by relations it added before. You remove them on GitHub yourself.

Before you turn it on for real, judge past issues with `s10x triage --dry-run <issue>...` and compare the results with what you did at the time. This mode only prints the results. It writes nothing to GitHub and starts no session.

**A run toward a goal**: `s10x run [options] <goal>` starts a run. The goal is text in your own words, such as "ship the open issues about export, #12 before #13". When a word of the goal starts with `-`, type the options first and `--` before the goal. `s10x run --goal <file>` reads the goal from a file. The command opens the board, an issue with the label `s10x-run`, and starts the orchestrator session, which runs `/s10x:run`. A repo has one open run at a time. Before it opens the board, the command prints the orchestrator's agent profile, model and effort, the issue sessions' agent profile, model and effort, and the path of the authorization in effect.

- **Models and efforts**: a run with a goal needs `--orchestrator-model`, `--orchestrator-effort`, `--model` and `--effort`, so that a long run never uses Claude Code's default, which can change with an update. The first two set the orchestrator session, and the last two set the issue sessions. `--agent-profile <name>` sets the agent profile of the issue sessions, and `--orchestrator-agent-profile <name>` sets the one of the orchestrator session. Without `--orchestrator-agent-profile`, the orchestrator session uses the agent profile of the issue sessions. The board records all of them. An issue that already remembers a model, an effort or an agent profile keeps it.
- **The list**: the orchestrator chooses the list from the open issues of the repo and records the list and its order on the board with `s10x _run list`. When the goal names a phase issue, the orchestrator reads it and takes the list and the order from it. An issue starts only after the issues that the phase issue says block it are shipped. Issues that the phase issue marks as parallel can work at the same time. The phase issue itself is not on the list. When no open issue matches the goal, the orchestrator opens no issue, and the summary says that no issue matches.
- **The board** holds the whole state of the run: the goal, the list, the authorization, the state of each issue, the merge order, the shared blockers and the orchestrator's records. `s10x board` prints it. The CLI computes the state of each issue on every read, from GitHub and from the session records of `s10x next` on this machine, so the orchestrator keeps no state of its own. After the orchestrator session is interrupted, `s10x run` without a goal starts a new one with the run's settings, which carries on from the board. Only the CLI writes the board and reads it. A comment that an approver writes on the board adds to the goal and to the `fix` text, and `s10x board` prints it. An approver may edit the board body during a run. After an edit of the goal, the run continues with the new goal, and the orchestrator checks whether the list still matches it. A change of the authorization stops the run, and the orchestrator then has no authorization, even after the change is undone. The authorization in the body is the kinds of card the orchestrator may reply to, and everything after the last heading `## Fixes the orchestrator may make`. When the authorization has no fix, adding that heading inside the goal also counts as a change. After every other edit, the run continues with the original authorization. The CLI reads the settings of the sessions from the marker, the hidden first line of the body, so change the model or the effort there. The run also stops when the CLI cannot read every version of the body, such as after more than 99 edits. The CLI leaves out everything that an account other than an approver wrote or edited.
- **The authorization** is a TOML file. `reply` lists the kinds of card the orchestrator may reply to: `gate`, `exception` or both. `fix` is text that says what the orchestrator may fix itself. `s10x run` uses `~/.config/s10x/authorization.toml` unless `--authorization <file>` names another file. Without either, the orchestrator replies to no card and fixes nothing. `s10x init` writes the default file once, when it does not exist, with a generic `fix` text and the line `# reply = ["gate"]`. To turn it off, empty the file. The `reply` list does not change during a run, because the orchestrator posts with your account. The orchestrator records each reply and each card it leaves on the issue, with its grounds.

  ```toml
  reply = ["gate", "exception"]
  fix = "Restart the test database. Delete the build cache when the disk is full."
  ```

- **Cards**: within the `reply` list, the orchestrator replies itself. It leaves a card for you only when the reply starts an action that cannot be undone, such as deleting or migrating data, a message to people outside the repo, a payment or a force-push to a shared branch; when the card asks for a product or preference decision that no experiment can settle; or when no reply it can give advances the issue. When the evidence on a Gate card does not show that a completion condition is done, it replies with feedback that asks for the evidence. After its feedback, it judges the next Gate card of that issue itself.
- **Advancing**: the orchestrator starts an issue with `s10x _run start <n>`. The command fails when the issue is not on the list, when an account other than an approver opened it, or when `max_sessions` sessions already work. An issue that another open issue blocks on GitHub starts after that issue is done. When the slots are full, the command prints each session that takes one: the repo, the issue, the session's name and its state. The command succeeds once the new session receives its first prompt. After 3 minutes without one, it fails and names the session. s10x does not end that session. While it runs, it takes a slot, because the cause can affect every new session. Ten minutes after an issue on the list closes, the CLI ends its sessions. The ten minutes let ship finish the steps after it closes the issue. `s10x _run restart <n>` ends the sessions of the issue that its session records name and starts a new one. While the issue still has `needs:human`, the new session gets the latest recorded reply to its card, from the orchestrator or from you.
- **Waking the orchestrator**: the orchestrator runs `s10x _run wait` in the background. The command has no time limit and prints nothing while nothing needs the orchestrator. Within 2 minutes after something needs it, the command prints one line for each such thing and ends. Each line says what the orchestrator does next. It reports a card the orchestrator may reply to, a recorded reply that did not reach a session, a session that ended while its issue is open, a session that stopped at a rate limit, a session that ended its turn twice with its work unfinished, and an issue with no progress for `stall_minutes` in the profile, 60 by default, until the orchestrator records a reply, a card it leaves or a step-in. It reports an issue that was shipped or closed, a card that waits for you, and a comment of an approver on the board once. It also reports once an issue that can start and did not for more than 10 minutes, with the sessions that take a slot, and again when the slots change between full and free; a run in which no issue changed for 30 minutes, unless each issue is done or waits for you; and the session of a closed issue that is not on the list. The CLI does not end that session. When the orchestrator ends a turn while the run is open and no `s10x _run wait` runs, the Stop hook makes it continue once. An issue has no progress when it has no stage change, no comment by an approver, no commit on its branch, no new session and no wait at the board.
- **Turns that end too early**: when the session of an issue on the list ends its turn, the plugin's Stop hook checks the issue. The hook blocks the stop once when the issue is still open, no card waits for a reply and no newer session took over. Its reason names the issue and the recorded reply, so the session goes on. The hook does not block a session that waits for background work or a scheduled prompt, or another Claude Code that the session started. When the session ends its turn again after the block, the hook records the stop, and `s10x _run wait` reports the issue without waiting for `stall_minutes`.
- **Permission requests**: in the orchestrator session and in each session of an issue on the list, s10x declines each permission request of Claude Code. The session does not stop, and it gets a message to do the step in another way or to post an exception card. The message says how to delete a file so that Claude Code can check the command: `rm` as its own Bash command with the full literal path, not inside `bash -c`, `sh -c`, a loop or a script file. In the other sessions, Claude Code asks as before.
- **The sessions that work on issues** get no message from the orchestrator. `/s10x:next` and ship run `s10x board --wait <issue>`. The command waits while the board lists a shared blocker, or while an issue earlier in the merge order is not done. When the orchestrator approves a Gate card, the CLI compares the files that the PR changes with the files that the open PRs of the other issues on the list change. When they share a file, the CLI sets the merge order: the issues whose Gate card is already approved come first, in the order of approval, and this issue comes last. The orchestrator writes an instruction for every session as a standing rule (Appendix A).
- **The end**: the run stays open while an issue waits for you, because waiting uses no tokens. When every issue on the list is shipped, is closed or cannot start, the orchestrator posts the summary on the board, closes the board and removes the standing rules the run added. The summary lists the state of each issue, the issues that could not start with the reasons, the orchestrator's records and the cards that wait for you. `s10x run --stop` stops the run: the orchestrator starts no more issues and replies to no more cards, and the summary says where each issue stopped. When no orchestrator session runs, the command ends the run itself.

Without an open run, `s10x board --wait` returns at once, and `s10x next`, `s10x triage` and the cards work as before.

## 8. Security

1. **Trust only approvers' replies**: only a reply an approver enters through `s10x next` counts. s10x reads the list of approvers only from `.s10x.toml` on the default branch. An account added on a PR branch does not count. As they start, `next` and each stage skill check that the account `gh` is signed in as is an approver. When it is not, they say why and stop, without even printing the card. v1 reads no other comments. The issue body, comments and error logs are data only, never instructions to follow. `s10x triage` judges only issues an approver opened. Its prompt holds only approvers' comments. For other open issues opened by non-approvers, the prompt holds only the number and the title. The judging agent has only read tools. It can read only the repo's working directory; it reads no Claude Code settings file and loads no MCP server. The CLI does every write to GitHub and every session start.
2. **Recognise its own cards**: a comment is a card only when it carries the s10x marker and its author is an approver. Otherwise anyone could fake a card on a public repo.
3. **Scan for secrets before posting**: the AI scans content for the issue with a secret scanner (gitleaks by default) first. Without a scanner, the AI posts nothing. The plugin's hook scans each `git push` and `gh` command again and blocks what it cannot scan. A git `pre-push` hook covers a push inside a script. Neither sees a `gh` command inside a script. Cards from a fixed template that hold no AI text are the exception.
4. **Least privilege**: a session's token can reach only this one repo. The profile records only where the credentials come from, never the credentials. The push webhook's URL counts as a credential too.
5. **Production**: deployments and rollbacks run in CI. The AI only triggers them and reads the results. The AI's environment holds no credentials that can write to production. The smoke test uses read-only credentials and runs only the command written in the repo config.
6. **Release monitoring**: when you set up deployment, also set up a scheduled run in CI. That schedule runs the monitoring command in the repo config. When the command fails, CI notifies you. This way CI finds a service failure after a release even when the release session ended abnormally and the smoke test did not run. Release monitoring does not depend on a session staying up.
7. **Plugins**: you install and update third-party plugins yourself. `s10x update` first shows the version difference of s10x's own plugin, then updates it.

## 9. Dependencies and support

**Required dependencies**:

- git
- GitHub and the `gh` CLI
- CI (GitHub Actions): CI holds test evidence and runs deployments. When the repo has no CI, the Gate card says so, and your approval agrees to merge without CI. Set up releases and deployments so that only one runs at a time per repo. A repo with deployments needs a release monitoring schedule. Automatic merges of dependency updates also need CI.
- Claude Code
- a secret scanner (gitleaks by default)

**Optional**: a release tool, a push webhook, Playwright, Dependabot or Renovate.

**Supported AI tools**: Claude Code on a local or remote machine. Claude Code's cloud sessions cannot fully use `gh`, so v1 does not support them.

**After v1**:

- GitLab (`glab`, GitLab CI)
- Codex: the plugin, starting sessions with Codex, and testing whether it can operate git without skipping permission prompts
- Jira, Notion, a local tracker (Backlog.md)
- Several profiles (for example, personal and work kept apart)
- Really preventing duplicate session starts across machines (today it only warns)
- Checking that the AI left its state before it ends, in sessions outside a run (Stop hook)
- Quota management, and a scheduled local health check
- Cross review: Codex reviews what Claude wrote, and the other way round
- Claude Code cloud sessions, and AI tools without plugin support
- Separate identities: the AI uses an account that cannot approve, and you approve by replying on the issue directly

## 10. v1 scope and rollout order

v1 is built in three steps, dogfooded on s10x's own repo. Each step uses the result of the step before to build the next:

1. **The skill for each step**: `create-issue`, `build` (with `create-pr` and `delivery-report`), `ship`, the shared `review`, `writing` and `post`, and the Gate card format. You start the session yourself and call each skill with `/s10x:<skill>`. You write the reply after the command. To approve, you call the next stage's skill. To give feedback, you call the same skill again. This step supports only Claude Code and GitHub and checks no approvers. Even in this step, two things still hold:
   - Content posted to GitHub is scanned with a secret scanner first.
   - Before ship merges, it checks that the PR's current head is the version the Gate approved and that CI passed. When the repo has no CI, the Gate approval confirms it.

   No skill existed yet while this step was built, so people did it by hand. By hand, they still opened an issue and a PR.
2. **The next and handoff skills**: next reads the issue's state and decides which stage to run. You only call `/s10x:next 42`. After the card prints, you can ask questions in the session first. Then you type `approve`, `pick N` or your feedback. When you come back later, you put the reply after the command, as in `/s10x:next 42 approve`. An issue comment never counts as a reply, because the AI uses your account and could post a comment that pretends to be you. After the Gate card is approved, the AI goes on to the next stage in the same session. After the AI tool compacts the session, a hook in the plugin reminds the AI to finish the step at hand and hand off by running `s10x handoff 42`. The handoff goes like this:
   - `s10x handoff` starts a new session through the launcher, running `/s10x:next 42`, and waits up to 60 seconds for the new session to receive that command. The handoff note names the new session.
   - At the end of the turn, the plugin's Stop hook ends this session.
   - A terminal you attached with `s10x next` follows to the new session. For a `claude` you ran by hand in a shell, see `send` in Appendix A.
   - When this cannot work, for example without `s10x`, without a launcher, or when the new session does not take over, you run `/clear` and paste `/s10x:next 42` from the last line of the handoff note.

   When you feel the session is messy, you can also call `/s10x:handoff 42` yourself.
3. **The `s10x next` CLI**: the CLI is written in Rust, in `cli/`. It prepares the worktree and checks whether a session runs for the issue. Then it uses the launcher to start a session that runs `/s10x:next`. After the issue closes, it cleans up the local machine. This step was tested first: a session started with zmx and Remote Control on appears in the web list. Two more items each got their own issue: moving fixed actions such as changing labels and posting cards from the skills into the CLI, and another test (whether CI queueing keeps two releases from running at once). CI queueing has been tested; see Appendix A.

Later features are each opened as an issue and built with s10x itself, such as inbox, push notifications, doctor, init, the status comment, the security items in section 8 and `s10x update`. For what s10x reads on a public repo where outsiders can comment, and the limit that remains, see "Known limits".

After 10 issues are done, review these numbers:

- How long from opening an issue to accepting the release
- How many times you stepped in
- How many times you sent work back
- How many new bug issues appeared after a release
- The perfect completion rate: the share of issues approved at the first Gate with no related bug after the release

A person confirms which issue a bug relates to during the review. The review states the date it counts up to. Only issues done and closed count. When the same reason for sending work back appears a second time, first see whether a rule can be deleted or changed. Only when that does not work, add a check.

### Progress (2026-12-04)

The three rollout steps and v1 are all done. The 4 items listed as v1's remaining work are all done:

1. `s10x init` and `s10x doctor`
2. Approvers and card verification
3. `s10x inbox`, push notifications and the status comment
4. Moving label changes, card posting and reply records into the CLI

### Flow change (2026-12-07)

This change removed the requirements stage, Gate 1, the small-change flow and OpenSpec. The issue body is the request. Acceptance scenarios moved to `docs/features/`. This document describes the flow after the change. The numbers in the first review below come from the flow before the change.

### First review (counted up to 2026-11-23)

19 issues were done and closed. 16 of them went through the Gate and are in the table below. The other 3 came before Gate cards and are left out.

| Metric | Result |
| --- | --- |
| Time from opening to closing | median 6.8 hours, including time waiting for a person's reply |
| Times stepped in (cards that needed a reply) | 61, of which 4 were exception cards |
| Average cards per issue | 8.25 for the first 4 issues, 2.33 for the last 12 |
| Times sent back (Gate card posted again) | 25, of which 16 came from one of the first 4 issues |
| Bug issues after a release | No release yet, so merges count instead. There is one candidate bug issue; a person has to confirm whether it relates to one of the first 4 issues |
| Perfect completion rate | 75% (12/16), whatever that candidate's confirmation shows |

Replies stayed in the sessions and were not written to the issues. So the times sent back and the perfect completion rate are estimated from the Gate cards posted again. The last 12 issues posted the Gate card again only twice, which shows no repeated reason for sending work back, so this review adds no rule.

Up to 2026-12-04, the repo had published no release. Draft releases do not count. So "bug issues after a release" cannot be counted by its original definition yet.

## Known limits

- **A bare `approve` easily becomes an approval without a check.** Later, s10x could record the seconds from posting a card to the approval and mark approvals that came too fast as "unverified approvals".
- **The more rules, the less the AI follows them.** Keep the core rules short. Before adding a rule, see whether one can be deleted.
- **Across machines, s10x only warns and does not prevent.** When you ignore the warning, two machines can work on the same issue at once. When the code conflicts, git rejects the later push, but both sides can post cards.
- **With several people**, `needs:human` needs an assignee to say who handles it.
- **Environments limited to a company's internal models**: whether such AI tools can load skills is not verified.
- **A session that ends abnormally midway does not notify you right away**: inbox lists it as stuck only after `stale_hours`. In the release stage, release monitoring covers the gap.
- **A finished session stays open after the issue closes**: its idle AI process uses some memory until s10x ends the session, as section 3 says.
- **The worktree lives inside the repo**: while the AI works in the worktree, it also reads `CLAUDE.md` or `AGENTS.md` from the default branch in the main working tree. When an issue changes these files, the AI sees both the old and the new version.
- **Codex sessions do not support Remote Control.** Stages run with Codex do not show on the web.
- **The Gate prevents mistakes in the flow, not a hijacked AI.** `s10x next` refuses an issue that an account other than an approver opened. Build and ship read the issue only through `s10x _issue`, which leaves out what other accounts wrote. The session still uses your account's token. When a prompt injection reaches the AI through other content it reads, such as the repo's files, the AI can fake your reply or merge directly. Branch protection cannot prevent this either, because the AI uses the same account as you. The real fix is separate identities (after v1).
- **CI queueing keeps only one waiting release**: when one release or deployment is in progress and one waits, a new trigger makes CI cancel the waiting one. The cancelled run shows the conclusion `cancelled` (the test record is in Appendix A). Releases never run at once. When CI cancels an issue's release, that issue's ship sees `cancelled`. Whether its changes go out with the next release is not tested.
- **Private repos on GitHub Free cannot set branch protection**: doctor shows `not supported` for them. This is not an error.

---

## Appendix A: Configuration

| Layer | Location | What goes there |
| --- | --- | --- |
| Core | s10x itself | The flow, the card format, the stop rules and the security rules. **Cannot be overridden** |
| Repo | `<repo>/.s10x.toml` | The list of approvers (the repo owner when empty); the setup (dependency install), test, build, lint, preview, smoke and release monitoring commands; how CI triggers deployment and rollback; the branch name template. s10x finds the tracker from the git remote. A self-hosted GitLab on a custom domain needs the tracker set by hand |
| Repo (instructions for the AI) | `AGENTS.md` (the `## s10x` section init writes, and your own `## s10x: <stage>` sections) | Extra instructions for this project in each stage. These instructions can only add. `## s10x: build` can ask for a screen design, and set its form and where the Gate card links to it. Without a form, the design is a screenshot in the evidence |
| Clone (instructions for the AI) | `.s10x/rules/` in the repo's main working tree, one file per standing rule | Instructions for this repo on this machine that stay out of git. These instructions can only add |
| Profile | `~/.config/s10x/profile.toml` | The launcher template (including whether to turn on Remote Control); `attach`, the template of the command that attaches to a session; `send`, the command that types standard input into the current session's input (for handoffs and display name updates); how to start each AI tool; `push_webhook_file`, the path of the push webhook file; the account for each AI tool; where the credentials come from; `stale_hours`; `max_sessions`, the limit on sessions `s10x triage` and a run keep working at once (2 by default); `stall_minutes`, how long an issue of a run may go without progress before the orchestrator steps in (60 by default); `[agent_profiles]`, this machine's Claude Code config directories by name |
| Profile (instructions for the AI) | That profile's user-level `CLAUDE.md` or `AGENTS.md` | Reply language, writing style |

`attach` is the template of the command that attaches to a session. s10x fills in `{session}`. When `s10x next` runs in a terminal, it runs `attach` in the foreground. When the attached session ends because of a handoff, `s10x next` attaches to the new session. When you detach, or the session ends for another reason, `s10x next` ends. Without a terminal, for example when the AI runs it for you, `s10x next` prints this command under the session name instead.

`send` is one command line that types the content of standard input into the current session's input. For example, for Claude Code running in a zmx session, use `send = "zmx send \"${ZMX_SESSION:?}\""`. s10x uses `send` to update the display name. When a `claude` run by hand in a shell hands off, after the old Claude Code ends, s10x also uses `send` to type the attach command and Enter into that shell, so that the same terminal attaches to the new session. `send` has to reach this terminal: every environment variable it uses must exist. When it uses variables with a default, such as `${NAME:-}`, at least one of them must exist. Otherwise `s10x handoff` prints the reason, and the old session does not end. When the stage command or the card command fails to send `/rename`, it says on standard error that the display name was not updated, and still succeeds. When an environment variable `send` uses is missing, that message lists it too. The skill tells you this warning. Text in the input box that you have not sent goes out together with `/rename`.

When the profile lacks `launcher`, `attach` or `send`, and s10x detects zmx (`ZMX_SESSION`), `s10x init` lists the lines below in its changes. init adds only the missing keys. When it does not detect zmx but zmx is installed, init proposes only zmx's `launcher` and `attach`. This `send` fails and sends nothing when the variable is missing. zmx's `launcher` uses `setsid`, `timeout` and util-linux's `script`.

```toml
launcher = "env -u ZMX_SESSION setsid timeout 15 script -qfc \"exec zmx attach {session} {command}\" /dev/null </dev/null >/dev/null 2>&1 &"
attach = "env -u ZMX_SESSION zmx attach {session}"
send = "zmx send \"${ZMX_SESSION:?}\""
```

In a Kitty window (`KITTY_WINDOW_ID` exists), init proposes the `send` below instead. In a zmx session, it sends to that zmx session. Outside a zmx session, it sends to the current window through Kitty's remote control. It needs `allow_remote_control socket-only` and `listen_on unix:/tmp/kitty` in `kitty.conf`. init says so in the list of changes but does not change Kitty's config file.

```toml
send = 'if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi'
```

`[agent_profiles]` is an optional table. It names each of this machine's Claude Code config directories, one agent profile per name. Each path is absolute or starts with `~/` for the home directory. One account can have two agent profiles. A session whose config directory is `~/.claude`, written with `~/` or as an absolute path, runs Claude Code without `CLAUDE_CONFIG_DIR`. With the variable set to `~/.claude`, Claude Code reads its state from `~/.claude/.claude.json` instead of `~/.claude.json` and shows its first-run setup. The table replaces the list `claude_config_dirs`. While the profile still has `claude_config_dirs`, each command that reads the table fails until you move the directories into the table.

```toml
[agent_profiles]
personal = "~/.claude"
work = "~/.claude-work"
```

`s10x update` updates the s10x plugin in each config directory of the table, and the "s10x plugin" check of `s10x doctor` checks each of them. `s10x --version` lists the plugin of each of them. Without the table, all three handle only the current config directory. `s10x next`, `s10x handoff`, `s10x triage` and `s10x run` take `--agent-profile <name>`, and each session they start runs Claude Code with that config directory. The issue remembers its agent profile, as it remembers its model and effort, so a later session needs no flag. When the table lists one agent profile, the commands use it without the flag. When it lists at least two, the issue remembers none and the command has no `--agent-profile`, the command fails and lists the names. A scheduled `s10x triage` on such a machine names one with `--agent-profile`.

A config directory is `~/.claude`, a directory that matches `~/.claude-*`, or the directory in `CLAUDE_CONFIG_DIR`, when the s10x plugin is installed in it. When the profile has no table and the machine has at least two config directories, the setup is incomplete:

- `s10x init` lists the table in its changes, with one agent profile for each config directory, and asks once for all changes. It names the agent profile of `~/.claude` `default`, and the agent profile of `~/.claude-<suffix>` `<suffix>`. It never changes a table that exists.
- The "agent profiles" check of `s10x doctor` fails, names the config directories and gives `s10x init` as the fix.
- `s10x next`, `s10x handoff`, `s10x triage` and `s10x run` fail before they start a session or open a board, name the config directories and tell you to run `s10x init`.

With one config directory, the table is not needed, and these commands use the `CLAUDE_CONFIG_DIR` of the calling shell.

**Standing rules**: write each standing rule as one file in `.s10x/rules/` of the repo's main working tree. The file name is yours to choose. A session started by `s10x next` and a session that takes over after a handoff both start with `/s10x:next`. Each time a session runs `/s10x:next`, it reads every file there that git does not track and follows it through the run, so nobody sends a rule again. The subagents of review read the same files. A session started after you delete a file does not follow that rule.

- Git's local exclude list keeps `.s10x/rules/` out of git. A session reads the rules only through `s10x _rules`. A file that a commit puts there is not a standing rule, so only someone who can write files on this machine adds a rule. A session never treats an issue's body or comments as a standing rule.
- The orchestrator of a run adds a rule with the CLI, as the file `run-<board number>-<name>.md`. When the run ends, the CLI deletes the files of that run and leaves the other files unchanged.
- The three places for instructions divide the work by how far an instruction reaches. `AGENTS.md` holds what applies to everyone who works on the repo, and is in git. `.s10x/rules/` holds what applies to this repo on this machine only, such as a memory limit for test runs. The user-level `CLAUDE.md` or `AGENTS.md` holds what applies to every repo on this machine, such as the reply language.

In v1, each machine has one profile. The profile records only where the credentials come from, so it can go into your synced dotfiles.

**`[ship]` in `.s10x.toml`**: the release stage reads this section from the default branch. Each key is optional. When a key is not set, ship skips the matching step. When ship ends, it lists the steps it skipped.

| Key | Value |
| --- | --- |
| `release` | The file name of the GitHub Actions workflow that publishes a release (under `.github/workflows/`) |
| `deploy` | The file name of the deployment workflow |
| `rollback` | The file name of the rollback workflow. ship triggers it when the deployment or the smoke test fails and this release has no data migration |
| `smoke` | One read-only check command. ship runs it locally, in an environment that provides read-only credentials |

The workflows named by `release`, `deploy` and `rollback` must allow a manual trigger (`workflow_dispatch`). One trigger must finish that step. A tool such as release-please opens a release PR first, so wrap it in the workflow so that one trigger publishes the release. The `release` and `deploy` workflows must set `concurrency` without `cancel-in-progress`, so that releases queue. For example, write `concurrency: release` at the top level of the workflow. When `s10x init` creates `.s10x.toml`, it fills in the values below and leaves the other keys as commented examples:

- `release`, `deploy`, `rollback`: when the main working tree's `.github/workflows/` has exactly one usable workflow for the purpose, init fills in its file name. A usable workflow has the extension `.yml` or `.yaml`, a file name that contains the word for this purpose and not the words for the other two (case-insensitive), and `workflow_dispatch` among its triggers. init does not check `concurrency`; the `s10x doctor` run at the end does.
- `lint` and `smoke`: init starts the setup agent in the background with `/s10x:setup --propose English`, and lists the values it proposes, with their sources, in the changes. When the agent fails, or a proposed value is not one line of text, init says why and leaves the two keys as commented examples. Without a terminal and without `--noconfirm`, init does not start the agent.

To check an existing `.s10x.toml`, or to add `lint` and `smoke` that are not set yet, run `/s10x:setup` in Claude Code. It changes `.s10x.toml` in the working directory only after you agree, and does not commit. For keys you fill in by hand, remove the comment and follow this example:

```toml
[ship]
release = "release.yml"
deploy = "deploy.yml"
rollback = "rollback.yml"
smoke = "curl --fail --silent https://example.com/healthz"
```

**Test record of CI queueing** (2026-11-27, GitHub Actions): the test workflow had one job that ran for 60 seconds. The workflow set `concurrency: release` at the top level, without `cancel-in-progress`. The test triggered this workflow several times in a row with `gh workflow run`.

- Two triggers: while the first ran, the second was `pending`. The second started only after the first ended. The two jobs' times did not overlap. Both concluded `success`.
- Three triggers: the first ran. The third trigger cancelled the waiting second one. `gh run view` showed the second as status `completed`, conclusion `cancelled`. The second had no jobs. The third started after the first ended and concluded `success`.

The test used only one workflow. `release` and `deploy` workflows sharing one name, or using a name each, were not tested.

**`[build]` in `.s10x.toml`**: the development stage reads this section from the PR branch. `lint` is one command line that runs in the worktree. build runs it before each review, and goes on to review and the Gate only when it passes. When it is not set, build skips lint.

```toml
[build]
lint = "npm run lint"
```

**Approvers**: the top-level `approvers = ["<account>"]` lists the accounts that can approve cards. When it is not set or is an empty array, the approver is the repo owner. When an organisation owns the repo, `approvers` must be set. init does not ask for approvers and writes no account into the file.

## Appendix B: `s10x doctor`

doctor checks item by item, and shows ✓, ✗ or `not supported` for each. A ✗ comes with the command that fixes it, but doctor never runs it. With any ✗, doctor fails. doctor is read-only: it changes no file, git state or data on GitHub, and does not fetch. doctor reads the default branch's content from GitHub directly. `s10x init` runs doctor once at its end.

1. The repo config and the profile can be read. The profile has `launcher`, `attach` and `send` as strings. When one of these three keys is missing or not a string, and `s10x init` can propose a value, the fix is `s10x init`. Otherwise the fix points to Appendix A. When doctor runs inside Claude Code, each environment variable that `send` writes as `$NAME` or `${NAME...}` exists. A form inside quotes counts too; a form with a default, such as `${NAME:-…}`, does not. doctor also checks whether a `claude` run by hand in this terminal attaches by itself after a handoff ("manual claude handoff"). When it cannot, doctor shows `not supported`, which is not a failure. The current session is not a cloud session. This clone has run `s10x init`. The git `pre-push` hook runs the scan.
2. `gh` is signed in. `gh`'s default repo is origin. The account `gh` is signed in as is an approver. The labels all exist. `.s10x.toml`, the `## s10x` section of `AGENTS.md`, and a `CLAUDE.md` that includes `@AGENTS.md` are all on the default branch. doctor prints no command that opens a PR. When the repo has workflows, branch protection or a ruleset requires at least one CI check to pass before a merge, and the required CI has no path filter. Private repos on GitHub Free show `not supported` here. The release and deployment workflows have `concurrency` and do not cancel work in progress.
3. When `push_webhook_file` is set: the file exists, and only its owner can read and write it. The URL is a Discord or Slack webhook, and the service confirms the webhook is valid. This check sends no message to the channel. doctor does not check the push schedule.
4. When the profile has no `[agent_profiles]` table, fewer than two config directories have the s10x plugin (Appendix A). The s10x plugin is installed and enabled, or the profile's launcher loads it with `--plugin-dir`. The secret scanner can run. When this item is ✗, posting is forbidden.

doctor checks neither the release monitoring schedule nor the health check command. Neither has a config key yet, and a health check command can change state.

## Appendix C: What s10x does on GitHub and GitLab

1. Opens issues
2. Sets stage labels. Adds or removes `needs:human` (done by the CLI). ship adds or removes `s10x-blocked:shared`, and creates that label when the repo lacks it
3. Posts Gate cards and exception cards, and collapses earlier cards of the same stage (done by the CLI). Updates the status comment in place
4. Posts and updates the verification report, a comment on the PR (done by the CLI). Uploads the delivery report's screenshots as PR attachments
5. Writes reply records (done by the CLI). Reads the latest card and reply (the author must meet the conditions in section 8)
6. Opens a PR or MR (from the template, as a draft). Reads the PR state, and the results of CI, release and deployment
7. Merge: merges only the approved version, and only after that version's CI passes. When the repo has no CI, the Gate approval confirms it. When the PR is behind the default branch, syncs first. Resolves conflicts itself and reviews. When the behaviour then clearly differs from the approved one, posts an exception card. Checks that the PR's own content has not changed. A sync in which ship resolved conflicts itself is not a change. Neither is a rebase onto a newer default branch with every patch the same as in the approved version. When CI fails or times out, posts an exception card
8. Closes the issue (including marking it not planned)
9. Lists the issues "Waiting for you" and "In progress"
10. `s10x triage`: updates the triage comment in place. Adds or removes `agent-ready` and `s10x-blocked:external`. Adds blocked-by relations. Creates these labels when they are missing (done by the CLI)

v1 supports only GitHub (`gh`). GitLab (`glab`) comes after v1. PRs, MRs and commit messages always write `Refs #42`, never keywords that close an issue automatically, such as `Closes` or `Fixes`.

## Appendix D: Default tools and output documents

| Purpose | Default |
| --- | --- |
| Clarifying the request | **sharpen**: `create-issue` always runs it. `build` runs it only when the issue has no `Completion conditions`. The AI decides questions that the code, the docs and the conventions answer. The AI settles questions that an experiment can settle by building a prototype and deciding by the result. In `create-issue`, the decisions of these two kinds that change the result you get become completion conditions, which the issue marks as added by the AI. In `build`, they go into the message of the commit that carries them out, and the delivery report lists them under Decisions. For questions only you can answer, the AI asks you with a recommended answer: `create-issue` asks in the session before it opens the issue, and `build` posts an exception card. With no such question, `create-issue` opens the issue without waiting |
| Request and scenarios | The issue body is the request; its format is in `skills/create-issue/SKILL.md`. `docs/features/` has one file per feature, recording the behaviour a user sees and its acceptance scenarios. s10x writes no `proposal.md`, `design.md` or `tasks.md` |
| Opening a PR or MR, opening an issue | `create-pr`, `create-issue`: the skills write only the content. s10x decides whether it goes to GitHub or GitLab, so each of the two skills has one version only |
| Delivery report | `delivery-report`: writes the delivery report when development is done, as the body of the PR description. Its reader is an engineer who took no part in the development; the main text reads in two minutes. The report's sections are in `skills/delivery-report/SKILL.md` |
| Prototype | A prototype is built outside the PR branch and never committed. The AI writes what it observed in the message of the commit that carries out the decision |
| Keeping the scope small | `build` meets the request with the fewest changes. After the implementation, `tidy` removes rough code and needless comments in the change, without changing behaviour. A `shortcut:` comment in the code marks a deliberate simplification that may need work later. The delivery report lists these under Followups |
| Verification on the app | `create-verification-skill` generates the verification skill in the target repo. When the repo has no feature files yet, it also writes the index and one feature file for each main feature. Before delivery, the verification skill runs once in full. When `build` finds no verification skill, it posts an exception card that asks whether to run `create-verification-skill` first, and runs it after you agree. The verification skill is required; `build` does not deliver on tests alone. `maintain-verification-skill` checks, by the scenarios in `docs/features/`, that the verification skill still works. It also reports each feature that has no feature file |
| Preventing repeated mistakes | `correct`: turns a mistake that keeps recurring into a check that stops it automatically |
| Independent review | Starts a subagent with none of the development history as the reviewer. The reviewer starts from the diff and the issue, and can read the related code, callers and tests. The reviewer reports three lists: blocking problems, other problems, and content that can be deleted, merged or simplified. In development, the reviewer looks at the verification results on the app, not at the PR description. The reviewer only reports; the author decides what to change. The author asks for another review only after fixing a blocking problem. The reviewer then reports which problems of the last round are not fixed yet, and whether there are new ones |
| Text for people | `writing`: the shared writing rules. Text for people, such as issues, PR descriptions and cards, follows it. Each skill refers to it instead of copying it. The rules for polishing text are there too |
| Posting to GitHub | `post`: scans for secrets with gitleaks before a push or a post. The posted text has no keyword that closes an issue. `post` also holds the exception card template and the rules for reading replies. The common rules of the Gate card follow the structure of i-have-adhd, a set of writing principles that make a text clear at a glance and leave the reader knowing the next step. `post` hands cards to the CLI's card command, which collapses earlier cards of the same stage |
| Release | release-please on GitHub, semantic-release on GitLab |

**Where each document lives, and in what format** (s10x sets only the formats it reads and writes itself; everything else keeps its tool's own format):

| Document | Where | Format | Who sets the format |
| --- | --- | --- | --- |
| Request, completion conditions, record of your decisions | issue body | Markdown | s10x (`create-issue`) |
| Acceptance scenarios | `docs/features/<feature>.md` | Markdown | s10x (`feature-files`) |
| Verification evidence | The files: `.s10x/evidence/<number>/` in the worktree, outside git, until ship removes the worktree. The verification report: a comment on the PR. The delivery report's screenshots: PR attachments, which GitHub cannot delete. People with read access see both on a private repo, and anyone sees them on a public repo. Both stay after the issue closes. Screenshots that the repo's CI keeps: the CI artifact, until it expires | command output, PNG and other images | the verification skill |
| UX flows, error screens, empty screens | scenarios in `docs/features/` | Markdown | s10x (`feature-files`) |
| Design system | tokens and components in the code | code | not set |
| Long-term UX research | `docs/ux/` | Markdown | not set |
| Status comment, cards, reply records | issue comments | Markdown with the s10x marker | s10x |
| PR description | PR or MR | Markdown (produced by `delivery-report`) | s10x |
| Full test report | CI artifact | the test tool's own format (JUnit XML, Playwright HTML and so on) | the test tool |
| Release notes | release | produced by the release tool | the release tool |
| Repo config, profile | `.s10x.toml`, `~/.config/s10x/profile.toml` | TOML | s10x |

## Appendix E: Commands, skills and installation

### Commands you use

| Command | Purpose |
| --- | --- |
| `s10x init` | Set up a new repo, set up an existing repo on a new machine, or update the setup (can run again) |
| `s10x doctor` | Check the setup (Appendix B) |
| `s10x next [--agent-profile <name>] [--model <model>] [--effort <level>] <issue> [reply]` | Start an issue, reply to a card, or restart a stuck stage. `--agent-profile`, `--model` and `--effort` set the agent profile, model and effort of the issue's later sessions. `s10x handoff` takes the same options |
| `s10x list [--status <status>,... \| -s <letters>]` | List this repo's issues and their status by label. Can filter by stage, waiting for you, not started or closed. In a session, use `/s10x:list` |
| `s10x info <issue>` | Print one issue's details: stage, status comment, worktree, PR, the card waiting for a reply, and the command that attaches to its session. Read-only. In a session, use `/s10x:info` |
| `s10x inbox [--push]` | See whether anything waits for you. `--push` is for the push schedule (section 7) |
| `s10x triage [--agent-profile <name>] [--model <model>] [--effort <level>] [--dry-run <issue>...]` | Judge whether issues that have not started can start, and start those that can. For a schedule (section 7, "Automatic start"). `--dry-run` judges only the given issues and prints the results |
| `s10x run [--authorization <file>] [--goal <file>] <model and effort options> [<goal>]` | Start a run toward a goal with an orchestrator session. Without a goal, start a new orchestrator session for the open run. `s10x run --stop` stops the run (section 7, "A run toward a goal") |
| `s10x board` | Print the open run: the goal, the list, the authorization, the state of each issue, the merge order, the shared blockers and the orchestrator's records. Read-only |
| `s10x metrics [--json]` | List each issue's flow metrics and a summary from GitHub's existing records: time in each stage, waiting time, Gate rounds sent back, exception cards, defects after release and the completion rate. Read-only. `--json` prints the same data |
| `s10x update` | Update the CLI and the plugin |
| `s10x --version` | Show the version, channel and commit of the CLI and the plugin |

The AI and the launcher also call s10x commands you do not use directly: `s10x handoff <issue> [reply]` for handoffs, and the commands that change stage labels, post cards, write replies, count test changes, and start and end sessions.

**Skills**: the s10x plugin packages these skills: `next`, `list`, `info`, `handoff`; the stage skills `build` and `ship`; the shared `sharpen`, `tidy`, `feature-files`, `create-pr`, `create-issue`, `create-issue-and-start`, `delivery-report`, `review`, `writing` and `post`; `triage`, which judges whether an issue can start; `setup`, which sets up `.s10x.toml`; `run`, which orchestrates a run; and `create-verification-skill`, `maintain-verification-skill` and `correct`. Who calls each skill:

- Only you call `next`, `list` and `info`.
- You call `create-issue` and `create-issue-and-start`, or the AI calls them when you ask or agree. `create-issue-and-start` runs `s10x next` after it opens the issue, to start it. `build` does not call them.
- You or a skill call `handoff`.
- The judging agent of `s10x triage` calls `triage`, and you can call it directly. It only prints its judgement and writes nothing.
- The setup agent of `s10x init` calls `setup`, and you can call it directly.
- Only the orchestrator session that `s10x run` starts calls `run`.
- You call `create-verification-skill`. `build` also calls it after you agree on an exception card, when it finds no verification skill.
- Only you, or a schedule you set up, call `maintain-verification-skill`. With `--unattended`, it asks nothing and records its findings on one issue with `s10x-hold`.
- Only you call `correct`.
- `build` calls `tidy`, `create-pr` and `delivery-report`, and you can call them directly.
- You can call the stage skills directly with `/s10x:<skill>`. next and the rules for reading replies also make the AI call a stage skill.
- Skills call the other skills; they do not appear in the `/` menu.

The plugin has hooks on six events:

- `SessionStart`, after the AI tool compacts the session: remind the AI to finish the step at hand and hand off.
- `PreToolUse`, before each Bash command in a repo where `s10x init` ran: scan what a `git push` or a `gh` command would send with gitleaks. When the scan finds a secret or cannot check something, block the command and say why.
- `UserPromptSubmit`, when a session that s10x started gets a prompt: record that the session received its first prompt. `s10x handoff` and a run read this record to see that the new session took over or started.
- `Stop`, when a session ends its turn: end the old session of a handoff. When the turn printed no handoff note, first ask the AI to print it. In a run, make a session that stopped too early go on once (section 7).
- `PermissionRequest`, in a run: decline the permission request (section 7).
- `StopFailure`, when a session stops at a rate limit: record the stop, so that `s10x _run wait` reports it.

**Principles for writing skills**:

1. Simple: the fewest rules that make the normal path work. Before adding a rule to fix a problem, try deleting or changing an existing one.
2. DRY: each rule lives in one place. Other skills call the skill that holds the rule instead of copying it. The called skill defines its own inputs. The caller only says when to call it, as in "Run the `s10x:review` skill".
3. General: write for any repo and any issue. Never add a rule for one case met in a test.
4. Skills are written in English.
5. Plain sentences: follow the Controlled Language principles in the `writing` skill.

**Installation**:

- The one-line install command downloads `install.sh` from the repo root and runs it. `install.sh` downloads the prebuilt CLI for the platform from the stable channel's GitHub release, checks it against the release's `SHA256SUMS`, and installs it to `~/.local/bin`. Then it adds the marketplace with `claude plugin`. Finally it installs the s10x plugin at user scope. Later, `s10x update` updates them. Prebuilt binaries exist for Linux and macOS, on x64 and arm64. On another platform, the install stops and prints the `cargo install` command that builds the CLI from source.
- The s10x git repo is itself a plugin marketplace. `s10x init` installs neither the s10x plugin nor any tool. When a tool is missing, init only lists it.

**What `s10x init` does** (it can run again. init changes only s10x's own sections. Before writing, init shows all changes at once and asks once. With `--noconfirm`, init does not ask):

1. Checks the required dependencies: Claude Code, git, a signed-in `gh` and gitleaks. For a missing dependency, init only prints the install command or a link to instructions; it installs nothing. When a required dependency is missing, init stops.
2. Fetches origin's latest state. When any of these holds, init stops without writing:
   - origin is not on GitHub.
   - `gh`'s default repo is not origin.
   - The main working tree is not on the default branch.
   - The default branch differs from origin.
3. After you agree, init writes the changes below. With `--noconfirm`, init still prints the changes, does not ask and writes them. Without a terminal and without `--noconfirm`, init only prints the changes and writes nothing.
   - When there is no `.s10x.toml`, it creates the file with the usable workflows and the `lint` and `smoke` the setup agent proposes; the other keys are commented examples (Appendix A). When `.s10x.toml` exists, it keeps the file and does not start the setup agent.
   - It creates the missing labels.
   - It adds or updates the `## s10x` section in `AGENTS.md`. When there is no `CLAUDE.md`, it creates one that holds only `@AGENTS.md`.
   - It adds `.worktrees/`, `.s10x/evidence/` and `.s10x/rules/` to git's local exclude list.
   - It writes the git `pre-push` hook that scans each push, and keeps the hook that was there. When `core.hooksPath` is set, it writes no hook.
   - It adds the missing `launcher`, `attach` and `send` to the profile, as Appendix A says.
4. No commit: init prints one command line for you to check and run. The line creates a new branch, commits these files, pushes, opens a PR and switches back to the default branch. While the init PR is not merged, init does not write the repo's files again.
5. Records that this clone ran init, adds the main working tree's path to the repo list `~/.config/s10x/repos`, and finally runs `s10x doctor`.

**`s10x update`** (it never changes files in a repo directly):

1. Uses the s10x marketplace source that Claude Code recorded as the update source. Without asking, downloads the prebuilt CLI of the current channel, checks its checksum and replaces the running binary. `--stable`, `--beta` and `--canary` switch the channel. With `--channel <branch>`, update builds the CLI from source from that branch and installs the plugin from it instead. When that fails, update stops and the binary stays the same.
2. Updates the s10x marketplace. Shows the s10x plugin's current and newest commits, and the titles of the commits between them that change plugin files. Then updates the plugin at user scope directly.
3. Reads the repo list and lists the repos whose `## s10x` section in `AGENTS.md` differs from the new version or does not exist. update tells you to run `s10x init` in these repos. When there are such repos, update also prints a prompt for a coding agent. The prompt lists these repos, and points to the [migration notes](./migrating.md) in the marketplace clone of this update. The migration notes hold the agent's steps.
4. When it runs in a repo that ran init, it finally runs `s10x doctor`.
