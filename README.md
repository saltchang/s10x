# s10x

[繁體中文](README.zh-TW.md)

s10x is a lightweight AI development workflow for Claude Code and GitHub. You open an issue, and the AI builds it, verifies it on the running app and ships it, with no spec written first. The AI stops only at cards on the issue that need you: one Gate card to accept the result, and an exception card when it cannot decide on its own. When you must see a screen or a flow before you can decide, an optional design stage first gives you a prototype to use and approve. The issue holds all state, so the work can go on from any session or machine.

**Status:** s10x is in early development, before version 1.0. It supports Claude Code and GitHub only. Commands, skills and the card format can change between versions. `s10x next` runs only issues an approver opened, and on those issues, every stage reads only what approvers wrote. The AI session uses your own GitHub account, so a prompt injection that reaches the AI can act as you: see "Known limits" in [docs/decisions.md](docs/decisions.md#known-limits).

The name: "Scale Everything 10×" sounds cool, but really, I just wanted to put my name and 10x together.

The decisions with their reasons and the roadmap are in [docs/decisions.md](docs/decisions.md). The settings are in [docs/configuration.md](docs/configuration.md). To contribute, read [CONTRIBUTING.md](CONTRIBUTING.md). For help, see [SUPPORT.md](SUPPORT.md). To report a security problem, follow [SECURITY.md](SECURITY.md).

## Install

Install the tools in [Requirements](#requirements) and `curl`, then run:

```sh
curl -fsSL https://raw.githubusercontent.com/saltchang/s10x/main/install.sh | sh
```

It downloads the prebuilt `s10x` CLI of the newest stable version to `~/.local/bin`, checks it against the release's checksum, and installs the s10x plugin for Claude Code at user scope. Restart Claude Code to load the plugin. To put the CLI in another directory, set `S10X_INSTALL_DIR` to that directory. Prebuilt binaries exist for Linux and macOS, on x64 and arm64. On another platform, the install stops and prints the `cargo install` command that builds the CLI from source with the [Rust toolchain](https://www.rust-lang.org/tools/install).

s10x has three channels. Each channel is a GitHub release with prebuilt binaries, and a branch of this repo that the plugin installs from:

- `stable`: the release marked as Latest. A maintainer makes a beta version stable after trying it.
- `beta`: the newest release. A workflow releases one on Mondays, Wednesdays and Fridays, when the default branch has a `feat` or `fix` commit since the last release.
- `canary`: the `canary` pre-release, built from each commit on the default branch.

To update, run `s10x update`. It stays on the current channel. To switch channels, run `s10x update --stable`, `s10x update --beta` or `s10x update --canary`. To install the CLI with the install command on another channel, set `S10X_CHANNEL` to `beta` or `canary`. To build the CLI from source from another branch of this repo, such as a pull request's branch to test it, run `s10x update --channel <branch>`. `s10x update` replaces the running `s10x` binary. To see the installed version, channel and commit of the CLI and the plugin, run `s10x --version`. A CLI installed before `s10x update` existed needs the install command above once more.

`s10x update` lists the repos whose `## s10x` section in `AGENTS.md` is out of date. It also prints a prompt for those repos to paste into a coding agent. The prompt points the agent to [docs/migrating.md](docs/migrating.md). That file holds the steps.

The skills call the `s10x` CLI to change labels, post cards and record replies, so the plugin alone cannot move an issue forward.

To develop s10x, load your clone instead with `claude --plugin-dir <path to your clone>`.

## Usage

1. Open an issue with `/s10x:create-issue <what you want>`. To open it and start it in one step, run `/s10x:create-issue-and-start <what you want>` instead. It opens the issue, then runs `s10x next <issue number>` for you, so it needs the `s10x` CLI.
2. Run `/s10x:next <issue number>` to start the issue or carry on with it. It runs the stage the issue is in: design, build or ship.
3. When a card needs you, reply in the session with `approve`, `pick <N>` on an exception card, or your feedback, in any language. `pick <N>` also works on a design card with options. You can ask questions first. When you come back later, put the reply after the command, as in `/s10x:next 42 approve`. Comments on the issue never count as a reply.

The design stage is optional. When a request holds something you must see or use before you can decide, such as a new page or another order of steps, `/s10x:create-issue` recommends a design first. You choose. To start the stage yourself, run `/s10x:design <issue number>`, or ask for a few versions to choose from while the issue is in build or at its Gate. The stage makes a prototype in `prototypes/` and asks with cards only about what is still open: the problem, the direction, the look and the details. Each card says how to open the prototype. Once you approve, the issue records the approved commit. Build then follows the design and asks before it deviates from it, and the Gate card lists each difference that is left. An issue can also end with the approved design. Ship then merges the prototype and lists the development issues it suggests.

When a session gets messy, run `/s10x:handoff <issue number>`. It commits and pushes the work, then runs `s10x handoff`. With a launcher in the profile, `s10x handoff` starts a new session running `/s10x:next`. Once that session takes over, the plugin's Stop hook ends the old one at the end of its turn. In that case, the handoff note names the new session. When no session can start, or the new one does not take over within 60 seconds, `s10x handoff` ends the new session. In that case, the old session keeps running. Its handoff note ends in a command to paste after `/clear` instead. After Claude Code compacts the session, s10x also hands off on its own. If the auto-compaction threshold is close to the context a new session uses to read the issue and its branch, handoffs come often and cost about as many tokens as the work itself.

When needed, run these yourself. `/s10x:create-verification-skill` writes the project skill that `review` follows to verify changes on the running app. `/s10x:maintain-verification-skill` checks that this skill still works and lists the features that have no feature file under `docs/features/`. `/s10x:correct` turns mistakes that keep recurring into checks that fail automatically. `/s10x:create-pr <issue number>` opens the issue's draft PR, and `/s10x:delivery-report <issue number>` writes its description. Build runs both too.

To run `/s10x:maintain-verification-skill` on a schedule, add `--unattended`. When the app differs from a feature file, or a feature has no file, the run records the findings on one issue with the label `s10x-hold`. While that issue is open, later runs update it, and close it once every finding is solved. When the verification skill itself is out of date, the run opens a pull request that fixes it. `s10x init` sets up no schedule. Add it yourself on one machine. For example, this crontab runs it every Monday at 06:00:

```crontab
PATH=/usr/local/bin:/usr/bin:/bin:<directory of claude and s10x>
0 6 * * 1 cd <path to your clone> && claude -p "/s10x:maintain-verification-skill --unattended" --permission-mode bypassPermissions >> "$HOME/maintain-verification-skill.log" 2>&1
```

The account `gh` is logged in as must be an approver. The run asks nothing, because nobody is there to answer. `bypassPermissions` therefore lets the session run commands without your approval. The log holds the outcome of each run. A run that is blocked and has no finding shows only there.

## s10x CLI

The skills call the `s10x` CLI to change stage labels, post cards and record each reply on the issue. `s10x next [--agent-profile <name>] [--model <model>] [--effort <level>] <issue number> [reply]` starts the session for you, from your terminal:

- Until `s10x init` has run in the clone, it starts nothing. See [Set up a repo](#set-up-a-repo).
- It creates or reuses the issue's worktree under `.worktrees/s10x/`, then starts a Claude Code session there running `/s10x:next <issue number> [reply]`. When all of these apply, it prints the running session's name and worktree instead and fails:
  - A session for the issue is still running.
  - The issue is not waiting for you.
  - That session itself does not run the command to hand off.
- With a reply while the issue waits for you, it first records the reply on the issue with your account. After the new session starts, it ends the issue's other running sessions on this machine. When that account is not an approver, it records nothing and starts no session.
- With `--agent-profile`, it starts Claude Code with that agent profile's config directory from `[agent_profiles]` in the profile, and remembers it for the issue. When the profile lists at least two agent profiles and the issue remembers none, the option is required. When the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, `s10x next` starts no session, names the directories and tells you to run `s10x init`. `s10x handoff`, `s10x run` and `s10x triage` refuse in the same way. An agent profile whose directory is `~/.claude` starts Claude Code without `CLAUDE_CONFIG_DIR`, because with the variable set to `~/.claude`, Claude Code shows its first-run setup.
- With `--model` or `--effort`, it remembers the value for the issue on this machine. It passes the remembered values to Claude Code's `--model` and `--effort` in every session it starts for the issue from then on, including `s10x handoff`, and prints them. Giving only one keeps the other remembered value. `--effort` takes `low`, `medium`, `high`, `xhigh` or `max`. Put these options before the reply: after the reply starts, they are part of the reply. s10x changes no Claude Code settings file. Cleaning up a closed issue forgets the values.
- Once the issue is closed, it ends the session. When the worktree and local branch are safe to delete, it removes them. Otherwise, it starts `/s10x:next` to sort out the rest with you.
- Every run fast-forwards the default branch of the repo's main working tree, without switching branches.

The [install command](#install) installs it.

### Set up a repo

Before you run `s10x next` in a clone for the first time, run `s10x init` there. It first checks the tools in [Requirements](#requirements). It installs nothing. Unless all of these apply, it stops:

- Origin is on GitHub.
- `gh` uses origin as its default repo.
- The repo's main working tree is on the default branch, level with origin.

It then shows every change it will make and asks once:

- When the repo has no `.s10x.toml`, it creates one. It fills in the `release`, `deploy` and `rollback` workflows it finds, and the `lint` and `smoke` that the `s10x:setup` skill proposes. The other keys are commented examples. When the repo has one, it keeps it as it is. To check it later, run `/s10x:setup` in Claude Code.
- It creates whichever of the labels `stage:designing`, `stage:building`, `stage:shipping`, `stage:shipped` and `needs:human` are missing.
- It adds or updates the `## s10x` section of `AGENTS.md` and leaves the rest of the file alone, including your own `## s10x: <stage>` sections. When the repo has no `CLAUDE.md`, it creates one holding `@AGENTS.md`.
- It adds `.worktrees/`, `.s10x/evidence/` and `.s10x/rules/` to the clone's local exclude list.
- It writes a git `pre-push` hook that scans the commits of each push with gitleaks. It keeps a `pre-push` hook that is already there, and the new hook runs it after the scan. When `core.hooksPath` is set, it writes no hook, and `s10x doctor` gives the line to add to your own.
- When the profile has no `[agent_profiles]` table and the s10x plugin is installed in at least two Claude Code config directories, it adds the table with one agent profile for each directory. It names the agent profile of `~/.claude` `default`, and the agent profile of `~/.claude-<suffix>` `<suffix>`. It never changes a table that exists.

To write without being asked, run `s10x init --noconfirm`. It still prints the changes. Without a terminal, as when an AI runs it for you, `s10x init` without `--noconfirm` only prints the changes and fails. It never commits. Instead, it prints one command line that scans its files with gitleaks, commits them on a new branch, pushes it, opens a pull request and switches back to the default branch. The pull request carries the whole of each file it lists, including any edits of yours to them that are not committed yet. Before you run the line, check them with `git diff HEAD`. Review the files, run the line and merge the pull request, then run `git pull --ff-only`. While that pull request is open, `s10x init` writes no repo files.

Run `s10x init` again at any time. It changes only what is missing or out of date. It records in the clone's git directory that it ran, so each new clone, on any machine, needs its own run. It ends by running `s10x doctor`.

`s10x doctor` checks, read-only, that the repo and this machine are set up: the repo config and profile, that this clone ran `s10x init`, the git `pre-push` hook, `gh` login, its default repo and that you are an approver, the labels, the s10x files on the default branch, the CI required before a merge, queueing for release and deploy workflows, who can comment on the repo, the push webhook, the agent profiles, the s10x plugin and gitleaks. Each check shows ✓, ✗ or `not supported`. Each ✗ comes with the command or step that fixes it, which doctor never runs. Each ✗ also makes doctor fail. Unless `.s10x.toml` lists accounts in `approvers = ["<account>"]`, the approver is the repo owner.

Unless you set a launcher template in `~/.config/s10x/profile.toml`, the session starts in the current terminal. s10x fills in `{session}`, a new name with the repo name and issue number, `{worktree}`, `{issue}` and `{command}`, which starts Claude Code. `{worktree}` and `{command}` come already quoted for the shell, so do not put them in quotes. Options after `{command}` go to Claude Code, after the prompt. Without a launcher, s10x runs `claude` with no options of yours other than the issue's remembered `--model` and `--effort`. Claude Code then loads the plugin the install command installed. If you develop s10x with `--plugin-dir`, set `launcher = "{command} --plugin-dir <path to your s10x clone>"`, which also starts the session in the current terminal. Without a terminal, as when an AI runs `s10x next` for you, a session that would start in the current terminal does not start, and the command fails. When the launcher succeeds but the new session has not deleted the issue's prompt file within 10 seconds, s10x deletes it so that no late session starts. The command then fails. Issue text and your reply never go into the template. This launcher starts each session in a detached [zmx](https://zmx.sh) session with Remote Control on, so it also appears in your session list on claude.ai:

```toml
launcher = "env -u ZMX_SESSION zmx attach {session} {command} --remote-control </dev/null >/dev/null"
```

Each session has two names. `{session}` is the launcher's name, `<repo>-<issue number>-<timestamp>`. It never changes. `attach` uses it. The display name is `<repo>-<issue number>-<state>`, as in `s10x-42-building`. s10x sets it with Claude Code's `--name`, so Claude Code shows it. When `--remote-control` has no name of its own, the session list on claude.ai shows it too. With `--remote-control {session}`, that list may show the launcher's name until the first rename. The state is the first of these that applies:

- `closed`: the issue is closed.
- `WAIT-design`, `WAIT-gate` or `WAIT-exception`: the issue waits for your reply to its latest card, and the session did not start with a reply.
- `designing`, `building` or `shipping`: the issue's stage. When it has none, the state is `designing` while its body has `Design questions`, and `building` otherwise. With `send`, a session shows `shipped` once shipping finishes.

The orchestrator session of a run, described below, has its own two names. The launcher's name is `<repo>-<board number>-orch-<timestamp>`, as in `s10x-74-orch-tqfye5`. The display name is `<repo>-<board number>-orch`, as in `s10x-74-orch`. It has no state.

With `send` in the profile, described below, whenever s10x changes the stage or posts a card, it renames the current session. Text you have typed but not sent goes out together with `/rename`. A session that a handoff starts gets its new display name when it starts. Three limits apply:

- s10x renames only the current session. When you reply from elsewhere with `s10x next <issue number> <reply>`, the session that stopped after the card keeps its name.
- Without `send`, the name stays as it was when the session started. It can be one stage behind, or still start with `WAIT` after you reply.
- Once a session you opened yourself runs an s10x skill, it loses the name it had.

To attach to the new session, set `attach` in the profile. s10x fills in `{session}`. In a terminal, `s10x next` runs it in the foreground. When the attached session hands off and ends, it attaches to the new session. When you detach or the session ends otherwise, it exits. Without a terminal, as when an AI runs the command for you, it prints the command under the session name instead. A session that starts in the current terminal gets no attach command:

```toml
attach = "env -u ZMX_SESSION zmx attach {session}"
```

Detach with `ctrl+\`. The session keeps running.

`send` is one command line that types its standard input into the current session. s10x renames the session through it. After a handoff from a Claude Code you started yourself in a shell, it also moves a terminal to the new session. Once that Claude Code ends, s10x types the `attach` command into the shell. This needs `attach`, and `send` must reach that terminal. Otherwise, `s10x handoff` prints why and leaves the old session running. Sessions started by `s10x next` need neither. `s10x next` itself follows the handoff. This one works for Claude Code running in a zmx session:

```toml
send = "zmx send \"${ZMX_SESSION:?}\""
```

`s10x init` suggests zmx's `launcher`, `attach` and `send`, and in Kitty a Kitty `send`. `s10x doctor` says whether a Claude Code started by hand in the current terminal can be attached after a handoff.

`s10x list` lists the repo's open issues, those waiting for you first, then newest first. Each issue takes two lines: an icon for its status (🟡 when it waits for you), its number, status and title, then its link. In a terminal, `s10x list` colours the status. To turn colours off, set `NO_COLOR` to any non-empty value. The status comes from the issue's labels: its `stage:` label, or `new` without one, and `waiting for you` when it has `needs:human`. To list only some statuses, name them with `--status`, separated by commas, or give their letters with `-s`. When an issue matches any of them, `s10x list` shows it:

| Status | Letter | Lists |
| --- | --- | --- |
| `designing` | `d` | open issues with `stage:designing` |
| `building` | `b` | open issues with `stage:building` |
| `shipping` | `i` | open issues with `stage:shipping` |
| `waiting` | `w` | open issues with `needs:human` |
| `new` | `n` | open issues with no `stage:` label |
| `closed` | `c` | the 30 newest closed issues |

For example, `s10x list -s w` lists the issues waiting for you. In a session, `/s10x:list` takes the same options and runs `s10x list` for you, so it needs the CLI too.

`s10x info <issue number>` prints where one issue stands. It is read-only. For a part the issue does not have, it writes `none`:

```text
#42 Add CSV export
https://github.com/<owner>/<repo>/issues/42
stage: building
status comment:
  🔄 [build] Just done: ...
  Next: ... | Needs you: ...
worktree: .worktrees/s10x/42
PR: https://github.com/<owner>/<repo>/pull/57 (draft)
card waiting for a reply: 🟡 Needs you: Gate (acceptance) #42 Add CSV export (about 10 minutes)
  https://github.com/<owner>/<repo>/issues/42#issuecomment-...
session: <your attach command>
```

- `stage` is the issue's `stage:` label or `new`, as in `s10x list`, or `closed` once the issue is closed.
- `status comment` is the status comment an approver last updated.
- PR is the newest PR from this repo's `s10x/<issue number>` branch, never one from a fork, with its state: `draft`, `open`, `merged` or `closed`.
- While the issue has `needs:human`, `card waiting for a reply` shows the first line and link of the last card an approver posted.
- `session` is the attach line. It appears only by the rule `s10x inbox` uses for its own, described below.

In a session, `/s10x:info <issue number>` runs `s10x info` for you, so it needs the CLI too.

### See what waits for you

`s10x inbox` reads every repo in `~/.config/s10x/repos`, the repos you ran `s10x init` in, and prints two lists. It is read-only: it changes no issue and starts no session.

- `Waiting for you`, longest wait first: issues with `needs:human`, issues whose status comment says it needs you, stuck issues, and the board of an open run whose orchestrator session on this machine has ended. When an issue has had no commit on its branch and no status update for longer than `stale_hours` in the profile, 2 hours by default, it is stuck.
- `In progress`: the other started issues, each with its status comment.

When the profile has both `launcher` and `attach`, each issue whose latest session is still running on this machine also gets a line with the command that attaches to it, the same one `s10x next` printed. `s10x inbox --push` puts that line in its message too, so keep out of `attach` anything the webhook's channel should not see.

An issue has started once it has a `stage:` label or a status comment. The stages keep one status comment on each issue and edit it in place. Only an approver's status comment counts.

`s10x inbox --push` also sends the items new in `Waiting for you` since the last push, as one message, to a Discord or Slack webhook. When there is no new item, it sends nothing. It needs `curl`. Put the webhook URL alone in a file that only you can read. Name the file in the profile. The URL is a credential, so keep that file out of your dotfiles:

```toml
push_webhook_file = "~/.config/s10x/webhook"
stale_hours = 2
```

To get notified, schedule `s10x inbox --push` yourself, for example every 15 minutes with cron. `s10x init` sets up no schedule. `s10x doctor` checks the webhook without sending a message.

### Run issues toward a goal

`s10x run <goal>` starts a run toward a goal in your own words, such as `s10x run --orchestrator-model opus --orchestrator-effort high --model sonnet --effort medium "Ship the open export issues, #12 before #13"`. `--goal <file>` reads the goal from a file. A run with a goal needs the four model and effort options. `--agent-profile` and `--orchestrator-agent-profile` choose the agent profiles of the issue sessions and of the orchestrator session. An orchestrator session chooses the list from the open issues, or takes it from a phase issue that the goal names. It starts each issue, replies to the cards the authorization covers, and leaves a card for you only for an action that cannot be undone, a product or preference decision, or a dead end. The CLI wakes it only when something needs it. It needs a `launcher` in the profile. `s10x board` prints the state of the run. `s10x run` without a goal starts a new orchestrator session for the open run, and `s10x run --stop` stops the run.

You can also turn the Claude Code session you are working in into the orchestrator, with everything it already knows about the work. Type `/s10x:run <goal>` there, or ask for it in your own words. It opens a board and starts no other orchestrator session. Issues already in progress join the run and their sessions go on. This does not work in a session that s10x started for an issue.

`/s10x:run <board issue number>` takes over an existing run:

- When its orchestrator still runs, the session asks before it replaces that one. s10x ends the replaced session if s10x started it. A session that you opened yourself goes on as an ordinary session.
- When its board is closed, also after `s10x run --stop`, the session reopens the board and carries the run on. A run that stopped because its authorization was changed cannot resume.

The authorization says what the orchestrator may do without asking. `s10x run` uses `~/.config/s10x/authorization.toml`, which `s10x init` writes once, unless `--authorization <file>` names another file. Without either, the orchestrator replies to no card and fixes nothing. To let it reply to Gate cards, remove the `#` before `reply`:

```toml
reply = ["gate"]
fix = "Restart the test database."
```

[The feature file](docs/features/run.md) describes what a run does.

### Measure the flow

`s10x metrics` prints, for every issue of the repo, how the issue went through s10x, then a summary. It reads only what GitHub already records, such as stage label changes, cards and merged PRs. It changes nothing on GitHub or in the repo. Times are in hours.

- Outcome: `done`, `unfinished` (closed without shipping), `not started` (never had a `stage:` label) or `in progress` (open and started), with the stage the issue stopped in.
- The time in each stage, the time waiting for you with `needs:human`, and the total time from opening the issue.
- Gate rounds sent back, exception cards by stage, ship sent back to design or build, and the number of cards.
- `defect after ship`: within 14 days after a done issue closed, a commit on the default branch reverted its PR, the `rollback` workflow in `.s10x.toml` ran after its PR merged, or an approver opened an issue titled `fix...` that mentions it.

`s10x metrics --json` prints the same data as one JSON object.

### Preview prototypes

`s10x protozero` shows the prototypes in the repo's `prototypes/` folder in the browser and prints the address. Only this machine can open it. To use a port other than 4870, add `--port <port>`. You can use the pages and switch between plans, pages, states, params and screen sizes, which include recent phones and tablets and three desktops. You can also click a width on the ruler, swap the width and the height, lock the height to that of the device, zoom, or drag the page to any size. The camera button saves the current screen, all devices or the devices you check as PNG files. To point an agent at a component, click `Select components`, click the components, then click `Copy`. The copied text has the fixed ID of each component, with labels in the language of the interface. The interface is in English or Traditional Chinese, light or dark. It follows the browser and the system until you use the two buttons at the top right.

A page can also show the design of a terminal program. Its size is then in columns and rows, and you can switch between dark colours, light colours and no colour.

`s10x protozero build` exports the preview as a folder of static files and prints its path. `s10x protozero text` saves each terminal page as plain text, so that an agent can compare the screen of the finished program with it. `s10x protozero check` checks the component IDs and the list of pages. [docs/prototypes.md](docs/prototypes.md) describes the folder and its rules. These commands need Node.js 22.18 or later with npm. The other `s10x` commands do not.

## Requirements

Install each of these tools before you use s10x:

| Tool | What s10x uses it for | Minimum version |
| --- | --- | --- |
| [Claude Code](https://code.claude.com/docs/en/setup) | Runs the s10x skills. | 2.1.0 |
| [git](https://git-scm.com/downloads) | Keeps each issue's work in its own worktree and branch, commits and pushes. | 2.36 |
| [GitHub CLI (`gh`)](https://cli.github.com/) | Reads and writes issues, pull requests, labels and comments. Uploads screenshots to pull requests. Merges pull requests and runs workflows. | 2.99.0 |
| [gitleaks](https://github.com/gitleaks/gitleaks) | Scans commits and text for secrets before anything goes to GitHub. | 8.19.0 |
| [`s10x` CLI](#install) | Changes stage labels, posts cards and records replies for the skills, and starts sessions. | Update it with the plugin by `s10x update`. |

## License

s10x is released under the [MIT License](LICENSE). Some skills adapt content from other MIT-licensed projects. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
