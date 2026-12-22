# Skill evals

A contributor to s10x runs `evals/run.sh` to measure how well a coding agent works with the skills, before and after a change. The agent can be any program that reads a prompt and works in a directory.

## Sub-features

- `evals-run`: runs every case, or the case that `--case` names, three times or as often as `--runs` says. It prints how many runs of each case passed.
- `evals-agent`: starts the agent with the command in the git config key `s10x.evalAgent`. When the key is not set, it prints the command that sets it, then stops with exit code `2`.
- `evals-compare`: with two commits, runs the cases with the skills of each and prints both results side by side.
- `evals-blind`: shows the agent no file, directory or prompt that says it is being tested.
- `evals-offline`: gives the agent made-up GitHub data and no GitHub login.
- `evals-results`: keeps the answer, the check result and the files of each run in `evals/results/`.

## How to get to it (user POV)

- Set the agent as `CONTRIBUTING.md` says, then run `evals/run.sh` in a checkout.

## Driving it with verify-s10x

Preconditions:

- A checkout of this repo.
- The value of `s10x.evalAgent` is noted, so that it can be restored.

Scenarios:

- **Right answer.** Run `git config s10x.evalAgent "sh $PWD/evals/cases/triage/answers/right.sh"`, then `evals/run.sh --case triage`. The row `triage` shows `3/3`, and the exit code is `0`.
- **Wrong answer.** Do the same with `wrong-duplicate.sh`. The row shows `0/3`, and the exit code is `0`.
- **Two commits.** Run `evals/run.sh --runs 1 origin/main HEAD`. The heading has the short hash of each commit, and each case has one result under each.
- **No agent set.** Run `git config --unset s10x.evalAgent`, then `evals/run.sh`. Standard error says to set `s10x.evalAgent`, and the exit code is `2`.
- **Real agent.** Set a real agent as `CONTRIBUTING.md` says, then run `evals/run.sh --runs 1`. Each case has a result, and `output.txt` of each run in `evals/results/` has the agent's answer.

## Gotchas

- A real agent calls a model, so its results differ between runs. A failed case is not a broken runner. Read `check.txt` in the results of that run for the reason.
- When the agent exits with an error, the run counts as failed and the exit code is `1`. `errors.txt` has what the agent printed.
- An agent whose shell changes `PATH` at startup can find the real `gh` and `s10x` before the made-up ones. They cannot sign in, so the `review` case then lacks its data.
