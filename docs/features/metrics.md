# Flow metrics

`s10x metrics` reads a repo's issue history from GitHub and shows how work flows. For each issue, it counts the hours in each stage and the hours spent waiting for the requester. It also counts the Gate round trips, the exception cards, and the returns from ship to design or build. A summary comes last. It changes nothing. `--json` prints the same numbers as JSON.

## Sub-features

- `metrics-row`: prints one line for each issue, in this order: the outcome, the stage it stopped at, the total and waiting hours, the hours of each stage, the Gate round trips, the exception cards, the returns from ship, the cards, whether a defect followed the ship, and the title.
- `metrics-design`: counts the design stage as a stage of its own. A design card does not count as a Gate round trip.
- `metrics-outcome`: puts each issue in `done`, `not started`, `unfinished` (closed without being done) or `in progress`.
- `metrics-defect`: marks a defect when a shipped change needed a fix within 14 days. A change needed a fix when any of these holds:
  - its pull request was reverted;
  - a rollback ran;
  - an approver opened a `fix` issue that mentions it.
- `metrics-summary`: after `Summary`, prints the count of each outcome, the completion rate, and the medians and totals of the closed issues.
- `metrics-json`: prints one object with `issues` and `summary`.

## How to get to it (user POV)

- Run `s10x metrics` or `s10x metrics --json` in a repo.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`.
- Test issue `<n>` has `stage:building` and a card, set by `s10x _stage <n> building` and `s10x _card <n> build <file>`.
- `$HOME/s10x-verify-outside` is an empty directory that this run created, outside any git repo.

Scenarios:

- **Table.** Run `s10x metrics`. The first line is `Times are in hours`. One line starts with `#<n> in progress stopped at building |` and has the hours of `designing`, `building` and `shipping`, in this order. After a blank line come `Summary` and a line that starts with `issue`. The exit code is `0`.
- **JSON.** Run `s10x metrics --json > metrics.json`, then `python3 -m json.tool metrics.json`, which succeeds. The entry with `"number": <n>` has `"outcome": "in_progress"` and `"stopped_stage": "building"`. `summary.issues` equals the number of lines in the table that start with `#`.
- **Read-only.** `gh issue view <n> --json labels,comments` gives the same result before and after both runs.
- **Outside a repo.** Run `s10x metrics` in `$HOME/s10x-verify-outside`. Standard error starts with `s10x:`, and the exit code is `1`. Then delete the directory with `rmdir "$HOME/s10x-verify-outside"`.

## Gotchas

- The hours grow over time, so two runs give different results. Compare the form and the outcomes, not the hours.
- The command reads every issue of the repo, including old test issues. For a large repo it runs for a long time and uses GitHub API quota.
- `$run` is inside the checkout's git repo. Running the outside-a-repo scenario under `$run` does not test that case.
- When `$HOME` is inside a git repo, the outside-a-repo scenario does not test that case. Use another empty directory on disk that is outside any git repo.
