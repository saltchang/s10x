# Decisions and roadmap

[繁體中文](decisions.zh-TW.md)

This document holds what the code and the skills cannot tell you: the core principles, the decisions with their reasons, the known limits and the roadmap. [The feature files](features/README.md) describe what s10x does. [Configuration](configuration.md) describes its settings. The research behind the design is in [the research notes](ai-development-workflow-research.md).

## Core principles

The goal: at any moment, you know within 3 seconds whether anything needs you.

1. **Only the normal path works well.** In an unusual situation, the AI stops and asks you with a card. s10x does not write a rule for each situation.
2. **No spec first.** The issue is the request, and the design of the code goes straight into its structure. This holds for development also after a design stage: an approved prototype says what the product looks like and how it behaves, not how to build it.
3. **State lives only on the issue and in the repo.** No output stays only in an AI conversation or on one machine, so the work can go on from another machine or another session. Verification evidence other than the report and its screenshots is the exception, because it serves only the acceptance of one change.
4. **You look at results, not code.** Development has one planned stop, the acceptance of the finished work. The optional design stage has cards of its own, because you decide there by using a prototype.
5. **You read cards, not the AI's conversation.**
6. **The core is not tied to an environment.** Settings of a machine, a tool or an organisation go into the configuration.
7. **Text for people follows one set of writing principles.**

## Decisions

### Issues and stages

- **One issue has one branch and one pull request, without sub-issues, and each stage has at most one Gate.** The design Gate accepts the prototype, and the Gate of build accepts the finished work. You accept the issue as a whole each time.
- **`create-issue` does not ask you to confirm the completion conditions.** For a clear request, a confirmation only adds a wait. The issue marks each condition the AI added, so you can check those afterwards.
- **The AI hands off to a new session after a compaction.** After a compaction, the AI easily forgets earlier decisions, stops following rules and drifts from the reply language.
- **A finished session stays open.** You can look back at what the AI did.
- **The AI updates one status comment in place.** A new comment for each update would notify you each time.
- **A program counts the changes to tests, not the AI.** The author of a change does not report on its own tests.
- **Tests that CI runs on the pull request and that the change does not affect do not run locally.** Build waits for CI before the Gate card, so a local run would only repeat it.
- **Build works on this machine first, and CI is the last check before the merge.** Fixing problems through CI costs one CI run and one wait for each fix.
- **Build fixes only the problems that it can reproduce and that block the merge.** They are an unmet completion condition, broken existing behaviour, and a risk to data, security or a release. Build lists every other problem, and you decide, because fixing them all can take longer than the change itself.
- **One full review covers the whole change, and later reviews cover only what changed since.** A small fix rarely breaks what it does not touch, so another full review costs more than it finds. Issues that touch sign-in, stored data or a migration get no extra full review, because their risks are blocking problems in the one full review.
- **A release includes other unpublished changes of the default branch without asking.** A release cannot pick one issue's change, and you already accepted the others. Changes left from a failed release are the exception.
- **Dependency updates do not go through s10x.** Dependabot or Renovate handles them.

### Design

- **The design stage is optional.** Most changes follow a pattern the product has, and a prototype for them only adds a wait. s10x suggests a design only when you must see or use something before you can decide, such as a new page or another order of steps. The size of the change does not count. A new value in an existing style, such as a padding, needs no design, also when many pages share the style.
- **The result is a standard that you approved, not a specification.** The issue holds the goal, the scope and the decisions. s10x writes no PRD, UX spec or handoff document next to it, because two sources for the same decision drift apart.
- **The approved design is one commit, and the issue records it.** The pull request keeps this commit available after its branch is deleted, so any clone can open the design later.
- **`prototypes/` on the default branch holds only approved designs that still wait for development.** Development deletes the pages it finished. A design that nobody will develop is deleted too. After a release, the product itself is the standard, and nobody keeps a prototype in step with it.
- **The AI never changes an approved design on its own.** It asks with an exception card, and the issue records what you agreed to. You can go back to the design stage at any time.
- **The product does not reuse the code of a prototype.** The code and the made-up data only have to show the design.

### Sessions

- **s10x implements no launcher.** An interactive session needs a terminal, and people provide one in different ways.
- **The command templates take only values that s10x generates.** Text from an issue or a reply in a shell command could run as a command.
- **s10x does not set the AI tool's permissions.** The AI tool's own settings manage them.
- **A session you start yourself does not count toward `max_sessions`.** You already decided to start it.

### Runs

- **A run with a goal needs an explicit model and effort.** Claude Code's defaults can change with an update, also during a long run.
- **A run stays open while an issue waits for you.** Waiting uses no tokens.
- **The kinds of card the orchestrator may reply to do not change during a run.** The orchestrator posts with your account, so s10x cannot tell its edit from yours.
- **s10x never ends a session that you opened yourself.** You may use it for other work. This holds when an issue closes and when another session replaces yours as the orchestrator.
- **A session becomes the orchestrator only when you ask.** From then on, s10x declines its permission requests, and it acts with your authorization.

### Prototypes

- **Each page of a prototype becomes one HTML file with everything inside, in the preview as in the export.** Some sharing services serve pages in a CSP sandbox, where a page cannot load scripts and fonts from its own server. One way to build a page also keeps the export the same as the preview.
- **Pages know nothing about Protozero.** A page reads its state from its address and links to other pages by file name. The product repo can keep its prototypes without Protozero.
- **The CLI carries the engine and installs it outside the repo.** The product repo can use any language and needs no `package.json`.
- **A terminal page is a web page of cells, and runs no terminal program.** The design comes before the program. One module sets the width of each character for the preview and for the text export, so both show the same columns.
- **The text export refuses what it cannot lay out.** It works without a browser, so it knows only a few elements and classes. A text that differs from the preview without a message would make an agent build the wrong screen.

### Security

- **An issue comment never counts as a reply.** The AI uses your account, so it could post a comment that pretends to be you.
- **The list of approvers comes only from the default branch.** Otherwise a pull request could add its own approver.
- **Deployments and rollbacks run only in CI.** The AI triggers them and reads the results, so its environment needs no credentials that can write to production. Give it none.
- **The profile holds no credentials.** You can then sync it with your dotfiles. The URL of the push webhook counts as a credential, so it has its own file. Keep the credentials of a scheduled command in a file that only you can read, and out of your dotfiles.
- **A push only reads issues.** Its token needs only read access. When two machines push by mistake, the worst result is duplicate notifications.

## Known limits

- **A bare `approve` easily becomes an approval without a check.** s10x does not tell the two apart.
- **The more rules, the less the AI follows them.**
- **s10x does not see sessions on other machines.** Two machines can work on the same issue at once. When their commits conflict, git rejects the later push, but both sides can post cards. Schedule `s10x triage` for a repo on one machine only.
- **`needs:human` does not say who handles the issue.** When several people work on a repo, agree on that yourselves.
- **s10x is not verified with AI tools limited to a company's internal models.** Whether they can load the skills is unknown.
- **A session that ends abnormally does not notify you right away.** `s10x inbox` lists the issue as stuck only after `stale_hours`. When the session ends between a deployment and its smoke test, s10x does not find a broken service. Monitor a deployed service with a scheduled CI workflow of your own.
- **`s10x triage` can judge an issue wrongly.** Before you schedule it, judge past issues with `s10x triage --dry-run <issue>...` and compare the results with what you did.
- **`s10x triage` does not remove a blocked-by relation it added.** When a judgement changes, remove the relation on GitHub yourself.
- **A finished session uses memory until s10x ends it.**
- **You cannot take back a screenshot that the delivery report uploaded.** Check the screenshots at the Gate, above all on a public repo.
- **The worktree lives inside the repo.** The AI in a worktree also reads `CLAUDE.md` and `AGENTS.md` of the main working tree. When an issue changes these files, the AI sees both versions.
- **The Gate prevents mistakes in the flow, not a hijacked AI.** Every stage leaves out what accounts other than approvers wrote on the issue. A prompt injection can still reach the AI through other content, such as the repo's files. The session uses your account's token, so the AI can then fake your reply or merge directly. Branch protection cannot prevent this, because the AI and you use the same account. The real fix is separate identities, which the roadmap lists.
- **s10x does not limit what the session's token can reach.** To limit the damage of a hijacked AI, use a token that reaches only the repos you work on.
- **CI keeps only one waiting release.** While one release runs and one waits, a new trigger makes CI cancel the waiting one. The ship stage of the cancelled release sees `cancelled`. Whether its changes go out with the next release is not tested. [Configuration](configuration.md#how-ci-queues-releases) has the test record.

## Roadmap

These items have no order and no date:

- GitLab, with `glab` and GitLab CI.
- Codex: the plugin, starting sessions with Codex, and a test of whether it can use git without skipping permission prompts. Codex sessions do not support Remote Control.
- Jira, Notion and a local tracker such as Backlog.md.
- Several profiles on one machine, such as one for personal use and one for work.
- Preventing two machines from working on the same issue.
- A check that the AI left its state before it ends, in sessions outside a run.
- An inbox item for an issue you replied to when no session goes on with it.
- Marking an approval as unverified when it comes too soon after its card.
- Quota management and a scheduled local health check.
- Cross review: Codex reviews what Claude wrote, and the other way round.
- Claude Code cloud sessions, which cannot fully use `gh`, and AI tools without plugin support.
- Separate identities: the AI uses an account that cannot approve, and you approve by replying on the issue.
