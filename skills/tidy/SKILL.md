---
name: tidy
description: Clean up rough code and needless comments in a branch's changes without changing behaviour. Used by build after implementing. Also run it by hand on any branch.
argument-hint: "[base branch]"
---

Clean up the changes on the current branch. The scope is the diff against the base branch, including uncommitted changes. When an argument is given, the base is that argument. Otherwise, the base is the repo's default branch.

## What to change

Change only lines the diff adds or changes:

- Comments that restate the code or differ from the file's style, and commented-out code.
- Defensive checks and try/catch blocks that are unusual on a trusted code path.
- Casts that only get around the type checker.
- Deep nesting that an early return makes flat.
- Other code that differs from the patterns in the file and the code around it.

## What to keep

- License and copyright headers.
- Comments on behaviour forced by an external dependency, platform or protocol that the code cannot make obvious.
- Doc comments that define a public API.
- Issue links that explain a limit the code cannot express.
- `shortcut:` comments.

A comment may explain surprising behaviour in this repo's own code. Delete it and make the code show the behaviour instead, such as by renaming a local name or extracting a function within the diff. When that needs more than a small edit, keep the comment and tell the caller where it is.

## Rules

- Never change behaviour. Run the tests that cover the changed files before and after. Their results must match.
- Make small edits, not rewrites.

Report the files you changed and the number of comments you deleted, in one to three sentences.
