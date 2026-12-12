# Tidy

`/s10x:tidy` cleans up the current branch's changes without changing what the code does. It deletes or rewrites this rough code:

- comments that repeat the code;
- code that is commented out;
- unusual defensive checks;
- casts that only quiet the type checker;
- needless nesting.

It keeps licence headers, comments that explain rules from outside the repo, documentation of public APIs, and `shortcut:` comments. Build runs it after writing a change.

## Sub-features

- `tidy-scope`: changes only the lines that the branch added or changed against the base, uncommitted changes included. The base is the branch given, or the default branch when none is given.
- `tidy-clean`: deletes or rewrites the rough code listed above.
- `tidy-keep`: keeps the comments listed above.
- `tidy-tests`: runs the tests that cover the changed files before and after, with the same result both times.
- `tidy-report`: says in one to three sentences which files it changed and how many comments it deleted.

## How to get to it (user POV)

- Run `/s10x:tidy [base branch]` in Claude Code on any branch.
- Run build. It runs tidy after writing a change.

## Driving it with verify-s10x

Preconditions:

- `$run/clone` is on a new branch `verify-tidy`.
- That branch has one commit that adds a small function to a source file. The function has a comment that repeats the next line, a line of commented-out code, and a `shortcut:` comment.

Scenarios:

- **Tidy.** Run `/s10x:tidy`. `git -C "$run/clone" diff` deletes the repeating comment and the commented-out line. The `shortcut:` comment stays. The session names that file and how many comments it deleted.
- **Scope.** `git -C "$run/clone" diff --stat` lists only the file of that commit.
- **Behaviour.** `cargo test --manifest-path cli/Cargo.toml` passes before and after the run.
- **Base.** Commit the result, then add a second commit that puts the same kind of rough code in another file. Run `/s10x:tidy HEAD~1`. Only the file of the second commit changes.
- **Nothing to do.** Commit the result and run `/s10x:tidy` again. `git -C "$run/clone" status --short` prints nothing.

## Gotchas

- What counts as rough code is the AI's judgement. Use clear examples, such as a comment that only repeats the code.
- Tidy does not commit its changes, so each scenario commits first before the next one.
- The tests compile the CLI. On a machine with little free memory, run them under a memory cap.
- Do not push the branch `verify-tidy`.
