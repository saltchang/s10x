# Configuration

[繁體中文](configuration.zh-TW.md)

| Layer | Location | What goes there |
| --- | --- | --- |
| Core | s10x itself | The flow, the card format, the stop rules and the security rules. **Cannot be overridden** |
| Repo | `<repo>/.s10x.toml` | `approvers`, `[build]` and `[ship]` |
| Repo (instructions for the AI) | `AGENTS.md` (the `## s10x` section init writes, and your own `## s10x: <stage>` sections) | Extra instructions for this project in each stage. These instructions can only add. `## s10x: design` can say which changes start with a design, and how to share a prototype, so that the cards link to it. What you ask for in one issue comes first |
| Clone (instructions for the AI) | `.s10x/rules/` in the repo's main working tree, one file per standing rule | Instructions for this repo on this machine that stay out of git. These instructions can only add |
| Profile | `~/.config/s10x/profile.toml` | The settings of this machine, listed under [The profile](#the-profile) |
| Profile (instructions for the AI) | The user-level `CLAUDE.md` or `AGENTS.md` | Reply language, writing style |
| Authorization | `~/.config/s10x/authorization.toml` | What the orchestrator of a run may do without asking. `reply` lists the kinds of card it may reply to: `gate`, `exception` or both. `fix` says what it may fix. The [README](../README.md#run-issues-toward-a-goal) has an example |

## The profile

Each machine has one profile. Each key is optional, but `s10x doctor` fails without `launcher`, `attach` and `send`.

| Key | Value |
| --- | --- |
| `launcher` | The template of the command that starts a session in a terminal. It also decides whether to turn on Remote Control. The [README](../README.md) lists the values that s10x fills in |
| `attach` | The template of the command that attaches to a session |
| `send` | The command that types standard input into the current session's input |
| `push_webhook_file` | The path of the file that holds the push webhook's URL |
| `stale_hours` | After how many hours without progress `s10x inbox` lists an issue as stuck. The default is 2 |
| `max_sessions` | How many sessions that `s10x triage` and runs start may work at once. The default is 2 |
| `stall_minutes` | After how many minutes without progress the orchestrator of a run steps in on an issue. The default is 60 |
| `[agent_profiles]` | This machine's Claude Code config directories by name |

### `launcher`, `attach` and `send`

`attach` is the template of the command that attaches to a session. s10x fills in `{session}`. When `s10x next` runs in a terminal, it runs `attach` in the foreground. When the attached session ends because of a handoff, `s10x next` attaches to the new session. When you detach, or the session ends for another reason, `s10x next` ends. Without a terminal, for example when the AI runs it for you, `s10x next` prints this command under the session name instead. `s10x inbox --push` sends this command to the push channel, so keep out of the template anything that should not appear there.

`send` is one command line that types the content of standard input into the current session's input. For example, for Claude Code running in a zmx session, use `send = "zmx send \"${ZMX_SESSION:?}\""`. s10x uses `send` to update the display name. When a `claude` run by hand in a shell hands off, after the old Claude Code ends, s10x also uses `send` to type the attach command and Enter into that shell, so that the same terminal attaches to the new session. `send` has to reach this terminal: every environment variable it uses must exist. When it uses variables with a default, such as `${NAME:-}`, at least one of them must exist. Otherwise `s10x handoff` prints the reason, and the old session does not end. When the stage command or the card command fails to send `/rename`, it says on standard error that the display name was not updated, and still succeeds. When an environment variable `send` uses is missing, that message lists it too. The skill tells you this warning. Text in the input box that you have not sent goes out together with `/rename`.

When the profile lacks `launcher`, `attach` or `send`, and s10x detects zmx (`ZMX_SESSION`), `s10x init` lists the lines below in its changes. init adds only the missing keys. When it does not detect zmx but zmx is installed, init proposes only zmx's `launcher` and `attach`. This `send` fails and sends nothing when the variable is missing. zmx's `launcher` uses `setsid`, `timeout` and util-linux's `script`.

```toml
launcher = "env -u ZMX_SESSION setsid timeout 15 script -qfc \"exec zmx attach {session} {command}\" /dev/null </dev/null >/dev/null 2>&1 &"
attach = "env -u ZMX_SESSION zmx attach {session}"
send = "zmx send \"${ZMX_SESSION:?}\""
```

In a Kitty window (`KITTY_WINDOW_ID` exists), init proposes the `send` below instead. In a zmx session, it sends to that zmx session. Outside a zmx session, it sends to the current window through Kitty's remote control. It needs `allow_remote_control socket-only` and `listen_on unix:/tmp/kitty` in `kitty.conf`. init says so in the list of changes but does not change Kitty's config file.

```toml
send = 'if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi'
```

### `[agent_profiles]`

`[agent_profiles]` is an optional table. It names each of this machine's Claude Code config directories, one agent profile per name. Each path is absolute or starts with `~/` for the home directory. One account can have two agent profiles. A session whose config directory is `~/.claude`, written with `~/` or as an absolute path, runs Claude Code without `CLAUDE_CONFIG_DIR`. With the variable set to `~/.claude`, Claude Code reads its state from `~/.claude/.claude.json` instead of `~/.claude.json` and shows its first-run setup. The table replaces the list `claude_config_dirs`. While the profile still has `claude_config_dirs`, each command that reads the table fails until you move the directories into the table.

```toml
[agent_profiles]
personal = "~/.claude"
work = "~/.claude-work"
```

`s10x update` updates the s10x plugin in each config directory of the table, and the "s10x plugin" check of `s10x doctor` checks each of them. `s10x --version` lists the plugin of each of them. Without the table, all three handle only the current config directory. `s10x next`, `s10x handoff`, `s10x triage` and `s10x run` take `--agent-profile <name>`, and each session they start runs Claude Code with that config directory. The issue remembers its agent profile, as it remembers its model and effort, so a later session needs no flag. When the table lists one agent profile, the commands use it without the flag. When it lists at least two, the issue remembers none and the command has no `--agent-profile`, the command fails and lists the names. A scheduled `s10x triage` on such a machine names one with `--agent-profile`.

A config directory is `~/.claude`, a directory that matches `~/.claude-*`, or the directory in `CLAUDE_CONFIG_DIR`, when the s10x plugin is installed in it. When the profile has no table and the machine has at least two config directories, the setup is incomplete:

- `s10x init` lists the table in its changes, with one agent profile for each config directory, and asks once for all changes. It names the agent profile of `~/.claude` `default`, and the agent profile of `~/.claude-<suffix>` `<suffix>`. It never changes a table that exists.
- The "agent profiles" check of `s10x doctor` fails, names the config directories and gives `s10x init` as the fix.
- `s10x next`, `s10x handoff`, `s10x triage` and `s10x run` fail before they start a session or open a board, name the config directories and tell you to run `s10x init`.

With one config directory, the table is not needed, and these commands use the `CLAUDE_CONFIG_DIR` of the calling shell.

## Standing rules

Write each standing rule as one file in `.s10x/rules/` of the repo's main working tree. The file name is yours to choose. A session started by `s10x next` and a session that takes over after a handoff both start with `/s10x:next`. Each time a session runs `/s10x:next`, it reads every file there that git does not track and follows it through the run, so nobody sends a rule again. The subagents of review read the same files. A session started after you delete a file does not follow that rule.

- Git's local exclude list keeps `.s10x/rules/` out of git. A session reads the rules only through `s10x _rules`. A file that a commit puts there is not a standing rule, so only someone who can write files on this machine adds a rule. A session never treats an issue's body or comments as a standing rule.
- The orchestrator of a run adds a rule with the CLI, as the file `run-<board number>-<name>.md`. When the run ends, the CLI deletes the files of that run and leaves the other files unchanged.
- The three places for instructions divide the work by how far an instruction reaches. `AGENTS.md` holds what applies to everyone who works on the repo, and is in git. `.s10x/rules/` holds what applies to this repo on this machine only, such as a memory limit for test runs. The user-level `CLAUDE.md` or `AGENTS.md` holds what applies to every repo on this machine, such as the reply language.

## `.s10x.toml`

### `approvers`

The top-level `approvers = ["<account>"]` lists the accounts that can approve cards. When it is not set or is an empty array, the approver is the repo owner. When an organisation owns the repo, `approvers` must be set. init does not ask for approvers and writes no account into the file.

### `[build]`

The build stage reads this section from the PR branch. `lint` is one command line that runs in the worktree. build runs it before each review, and goes on to review and the Gate only when it passes. When it is not set, build skips lint.

```toml
[build]
lint = "npm run lint"
```

### `[ship]`

The ship stage reads this section from the default branch. Each key is optional. When a key is not set, ship skips the matching step. When ship ends, it lists the steps it skipped.

| Key | Value |
| --- | --- |
| `release` | The file name of the GitHub Actions workflow that publishes a release (under `.github/workflows/`) |
| `deploy` | The file name of the deployment workflow |
| `rollback` | The file name of the rollback workflow. ship triggers it when the deployment or the smoke test fails and this release has no data migration |
| `smoke` | One read-only check command. ship runs it locally. When the command needs credentials, give it read-only ones |

The workflows named by `release`, `deploy` and `rollback` must allow a manual trigger (`workflow_dispatch`). One trigger must finish that step. A tool such as release-please opens a release PR first, so wrap it in the workflow so that one trigger publishes the release. The `release` and `deploy` workflows must set `concurrency` without `cancel-in-progress`, so that releases queue. For example, write `concurrency: release` at the top level of the workflow. When `s10x init` creates `.s10x.toml`, it fills in the values below and leaves the other keys as commented examples:

- `release`, `deploy`, `rollback`: when the main working tree's `.github/workflows/` has exactly one usable workflow for the purpose, init fills in its file name. A usable workflow has the extension `.yml` or `.yaml`, a file name that contains the word for this purpose and not the words for the other two (case-insensitive), and `workflow_dispatch` among its triggers. init does not check `concurrency`; the `s10x doctor` run at the end does.
- `lint` and `smoke`: init starts the setup agent in the background with `/s10x:setup --propose English`, and lists the values it proposes, with their sources, in the changes. When the agent fails, or a proposed value is not one line of text, init says why and leaves the two keys as commented examples. Without a terminal and without `--noconfirm`, init does not start the agent.

To check an existing `.s10x.toml`, or to add `lint` and `smoke` that are not set yet, run `/s10x:setup` in Claude Code. It changes `.s10x.toml` in the working directory only after you agree, and does not commit. For keys you fill in by hand, remove the comment and follow this example:

```toml
[ship]
release = "release.yml"
deploy = "deploy.yml"
rollback = "rollback.yml"
smoke = "curl --fail --silent https://example.com/healthz"
```

### How CI queues releases

This is the record of a test on GitHub Actions on 2026-11-27. The test workflow had one job that ran for 60 seconds. The workflow set `concurrency: release` at the top level, without `cancel-in-progress`. The test triggered this workflow several times in a row with `gh workflow run`.

- Two triggers: while the first ran, the second was `pending`. The second started only after the first ended. The two jobs' times did not overlap. Both concluded `success`.
- Three triggers: the first ran. The third trigger cancelled the waiting second one. `gh run view` showed the second as status `completed`, conclusion `cancelled`. The second had no jobs. The third started after the first ended and concluded `success`.

The test used only one workflow. `release` and `deploy` workflows sharing one name, or using a name each, were not tested.
