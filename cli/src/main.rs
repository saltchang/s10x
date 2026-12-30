//! `s10x next <n> [reply]`: prepare issue <n>'s worktree and start a Claude Code session running `/s10x:next`.
//! `s10x handoff <n> [reply]`: start a new session running `/s10x:next`, and once it takes over, have the plugin's Stop hook end this one.
//! `s10x list`: list the repo's issues by s10x status.
//! `s10x info <n>`: print where issue <n> stands.
//! `s10x init` and `s10x doctor`: set up and check s10x for this repo and machine.
//! `s10x inbox [--push]`: list what waits for you in every repo `s10x init` ran in.
//! `s10x metrics [--json]`: compute the flow metrics of this repo's issues.
//! `s10x protozero [build|text|check]`: preview, export and check the prototypes in `prototypes/`.
//! `s10x update [--stable | --beta | --canary | --channel <branch>]`: update the CLI and the s10x plugin from the current channel, switch to another, or build a branch from source, and list repos to run `s10x init` in again.
//! `s10x triage [--dry-run <n>...]`: judge the repo's new issues and start those that can start.
//! `s10x run [<goal>]` and `s10x board`: start a run toward a goal, or without a goal start a new orchestrator session for the open run, and print the open run's board.
//! `s10x --version`: print the version, channel and commit of the CLI and of the s10x plugin.
mod agent;
mod checks;
mod doctor;
mod github;
mod guard;
mod inbox;
mod info;
mod init;
mod issue_ops;
mod list;
mod metrics;
mod profile;
mod protozero;
mod repo;
mod report;
mod run;
mod session;
mod triage;
mod update;
mod util;
mod verification;
mod version;
mod worktree;

use crate::{
    list::{list, STATUSES},
    repo::rules,
    session::{end, handoff, next, ready, start_claude, stop},
    util::{here, issue_number, R},
};
use clap::{Parser, Subcommand};
use std::{path::PathBuf, process::exit};

#[derive(Parser)]
#[command(
    about = "s10x: run GitHub issues through design, build and ship",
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
        after_help = "Statuses: designing (d), building (b), shipping (i), waiting (w), new (n), closed (c)"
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
    /// Preview the prototypes in `prototypes/` in the browser and pick their components
    #[command(args_conflicts_with_subcommands = true)]
    Protozero {
        /// The port on 127.0.0.1 to serve on
        #[arg(long, default_value_t = 4870)]
        port: u16,
        #[command(subcommand)]
        op: Option<ProtozeroOp>,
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
        /// Make the Claude Code session that runs this command the orchestrator, instead of starting a session
        #[arg(long, conflicts_with_all = ["stop", "orchestrator_agent_profile"])]
        here: bool,
        /// With --here, the board of the run to take over, which can be closed; the open run by default
        #[arg(long, value_name = "ISSUE", value_parser = issue_arg, requires = "here", conflicts_with_all = ["goal", "goal_file"])]
        board: Option<String>,
        /// With --here, take over also from an orchestrator session that still runs
        #[arg(long, requires = "here", conflicts_with_all = ["goal", "goal_file"])]
        replace: bool,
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
    #[command(name = "_verification-report", hide = true)]
    VerificationReport {
        #[arg(value_parser = issue_arg)]
        n: String,
        /// The report to post; without it, print the link of the posted one
        file: Option<String>,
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
    Closed,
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
    End {
        /// The file with the problems that the issues left unfixed
        file: Option<String>,
    },
}

#[derive(Subcommand)]
enum ProtozeroOp {
    /// Export the preview as a folder of static files and print its path
    Build,
    /// Save each state of each terminal page as a plain text file and print the folder's path
    Text {
        /// The number of columns
        #[arg(long, default_value_t = 80, value_parser = clap::value_parser!(u16).range(10..=400))]
        cols: u16,
        /// The number of rows
        #[arg(long, default_value_t = 24, value_parser = clap::value_parser!(u16).range(5..=200))]
        rows: u16,
    },
    /// Check the component IDs and each site.json
    Check,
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
        Cmd::Protozero { port, op } => protozero::protozero(match op {
            None => protozero::Op::Serve(port),
            Some(ProtozeroOp::Build) => protozero::Op::Build,
            Some(ProtozeroOp::Text { cols, rows }) => protozero::Op::Text(cols, rows),
            Some(ProtozeroOp::Check) => protozero::Op::Check,
        }),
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
        Cmd::VerificationReport { n, file } => {
            here().and_then(|d| verification::report(&d, &n, file.as_deref()))
        }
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
            here: in_session,
            board,
            replace,
            authorization,
            goal_file,
            orchestrator_agent_profile,
            orchestrator_model,
            orchestrator_effort,
            settings,
            goal,
        } => run::start(run::Start {
            stop,
            here: in_session,
            board,
            replace,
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
            RunOp::Closed => run::closed(),
            RunOp::List { issues } => run::list(&issues),
            RunOp::Start { n } => run::start_issue(&n),
            RunOp::Restart { n } => run::restart(&n),
            RunOp::Reply { n, file, reply } => run::reply(&n, &file, &reply.join(" ")),
            RunOp::Leave { n, file } => run::leave(&n, &file),
            RunOp::SteppedIn { n, file } => run::stepped_in(&n, &file),
            RunOp::Rule { name, file } => run::rule(&name, file.as_deref()),
            RunOp::Blockers { file } => run::blockers(&file),
            RunOp::End { file } => run::end(file.as_deref()),
        },
        Cmd::TestChanges { base } => here().and_then(|d| report::test_changes(&d, &base)),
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
