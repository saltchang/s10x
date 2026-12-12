---
name: handoff
description: Hand an s10x issue's work over to a session with a clear context - commit and push the work, run `s10x handoff` to start a new session that takes over while this one ends, or print the /s10x:next command to paste after /clear, then stop.
argument-hint: <issue number> [reply not handled yet]
---

Hand over the work on: $ARGUMENTS

The first argument is the issue number `<n>`. Any text after it is a reply or feedback from the requester that the work has not handled yet. A reply in this session to the latest card is not handled yet while the issue still has `needs:human`. Pass it on as the reply. Before you write anything a person reads, run the `s10x:writing` skill and follow it.

When all of these hold, do not hand over. Carry on with the work:

- You run this because the session was compacted.
- At the compaction, this session had made no commit.
- At the compaction, the worktree `.worktrees/s10x/<n>` (under the repo's main working tree) had no changes.

Otherwise:

1. When the worktree has uncommitted changes, commit them with `Refs #<n>`.
2. When the branch `s10x/<n>` has commits that origin lacks, push it with the `s10x:post` skill.
3. In the worktree, run `s10x handoff <n>`, followed by the reply in single quotes, with each `'` in it written as `'\''`.
4. Print the handoff note in the session only, never on the issue, then stop. Keep its 🔁 mark. Until your last message has this mark, the Stop hook keeps this session running once more.

   ```markdown
   🔁 Handoff: #<n> <issue title>
   Done: <what this session finished>
   Next: <where the work picks up>
   <last part>
   ```

   The last part depends on `s10x handoff`. When it exited with success, the last part names the new session. Under it, add as is each line printed after the session name, such as an attach command or why the terminal cannot be attached:

   ```markdown
   New session: <the session name s10x handoff printed>
   ```

   When it printed no reason that the terminal cannot be attached, add this line last:

   ```markdown
   This session ends now. A terminal that `s10x next` attached, or the shell that started this Claude Code, attaches to the new session. Attach any other terminal with the command above.
   ```

   When `s10x handoff` did not run or failed, the last part starts with the reason it printed. These lines follow. When there is a reply, put it after the command:

   ```markdown
   Run /clear, then paste:
   /s10x:next <n> <reply>
   ```
