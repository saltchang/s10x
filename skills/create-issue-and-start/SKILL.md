---
name: create-issue-and-start
description: Open a GitHub issue from a one-line description, then start it with `s10x next`. Use only when the requester asks for an issue or agrees to one you suggested, and has said to start it once it is open.
argument-hint: <what you want>
---

Open a GitHub issue and start it for this request: $ARGUMENTS

1. Run `command -v s10x`. When the `s10x` command is not found, tell the requester that `/s10x:create-issue-and-start` needs the `s10x` CLI. Say that the install command in the s10x README installs it, then stop. Open no issue.
2. Run the `s10x:create-issue` skill with the description. When it opens no issue, stop.
3. Run `s10x next <issue number>`. Add each of `--agent-profile`, `--model` and `--effort` that the requester gave, with its value. Print the issue URL, then the command's output exactly as it is, in a code block.
4. When the command fails, also print the command you ran, for the requester to run in a terminal, then stop. Never start the session another way. Never run a stage of the issue yourself.
