//! `s10x next <n> [reply]`: prepare issue <n>'s worktree and start a Claude Code session running `/s10x:next`.
//! `s10x handoff <n> [reply]`: start a new session running `/s10x:next`, and once it takes over, have the plugin's Stop hook end this one.
//! `s10x list`: list the repo's issues by s10x status.
//! `s10x info <n>`: print where issue <n> stands.
//! `s10x init` and `s10x doctor`: set up and check s10x for this repo and machine.
//! `s10x inbox [--push]`: list what waits for you in every repo `s10x init` ran in.
//! `s10x metrics [--json]`: compute the flow metrics of this repo's issues.
//! `s10x update [--stable | --beta | --canary | --channel <branch>]`: update the CLI and the s10x plugin from the current channel, switch to another, or build a branch from source, and list repos to run `s10x init` in again.
//! `s10x triage [--dry-run <n>...]`: judge the repo's new issues and start those that can start.
//! `s10x run [<goal>]` and `s10x board`: start a run toward a goal, or without a goal start a new orchestrator session for the open run, and print the open run's board.
//! `s10x --version`: print the version, channel and commit of the CLI and of the s10x plugin.
mod agent;
mod checks;
mod doctor;
mod evidence;
mod guard;
mod inbox;
mod info;
mod init;
mod issue_ops;
mod metrics;
mod report;
mod run;
mod triage;
mod update;
mod version;

use clap::{Parser, Subcommand};
use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{exit, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type R<T> = Result<T, String>;

/// Each status: name, letter, icon and ANSI color. An issue waiting for you shows the `waiting` icon.
const STATUSES: [(&str, char, &str, &str); 5] = [
    ("building", 'b', "🔨", "35"),
    ("shipping", 'i', "🚀", "32"),
    ("waiting", 'w', "🟡", "1;33"),
    ("new", 'n', "🆕", "36"),
    ("closed", 'c', "✅", "90"),
];

#[derive(Parser)]
#[command(
    about = "s10x: run GitHub issues through build and ship",
    arg_required_else_help = true,
    args_conflicts_with_subcommands = true
)]
struct Cli {
    /// Print the version, channel and commit of the CLI and of the s10x plugin
    #[arg(short = 'V', long)]
    version: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Set up s10x for this repo and machine
    Init {
        /// Write the changes without asking
        #[arg(long)]
        noconfirm: bool,
    },
    /// Check the s10x setup
    Doctor,
    /// Update the CLI and the s10x plugin to the newest version of the current channel, or switch channels
    #[command(group = clap::ArgGroup::new("pick").multiple(false))]
    Update {
        /// Switch to the stable channel
        #[arg(long, group = "pick")]
        stable: bool,
        /// Switch to the beta channel, the newest release
        #[arg(long, group = "pick")]
        beta: bool,
        /// Switch to the canary channel, built from each commit on the default branch
        #[arg(long, group = "pick")]
        canary: bool,
        /// Build the CLI from source from this branch of the s10x repo instead, such as a PR branch to test
        #[arg(long, value_name = "BRANCH", group = "pick")]
        channel: Option<String>,
    },
    /// Start or continue an issue in a Claude Code session
    Next {
        /// Issue number
        #[arg(value_name = "ISSUE", value_parser = issue_arg)]
        n: String,
        #[command(flatten)]
        settings: Settings,
        /// Your reply to the issue's latest card
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        reply: Vec<String>,
    },
    /// Hand the issue over to a session with a clear context
    Handoff {
        /// Issue number
        #[arg(value_name = "ISSUE", value_parser = issue_arg)]
        n: String,
        #[command(flatten)]
        settings: Settings,
        /// Your reply to the issue's latest card
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        reply: Vec<String>,
    },
    /// List what waits for you in every repo s10x init ran in
    Inbox {
        /// Send it as a push notification
        #[arg(long)]
        push: bool,
    },
    /// List the repo's issues by s10x status
    #[command(
        after_help = "Statuses: building (b), shipping (i), waiting (w), new (n), closed (c)"
    )]
    List {
        /// Comma-separated status names
        #[arg(long, value_name = "STATUS,...", value_parser = statuses_by_name, conflicts_with = "s")]
        status: Option<Statuses>,
        /// Status letters
        #[arg(short, value_name = "LETTERS", value_parser = statuses_by_letter)]
        s: Option<Statuses>,
    },
    /// Compute the flow metrics of this repo's issues
    Metrics {
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Judge the repo's new issues and start those that can start; run it on a schedule
    Triage {
        /// Judge the given issues and print the results, without writing to GitHub or starting sessions
        #[arg(long, requires = "issues")]
        dry_run: bool,
        /// Issue numbers, with --dry-run
        #[arg(value_name = "ISSUE", value_parser = issue_arg, requires = "dry_run")]
        issues: Vec<String>,
        #[command(flatten)]
        settings: Settings,
    },
    /// Start a run toward a goal, or without a goal start a new orchestrator session for the open run
    Run {
        /// Stop the open run
        #[arg(long, conflicts_with_all = ["authorization", "goal", "goal_file"])]
        stop: bool,
        /// A TOML file with what the orchestrator may do without asking: `reply`, a list of gate or exception, and `fix`, text; ~/.config/s10x/authorization.toml by default
        #[arg(long, value_name = "FILE")]
        authorization: Option<String>,
        /// A file with the goal of the run
        #[arg(long = "goal", value_name = "FILE", conflicts_with = "goal")]
        goal_file: Option<String>,
        /// The agent profile of the orchestrator session; the agent profile of the issue sessions by default
        #[arg(long, value_name = "NAME")]
        orchestrator_agent_profile: Option<String>,
        /// The Claude Code model of the orchestrator session
        #[arg(long, value_name = "MODEL")]
        orchestrator_model: Option<String>,
        /// The Claude Code effort of the orchestrator session
        #[arg(long, value_name = "EFFORT", value_parser = EFFORTS)]
        orchestrator_effort: Option<String>,
        /// The agent profile, model and effort of the issue sessions
        #[command(flatten)]
        settings: Settings,
        /// The goal of the run, in your own words; options after it still count as options
        goal: Vec<String>,
    },
    /// Print the open run's board
    Board {
        /// Return once the board does not stop this issue
        #[arg(long, value_name = "ISSUE", value_parser = issue_arg)]
        wait: Option<String>,
        /// The time limit of --wait in minutes
        #[arg(long, default_value_t = 30, requires = "wait")]
        timeout: u64,
    },
    /// Print where an issue stands
    Info {
        /// Issue number
        #[arg(value_name = "ISSUE", value_parser = issue_arg)]
        n: String,
    },
    #[command(name = "_update", hide = true)]
    AfterUpdate {
        // An older CLI runs `_update` without a channel.
        #[arg(default_value = "stable")]
        channel: String,
    },
    #[command(name = "_stage", hide = true)]
    Stage {
        #[arg(value_parser = issue_arg)]
        n: String,
        stage: String,
    },
    #[command(name = "_card", hide = true)]
    Card {
        #[arg(value_parser = issue_arg)]
        n: String,
        skill: String,
        file: String,
    },
    #[command(name = "_reply", hide = true, disable_help_flag = true)]
    Reply {
        #[arg(value_parser = issue_arg)]
        n: String,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        reply: Vec<String>,
    },
    #[command(name = "_issue", hide = true)]
    Issue {
        #[arg(value_parser = issue_arg)]
        n: String,
        /// Record now as the start of the run
        #[arg(long)]
        start: bool,
    },
    #[command(name = "_evidence-publish", hide = true)]
    EvidencePublish {
        #[arg(value_parser = issue_arg)]
        n: String,
        dir: String,
    },
    #[command(name = "_evidence-list", hide = true)]
    EvidenceList {
        #[arg(value_parser = issue_arg)]
        n: String,
    },
    #[command(name = "_wait-checks", hide = true)]
    WaitChecks {
        pr: u32,
        /// The time limit in minutes
        #[arg(long, default_value_t = 30)]
        timeout: u64,
        /// A workflow that must have a check on the PR head; repeat for each
        #[arg(long)]
        workflow: Vec<String>,
    },
    #[command(name = "_rules", hide = true)]
    Rules,
    #[command(name = "_run", hide = true)]
    RunOp {
        #[command(subcommand)]
        op: RunOp,
    },
    #[command(name = "_test-changes", hide = true)]
    TestChanges { base: String },
    #[command(name = "_check-report", hide = true)]
    CheckReport { file: String },
    #[command(name = "_claude", hide = true)]
    Claude {
        /// The Claude Code config directory of the session's agent profile
        #[arg(long)]
        config_dir: Option<PathBuf>,
        dir: PathBuf,
        #[arg(value_parser = issue_arg)]
        n: String,
        #[arg(allow_hyphen_values = true)]
        session: String,
        #[arg(allow_hyphen_values = true)]
        display: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },
    #[command(name = "_guard", hide = true)]
    Guard,
    #[command(name = "_pre-push", hide = true)]
    PrePush,
    #[command(name = "_ready", hide = true)]
    Ready,
    #[command(name = "_stop", hide = true)]
    Stop,
    #[command(name = "_permission", hide = true)]
    Permission,
    #[command(name = "_limited", hide = true)]
    Limited,
    #[command(name = "_end", hide = true)]
    End {
        pid: String,
        #[arg(allow_hyphen_values = true)]
        attach: Option<String>,
    },
}

/// The Claude Code efforts s10x accepts.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The agent profile, model and effort of a session; each one given replaces the one the issue remembers.
#[derive(clap::Args, Clone, Default)]
struct Settings {
    /// The agent profile of the issue sessions, a name in [agent_profiles] of the profile; each issue remembers it
    #[arg(long, value_name = "NAME")]
    agent_profile: Option<String>,
    /// The Claude Code model of the issue sessions; each issue remembers it
    #[arg(long)]
    model: Option<String>,
    /// The Claude Code effort of the issue sessions; each issue remembers it
    #[arg(long, value_parser = EFFORTS)]
    effort: Option<String>,
}

/// The orchestrator's commands.
#[derive(Subcommand)]
enum RunOp {
    Wait {
        /// Return after this many minutes even when nothing needs the orchestrator; no limit by default
        #[arg(long)]
        timeout: Option<u64>,
    },
    List {
        #[arg(value_parser = issue_arg)]
        issues: Vec<String>,
    },
    Start {
        #[arg(value_parser = issue_arg)]
        n: String,
    },
    Restart {
        #[arg(value_parser = issue_arg)]
        n: String,
    },
    Reply {
        #[arg(value_parser = issue_arg)]
        n: String,
        /// The file with the grounds
        file: String,
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        reply: Vec<String>,
    },
    Leave {
        #[arg(value_parser = issue_arg)]
        n: String,
        file: String,
    },
    SteppedIn {
        #[arg(value_parser = issue_arg)]
        n: String,
        file: String,
    },
    Rule {
        name: String,
        file: Option<String>,
    },
    Blockers {
        file: String,
    },
    End,
}

/// The statuses `s10x list` filters by.
#[derive(Clone)]
struct Statuses(Vec<&'static str>);

fn statuses_by_name(v: &str) -> R<Statuses> {
    statuses(
        v,
        v.split(',')
            .map(|s| STATUSES.iter().find(|x| x.0 == s).map(|x| x.0)),
    )
}

fn statuses_by_letter(v: &str) -> R<Statuses> {
    statuses(
        v,
        v.chars()
            .map(|c| STATUSES.iter().find(|x| x.1 == c).map(|x| x.0)),
    )
}

fn statuses(v: &str, found: impl Iterator<Item = Option<&'static str>>) -> R<Statuses> {
    match found.collect::<Option<Vec<_>>>() {
        Some(n) if !n.is_empty() => Ok(Statuses(n)),
        _ => Err(format!("unknown status: {v}")),
    }
}

fn issue_arg(n: &str) -> R<String> {
    issue_number(n).map(String::from)
}

fn main() {
    // arg_required_else_help leaves no subcommand only with --version.
    let Some(cmd) = Cli::parse().cmd else {
        return version::print();
    };
    let r = match cmd {
        Cmd::Next { n, settings, reply } => next(&n, &reply.join(" "), settings),
        Cmd::Handoff { n, settings, reply } => handoff(&n, &reply.join(" "), settings),
        Cmd::List { status, s } => list(status.or(s).map(|x| x.0).unwrap_or_default()),
        Cmd::Info { n } => info::info(&n),
        Cmd::Metrics { json } => metrics::metrics(json),
        Cmd::Init { noconfirm } => init::init(noconfirm),
        Cmd::Doctor => doctor::doctor(),
        Cmd::Update {
            stable,
            beta,
            canary,
            channel,
        } => {
            let release = [(stable, "stable"), (beta, "beta"), (canary, "canary")]
                .into_iter()
                .find_map(|(on, c)| on.then_some(c));
            update::update(release, channel)
        }
        Cmd::Inbox { push } => inbox::inbox(push),
        Cmd::Triage {
            dry_run,
            issues,
            settings,
        } => {
            if dry_run {
                triage::dry_run(&issues)
            } else {
                triage::triage(settings)
            }
        }
        Cmd::AfterUpdate { channel } => update::after_cli(&channel),
        Cmd::Stage { n, stage } => here().and_then(|d| issue_ops::stage(&d, &n, &stage)),
        Cmd::Card { n, skill, file } => here().and_then(|d| issue_ops::card(&d, &n, &skill, &file)),
        Cmd::Reply { n, reply } => here().and_then(|d| issue_ops::reply(&d, &n, &reply.join(" "))),
        Cmd::Issue { n, start } => here().and_then(|d| issue_ops::issue(&d, &n, start)),
        Cmd::EvidencePublish { n, dir } => here().and_then(|d| evidence::publish(&d, &n, &dir)),
        Cmd::EvidenceList { n } => here().and_then(|d| evidence::list(&d, &n)),
        Cmd::WaitChecks {
            pr,
            timeout,
            workflow,
        } => here()
            .and_then(|d| checks::wait(&d, &pr.to_string(), timeout, &workflow))
            .map(|code| exit(code)),
        Cmd::Rules => here().and_then(|d| rules(&d)),
        Cmd::Run {
            stop,
            authorization,
            goal_file,
            orchestrator_agent_profile,
            orchestrator_model,
            orchestrator_effort,
            settings,
            goal,
        } => run::start(run::Start {
            stop,
            authorization,
            goal_file,
            goal: goal.join(" "),
            orchestrator: Settings {
                agent_profile: orchestrator_agent_profile,
                model: orchestrator_model,
                effort: orchestrator_effort,
            },
            issues: settings,
        }),
        Cmd::Board { wait, timeout } => run::board(wait.as_deref(), timeout),
        Cmd::RunOp { op } => match op {
            RunOp::Wait { timeout } => run::wait(timeout),
            RunOp::List { issues } => run::list(&issues),
            RunOp::Start { n } => run::start_issue(&n),
            RunOp::Restart { n } => run::restart(&n),
            RunOp::Reply { n, file, reply } => run::reply(&n, &file, &reply.join(" ")),
            RunOp::Leave { n, file } => run::leave(&n, &file),
            RunOp::SteppedIn { n, file } => run::stepped_in(&n, &file),
            RunOp::Rule { name, file } => run::rule(&name, file.as_deref()),
            RunOp::Blockers { file } => run::blockers(&file),
            RunOp::End => run::end(),
        },
        Cmd::TestChanges { base } => here().and_then(|d| report::test_changes(&d, &base)),
        Cmd::CheckReport { file } => report::check_report(&file),
        Cmd::Claude {
            config_dir,
            dir,
            n,
            session,
            display,
            extra,
        } => start_claude(&dir, config_dir.as_deref(), &n, &session, &display, &extra),
        Cmd::Guard => guard::guard(),
        Cmd::PrePush => guard::pre_push(),
        Cmd::Ready => ready(),
        Cmd::Stop => stop(),
        Cmd::Permission => run::permission(),
        Cmd::Limited => run::limited(),
        Cmd::End { pid, attach } => end(&pid, attach.as_deref()),
    };
    if let Err(e) = r {
        eprintln!("s10x: {e}");
        exit(1);
    }
}

fn here() -> R<PathBuf> {
    env::current_dir().map_err(|e| e.to_string())
}

fn issue_number(n: &str) -> R<&str> {
    if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
        Ok(n)
    } else {
        Err(format!("the issue number must be a number: {n}"))
    }
}

/// Runs `prog` in `dir`; returns its trimmed stdout, or its stderr as the error.
fn run(dir: &Path, prog: &str, args: &[&str]) -> R<String> {
    let o = Command::new(prog)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run {prog}: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if o.status.success() {
        Ok(text(&o.stdout))
    } else {
        Err(text(&o.stderr))
    }
}

fn git(dir: &Path, args: &[&str]) -> R<String> {
    run(dir, "git", args)
}

fn common_dir(dir: &Path) -> R<PathBuf> {
    git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map(PathBuf::from)
    .map_err(|_| "run this in a git repo".to_string())
}

fn main_dir(dir: &Path) -> R<PathBuf> {
    Ok(common_dir(dir)?
        .parent()
        .ok_or("cannot find the repo's main working tree")?
        .to_path_buf())
}

/// The file that records that `s10x init` ran in this clone; it lives in the git directory, so git never tracks it.
fn init_record(dir: &Path) -> R<PathBuf> {
    Ok(common_dir(dir)?.join("s10x-init"))
}

/// The user's list of repos `s10x init` ran in, one main directory per line.
fn repo_list() -> R<PathBuf> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(Path::new(&home).join(".config/s10x/repos"))
}

fn repo_list_text() -> String {
    repo_list()
        .and_then(|p| fs::read_to_string(p).map_err(|e| e.to_string()))
        .unwrap_or_default()
}

const NOT_INIT: &str = "s10x init has not run in this clone: run s10x init in the repo first";

/// What the local exclude list must hold: s10x's worktrees, and the verification evidence and standing rules, which stay out of git.
const EXCLUDED: [&str; 3] = [".worktrees/", ".s10x/evidence/", ".s10x/rules/"];

/// The local exclude list: its path, its text, and its text with every line of `EXCLUDED` in it.
fn exclude(main: &Path) -> R<(PathBuf, String, String)> {
    let path = PathBuf::from(git(
        main,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "info/exclude",
        ],
    )?);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut new = text.clone();
    for line in EXCLUDED {
        if !text.lines().any(|l| l.trim() == line) {
            if !new.is_empty() && !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(line);
            new.push('\n');
        }
    }
    Ok((path, text, new))
}

/// Prints each standing rule: a file in `.s10x/rules/` of the main working tree that git does not track.
/// A file that a commit put there is left out, because an account that is not an approver can write it.
fn rules(dir: &Path) -> R<()> {
    let main = main_dir(dir)?;
    // -z keeps a name with non-ASCII characters as it is; without it git quotes the name.
    let files = git(&main, &["ls-files", "--others", "-z", "--", ".s10x/rules/"])?;
    for file in files.split('\0').filter(|f| !f.is_empty()) {
        // A file that is not text, such as an editor's swap file, must not hide the other rules.
        match fs::read_to_string(main.join(file)) {
            Ok(text) => println!("== {file}\n{}", text.trim_end()),
            Err(e) => eprintln!("s10x: skipped {file}: {e}"),
        }
    }
    Ok(())
}

/// Asks `question` on the terminal; true when the answer is yes or empty.
fn confirm(question: &str) -> R<bool> {
    print!("{question} [Y/n] ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    let read = io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    // 0 bytes is end of input (Ctrl-D), which must not count as Enter.
    Ok(read > 0 && ["", "y", "yes"].contains(&answer.trim().to_lowercase().as_str()))
}

fn has_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

// shortcut: reads flat objects of `claude ... --json` output by string search; use a JSON parser if its format changes.
/// The objects in a JSON array of flat objects, as text.
fn json_objects(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1)
}

/// The string field `k` of a JSON object read by `json_objects`, or "" when it has none.
fn field(o: &str, k: &str) -> String {
    o.split(&format!("\"{k}\": \""))
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap_or_default()
        .to_string()
}

fn write_file(path: &Path, text: &str) -> R<()> {
    fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::write(path, text))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn path_str(p: &Path) -> R<&str> {
    p.to_str()
        .ok_or_else(|| format!("the path is not UTF-8: {}", p.display()))
}

const LABELS: [&str; 4] = [
    "stage:building",
    "stage:shipping",
    "stage:shipped",
    "needs:human",
];

/// The host and `owner/name` of origin, from origin's URL as configured.
fn origin(main: &Path) -> R<(String, String)> {
    let url = git(main, &["config", "--get", "remote.origin.url"])
        .map_err(|_| "this repo has no origin".to_string())?;
    let (host, slug, ssh) =
        url_parts(&url).ok_or_else(|| format!("cannot read a GitHub repo from origin: {url}"))?;
    Ok((github_host(&host, ssh), slug))
}

/// The host, `owner/name`, and whether it is an SSH URL, from a git remote URL.
fn url_parts(url: &str) -> Option<(String, String, bool)> {
    let (host, path, ssh) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
            (auth, path, scheme.contains("ssh"))
        }
        // scp-like syntax: [user@]host:owner/name
        None => url.split_once(':').map(|(h, p)| (h, p, true))?,
    };
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_lowercase();
    let slug = path.trim_end_matches('/').trim_end_matches(".git");
    let ok =
        !host.is_empty() && slug.split('/').count() == 2 && !slug.split('/').any(str::is_empty);
    ok.then(|| (host, slug.to_string(), ssh))
}

/// The host gh uses for `host`: an SSH alias resolves through the SSH config, and a subdomain of github.com is github.com, as in gh.
fn github_host(host: &str, ssh: bool) -> String {
    let resolved = ssh
        .then(|| run(Path::new("/"), "ssh", &["-G", host]).ok())
        .flatten()
        .and_then(|o| {
            o.lines()
                .find_map(|l| l.strip_prefix("hostname ").map(str::to_lowercase))
        })
        .unwrap_or_else(|| host.to_string());
    if resolved.ends_with(".github.com") {
        "github.com".into()
    } else {
        resolved
    }
}

/// The account gh uses on `host`; fails with the login command when it has none that works.
fn gh_account(dir: &Path, host: &str) -> R<String> {
    run(dir, "gh", &["api", "user", "--hostname", host, "--jq", ".login"]).map_err(|_| {
        format!("gh is not logged in to {host}; s10x supports only GitHub and GitHub Enterprise\n  fix: gh auth login --hostname {host}")
    })
}

/// The repo on GitHub: visibility (PUBLIC, PRIVATE or INTERNAL), owner, and default branch, empty when it has none.
/// Fails naming the account when gh's account on `host` cannot write to it.
fn repo_info(main: &Path, host: &str, slug: &str) -> R<(String, String, String)> {
    let out = run(
        main,
        "gh",
        &[
            "repo",
            "view",
            &format!("{host}/{slug}"),
            "--json",
            "visibility,owner,viewerPermission,defaultBranchRef",
            "--jq",
            r#"[.visibility, .owner.login, .viewerPermission, (.defaultBranchRef.name // "")] | join(" ")"#,
        ],
    );
    let mut parts: Vec<String> = out
        .as_deref()
        .unwrap_or_default()
        .split(' ')
        .map(String::from)
        .collect();
    // `run` trims the trailing space an empty default branch leaves.
    if parts.len() == 3 {
        parts.push(String::new());
    }
    match &parts[..] {
        [v, o, p, d] if ["ADMIN", "MAINTAIN", "WRITE"].contains(&p.as_str()) => {
            Ok((v.clone(), o.clone(), d.clone()))
        }
        _ => {
            let login = gh_account(main, host)?;
            let why = out.err().map(|e| format!(" ({e})")).unwrap_or_default();
            Err(format!(
                "the account {login} that gh uses on {host} cannot read {slug} or cannot write to it{why}\n  fix: switch to an account with access: gh auth switch --hostname {host}"
            ))
        }
    }
}

fn gh_default_check(main: &Path, host: &str, slug: &str) -> R<()> {
    // The repo `gh` uses when none is named.
    let d = run(
        main,
        "gh",
        &[
            "repo",
            "view",
            "--json",
            "nameWithOwner",
            "--jq",
            ".nameWithOwner",
        ],
    )
    .unwrap_or_default();
    if d.eq_ignore_ascii_case(slug) {
        Ok(())
    } else {
        let now = if d.is_empty() { "not set" } else { &d };
        Err(format!(
            "gh's default repo ({now}) is not origin's {slug}\n  fix: gh repo set-default {host}/{slug}"
        ))
    }
}

/// The accounts `.s10x.toml` lists as approvers; None when it lists none, and the repo owner approves.
fn approvers(config: &toml::Table) -> Option<Vec<&str>> {
    let list = config.get("approvers")?.as_array()?;
    Some(list.iter().filter_map(|v| v.as_str()).collect()).filter(|l: &Vec<&str>| !l.is_empty())
}

/// The approvers as `skills/post/SKILL.md` defines them: from `.s10x.toml` on origin's `default` branch as last fetched, or `owner`.
fn origin_approvers(dir: &Path, default: &str, owner: &str) -> R<Vec<String>> {
    let config: toml::Table = git(dir, &["show", &format!("origin/{default}:.s10x.toml")])
        .unwrap_or_default()
        .parse()
        .map_err(|e| format!(".s10x.toml has a format error: {e}"))?;
    let list = approvers(&config).unwrap_or(vec![owner]);
    Ok(list.into_iter().map(String::from).collect())
}

/// The s10x labels `repo` (`host/owner/name`) lacks; GitHub matches label names without case.
fn missing_labels(main: &Path, repo: &str) -> R<Vec<&'static str>> {
    let out = run(
        main,
        "gh",
        &[
            "label", "list", "-R", repo, "--limit", "1000", "--json", "name", "--jq", ".[].name",
        ],
    )?;
    Ok(LABELS
        .into_iter()
        .filter(|l| !out.lines().any(|h| h.eq_ignore_ascii_case(l)))
        .collect())
}

/// URLs of open PRs from this repo, not a fork, whose branch `s10x init` named.
fn init_prs(main: &Path, repo: &str) -> R<Vec<String>> {
    let out = run(
        main,
        "gh",
        &[
            "pr",
            "list",
            "-R",
            repo,
            "--state",
            "open",
            "--limit",
            "10000",
            "--json",
            "headRefName,isCrossRepository,url",
            "--jq",
            r#".[] | "\(.headRefName) \(.isCrossRepository) \(.url)""#,
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| match l.split(' ').collect::<Vec<_>>()[..] {
            [head, "false", url] if head.starts_with("s10x/init-") => Some(url.to_string()),
            _ => None,
        })
        .collect())
}

/// Issue `n`'s state, author and comma-joined labels, as `<state> <author> <labels>`.
fn issue_line(main: &Path, n: &str) -> R<String> {
    run(
        main,
        "gh",
        &[
            "issue",
            "view",
            n,
            "--json",
            "state,author,labels",
            "--jq",
            r#".state + " " + .author.login + " " + ([.labels[].name] | join(","))"#,
        ],
    )
    .map_err(|e| format!("cannot find issue #{n}: {e}"))
}

/// The state, author and labels in `issue_line`'s output.
fn issue_fields(issue: &str) -> [&str; 3] {
    let mut f = issue.splitn(3, ' ');
    [(); 3].map(|_| f.next().unwrap_or_default())
}

/// The repo's name, default branch and owner, as `<name> <default> <owner>`.
fn repo_line(main: &Path) -> R<String> {
    run(
        main,
        "gh",
        &[
            "repo",
            "view",
            "--json",
            "name,defaultBranchRef,owner",
            "--jq",
            r#".name + " " + .defaultBranchRef.name + " " + .owner.login"#,
        ],
    )
}

/// The display name of issue `n`'s session, from `issue_line`'s output; a `reply` means the session carries on instead of waiting.
fn display_name(main: &Path, repo: &str, n: &str, issue: &str, reply: &str) -> String {
    let replied = !reply.trim().is_empty();
    let [state, _, labels] = issue_fields(issue);
    let card = || issue_ops::latest_card(main, n);
    let state = issue_ops::state(state == "CLOSED", labels, replied, card);
    issue_ops::display(repo, n, state)
}

/// A terminal stays attached to the session and each one it hands off to.
/// Each of `settings` that is given replaces the one remembered for the issue.
fn next(n: &str, reply: &str, settings: Settings) -> R<()> {
    let Some(s) = start(n, reply, settings)? else {
        return Ok(());
    };
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    if tty && attach_line(&s.session)?.is_some() {
        println!("started session: {}", s.session);
        println!("worktree: {}", s.dir.display());
        return follow(&s.main, n, s.session);
    }
    print_started(&s)
}

/// Attaches this terminal to `session`; each time the attached session ends because it handed off, attaches to the new one.
fn follow(main: &Path, n: &str, mut session: String) -> R<()> {
    while let Some(attach) = attach_line(&session)? {
        Command::new("sh")
            .arg("-c")
            .arg(&attach)
            .current_dir(main)
            .status()
            .map_err(|e| e.to_string())?;
        let text = fs::read_to_string(state_file(main, n, "handoff")).unwrap_or_default();
        let Some(new) = text
            .lines()
            .filter_map(|l| l.split_once(' '))
            .find(|(old, _)| *old == session)
            .map(|(_, new)| new.to_string())
        else {
            break;
        };
        // Still running: the user detached.
        if sessions(main, n)
            .iter()
            .any(|(_, s, alive)| *alive && *s == session)
        {
            break;
        }
        session = new;
    }
    Ok(())
}

/// A session the launcher started: the repo's main working tree, the session's directory and name, and when the launcher ended.
struct Started {
    main: PathBuf,
    dir: PathBuf,
    session: String,
    end: Instant,
}

/// Prepares issue <n>'s worktree and starts its session through the launcher, or in this terminal without one; None when a closed issue needed no session.
fn start(n: &str, reply: &str, settings: Settings) -> R<Option<Started>> {
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let issue = issue_line(&main, n)?;
    let [state, author, labels] = issue_fields(&issue);
    let inited = init_record(&main)?.exists();
    if state != "CLOSED" && !inited {
        return Err(NOT_INIT.into());
    }
    let repo = repo_line(&main)?;
    let [name, default, owner] = repo.split(' ').collect::<Vec<_>>()[..] else {
        return Err(format!("cannot read the repo's default branch: {repo}"));
    };
    let fetched = match git(&main, &["fetch", "--quiet", "--prune", "origin"]) {
        Ok(_) => {
            update_default(&main, default);
            true
        }
        Err(e) => {
            println!("skipped updating {default}: cannot fetch origin ({e})");
            false
        }
    };
    let wt = main.join(".worktrees/s10x").join(n);
    let remembered = remembered_model(&main, n);
    let remembered = remembered
        .iter()
        .find(|(k, _)| k == AGENT_KEY)
        .map(|(_, v)| v.as_str());
    if state == "CLOSED" {
        if !clean_up(&main, n, &wt, default, fetched, inited)? {
            return Ok(None);
        }
        // Only a session needs the agent profile, so a closed issue with nothing left needs none.
        let agent = agent_profile(settings.agent_profile.as_deref(), remembered)?;
        let config_dir = agent.as_deref().map(agent_dir).transpose()?;
        let display = issue_ops::display(name, n, "closed");
        return launch(
            &main,
            &main,
            n,
            name,
            &display,
            &format!("/s10x:next {n}"),
            config_dir.as_deref(),
        )
        .map(Some);
    }
    // Only an approver's issue runs, so a stranger's issue cannot steer the agent.
    if !origin_approvers(&main, default, owner)?
        .iter()
        .any(|a| a.eq_ignore_ascii_case(author))
    {
        return Err(format!(
            "#{n} was opened by {author}, who is not an approver, so s10x does not run it\n  fix: have an approver open an issue with the request"
        ));
    }
    let waiting = labels.split(',').any(|l| l == "needs:human");
    if !waiting {
        // The latest session running `s10x next` itself is handing off, so it does not block.
        let running = sessions(&main, n)
            .pop()
            .filter(|(_, s, alive)| *alive && env::var("S10X_SESSION").as_deref() != Ok(s));
        if let Some((_, session, _)) = running {
            let mut e = format!(
                "#{n} already has a running session: {session}\nworktree: {}",
                wt.display()
            );
            if !reply.is_empty() {
                e += "\nthis reply was not sent: type it in that session, or end that session and run this again";
            }
            return Err(e);
        }
    }
    let agent = agent_profile(settings.agent_profile.as_deref(), remembered)?;
    let config_dir = agent.as_deref().map(agent_dir).transpose()?;
    if !reply.is_empty() && waiting {
        issue_ops::reply(&main, n, reply)?;
    }
    add_worktree(&main, n, &wt, default)?;
    // A session that will not start records nothing.
    if launcher()?.is_none() && !has_terminal() {
        return Err(NO_TERMINAL.into());
    }
    let given = Settings {
        agent_profile: settings.agent_profile.and(agent),
        ..settings
    };
    for (key, value) in remember_model(&main, n, given)? {
        println!("{}: {value}", key.replace('_', " "));
    }
    let prompt = if reply.is_empty() {
        format!("/s10x:next {n}")
    } else {
        format!("/s10x:next {n} {reply}")
    };
    let display = display_name(&main, name, n, &issue, reply);
    let replies = !reply.is_empty() && waiting;
    // Without a launcher, the new session takes over this process, so nothing can run after it.
    if replies && launcher()?.is_none() {
        end_sessions(&main, n, None)?;
    }
    let started = launch(
        &main,
        &wt,
        n,
        name,
        &display,
        &prompt,
        config_dir.as_deref(),
    )?;
    // Until the new session runs, `s10x _run wait` would report an issue whose latest session ended.
    if replies {
        if let Err(e) = end_sessions(&main, n, Some(&started.session)) {
            eprintln!("s10x: {e}");
        }
    }
    Ok(Some(started))
}

/// As `start`, for a session that a run or `s10x triage` starts: its `.auto` file records that it takes a slot of `max_sessions`.
fn start_auto(n: &str, reply: &str, settings: Settings) -> R<Option<Started>> {
    let s = start(n, reply, settings)?;
    if let Some(s) = &s {
        write_file(&state_file(&s.main, &s.session, "auto"), "")?;
    }
    Ok(s)
}

/// Whether a run or `s10x triage` started `session`, or the session that handed off to it.
fn started_by_s10x(main: &Path, session: &str) -> bool {
    state_file(main, session, "auto").exists()
}

/// Prints the name of the started session, how to attach to it and its worktree.
fn print_started(s: &Started) -> R<()> {
    println!("started session: {}", s.session);
    if let Some(attach) = attach_line(&s.session)? {
        println!("{attach}");
    }
    println!("worktree: {}", s.dir.display());
    Ok(())
}

/// Starts a new session running `/s10x:next`, waits until its Claude Code receives it, then records that the Stop hook ends this one.
fn handoff(n: &str, reply: &str, settings: Settings) -> R<()> {
    if launcher()?.is_none() {
        return Err(format!(
            "the profile has no launcher, so no new session can start: {PROFILE_DOCS}"
        ));
    }
    // A line break would submit the command early.
    let words: Vec<&str> = reply
        .split(['\n', '\r'])
        .filter(|s| !s.is_empty())
        .collect();
    // The new session takes over the slot of `max_sessions` this one has.
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let auto = env::var("S10X_SESSION").is_ok_and(|s| started_by_s10x(&main, &s));
    let start = if auto { start_auto } else { start };
    let Some(s) = start(n, &words.join(" "), settings)? else {
        return Ok(());
    };
    let secs = wait_for_prompt(&s, 60);
    if fs::remove_file(state_file(&s.main, &s.session, "wait")).is_ok() {
        for (pid, name, alive) in sessions(&s.main, n) {
            if alive && name == s.session {
                run(&s.main, "kill", &[&pid]).ok();
            }
        }
        return Err(format!(
            "the new session {} did not take over within {secs} seconds, so it was ended; this session carries on",
            s.session
        ));
    }
    println!("started session: {}", s.session);
    let attach = attach_line(&s.session)?;
    if let Some(a) = &attach {
        println!("{a}");
    }
    if let Err(why) = end_old(&s, n, attach.as_deref()) {
        println!("cannot attach on its own: {why}; this session does not end");
    }
    Ok(())
}

/// Waits until the session's Claude Code receives its first prompt, for at most `secs` after the launcher ended; returns that limit.
/// The session's `.wait` file still exists when it received none.
fn wait_for_prompt(s: &Started, secs: u64) -> u64 {
    // shortcut: S10X_READY_SECS only lets the tests wait less; drop it if a setting is ever wanted.
    let secs = env::var("S10X_READY_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(secs);
    let wait = state_file(&s.main, &s.session, "wait");
    while wait.exists() && s.end.elapsed() < Duration::from_secs(secs) {
        sleep(Duration::from_millis(100));
    }
    secs
}

/// For how many minutes `session` has not received its first prompt; None once it received one.
fn unprompted_minutes(main: &Path, session: &str) -> Option<u64> {
    let since = fs::metadata(state_file(main, session, "wait")).ok()?;
    Some(
        since
            .modified()
            .ok()?
            .elapsed()
            .unwrap_or_default()
            .as_secs()
            / 60,
    )
}

/// Deletes the session records of issue or run `n`.
fn forget_sessions(main: &Path, n: &str) {
    for (_, session, _) in sessions(main, n) {
        fs::remove_file(state_file(main, &session, "wait")).ok();
        fs::remove_file(state_file(main, &session, "auto")).ok();
    }
    fs::remove_file(state_file(main, n, "session")).ok();
}

/// The profile's `attach` for `session`, when it has one.
fn attach_line(session: &str) -> R<Option<String>> {
    Ok(profile()?
        .and_then(|p| p.get("attach")?.as_str().map(String::from))
        .map(|a| a.replace("{session}", session)))
}

/// Where `handoff` leaves, for the Stop hook, the Claude Code it ends: one file per pid.
fn handoff_dir() -> R<PathBuf> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(Path::new(&home).join(".config/s10x/handoff"))
}

/// When process `pid` started, as `ps` prints it, which tells a reused pid apart.
fn lstart(pid: &str) -> R<String> {
    run(Path::new("/"), "ps", &["-o", "lstart=", "-p", pid])
}

/// Records that the Stop hook ends the Claude Code running this handoff, and for one started by hand, the attach command to send to its shell.
/// Fails saying why when a Claude Code started by hand could not have its terminal attached to the new session; it then keeps running.
fn end_old(s: &Started, n: &str, attach: Option<&str>) -> R<()> {
    let pid = env::var("CLAUDE_PID")
        .ok()
        .filter(|p| issue_number(p).is_ok())
        .ok_or("cannot find the Claude Code running s10x handoff")?;
    let started = lstart(&pid).map_err(|_| "cannot find the Claude Code running s10x handoff")?;
    let line = if let Ok(old) = env::var("S10X_SESSION") {
        // `s10x next` attached to the old session follows this line to the new one.
        let file = state_file(&s.main, n, "handoff");
        let text = fs::read_to_string(&file).unwrap_or_default();
        write_file(&file, &format!("{text}{old} {}\n", s.session))?;
        String::new()
    } else {
        let parent = run(Path::new("/"), "ps", &["-o", "ppid=", "-p", &pid])?;
        let comm = run(Path::new("/"), "ps", &["-o", "comm=", "-p", &parent]).unwrap_or_default();
        let comm = comm
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_start_matches('-');
        if !["sh", "bash", "zsh", "fish", "dash", "ksh"].contains(&comm) {
            return Err("Claude Code does not return to a shell when it ends".into());
        }
        manual_attach(attach)?
    };
    write_file(&handoff_dir()?.join(&pid), &format!("{started}\n{line}"))
}

/// The `attach` that `send` can type into this terminal's shell after a handoff, or why it cannot.
fn manual_attach(attach: Option<&str>) -> R<String> {
    let attach = attach.ok_or("the profile has no attach")?;
    let send = send_template()?.ok_or("the profile has no send")?;
    send_target(&send).map_err(|e| format!("this terminal cannot receive what send sends: {e}"))?;
    Ok(attach.to_string())
}

/// `s10x _ready`, the UserPromptSubmit hook: records that this session's Claude Code received its first prompt.
fn ready() -> R<()> {
    let session = env::var("S10X_SESSION").map_err(|e| e.to_string())?;
    if !session.contains('/') {
        fs::remove_file(state_file(&main_dir(&here()?)?, &session, "wait")).ok();
    }
    Ok(())
}

/// `s10x _stop`, the Stop hook: when `handoff` recorded the Claude Code running this hook, starts `s10x _end` for it, detached, and returns.
/// When the reply that ended the turn has no handoff note, it first asks Claude Code to continue once to print it.
/// Without a handoff, `run::turn_ended` handles the sessions of a run.
fn stop() -> R<()> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).ok();
    let input: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
    let again = input["stop_hook_active"].as_bool();
    // A Claude Code that does not send its last reply never gets a reminder.
    let card_missing = again == Some(false)
        && input["last_assistant_message"]
            .as_str()
            .is_some_and(|reply| !reply.contains('🔁'));
    let dir = handoff_dir()?;
    let mut pid = std::os::unix::process::parent_id().to_string();
    // The hook's ancestors, up to its Claude Code.
    for _ in 0..10 {
        let record = dir.join(&pid);
        if let Ok(text) = fs::read_to_string(&record) {
            let (started, attach) = text.split_once('\n').unwrap_or((&text, ""));
            let alive = lstart(&pid).as_deref() == Ok(started);
            if alive && card_missing {
                println!(
                    r#"{{"decision":"block","reason":"Print the handoff note from the s10x:handoff skill, then stop."}}"#
                );
                return Ok(());
            }
            fs::remove_file(&record).ok();
            fs::remove_dir(&dir).ok();
            if alive {
                let mut end = Command::new(env::current_exe().map_err(|e| e.to_string())?);
                end.args(["_end", &pid]);
                if !attach.is_empty() {
                    end.arg(attach);
                }
                end.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .process_group(0)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        match run(Path::new("/"), "ps", &["-o", "ppid=", "-p", &pid]) {
            Ok(p) if p.parse::<u32>().is_ok_and(|p| p > 1) => pid = p,
            _ => break,
        }
    }
    // Background work or a scheduled prompt wakes the session again.
    let pauses = ["background_tasks", "session_crons"]
        .iter()
        .any(|k| input[*k].as_array().is_some_and(|a| !a.is_empty()));
    again.map_or(Ok(()), |again| run::turn_ended(again, pauses))
}

/// `s10x _end <pid> [attach]`: ends the Claude Code `pid`, then sends `attach` and Enter to the shell it returns to.
fn end(pid: &str, attach: Option<&str>) -> R<()> {
    run(Path::new("/"), "kill", &[pid])?;
    let deadline = Instant::now() + Duration::from_secs(30);
    // A zombie has ended; only its parent can reap it.
    while run(Path::new("/"), "ps", &["-o", "stat=", "-p", pid]).is_ok_and(|s| !s.starts_with('Z'))
    {
        if Instant::now() > deadline {
            return Err(format!("Claude Code (pid {pid}) did not end"));
        }
        sleep(Duration::from_millis(100));
    }
    if let Some(attach) = attach {
        let send = send_template()?.ok_or("the profile has no send")?;
        send_pieces(&send, &[attach, "\r"])?;
    }
    Ok(())
}

/// Sends each piece through the `send` template, a second apart, and stops at the first that fails.
fn send_pieces(send: &str, pieces: &[&str]) -> R<()> {
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 {
            // Claude Code does not submit text that arrives together with its Enter.
            sleep(Duration::from_secs(1));
        }
        send_piece(send, piece)?;
    }
    Ok(())
}

/// Runs the `send` template with `piece` on standard input, so a reply never reaches a shell.
fn send_piece(send: &str, piece: &str) -> R<()> {
    let mut child = Command::new("sh")
        .args(["-c", send])
        .stdin(Stdio::piped())
        // The handoff skill reads what s10x prints, so the template's own output stays out of it.
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // A template that does not read its input closes the pipe; its exit status decides.
    let _ = child.stdin.take().unwrap().write_all(piece.as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(status.to_string())
    }
}

/// Fast-forwards the default branch without switching branches, as the ship skill does.
fn update_default(main: &Path, d: &str) {
    let r = if git(main, &["symbolic-ref", "--short", "-q", "HEAD"]).as_deref() == Ok(d) {
        git(
            main,
            &[
                "merge",
                "--ff-only",
                "--no-autostash",
                "--quiet",
                &format!("origin/{d}"),
            ],
        )
    } else {
        git(main, &["fetch", "--quiet", "origin", &format!("{d}:{d}")])
    };
    if let Err(e) = r {
        println!("skipped updating {d}: {e}");
    }
}

fn state_file(main: &Path, n: &str, ext: &str) -> PathBuf {
    main.join(".worktrees/s10x").join(format!("{n}.{ext}"))
}

/// The key of the agent profile in a `.model` file.
const AGENT_KEY: &str = "agent_profile";

/// Issue <n>'s remembered agent profile, model and effort, as `<key> <value>` lines in its `.model` file; Claude Code's own default applies to a missing model or effort.
fn remembered_model(main: &Path, n: &str) -> Vec<(String, String)> {
    fs::read_to_string(state_file(main, n, "model"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Replaces the given ones of issue <n>'s remembered agent profile, model and effort, and returns the result.
fn remember_model(main: &Path, n: &str, given: Settings) -> R<Vec<(String, String)>> {
    let old = remembered_model(main, n);
    if given.agent_profile.is_none() && given.model.is_none() && given.effort.is_none() {
        return Ok(old);
    }
    let kept = |key| old.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let new: Vec<(String, String)> = [
        (AGENT_KEY, given.agent_profile.or_else(|| kept(AGENT_KEY))),
        ("model", given.model.or_else(|| kept("model"))),
        ("effort", given.effort.or_else(|| kept("effort"))),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k.to_string(), v?)))
    .collect();
    let text: String = new.iter().map(|(k, v)| format!("{k} {v}\n")).collect();
    write_file(&state_file(main, n, "model"), &text)?;
    Ok(new)
}

/// Issue <n>'s sessions, oldest first: pid, name, and whether the pid is still claude running `/s10x:next <n>`.
fn sessions(main: &Path, n: &str) -> Vec<(String, String, bool)> {
    sessions_of(main, n, "next")
}

/// As `sessions`, for the sessions that run `/s10x:<skill> <n>`; the orchestrator of run <n> runs `/s10x:run <n>`.
fn sessions_of(main: &Path, n: &str, skill: &str) -> Vec<(String, String, bool)> {
    let text = fs::read_to_string(state_file(main, n, "session")).unwrap_or_default();
    let key = format!(" /s10x:{skill} {n}");
    let ours =
        |a: String| a.contains("claude") && (a.ends_with(&key) || a.contains(&format!("{key} ")));
    text.lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(pid, name)| {
            let alive = issue_number(pid).is_ok()
                && run(main, "ps", &["-p", pid, "-o", "args="]).is_ok_and(ours);
            (pid.to_string(), name.to_string(), alive)
        })
        .collect()
}

/// Ends issue <n>'s running sessions, other than `new` and the one that runs this command.
fn end_sessions(main: &Path, n: &str, new: Option<&str>) -> R<()> {
    let own = env::var("S10X_SESSION").unwrap_or_default();
    let others = sessions(main, n)
        .into_iter()
        .filter(|s| s.2 && s.1 != own && Some(s.1.as_str()) != new);
    for (pid, session, _) in others {
        run(main, "kill", &[&pid])?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while sessions(main, n).iter().any(|s| s.0 == pid && s.2) {
            if Instant::now() > deadline {
                return Err(format!("the session {session} did not end"));
            }
            sleep(Duration::from_millis(100));
        }
        println!("ended session: {session}");
    }
    Ok(())
}

/// Adds the lines of `EXCLUDED` that the local exclude list lacks.
fn ensure_excluded(main: &Path) -> R<()> {
    let (path, old, new) = exclude(main)?;
    if new != old {
        write_file(&path, &new)?;
    }
    Ok(())
}

fn add_worktree(main: &Path, n: &str, wt: &Path, default: &str) -> R<()> {
    ensure_excluded(main)?;
    if wt.exists() {
        return Ok(());
    }
    let (w, branch) = (path_str(wt)?, format!("s10x/{n}"));
    let has = |r: String| git(main, &["rev-parse", "--verify", "--quiet", &r]).is_ok();
    let r = if has(format!("refs/heads/{branch}")) {
        git(main, &["worktree", "add", "--quiet", w, &branch])
    } else if has(format!("refs/remotes/origin/{branch}")) {
        git(
            main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                &branch,
                w,
                &format!("origin/{branch}"),
            ],
        )
    } else {
        git(
            main,
            &[
                "worktree",
                "add",
                "--quiet",
                "--no-track",
                "-b",
                &branch,
                w,
                &format!("origin/{default}"),
            ],
        )
    };
    r.map(|_| ())
        .map_err(|e| format!("cannot create the worktree: {e}"))
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The machine's profile, or None when it has none.
fn profile() -> R<Option<toml::Table>> {
    let Some(home) = env::var_os("HOME") else {
        return Ok(None);
    };
    let Ok(text) = fs::read_to_string(Path::new(&home).join(".config/s10x/profile.toml")) else {
        return Ok(None);
    };
    text.parse()
        .map(Some)
        .map_err(|e| format!("the profile has a format error: {e}"))
}

/// The profile's `send` command line, when it has one.
fn send_template() -> R<Option<String>> {
    Ok(profile()?.and_then(|p| p.get("send")?.as_str().map(String::from)))
}

/// The profile's `[agent_profiles]`: each name with its Claude Code config directory as written, in the order of the file.
fn agent_profiles() -> R<Vec<(String, String)>> {
    let profile = profile()?;
    if profile
        .as_ref()
        .is_some_and(|p| p.contains_key("claude_config_dirs"))
    {
        return Err("the profile still has claude_config_dirs: replace it with an [agent_profiles] table of names and config directories".into());
    }
    let Some(value) = profile.and_then(|p| p.get("agent_profiles").cloned()) else {
        return Ok(Vec::new());
    };
    let bad = "agent_profiles in the profile must be a table of names and config directories";
    let table = value.as_table().ok_or(bad)?;
    table
        .iter()
        .map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect::<Option<_>>()
        .ok_or(bad.into())
}

/// The Claude Code config directories of the profile's agent profiles, as written; empty when it lists none.
fn agent_profile_dirs() -> R<Vec<String>> {
    Ok(agent_profiles()?.into_iter().map(|(_, d)| d).collect())
}

/// The Claude Code config directories with the s10x plugin installed, each with the name `s10x init` gives its agent profile and its path as the profile writes it.
/// They are `~/.claude`, each `~/.claude-*` and the directory in `CLAUDE_CONFIG_DIR`.
fn config_dirs() -> Vec<(String, String)> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = fs::read_dir(&home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".claude-"))
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths.insert(0, home.join(".claude"));
    paths.extend(
        env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
    );
    let mut found: Vec<(String, String)> = Vec::new();
    for path in paths {
        // shortcut: reads Claude Code's record of installed plugins instead of running `claude plugin list` for each directory; switch if Claude Code moves that file.
        let plugin = fs::read_to_string(path.join("plugins/installed_plugins.json"))
            .is_ok_and(|t| t.contains("\"s10x@"));
        let raw = match path.strip_prefix(&home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        };
        if !plugin || found.iter().any(|(_, r)| *r == raw) {
            continue;
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let base = match file.strip_prefix(".claude-") {
            Some(suffix) => suffix,
            None if file == ".claude" => "default",
            None => file.trim_start_matches('.'),
        };
        // A CLAUDE_CONFIG_DIR outside the home directory can have the base name of one inside it.
        let mut name = base.to_string();
        for i in 2.. {
            if !found.iter().any(|(n, _)| *n == name) {
                break;
            }
            name = format!("{base}-{i}");
        }
        found.push((name, raw));
    }
    found
}

/// Fails when the profile has no `[agent_profiles]` table and at least two config directories have the s10x plugin, naming them.
fn agent_profiles_setup() -> R<()> {
    if profile()?.is_some_and(|p| p.contains_key("agent_profiles")) {
        return Ok(());
    }
    let dirs: Vec<String> = config_dirs().into_iter().map(|(_, d)| d).collect();
    if dirs.len() < 2 {
        return Ok(());
    }
    Err(format!(
        "the profile has no [agent_profiles] table, and the s10x plugin is installed in more than one Claude Code config directory: {}\n  fix: s10x init",
        dirs.join(", ")
    ))
}

/// Whether `dir` is `~/.claude`, the config directory Claude Code uses while `CLAUDE_CONFIG_DIR` is not set.
fn default_config_dir(dir: &Path) -> bool {
    let Some(home) = env::var_os("HOME") else {
        return false;
    };
    let default = Path::new(&home).join(".claude");
    dir == default
        || (dir.canonicalize().ok().zip(default.canonicalize().ok())).is_some_and(|(a, b)| a == b)
}

/// A config directory as the profile writes it, with `~/` as the home directory.
fn config_path(raw: &str) -> PathBuf {
    match (raw.strip_prefix("~/"), env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(raw),
    }
}

/// The agent profile a session uses: `wanted`, else `remembered`, else the only one the profile lists; None when the profile lists none.
/// Fails when the profile lists at least two and neither names one, or when the name is not in the profile.
fn agent_profile(wanted: Option<&str>, remembered: Option<&str>) -> R<Option<String>> {
    let all = agent_profiles()?;
    if all.is_empty() {
        agent_profiles_setup()?;
    }
    let names: Vec<&str> = all.iter().map(|(k, _)| k.as_str()).collect();
    let name = match (wanted.or(remembered), &names[..]) {
        (None, []) => return Ok(None),
        (None, [one]) => one,
        (None, _) => {
            return Err(format!(
            "the profile lists more than one agent profile, so name one with --agent-profile: {}",
            names.join(", ")
        ))
        }
        (Some(n), _) => n,
    };
    if !names.contains(&name) {
        return Err(format!(
            "the profile has no agent profile {name}: it lists [{}]",
            names.join(", ")
        ));
    }
    Ok(Some(name.to_string()))
}

/// The config directory of agent profile `name`, which must exist.
fn agent_dir(name: &str) -> R<PathBuf> {
    let all = agent_profiles()?;
    let raw = all.iter().find(|(k, _)| k == name).map(|(_, d)| d.as_str());
    let raw = raw.ok_or(format!("the profile has no agent profile {name}"))?;
    let path = config_path(raw);
    if path.is_absolute() && path.is_dir() {
        Ok(path)
    } else {
        Err(format!(
            "the config directory of agent profile {name} does not exist: {raw}"
        ))
    }
}

/// Calls `f` for each listed directory with `CLAUDE_CONFIG_DIR` pointing at it, then restores the variable.
/// A path that is not an existing absolute or `~/` directory reaches `f` as an error instead.
fn each_config_dir(dirs: &[String], mut f: impl FnMut(&str, R<()>)) {
    const VAR: &str = "CLAUDE_CONFIG_DIR";
    let old = env::var_os(VAR);
    for raw in dirs {
        let path = config_path(raw);
        let found = path.is_absolute() && path.is_dir();
        if found {
            env::set_var(VAR, &path);
        }
        f(
            raw,
            found
                .then_some(())
                .ok_or(format!("the config directory does not exist: {raw}")),
        );
    }
    match old {
        Some(v) => env::set_var(VAR, v),
        None => env::remove_var(VAR),
    }
}

/// The repo's `.s10x.toml` in `dir`, or None when it has none.
fn repo_config(dir: &Path) -> R<Option<toml::Table>> {
    let Ok(text) = fs::read_to_string(dir.join(".s10x.toml")) else {
        return Ok(None);
    };
    text.parse()
        .map(Some)
        .map_err(|e| format!(".s10x.toml has a format error: {e}"))
}

fn launcher() -> R<Option<String>> {
    Ok(profile()?.and_then(|p| p.get("launcher")?.as_str().map(String::from)))
}

/// Where the s10x docs explain the profile's keys.
const PROFILE_DOCS: &str =
    "write it to ~/.config/s10x/profile.toml as appendix A of docs/ai-dev-workflow.md in the s10x repo says";

const ZMX: [(&str, &str); 3] = [
    // zmx only creates a session from an attached client, so attach through a throwaway pty and drop it after 15 seconds.
    (
        "launcher",
        r#"env -u ZMX_SESSION setsid timeout 15 script -qfc "exec zmx attach {session} {command}" /dev/null </dev/null >/dev/null 2>&1 &"#,
    ),
    // zmx attach does nothing inside a zmx session unless ZMX_SESSION is unset.
    ("attach", "env -u ZMX_SESSION zmx attach {session}"),
    ("send", r#"zmx send "${ZMX_SESSION:?}""#),
];

/// A `send` into the zmx session, or else, through Kitty's socket, into the Kitty window; ZMX_SESSION and KITTY_LISTEN_ON have a default form, so either may be missing, and printenv keeps KITTY_WINDOW_ID from counting as a third choice.
const KITTY_SEND: &str = r#"if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi"#;

/// What `s10x init` suggests for the profile here: zmx's keys in a zmx session, or its `launcher` and `attach` when zmx is installed; in Kitty, the Kitty `send`.
fn suggestion() -> Option<Vec<(&'static str, &'static str)>> {
    let mut keys = if env::var_os("ZMX_SESSION").is_some() {
        ZMX.to_vec()
    } else if run(Path::new("/"), "zmx", &["version"]).is_ok() {
        ZMX[..2].to_vec()
    } else {
        return None;
    };
    if env::var_os("KITTY_WINDOW_ID").is_some() {
        keys.retain(|k| k.0 != "send");
        keys.push(("send", KITTY_SEND));
    }
    Some(keys)
}

/// How to fix a `send` whose variables are missing.
const SEND_FIX: &str =
    "run Claude Code in a session the launcher started, or fix send in the profile";

/// The variables `send` expands, written `$NAME` or `${NAME...`, each with whether it has a default form such as `${NAME:-...}`.
fn send_vars(send: &str) -> Vec<(&str, bool)> {
    let mut vars = Vec::new();
    for part in send.split('$').skip(1) {
        let braced = part.strip_prefix('{');
        let part = braced.unwrap_or(part);
        let end = part
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(part.len());
        let name = &part[..end];
        let rest = &part[end..];
        let defaulted =
            braced.is_some() && [":-", "-", ":+", "+"].iter().any(|d| rest.starts_with(d));
        if name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            vars.push((name, defaulted));
        }
    }
    vars
}

/// Why `send` cannot reach its session: the variables it requires, those without a default form, that this environment lacks.
fn missing_send(send: &str) -> Option<String> {
    let mut missing: Vec<&str> = Vec::new();
    for (name, defaulted) in send_vars(send) {
        if !defaulted && env::var_os(name).is_none() && !missing.contains(&name) {
            missing.push(name);
        }
    }
    (!missing.is_empty()).then(|| {
        format!(
            "send cannot find its session: {} does not exist",
            missing.join(", ")
        )
    })
}

/// Whether `send` finds its target here: every required variable exists, and when it has variables with a default form, at least one of them does.
fn send_target(send: &str) -> R<()> {
    if let Some(why) = missing_send(send) {
        return Err(why);
    }
    let mut optional: Vec<&str> = Vec::new();
    for (name, defaulted) in send_vars(send) {
        if defaulted && !optional.contains(&name) {
            optional.push(name);
        }
    }
    if !optional.is_empty() && optional.iter().all(|v| env::var_os(v).is_none()) {
        return Err(format!(
            "send cannot find its session: none of {} exists",
            optional.join(", ")
        ));
    }
    Ok(())
}

/// `n` in base 36, which keeps names short.
fn base36(mut n: u128) -> String {
    let mut s = String::new();
    while n > 0 {
        s.insert(0, char::from_digit((n % 36) as u32, 36).unwrap());
        n /= 36;
    }
    s
}

fn now() -> R<std::time::Duration> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())
}

/// Starts a session in `dir` sending `prompt`. The prompt goes through a file, so issue text and replies never reach a shell.
/// `display` becomes the session's display name in Claude Code; the launcher's session name stays `<repo>-<n>-<stamp>`.
/// The session's `.wait` file exists from before the launcher runs until its Claude Code receives the prompt. `config_dir` is the Claude Code config directory of the session's agent profile.
fn launch(
    main: &Path,
    dir: &Path,
    n: &str,
    repo: &str,
    display: &str,
    prompt: &str,
    config_dir: Option<&Path>,
) -> R<Started> {
    let prompt_file = state_file(main, n, "prompt");
    fs::create_dir_all(prompt_file.parent().unwrap())
        .and_then(|_| fs::write(&prompt_file, prompt))
        .map_err(|e| e.to_string())?;
    // Seconds keep the name short: launchers like zmx put it in a socket path, which has a length limit.
    let stamp = base36(now()?.as_secs().into());
    let session = issue_ops::display(repo, n, &stamp);
    let d = path_str(dir)?;
    let profile = profile()?;
    let get = |k| profile.as_ref()?.get(k)?.as_str().map(String::from);
    let Some(template) = get("launcher") else {
        println!("starting session {session} in this terminal");
        start_claude(dir, config_dir, n, &session, display, &[])?;
        unreachable!("start_claude becomes claude when it succeeds");
    };
    let wait_file = state_file(main, &session, "wait");
    write_file(&wait_file, "")?;
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let config = match config_dir {
        Some(c) => format!(" --config-dir {}", quote(path_str(c)?)),
        None => String::new(),
    };
    let command = format!(
        "{} _claude{config} {} {n} {session} {display}",
        quote(path_str(&exe)?),
        quote(d)
    );
    let line = template
        .replace("{session}", &session)
        .replace("{worktree}", &quote(d))
        .replace("{issue}", n)
        .replace("{command}", &command);
    let status = Command::new("sh")
        .arg("-c")
        .arg(&line)
        .current_dir(main)
        .status()
        .map_err(|e| e.to_string())?;
    let end = Instant::now();
    if !status.success() {
        fs::remove_file(&wait_file).ok();
        return Err(format!("the launcher failed ({status})"));
    }
    // The new session deletes the prompt file when it starts; whoever deletes it first decides.
    let deadline = Instant::now() + Duration::from_secs(10);
    while prompt_file.exists() && Instant::now() < deadline {
        sleep(Duration::from_millis(100));
    }
    match fs::remove_file(&prompt_file) {
        Ok(()) => {
            fs::remove_file(&wait_file).ok();
            return Err(
                "the session did not start within 10 seconds after the launcher ended: check the launcher in the profile".into(),
            );
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.to_string()),
        Err(_) => {}
    }
    Ok(Started {
        main: main.to_path_buf(),
        dir: dir.to_path_buf(),
        session,
        end,
    })
}

/// Variables Claude Code sets for its own session; a session started from one inherits them and runs as its child, without saving a transcript.
const SESSION_VARS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_PID",
    "AI_AGENT",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
];

const NO_TERMINAL: &str = "no terminal, so Claude Code does not start: run s10x next in a terminal, or set a launcher in the profile that starts sessions in a new terminal";

/// `s10x _claude [--config-dir <dir>] <dir> <n> <session> <display> [claude args...]`: record this process as issue <n>'s session, then become claude.
fn start_claude(
    dir: &Path,
    config_dir: Option<&Path>,
    n: &str,
    session: &str,
    display: &str,
    extra: &[String],
) -> R<()> {
    if !has_terminal() {
        return Err(NO_TERMINAL.into());
    }
    let main = main_dir(dir)?;
    let prompt_file = state_file(&main, n, "prompt");
    let prompt = fs::read_to_string(&prompt_file)
        .map_err(|_| format!("cannot find the command for #{n}"))?;
    // Once `s10x next` gave up and deleted it, a late session must not start a second claude.
    fs::remove_file(&prompt_file).map_err(|_| format!("cannot find the command for #{n}"))?;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state_file(&main, n, "session"))
        .and_then(|mut f| writeln!(f, "{} {session}", std::process::id()))
        .map_err(|e| e.to_string())?;
    let mut claude = Command::new("claude");
    for v in SESSION_VARS {
        claude.env_remove(v);
    }
    claude.args(["--name", display]);
    for (key, value) in remembered_model(&main, n) {
        if key != AGENT_KEY {
            claude.arg(format!("--{key}")).arg(value);
        }
    }
    match config_dir {
        // With the variable set to ~/.claude, Claude Code reads ~/.claude/.claude.json instead of ~/.claude.json and shows its first-run setup.
        Some(c) if default_config_dir(c) => {
            claude.env_remove("CLAUDE_CONFIG_DIR");
        }
        Some(c) => {
            claude.env("CLAUDE_CONFIG_DIR", c);
        }
        None => {}
    }
    let e = claude
        // The prompt comes before the launcher's options: a last option that takes an optional value, like `--remote-control`, would take the prompt as its value.
        .arg(prompt)
        .args(extra)
        .current_dir(dir)
        .env("S10X_SESSION", session)
        .env("S10X_ISSUE", n)
        .exec();
    Err(format!("cannot run claude: {e}"))
}

/// Ends a closed issue's session and deletes what is certainly safe to delete; true when the rest needs `/s10x:next`.
fn clean_up(
    main: &Path,
    n: &str,
    wt: &Path,
    default: &str,
    fetched: bool,
    inited: bool,
) -> R<bool> {
    let mut found = false;
    let mut kept = Vec::new();
    for (pid, session, _) in sessions(main, n).into_iter().filter(|s| s.2) {
        found = true;
        run(main, "kill", &[&pid]).ok();
        println!("ended session: {session}");
    }
    forget_sessions(main, n);
    fs::remove_file(state_file(main, n, "prompt")).ok();
    fs::remove_file(state_file(main, n, "handoff")).ok();
    fs::remove_file(state_file(main, n, "model")).ok();
    fs::remove_file(state_file(main, n, "start")).ok();
    fs::remove_file(state_file(main, n, "limited")).ok();
    fs::remove_file(state_file(main, n, run::IDLE)).ok();
    if wt.exists() {
        found = true;
        let w = path_str(wt)?;
        // Without --force, git refuses a worktree with uncommitted or untracked files, but only sees untracked ones when status shows them.
        if git(
            main,
            &[
                "-c",
                "status.showUntrackedFiles=normal",
                "worktree",
                "remove",
                w,
            ],
        )
        .is_ok()
        {
            println!("removed worktree: {w}");
        } else {
            kept.push(format!("worktree {w}"));
        }
    }
    let branch = format!("s10x/{n}");
    if let Ok(head) = git(
        main,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    ) {
        found = true;
        let merged = run(
            main,
            "gh",
            &[
                "pr",
                "list",
                "--head",
                &branch,
                "--state",
                "merged",
                "--json",
                "headRefOid",
                "--jq",
                ".[].headRefOid",
            ],
        )
        .unwrap_or_default();
        let in_origin = fetched
            && [&branch, default].iter().any(|b| {
                git(
                    main,
                    &[
                        "merge-base",
                        "--is-ancestor",
                        &head,
                        &format!("refs/remotes/origin/{b}"),
                    ],
                )
                .is_ok()
            });
        if (merged.lines().any(|l| l == head) || in_origin)
            && git(main, &["branch", "-D", &branch]).is_ok()
        {
            println!("deleted branch: {branch}");
        } else {
            kept.push(format!("branch {branch}"));
        }
    }
    if !found {
        println!("issue #{n} is closed; this machine has no worktree, branch or session for it");
    } else if kept.is_empty() {
        println!("issue #{n} is closed; this machine is cleaned up");
    } else if !inited {
        return Err(format!(
            "issue #{n} is closed; kept {}. {NOT_INIT}, then run s10x next {n} again",
            kept.join(", ")
        ));
    } else {
        println!(
            "issue #{n} is closed; kept {} for /s10x:next {n} to judge",
            kept.join(", ")
        );
        return Ok(true);
    }
    Ok(false)
}

/// `s10x list [--status <names> | -s <letters>]`: list the repo's issues with their s10x status, read from labels.
fn list(wanted: Vec<&str>) -> R<()> {
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let mut rows = Vec::new();
    if wanted.is_empty() || wanted.iter().any(|s| *s != "closed") {
        for (n, url, labels, title) in issues(&main, "open", "10000")? {
            let stages: Vec<&str> = labels
                .split(',')
                .filter_map(|l| l.strip_prefix("stage:"))
                .collect();
            let waiting = labels.split(',').any(|l| l == "needs:human");
            let keep = wanted.is_empty()
                || wanted.iter().any(|w| match *w {
                    "waiting" => waiting,
                    "new" => stages.is_empty(),
                    s => stages.contains(&s),
                });
            if keep {
                let status = if stages.is_empty() {
                    "new".to_string()
                } else {
                    stages.join(",")
                };
                rows.push((n, status, waiting, title, url));
            }
        }
        rows.sort_by_key(|r| !r.2); // stable: newest first within each group
    }
    if wanted.contains(&"closed") {
        for (n, url, _, title) in issues(&main, "closed", "30")? {
            rows.push((n, "closed".to_string(), false, title, url));
        }
    }
    if rows.is_empty() {
        println!("no issue matches");
    }
    let width = rows
        .iter()
        .map(|r| r.0.to_string().len())
        .max()
        .unwrap_or(0);
    let color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    let paint = |code: &str, s: &str| {
        if color && !code.is_empty() {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    };
    let look = |name: &str| {
        STATUSES
            .iter()
            .find(|x| x.0 == name)
            .map_or(("🔹", ""), |x| (x.2, x.3))
    };
    let (wait_icon, wait_code) = look("waiting");
    for (n, status, waiting, title, url) in rows {
        let (icon, code) = look(status.split(',').next().unwrap_or_default());
        let icon = if waiting { wait_icon } else { icon };
        let mark = if waiting {
            format!(" {}", paint(wait_code, "waiting for you"))
        } else {
            String::new()
        };
        println!(
            "{icon} {} {}{mark} {title}\n   {}",
            paint("1", &format!("#{n:<width$}")),
            paint(code, &format!("{status:<8}")),
            paint("2", &url)
        );
    }
    Ok(())
}

/// The repo's issues in `state`, newest first: number, url, comma-joined labels and title.
fn issues(main: &Path, state: &str, limit: &str) -> R<Vec<(u64, String, String, String)>> {
    let jq = r#".[] | "\(.number)\t\(.url)\t\([.labels[].name] | join(","))\t\(.title)""#;
    let out = run(
        main,
        "gh",
        &[
            "issue",
            "list",
            "--state",
            state,
            "--limit",
            limit,
            "--json",
            "number,url,labels,title",
            "--jq",
            jq,
        ],
    )?;
    let mut v: Vec<_> = out
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(4, '\t');
            Some((
                p.next()?.parse::<u64>().ok()?,
                p.next()?.to_string(),
                p.next()?.to_string(),
                p.next()?.to_string(),
            ))
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::{approvers, url_parts};

    #[test]
    fn an_empty_approver_list_leaves_the_repo_owner_as_approver() {
        let parse = |t: &str| t.parse::<toml::Table>().unwrap();
        assert_eq!(approvers(&parse("approvers = []")), None);
        assert_eq!(approvers(&parse("")), None);
        assert_eq!(approvers(&parse("approvers = [\"a\"]")), Some(vec!["a"]));
    }

    #[test]
    fn reads_host_and_repo_from_remote_urls() {
        let p = |h: &str, s: &str, ssh| Some((h.to_string(), s.to_string(), ssh));
        for (url, want) in [
            ("https://github.com/o/r.git", p("github.com", "o/r", false)),
            (
                "https://x@GHE.example.com:8443/o/r/",
                p("ghe.example.com", "o/r", false),
            ),
            (
                "git@ghe.example.com:o/r.git",
                p("ghe.example.com", "o/r", true),
            ),
            ("ssh://git@alias:22/o/r", p("alias", "o/r", true)),
            ("work:o/r", p("work", "o/r", true)),
            ("/srv/git/r.git", None),
            ("https://github.com/o", None),
        ] {
            assert_eq!(url_parts(url), want, "{url}");
        }
    }
}
