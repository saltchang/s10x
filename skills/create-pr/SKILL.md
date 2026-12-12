---
name: create-pr
description: Open a draft PR for an s10x issue's branch, or reuse the open one. Used by build. The requester can run it by hand.
argument-hint: "[issue number]"
---

Open a draft PR for issue $ARGUMENTS from branch `s10x/<n>`, where `<n>` is the issue number. Without an argument, take `<n>` from the current branch `s10x/<n>`, or else ask the requester.

1. If the branch already has an open PR, print its URL and stop. Never open a second one.
2. Write the title in Conventional Commits, describing what the issue delivers. Put `[issue #<n>]`, kept as is, right after the colon and space that end the type and optional scope. For example: `feat(install): [issue #112] add one-line install script`. Write the description as one sentence on what the PR will deliver, then `Refs #<n>`. Run the `s10x:writing` skill and follow it.
3. Run the `s10x:post` skill. Push `s10x/<n>`, then open the PR as a draft from `s10x/<n>` to the repo's default branch, with that title and description. Print its URL.
