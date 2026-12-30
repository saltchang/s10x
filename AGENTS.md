# AGENTS.md

s10x is a lightweight AI development workflow. An issue moves through build and ship, with no spec written first. When the requester must see a screen or a flow before they decide, an optional design stage comes before build. The AI stops only at cards that need the requester. The core principles, the decisions with their reasons, the known limits and the roadmap are in `docs/decisions.md`. Before changing workflow behaviour or adding a skill, read it.

## Where the project is

s10x is in early development, before version 1.0. It supports Claude Code and GitHub only. Run an issue with `/s10x:next <n>`. It runs the stage the issue is in. The `s10x` CLI is required. `s10x next <n>` prepares the issue's worktree, starts a session running `/s10x:next <n>`, fast-forwards the default branch and cleans up after the issue is closed. The skills call its internal commands to change stage labels, post cards and record replies. The skills do everything else themselves. Work that has no skill yet still follows the same flow by hand: an issue, then a PR.

## Layout

- `cli/`: the `s10x` CLI, in Rust. `cli/protozero/` holds the Node.js engine of `s10x protozero`, which the binary carries.
- `examples/prototypes/`: the example prototype, which the tests of `s10x protozero` use.
- The repo root is a Claude Code plugin (`.claude-plugin/plugin.json`). Each skill is `skills/<name>/SKILL.md`. The plugin's hooks are in `hooks/hooks.json`.
- The s10x issue format lives only in `skills/create-issue/SKILL.md`. The repo has no GitHub issue template.
- `evals/`: cases that measure how well any coding agent works with the skills, and `evals/run.sh`, which runs them.
- `docs/features/`: one file per feature a user sees, with its acceptance scenarios. Update it only when that behaviour changes.

## Testing a skill

Run the tests and test each skill you change as `CONTRIBUTING.md` says.

## Writing skills

1. Simple: the fewest rules that make the normal path work. Before adding a rule to fix a problem, try deleting or changing an existing one.
2. DRY: each rule lives in one place. Other skills run the skill that holds it instead of copying it. The called skill defines its own inputs. The caller only says when to call it, as in "Run the `s10x:review` skill."
3. General: write for any repo and any issue. Never fit a rule to one case from a test run.
4. Plain sentences: follow the Controlled Language principles in `skills/writing/SKILL.md`.

## Rules

- This repo is public: keep personal names, accounts, hostnames and company details out of every file, issue and PR. Exception: the README, `install.sh`, `.claude-plugin/plugin.json` and `.claude-plugin/marketplace.json` may name this repo's GitHub path. The marketplace's `owner.name` may name the repo owner. `LICENSE` may name the repo owner as the copyright holder. `THIRD_PARTY_NOTICES.md` may name the authors and copyright holders of the content it lists.
- The core stays environment-agnostic. Anything specific to a machine, tool install or organisation belongs in repo config or the device profile, not in skills. `docs/configuration.md` describes both.
- Minimal: make the normal path work well. For unusual cases, the AI stops and asks the requester.
- Scan anything posted to GitHub with `gitleaks` first.
- Commit and PR titles use Conventional Commits. Reference issues as `Refs #N`. The workflow closes issues, so leave out `Closes` and `Fixes`.
- After a PR merges into the default branch, run `scripts/wait-canary.sh <merge commit>` as a background task. It waits until the canary release contains the merge commit, then runs `s10x update --canary`. When it fails, report the failure in the session only. Closing the issue does not wait for it.
- Language:
  - Issues and PR descriptions can be in any language. The AI writes them in the language it uses with the requester.
  - PR titles and commit messages are in English.
  - Docs that people read, other than `docs/features/`, are in English, with a Traditional Chinese version named `<name>.zh-TW.md` next to each. The English version is the main one. The two versions link to each other. Change both in the same PR.
  - Code, skills and the feature files under `docs/features/` are in English.
- Docs never cite this repo's issue or PR numbers. Describe the change itself instead.

## s10x

This repo uses s10x. Each issue moves through build and ship. The design stage before build is optional and runs with `/s10x:design <issue number>`. The AI stops only at cards that need a person. Run an issue with `/s10x:next <issue number>`. Before you write docs, commit messages or code comments, or post text to an issue or PR, run the `s10x:writing` skill and follow it. Add instructions for one stage under a `## s10x: <stage>` heading, such as `## s10x: build`. `s10x init` leaves those sections alone. A standing rule for the sessions that work on issues is one file in `.s10x/rules/` of the repo's main working tree. Only the requester, or a session that manages several issues for the requester, adds one. Such a session deletes only the files it added.
