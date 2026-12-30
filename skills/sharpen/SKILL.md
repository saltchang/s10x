---
name: sharpen
description: Settle what a request or an s10x issue leaves undecided without waiting for the requester - answer from the repo, prototype what an experiment can settle, and leave only the questions the requester alone can answer, each with a recommended answer, and the design questions they answer by using a prototype. Used by create-issue and build.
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
   - The requester must see it or use it before they can decide: write it as a design question. A design question is about a screen, which is a GUI or a terminal program that redraws the whole screen. There is one when the request does any of the following. The size of the change does not matter.
     - It adds a page or a flow.
     - It changes the steps of a task or how the information is organised.
     - It has several reasonable solutions on the screen, and the requester named none.
     - It gives a new look to the whole product, or to a component that several pages share.

     A change that follows a pattern the product already has is no design question. Neither is a new value for one property of an existing style, such as a padding, also when several pages share the style. Neither is a point that `Approved design` or `Decided` in the issue settles, or that the request says an approved design settles.
   - The repo's code, its docs or common practice answers it: decide it yourself.
   - An experiment can settle it, such as a measurement or a side-by-side build: prototype each option, observe, and pick by what you observed. Commit none of these prototypes. When there is a PR branch, build them outside it.
   - Only the requester can decide it, such as a product or preference choice: write it as a question with a recommended answer. What they chose in another repo is a recommended answer, never a decision for this one.
4. Return to the caller the decisions you made, the questions with their recommended answers, and the design questions. For a choice settled by a prototype, add what you observed.
