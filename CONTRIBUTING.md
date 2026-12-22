# Contributing

[繁體中文](CONTRIBUTING.zh-TW.md)

s10x is a Claude Code plugin with a CLI. The repo root holds `.claude-plugin/plugin.json`. Each skill is `skills/<name>/SKILL.md`. Install the tools in the README's [Requirements](README.md#requirements) first. Everyone who takes part follows the [code of conduct](CODE_OF_CONDUCT.md). For questions, see [SUPPORT.md](SUPPORT.md).

## Set up a test repo

A skill test opens issues and pull requests and can merge them. Run tests only against a repo that you use for testing, never against this repo.

1. Make a test repo on GitHub. A fork of this repo or a new repo, public or private, both work. GitHub does not let the owner of this repo fork it into the same account, so the owner makes a new repo instead.
2. Turn on Issues in the test repo's settings. Forks start with Issues off.
3. In your clone of this repo, name the test repo in the local git config:

   ```sh
   git config s10x.testRepo <owner>/<repo>
   ```

This leaves the default repo of `gh` in the clone unchanged, so `gh` commands there still reach this repo. The verification skill, `.claude/skills/verify-s10x/SKILL.md`, checks that `s10x.testRepo` names a repo other than this one. It opens test issues there only.

## Run the tests

The `s10x` CLI in `cli/` and the repo checks in `checks/` need the [Rust toolchain](https://www.rust-lang.org/tools/install). `checks/` holds the rule check and the tests of the repo's scripts. s10x does not install it. Build the CLI and run the tests from the repo root:

```sh
cargo build --manifest-path cli/Cargo.toml
cargo test --manifest-path cli/Cargo.toml
cargo test --manifest-path checks/Cargo.toml
```

Before you open a pull request, run `git fetch origin`, then every check from the repo root. CI runs the same script when a pull request opens, on each push to it and on each push to `main`. A separate workflow, `pr-text`, checks the title and the description of a pull request, also after each edit. Commit messages and gitleaks cover the commits in `origin/main..HEAD`. On a push to `main`, CI checks the commits since the previous tip of `main`, unless the push creates or rewrites `main`.

```sh
scripts/check.sh
```

Install Rust through rustup, which then installs the version in `rust-toolchain.toml`. Also install [ShellCheck](https://github.com/koalaman/shellcheck) 0.10.0, [gitleaks](https://github.com/gitleaks/gitleaks) 8.30.1 and [rumdl](https://github.com/rvben/rumdl) 0.3.10. The tests in `checks/` also need [jq](https://jqlang.org). When a tool is missing, the script fails.

## Test a skill

Run each skill you change in a fresh, non-interactive session, against the issues of your test repo. Run the session as a background command and wait for it to exit:

```sh
CLAUDE_CODE_DISABLE_AUTO_MEMORY=1 claude -p "/s10x:<skill> <args>" --plugin-dir <this checkout> --setting-sources project,local --permission-mode bypassPermissions --output-format json
```

- A session that stops to ask a question has exited. Answer it with `--resume <session_id>`.
- To test a change to a later stage only, rerun that stage with feedback on an open test issue that already passed the earlier Gate.

Close issues opened for testing as not planned. Record the test issues and their results in the pull request body.

## Write docs

Docs, issues and pull request descriptions are in English. Each doc for people, other than `docs/features/`, also has a Traditional Chinese version named `<name>.zh-TW.md`. When you change one version, change the other in the same pull request. Skills and the feature files under `docs/features/` are in English only.

## Open a pull request

Write the title in [Conventional Commits](https://www.conventionalcommits.org/), such as `fix(cli): ...`. Reference an issue as `Refs #<number>`. Never write `Closes` or `Fixes`: the workflow closes issues itself. Fill in the pull request template.
