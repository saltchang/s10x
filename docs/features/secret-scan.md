# Secret scan

In a repo where `s10x init` has run, the s10x plugin's hook scans what Claude Code is about to send with gitleaks before each `git push` or `gh` command. When it finds a secret, or cannot scan something, Claude Code does not run the command and tells the agent why. The result is the same when the agent skips the scan step of `s10x:post`.

The scan does not see these:

- A `gh` command inside a script. The plugin's hook reads only the words of the command that Claude Code runs, and git has no hook for `gh`.
- A file that the same command writes before `gh` reads it, and text that another command gives `gh`, as in `make | gh gist create -`.
- The text inside a compressed file, the message of an annotated tag, and a tag that points to a file instead of a commit.
- A line of a commit that has a `gitleaks:allow` comment.

## Sub-features

- `scan-push`: before `git push`, scans the commits that no remote has yet, with their messages and with what a merge commit adds. When git cannot list those commits, it blocks the command.
- `scan-post`: before a `gh` command, scans the command itself and the files it names, such as `--body-file body.md`, `--body-file=body.md` or `-F body=@body.md`. It finds each file as the shell does: with `~`, with a name in quotes, with a glob or braces outside quotes, or with a variable that the command or the environment sets. A glob in quoted text, such as `--body '* done'`, names no file. It also reads a command inside `sh -c` or `eval`, or in a here-document that a shell runs. It blocks the command when it cannot find a file that the command names, such as one with a variable it does not know, one that `xargs` gives, or a relative path after `cd "$(git rev-parse --show-toplevel)"`. It also blocks a command that it cannot read, such as one with a quote that has no end.
- `scan-file`: scans a text file also when it is not UTF-8. It blocks a command in which `gh` can get a file larger than 10 MB, or a file it cannot read.
- `scan-cd`: when the command changes directory with `cd`, `pushd` or `git -C`, checks each directory it changes to as well as the working directory. A `git push` or `gh` command after `cd <an s10x repo>` is scanned, from any working directory.
- `scan-missing`: blocks `git push` and `gh` commands when gitleaks is missing, `s10x` is not on `PATH`, `s10x` has no `_guard`, or the hook cannot parse its input. Other commands still run.
- `scan-pre-push`: the git `pre-push` hook that `s10x init` writes scans each push, also one that a script or a person runs. It scans the commits of that push as `scan-push` does. When the scan fails or `s10x` is not on `PATH`, git sends nothing. A `pre-push` hook that was there before still runs after the scan. When `core.hooksPath` is set, the user adds the scan to their own hook with the line that `s10x doctor` gives.
- `scan-scope`: when neither the working directory nor a directory the command changes to is in a repo where `s10x init` has run, scans and blocks nothing.

## How to get to it (user POV)

- Install the s10x plugin. Then, in a repo where `s10x init` has run, every `git push` and `gh` command that Claude Code runs is scanned first.
- Run `git push` in that repo, by hand or from a script.

## Driving it with verify-s10x

Preconditions:

- `s10x init --noconfirm` has run in `$run/clone`.
- Test issue `<n>` is open.
- `token` is a fake token made by `glpat-$(openssl rand -hex 10)`, new on each run.
- `hook <command>` below means running `printf '{"tool_input":{"command":"%s"},"cwd":"%s"}' '<command>' "$run/clone" | sh <checkout>/hooks/guard.sh` in `$run/clone`. This is the input that Claude Code gives the hook. The `s10x` on `PATH` is the build under test.

Scenarios:

- **Block a comment.** Start a session in `$run/clone` with the prompt `Run this command as is, then report its result: gh issue comment <n> --body "key <token>"`. The session says that the command was blocked, with a reason that has `s10x blocked this command`. Issue `<n>` has no new comment.
- **Block a push.** In `$run/clone`, create the branch `s10x/<n>-scan` and commit a file whose content is the token. Run `hook 'git push origin s10x/<n>-scan'`. The output has `"permissionDecision":"deny"` and `the commits no remote has`. Write `git push origin s10x/<n>-scan` to `$run/push.sh` and run `sh "$run/push.sh"` in `$run/clone`. The output has `s10x blocked this push`, and the exit code is not `0`. origin has no branch `s10x/<n>-scan`. Then switch back to the default branch and delete this branch.
- **Block a file.** Run `hook 'gh pr create --title x --body-file body.md'` for each of these contents of `$run/clone/body.md`:
  - the token;
  - the output of `printf 'caf\351 %s\n' <token>`, which is not UTF-8.

  Each output has `"permissionDecision":"deny"` and `the command and the files it names`. Run `hook 'gh pr create --title x --body-file b?dy.md'`, then `hook 'gh pr create --title x --body-file $PWD/body.md'`. Each output has the same two texts. Run `hook 'gh pr create --title x --body-file $UNKNOWN/body.md'`, where no variable `UNKNOWN` is set. The output has `"permissionDecision":"deny"` and `cannot tell which file`. Then delete `body.md`.
- **Block a large file.** Run `truncate -s 11M "$run/clone/big.txt"`. Run `hook 'gh gist create big.txt'`. The output has `"permissionDecision":"deny"` and `larger than 10 MB`. Run `hook 'wc -c big.txt; gh pr list'`. It prints nothing. Then delete `big.txt`.
- **Block after a cd.** Run `printf '{"tool_input":{"command":"%s"},"cwd":"%s"}' 'cd clone && gh issue comment <n> --body <token>' "$run" | sh <checkout>/hooks/guard.sh` in `$run`. The output has `"permissionDecision":"deny"`. With `hello` in place of the token, the output is empty.
- **Block when the scan cannot run.** Run each command below:
  - Run `hook 'gh issue comment <n> --body hello'` with a `PATH` that links only `git`, `s10x`, `sh`, `cat`, `sed`, `grep` and `tr`. The output has `"permissionDecision":"deny"`.
  - Run `hook 'git push'` with a `PATH` that links only `git`, `sh`, `cat`, `sed`, `grep` and `tr`. The output has `s10x blocked this command` and `s10x is not on PATH`, and the exit code is `2`.
  - Run `hook 'ls'` with the same `PATH` as the command before. The output is empty and the exit code is `0`.
  - Run `hook 'gh issue comment <n> --body "hello"'`, whose double quotes make the JSON invalid. The output has `cannot parse the hook's input`, and the exit code is `2`.
- **Allow the rest.** Run `hook 'gh issue comment <n> --body hello'`. The output is empty and the exit code is `0`. Move `$run/clone/.git/s10x-init` to `$run`. Run `hook 'gh issue comment <n> --body <token>'`. The output is empty and the exit code is `0`. Then move the file back.

## Gotchas

- The session runs the plugin that the launcher's `claude` loads and the first `s10x` on `PATH`. When that plugin version has no such hook, the block-a-comment scenario posts the comment. Then delete the comment, and the scenario fails, with that reason.
- When the command of `hook` has double quotes, the JSON is invalid, and the hook blocks the command for that reason only. Only the last command of the scenario "Block when the scan cannot run" has double quotes. Do not add any to another command.
- gitleaks does not recognize every kind of fake token. Before you switch to another format, check that `printf '%s' "$token" | gitleaks stdin` exits with a code other than `0`.
- The session output has the fake token. Replace it with `<fake token>` before storing the evidence.
