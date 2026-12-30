# Design

The design stage is optional and comes before build. It makes a prototype in `prototypes/` that the requester uses in a browser, and asks with cards about each open design question. Once the requester approves the design, the issue records the approved commit, and build follows it. An issue can also end with the approved design. Ship then merges the prototype.

## Sub-features

- `design-start`: `/s10x:next <n>` runs the stage for an issue with `stage:designing`, and for an issue with no stage whose body has `## Design questions`. `/s10x:design <n>` starts it for any open issue. The issue gets `stage:designing`.
- `design-back`: when the requester asks for a design or for versions to choose from during build or at the Gate card, the issue returns to `stage:designing` without a question. The body then has `## Design questions`. An earlier approved design comes back from its commit.
- `design-rounds`: runs only the rounds that hold something undecided, in this order: problem, direction, look and detail. One choice, such as the look of one component, takes one card.
- `design-direction`: shows three plans in shades of grey. They solve the same tasks with the same made-up data, and each has other steps or another page structure. The card gives the main idea and the number of steps of each plan.
- `design-look`: shows one key screen in three styles.
- `design-detail`: completes the pages and the states of the chosen plan. A subagent that took no part in the design does the tasks in a browser, and the stage fixes each place where the flow breaks off before the design Gate.
- `design-current-page`: when the design changes a page that the product has, starts from that page as it is now.
- `design-terminal`: shows a terminal program as terminal pages of `s10x protozero`, which react to its keys.
- `design-card`: each card says how to open the prototype and recommends an answer. When `## s10x: design` in the repo's instructions says how to share a prototype, the card has the shared link.
- `design-gate`: the prototype of the design Gate holds only the chosen plan and passes `s10x protozero check`. When the design has one choice only, the card with the options is also the Gate, and `pick N` approves option N. The stage then deletes the other plans and changes nothing else. When the repo has CI, a card that can approve the design comes after the checks pass.
- `design-approved`: replaces `## Design questions` in the issue body with `## Approved design`, which has the full SHA of the approved commit and the commands that open the design. It also writes the completion conditions of the screens and the flow. The commands work in a new clone after the branch is gone.
- `design-then-build`: when development follows in the same issue, goes on with build on the same branch and the same pull request.
- `design-only`: when the issue ends with the design, goes on with ship. After the merge, the session lists the development issues it suggests, and opens only those that the requester picks.
- `design-from-ship`: when ship sends an issue that ends with the design back, merges the default branch, fixes what the card of ship reports and posts a new design Gate card. Ship never runs again without a new approval.

## How to get to it (user POV)

- Run `/s10x:next <n>` or `s10x next <n>` for an issue that `/s10x:create-issue` opened with a design first.
- Run `/s10x:design <n> [what to design]` in Claude Code.
- Ask for a design or for a few versions while build runs, or as the reply to a Gate card.
- Reply to a design card in the session, or with `/s10x:next <n> <reply>`.

## Driving it with verify-s10x

Preconditions:

- Run in `$run/scratch`. The throwaway repo has a small web page, a verification skill that opens it, and no `prototypes/` on its default branch.
- Node.js 22.18 or later and npm are on `PATH`, and the npm registry is reachable.
- Test issue `<n>` has no stage. It asks for a new page with a flow of at least two steps. Its body has `## Goal` and `## Design questions`, whose first sentence says that development follows in the same issue.
- Test issue `<m>` has no stage. It asks for the look of one button of the page. Its body has `## Goal` and `## Design questions`, whose first sentence says that the issue ends with the approved design.

Scenarios:

- **Direction.** Run `/s10x:next <n>`. When the session stops at a card of the problem round, take its recommendation with `/s10x:next <n> approve`. The issue has `stage:designing` and `needs:human`, and its latest card starts with `🟡 Needs you: design (direction) #<n>`. The card has a line that starts with `Open the prototype:`, and three options, each with its number of steps. In `.worktrees/s10x/<n>`, `prototypes/` has three plans, and `s10x protozero check` prints `prototypes: no problems`. The branch has a draft pull request and changes no file outside `prototypes/`.
- **Design Gate.** Reply to the cards of `<n>` with `/s10x:next <n> 'pick 1'` until a card starts with `🟡 Needs you: design (Gate) #<n>`. `prototypes/` on the branch has one plan, and `s10x protozero check` passes. The body of the issue still has `## Design questions`.
- **Approve, then build.** Run `/s10x:next <n> approve`. The issue body has `## Approved design` with a full SHA, has `## Completion conditions`, and has no `## Design questions`. The issue goes on with `stage:building` to a card that starts with `🟡 Needs you: Gate (acceptance) #<n>`. That card has the line `Differences from the approved design:`. The same pull request is ready, and none of its files is in `prototypes/`.
- **Back from the Gate.** Run `/s10x:next <n> 'Make a few versions of the first step so that I can choose'`. No card asks whether to switch. The issue has `stage:designing`, its latest card is a design card, and the prototype has the pages of the approved design again.
- **One choice, design only.** Run `/s10x:next <m>`. The first card has options and says that the reply approves the design. Run `/s10x:next <m> 'pick 2'`. The commits after the card's `Based on:` commit only delete files of the other plans, or their components. The issue is closed with `stage:shipped`. `prototypes/` on the default branch has one plan. The session lists the development issues it suggests, or says that there is none, and `gh issue list` shows no new issue.
- **Back from ship.** Open an issue like `<m>`, approve its design, and stop the session before the merge. Push a commit to the default branch that changes a file of the prototype in another way. Post a card with `s10x _card <number> ship <file>`: a ship exception card that names the conflict and has going back to development as its only option. Run `/s10x:next <number> 'pick 1'`, then `/s10x:next <number>` when the first session hands off. The branch has the default branch's commit. The body has `## Design questions` again, and the latest card starts with `🟡 Needs you: design (Gate) #<number>`. The pull request is not merged.
- **Open the approved design later.** Clone the throwaway repo again. Run in it the commands under `## Approved design` of issue `<m>`, although origin no longer has the branch `s10x/<m>`. `s10x protozero` prints the address of the preview, which shows option 2.

## Gotchas

- One issue takes several sessions that each run for tens of minutes. Run one at a time. Stop each preview that a session left.
- When the AI settles the look or the detail round from the product's own style, those cards do not appear. Check the order of the rounds that ran, not their number.
- The first run of `s10x protozero` installs its engine. Without the network, the stage posts an exception card, and the scenario fails with that reason.
- The AI makes the plans and writes the cards. Check the files, the labels and the structure of the cards, not the wording.
