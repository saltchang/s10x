# s10x features

This directory records the s10x features a user sees, one file per feature. When a change alters behaviour a user sees, update that feature's file in the same change. `skills/feature-files/SKILL.md` holds the file format. `.claude/skills/verify-s10x/` says how to build, start and drive s10x.

## Feature files

- [Install and update](./install.md): `install.sh`, `s10x update` and `s10x --version`.
- [Set up a repo](./init-and-doctor.md): `s10x init`, `s10x doctor` and `/s10x:setup`.
- [Run an issue](./next.md): `s10x next`, `/s10x:next`, handoff and the session lifecycle.
- [Standing rules](./standing-rules.md): instructions in `.s10x/rules/` that every session that works on an issue follows.
- [Cards and replies](./cards-and-replies.md): Gate cards, exception cards, replies and the status comment.
- [Secret scan](./secret-scan.md): the gitleaks hooks before `git push` and `gh` commands.
- [Open an issue](./create-issue.md): `/s10x:create-issue` and `/s10x:create-issue-and-start`.
- [Design](./design.md): the optional design stage, from the design questions to the approved prototype.
- [Build](./build.md): the build stage, from reading the issue to the Gate card.
- [Pull request and delivery report](./delivery-report-and-pr.md): `/s10x:create-pr` and `/s10x:delivery-report`.
- [Ship](./ship.md): the ship stage, from approval to closing the issue.
- [Issue lists](./inbox-list-info.md): `s10x list`, `s10x info`, `s10x inbox`, `/s10x:list` and `/s10x:info`.
- [Triage](./triage.md): `s10x triage` and `/s10x:triage`.
- [Run issues toward a goal](./run.md): `s10x run`, `s10x board` and `/s10x:run`.
- [Flow metrics](./metrics.md): `s10x metrics`.
- [Protozero](./protozero.md): `s10x protozero`, which previews, exports and checks prototypes, and saves terminal pages as text.
- [Verification skill](./verification-skill.md): `/s10x:create-verification-skill` and `/s10x:maintain-verification-skill`.
- [Tidy](./tidy.md): `/s10x:tidy`.
- [Correct](./correct.md): `/s10x:correct`.
- [Repo checks](./repo-checks.md): `scripts/check.sh` and the CI that runs it.
- [Skill evals](./skill-evals.md): `evals/run.sh`, which measures how well an agent works with the skills.

## Shared preconditions

- The Launch and health check of `verify-s10x` are done. The CLI is built and `$run` exists.
- For the whole run, the built CLI comes first on `PATH`, and the skills' sessions also call it. Run `export PATH="<checkout>/cli/target/debug:$PATH"`. Then `command -v s10x` prints `<checkout>/cli/target/debug/s10x`.
- `$run/clone` is a clone of this repo's origin, made as "The CLI" in `verify-s10x` says. Scenarios that change only local state and write nothing to GitHub run there.
- A throwaway repo is a GitHub repo used only for tests, such as the test repo that `CONTRIBUTING.md` describes. Its issues, PRs, labels and merges can all be discarded. These docs do not name it.
- `$run/scratch` is a clone of the throwaway repo. In it, run `gh repo set-default <owner>/<repo>` so that it points to the throwaway repo itself. Then run `s10x init --noconfirm`.
- The following scenarios run only in `$run/scratch`, never in this repo itself:
  - opening an issue or PR;
  - posting a card or reply;
  - merging;
  - running triage;
  - starting a session.
- The account `gh` is signed in as is an approver of the throwaway repo.
- `<n>` is the number of the test issue that `verify-s10x` opened in the throwaway repo.

## Rules for running scenarios

- `s10x` commands run in the directory the scenario names. When it names none, they run in `$run/scratch`.
- The CLI writes errors to standard error as `s10x: <message>`, with exit code `1`. When the CLI cannot parse its arguments, the exit code is `2`.
- The CLI prints English. Strings in quotes must match exactly, punctuation included.
- `/s10x:<skill> <args>` means a non-interactive session started as "The skills" in `verify-s10x` says, with this line as the prompt. When the session asks a question, answer it with `--resume <session_id>`.
- Write prompts and answers in English. The skills translate card templates into the requester's language, so the scenarios expect English cards.
- Some scenarios start from a state that only a whole stage reaches. Set that starting state with internal commands, such as `s10x _stage <n> building` for the stage and `s10x _card <n> build <file>` for a card. Never use an internal command in place of the step the scenario checks.
- When a precondition does not hold, the scenario fails, with the commands run and the missing precondition written down.

## After the run

Clean up as the Cleanup of `verify-s10x` says. Also undo the scenarios' changes in `~/.config/s10x/`:

- delete the lines for `$run/clone` and `$run/scratch` from `repos`;
- delete the keys that `s10x init` added to the profile.
