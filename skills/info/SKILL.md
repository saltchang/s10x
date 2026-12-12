---
name: info
description: Show one s10x issue's details - stage, status comment, worktree, PR, waiting card and attach command - by running the s10x CLI.
argument-hint: "<issue number>"
disable-model-invocation: true
---

Run `s10x info $ARGUMENTS` in the repo and print its output exactly as it is, in a code block.

When the `s10x` command is not found, tell the requester that `/s10x:info` needs the `s10x` CLI. Say that the install command in the s10x README installs it, then stop. Never read the issue another way.
