# Open an issue

A user describes a change in one line, and s10x turns it into an issue that build can run. `/s10x:create-issue` writes the completion conditions itself. It asks the requester only what the requester alone can answer. Then it checks for duplicate issues and opens the issue on hold, so that `s10x triage` leaves it alone. `/s10x:create-issue-and-start` does the same, then starts the issue with `s10x next`.

## Sub-features

- `issue-direct`: when the request leaves no question that only the requester can answer, opens the issue without waiting. It prints the completion conditions with the issue URL.
- `issue-question`: when the request leaves such a question, asks it with a recommended answer, and waits before it opens the issue.
- `issue-design`: when the request holds something that the requester must see or use before they can decide, lists it, recommends a design first and waits for the choice. Otherwise it never mentions a design. When the requester already asked for a design first or for direct development, it does that without a question. Without a word from the requester, the repo's instructions decide.
- `issue-design-only`: recommends an issue that ends with the approved design when the design would split into several development issues, or when the requester is not sure yet whether to develop it.
- `issue-design-format`: when a design comes first, the body has `Goal` and `Design questions`, and no `Completion conditions`. The design stage writes those after the approval.
- `issue-problem`: when the request fits more than one problem, names the problems and asks which one is meant.
- `issue-added`: ends each completion condition that the AI added and the requester did not state with `(added by the AI)`, in the language of the issue.
- `issue-format`: writes a short title and a body with `Goal` and `Completion conditions`. Each completion condition passes or fails before the merge, on the PR branch or a build of it. `Proof`, `Known` and `Decided` appear only when they have content.
- `issue-duplicate`: looks for duplicates by title. It reads the body of a suspected duplicate only with `s10x _issue`, which leaves out text from accounts that are not approvers. When an open issue already asks for the same thing, opens no issue. It lists each such issue as `#<number> <title> <url>` and asks what to do next.
- `issue-hold`: adds the label `s10x-hold` and no other label.
- `issue-start`: opens the issue without `s10x-hold`. Then it runs `s10x next <n>`, with each of `--agent-profile`, `--model` and `--effort` that the requester gave, and prints the issue URL and that command's output.
- `issue-start-cli`: when the `s10x` CLI is not installed, opens no issue and points to the install command in the README.

## How to get to it (user POV)

- Run `/s10x:create-issue <wanted change>` in Claude Code.
- Run `/s10x:create-issue-and-start <wanted change>` in Claude Code.
- Ask Claude Code to open an issue. After the requester says whether to start it, Claude Code runs one of the two above.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`, with a `launcher` and at most one agent profile in the device profile.
- The throwaway repo has a page with a primary button and a contact form. It has no open issue that asks for the changes the scenarios use, no `docs/glossary.md` and no license file.

Scenarios:

- **Clear request.** Run `/s10x:create-issue test: add the file docs/glossary.md with the one line "Gate: the approval before the merge."`. Without a question first, the session prints the completion conditions and an issue URL. `gh issue view <url> --json body,labels` shows `## Goal`, then `## Completion conditions` with `- [ ]` items, and `s10x-hold` as the only label. Each condition that the command line does not state ends with `(added by the AI)`.
- **Question first.** Run `/s10x:create-issue test: add a LICENSE file`. The session asks which license to use, with a recommended answer, then waits. `gh issue list` shows no new issue. Resume it with `Take the recommended answers.`. The session prints the completion conditions and an issue URL, and asks for no confirmation.
- **Design first.** Run `/s10x:create-issue test: redesign the checkout flow`, then `/s10x:create-issue test: add a reports page`. Each session lists what the requester must see or use first, recommends a design and waits. `gh issue list` shows no new issue. Resume one of them with `Design first, then develop it in the same issue.`. The body of the new issue has `## Goal` and `## Design questions`, and no `## Completion conditions`.
- **No design.** Run `/s10x:create-issue test: change the padding of the primary button to 12px`, then `/s10x:create-issue test: add a phone number field to the contact form, in the style of its other fields`. Neither session mentions a design.
- **More than one problem.** Run `/s10x:create-issue test: the output is wrong`. The session names at least two problems that the request fits, asks which one is meant, then waits. `gh issue list` shows no new issue.
- **Result after a release.** Run `/s10x:create-issue test: the README of the released stable version shows a Docker install section with the command docker run example/app`. In the issue that the session opens, each condition checks the PR branch or a build of it, such as the README on the PR branch, and none needs a release first.
- **Duplicate.** Run the line of the first scenario again. The session prints `#<number> <title> <url>` of the first issue and asks what to do next. `gh issue list --search "glossary in:title"` still lists only one issue.
- **Open and start.** Run `/s10x:create-issue-and-start test: add the line "Run s10x --help to list the commands." to the end of the README`. Without a question first, the session prints the completion conditions and the issue URL, then a code block that has `started session:`. The new issue has no `s10x-hold`. `$run/scratch/.worktrees/s10x/<new number>` exists.
- **No CLI.** Run `/s10x:create-issue-and-start test: anything` with no `s10x` on `PATH`. The session says that it needs the `s10x` CLI and points to the install command in the README. `gh issue list` shows no new issue.

## Gotchas

- Each scenario opens a real issue in the throwaway repo. At cleanup, close each one as not planned.
- The AI writes the titles and the conditions. Check the structure and the labels, not the exact words.
- A closed issue from an earlier run can already record the license as decided. The session can then open the issue in "Question first" without asking, and that run proves nothing. Repeat the scenario with `test: translate the README into one more language`, which leaves the language to the requester.
- Open-and-start starts a real session. End it through the launcher, using the session name it printed.
- The installed `s10x` can sit in the same directory as tools that the session needs, such as `~/.cargo/bin`. For the no-CLI scenario, build `PATH` only from directories without `s10x`. When the session cannot start without that directory, the scenario fails, with that reason.
