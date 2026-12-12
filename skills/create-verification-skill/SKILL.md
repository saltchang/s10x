---
name: create-verification-skill
description: Generate a project skill that launches this repo's app, drives it the way a user does, captures evidence and cleans up - for any language or platform. Run it when the requester asks for it, or from build once the requester agrees on a repo with no `.claude/skills/verify-*/`.
---

Generate a project skill that the next agent follows to prove the app's behaviour. That agent reads it cold, in the middle of a task. It has never seen the app.

## 1. Learn the app from the repo

Answer each question from the code and docs on the current branch. Never copy a verification skill from another branch or worktree:

- Interface: what a user touches, such as a web UI, a CLI, an API or a desktop app. When there are several, pick the main one and note the rest.
- Launch: how the app starts locally, preferring the repo's own documented command. Note ports, environment variables, seed data and accounts.
- Drive: how an agent can operate it. Prefer the repo's own harness, such as Playwright specs or a test helper. Otherwise use a browser for web apps, a terminal session for a CLI, or HTTP for a service.
- Evidence: what can be captured, such as screenshots, terminal transcripts, response bodies, logs, exit codes and database rows.
- Isolation: whether two copies can run side by side, such as on other ports or data directories.

Ask the requester only what the repo cannot tell you. When build runs this skill, ask nothing: decide it yourself and return each such decision to the caller.

Verification uses test data and test accounts only, never real personal data or production secrets.

When the repo cannot build or start as it is, report the exact reason and stop without generating a skill.

## 2. Write the skill

Write `.claude/skills/verify-<app>/SKILL.md`, where `<app>` is the app's short name. The frontmatter has `name: verify-<app>` and a `description` naming the app, its interface and when to use it. The body has these five parts, each with this repo's real commands, selectors or paths and no placeholders:

- Launch: the command that starts the app from an empty data directory, including migrations and seed data. Say how to tell it is ready to use, not merely running.
- Health check: one read-only check of whether this running copy is worth driving. For example, it checks that our process owns our port and runs the right build.
- Drive: how to operate the app, using stable handles such as labels, routes, prompts or subcommands.
- Evidence: what to capture and where it goes, including how to capture each kind of presentation the app has, as the `s10x:review` skill says. Evidence goes to the directory the caller names. Give a default for when the caller names none. A proof takes the real user path. It captures the action and the resulting state. It checks side effects such as files written or rows added.
- Cleanup: stop only the processes and scratch state this run started, never by process name. Keep the evidence.

Write how to operate the app, never what it should do. The feature files under `docs/features/` hold the behaviour, so never copy their scenarios. Link to `docs/features/README.md` instead. When one feature needs care to reach, add a file named after it next to `SKILL.md`. That file says how to get there and what to watch for.

`SKILL.md` shows how to run each script the skill ships.

After you write the skill, run the `s10x:feature-files` skill.

## 3. Run it once before handing it over

Follow the generated skill end to end: launch, health check, drive one scenario from `docs/features/`, capture evidence, clean up. When a step fails, run the cleanup, fix the skill and run it again. Never hand over a skill that has not run end to end.

Report the skill's path, the scenario you drove and where its evidence is.
