---
name: sharpen
description: Settle what a request or an s10x issue leaves undecided without waiting for the requester - answer from the repo, prototype what an experiment can settle, and leave only the questions the requester alone can answer, each with a recommended answer. Used by create-issue and build.
argument-hint: <issue number | request>
user-invocable: false
---

Settle the undecided points of: $ARGUMENTS

The argument is an issue number `<n>`, or the text of a request that has no issue yet. For an issue, work in the worktree `.worktrees/s10x/<n>` of the repo's main working tree. Run the `s10x:writing` skill and follow it. Never stop in the session to wait for the requester.

1. Make the request deeper, not bigger. Answer these four questions from the code, the data and the logs, not from summaries of them:
   - What would a senior practitioner do here that the request does not ask for?
   - Which material would they start from, before anyone summarised it?
   - Which methods and tools would they use?
   - What evidence, apart from your word and the requester's, would show that the result is right?
2. List what the request leaves undecided about the requirements, the UX when the change touches a screen, and the technical choices. Include what step 1 shows is missing.
3. Handle each point by the first case that applies:
   - The answer would not change what gets built: drop the point.
   - The repo's code, its docs or common practice answers it: decide it yourself.
   - An experiment can settle it, such as a measurement or a side-by-side build: prototype each option, observe, and pick by what you observed. Commit none of the prototypes. When there is a PR branch, build them outside it.
   - Only the requester can decide it, such as a product or preference choice: write it as a question with a recommended answer. What they chose in another repo is a recommended answer, never a decision for this one.
4. Return to the caller the decisions you made and the questions with their recommended answers. For a choice settled by a prototype, add what you observed.
