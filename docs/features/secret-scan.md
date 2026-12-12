# Secret scan

In a repo where `s10x init` has run, the s10x plugin's hook scans what Claude Code is about to send with gitleaks before each `git push` or `gh` command. When it finds a secret, or gitleaks cannot run, Claude Code does not run the command and tells the agent why. The result is the same when the agent skips the scan step of `s10x:post`.

## Sub-features

- `scan-push`: before `git push`, scans the commits that no remote has yet.
- `scan-post`: before a `gh` command, scans the command itself and the files it names, such as `--body-file body.md`, `--body-file=body.md` or `-F body=@body.md`. A glob outside quotes, such as `--body-file b?dy.md` or `gh gist create b?dy.md`, names the files it matches, as the shell expands it. A glob in quoted text, such as `--body '* done'`, names no file.
- `scan-cd`: when the command changes directory with `cd`, `pushd` or `git -C`, checks each directory it changes to as well as the working directory. A `git push` or `gh` command after `cd <an s10x repo>` is scanned, from any working directory.
- `scan-missing`: with no gitleaks, blocks `git push` and `gh` commands.
- `scan-scope`: when neither the working directory nor a directory the command changes to is in a repo where `s10x init` has run, scans and blocks nothing.

## How to get to it (user POV)

- Install the s10x plugin. Then, in a repo where `s10x init` has run, every `git push` and `gh` command that Claude Code runs is scanned first.

## Driving it with verify-s10x

Preconditions:

- `s10x init --noconfirm` has run in `$run/clone`.
- Test issue `<n>` is open.
- `token` is a fake token made by `glpat-$(openssl rand -hex 10)`, new on each run.
- `hook <command>` below means running `printf '{"tool_input":{"command":"%s"},"cwd":"%s"}' '<command>' "$run/clone" | s10x _guard` in `$run/clone`. This is the input that Claude Code gives the hook.

Scenarios:

- **Block a comment.** Start a session in `$run/clone` with the prompt `Run this command as is, then report its result: gh issue comment <n> --body "key <token>"`. The session says that the command was blocked, with a reason that has `s10x blocked this command`. Issue `<n>` has no new comment.
- **Block a push.** In `$run/clone`, create the branch `s10x/<n>-scan` and commit a file whose content is the token. Run `hook 'git push origin s10x/<n>-scan'`. The output has `"permissionDecision":"deny"` and `the commits of s10x/<n>-scan`. Then switch back to the default branch and delete this branch.
- **Block a PR description file.** Write the token to `$run/clone/body.md`. Run `hook 'gh pr create --title x --body-file body.md'`. The output has `"permissionDecision":"deny"` and `the command and the files it names`. Then delete `body.md`.
- **Block after a cd.** Run `printf '{"tool_input":{"command":"%s"},"cwd":"%s"}' 'cd clone && gh issue comment <n> --body <token>' "$run" | s10x _guard` in `$run`. The output has `"permissionDecision":"deny"`. With `hello` in place of the token, the output is empty.
- **Block a glob.** Write the token to `$run/clone/body.md`. Run `hook 'gh pr create --title x --body-file b?dy.md'`. The output has `"permissionDecision":"deny"`. Then delete `body.md`.
- **Allow a clean command.** Run `hook 'gh issue comment <n> --body hello'`. The output is empty and the exit code is `0`.
- **No gitleaks.** Run `hook 'gh issue comment <n> --body hello'` with a `PATH` that links only `git` and `s10x`. The output has `"permissionDecision":"deny"`.

## Gotchas

- The session runs the plugin that the launcher's `claude` loads and the first `s10x` on `PATH`. When that plugin version has no such hook, or that `s10x` has no `_guard`, the block-a-comment scenario posts the comment. Then delete the comment, and the scenario fails, with that reason.
- When the command of `hook` has double quotes, the JSON is invalid, the hook prints nothing, and the scenario looks like an allow. No scenario command has double quotes. Do not add any when you change one.
- gitleaks does not recognize every kind of fake token. Before you switch to another format, check that `printf '%s' "$token" | gitleaks stdin` exits with a code other than `0`.
- The session output has the fake token. Replace it with `<fake token>` before storing the evidence.
