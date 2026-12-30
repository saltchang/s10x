---
name: list
description: List the repo's s10x issues with their status - designing, building, shipping, waiting for you, new or closed - by running the s10x CLI.
argument-hint: "[--status <status>,... | -s <letters>]"
disable-model-invocation: true
---

Run `s10x list $ARGUMENTS` in the repo and print its output exactly as it is, in a code block.

When the `s10x` command is not found, tell the requester that `/s10x:list` needs the `s10x` CLI. Say that the install command in the s10x README installs it, then stop. Never list the issues another way.
