//! The Claude Code sessions of issues: `s10x next`, `s10x handoff`, the hooks that end a session, and the records in `.worktrees/s10x/`.
use crate::{
    github::{issue_fields, issue_line, repo_line},
    issue_ops,
    profile::{
        agent_dir, agent_profile, attach_line, default_config_dir, launcher, profile, send_pieces,
        send_target, send_template, PROFILE_DOCS,
    },
    repo::{init_record, main_dir, origin_approvers, NOT_INIT},
    run,
    util::{
        base36, git, has_terminal, here, issue_number, now, path_str, quote, run, write_file, R,
    },
    worktree::{add_worktree, clean_up, update_default},
    Settings,
};
use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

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
pub(crate) fn next(n: &str, reply: &str, settings: Settings) -> R<()> {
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
pub(crate) struct Started {
    pub(crate) main: PathBuf,
    pub(crate) dir: PathBuf,
    pub(crate) session: String,
    pub(crate) end: Instant,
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
    let prefix = issue_ops::session_prefix(name, n);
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
            &prefix,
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
        let running = sessions(&main, n).pop().filter(|s| s.2 && !is_own(s));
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
    // A session that will not start records nothing.
    if launcher()?.is_none() && !has_terminal() {
        return Err(NO_TERMINAL.into());
    }
    if !reply.is_empty() && waiting {
        issue_ops::reply(&main, n, reply)?;
    }
    add_worktree(&main, n, &wt, default)?;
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
        end_sessions(&main, n, "next", None)?;
    }
    let started = launch(
        &main,
        &wt,
        n,
        &prefix,
        &display,
        &prompt,
        config_dir.as_deref(),
    )?;
    // Until the new session runs, `s10x _run wait` would report an issue whose latest session ended.
    if replies {
        if let Err(e) = end_sessions(&main, n, "next", Some(&started.session)) {
            eprintln!("s10x: {e}");
        }
    }
    Ok(Some(started))
}

/// As `start`, for a session that a run or `s10x triage` starts: its `.auto` file records that it takes a slot of `max_sessions`.
pub(crate) fn start_auto(n: &str, reply: &str, settings: Settings) -> R<Option<Started>> {
    let s = start(n, reply, settings)?;
    if let Some(s) = &s {
        write_file(&state_file(&s.main, &s.session, "auto"), "")?;
    }
    Ok(s)
}

/// Whether a run or `s10x triage` started `session`, or the session that handed off to it.
pub(crate) fn started_by_s10x(main: &Path, session: &str) -> bool {
    state_file(main, session, "auto").exists()
}

/// Prints the name of the started session, how to attach to it and its worktree.
pub(crate) fn print_started(s: &Started) -> R<()> {
    println!("started session: {}", s.session);
    if let Some(attach) = attach_line(&s.session)? {
        println!("{attach}");
    }
    println!("worktree: {}", s.dir.display());
    Ok(())
}

/// Starts a new session running `/s10x:next`, waits until its Claude Code receives it, then records that the Stop hook ends this one.
pub(crate) fn handoff(n: &str, reply: &str, settings: Settings) -> R<()> {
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
pub(crate) fn wait_for_prompt(s: &Started, secs: u64) -> u64 {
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
pub(crate) fn unprompted_minutes(main: &Path, session: &str) -> Option<u64> {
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
pub(crate) fn forget_sessions(main: &Path, n: &str) {
    for (pid, session, _) in sessions(main, n) {
        fs::remove_file(state_file(main, &session, "wait")).ok();
        fs::remove_file(state_file(main, &session, "auto")).ok();
        fs::remove_file(wait_lock(main, &pid)).ok();
        if registered(&pid).is_some_and(|r| r.n == n && r.main == main) {
            registry().map(|d| fs::remove_file(d.join(&pid))).ok();
        }
    }
    fs::remove_file(state_file(main, n, "session")).ok();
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
    let pid = own_pid().ok_or("cannot find the Claude Code running s10x handoff")?;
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
pub(crate) fn manual_attach(attach: Option<&str>) -> R<String> {
    let attach = attach.ok_or("the profile has no attach")?;
    let send = send_template()?.ok_or("the profile has no send")?;
    send_target(&send).map_err(|e| format!("this terminal cannot receive what send sends: {e}"))?;
    Ok(attach.to_string())
}

/// `s10x _ready`, the UserPromptSubmit hook: records that this session's Claude Code received its first prompt.
pub(crate) fn ready() -> R<()> {
    let session = env::var("S10X_SESSION").map_err(|e| e.to_string())?;
    if !session.contains('/') {
        fs::remove_file(state_file(&main_dir(&here()?)?, &session, "wait")).ok();
    }
    Ok(())
}

/// `s10x _stop`, the Stop hook: when `handoff` recorded the Claude Code running this hook, starts `s10x _end` for it, detached, and returns.
/// When the reply that ended the turn has no handoff note, it first asks Claude Code to continue once to print it.
/// Without a handoff, `run::turn_ended` handles the sessions of a run.
pub(crate) fn stop() -> R<()> {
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
pub(crate) fn end(pid: &str, attach: Option<&str>) -> R<()> {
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

pub(crate) fn state_file(main: &Path, n: &str, ext: &str) -> PathBuf {
    main.join(".worktrees/s10x").join(format!("{n}.{ext}"))
}

/// The file that `s10x _run wait` locks while it runs in the session `pid`, which tells the Stop hook that something wakes the orchestrator.
/// Each session has its own, so a wait of a replaced orchestrator does not count.
pub(crate) fn wait_lock(main: &Path, pid: &str) -> PathBuf {
    state_file(main, &format!("run-wait-{pid}"), "lock")
}

/// The key of the agent profile in a `.model` file.
pub(crate) const AGENT_KEY: &str = "agent_profile";

/// Issue <n>'s remembered agent profile, model and effort, as `<key> <value>` lines in its `.model` file; Claude Code's own default applies to a missing model or effort.
pub(crate) fn remembered_model(main: &Path, n: &str) -> Vec<(String, String)> {
    fs::read_to_string(state_file(main, n, "model"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Replaces the given ones of issue <n>'s remembered agent profile, model and effort, and returns the result.
pub(crate) fn remember_model(main: &Path, n: &str, given: Settings) -> R<Vec<(String, String)>> {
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
pub(crate) fn sessions(main: &Path, n: &str) -> Vec<(String, String, bool)> {
    sessions_of(main, n, "next")
}

/// As `sessions`, for the sessions that run `/s10x:<skill> <n>`; the orchestrator of run <n> runs `/s10x:run <n>`.
/// An ended session of an issue that a person started comes first, so the one that s10x started counts again as the latest. A replaced orchestrator never does.
pub(crate) fn sessions_of(main: &Path, n: &str, skill: &str) -> Vec<(String, String, bool)> {
    let text = fs::read_to_string(state_file(main, n, "session")).unwrap_or_default();
    let mut all: Vec<(String, String, bool)> = text
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(pid, name)| {
            let alive = issue_number(pid).is_ok()
                && match registered(pid) {
                    Some(r) => r.skill == skill && r.n == n && r.main == main,
                    None => launched_for(pid, n, skill),
                };
            (pid.to_string(), name.to_string(), alive)
        })
        .collect();
    if skill == "next" {
        all.sort_by_key(|(pid, name, alive)| *alive || !name.ends_with(&by_hand_suffix(pid)));
    }
    all
}

/// Whether `pid` is a claude that was started with the prompt `/s10x:<skill> <n>`.
fn launched_for(pid: &str, n: &str, skill: &str) -> bool {
    let key = format!(" /s10x:{skill} {n}");
    run(Path::new("/"), "ps", &["-p", pid, "-o", "args="]).is_ok_and(|a| {
        a.contains("claude") && (a.ends_with(&key) || a.contains(&format!("{key} ")))
    })
}

/// What a session that a person started works on, as `register` recorded it.
struct Registered {
    /// `next` for issue `n`, or `run` for the run with board `n`.
    skill: String,
    n: String,
    main: PathBuf,
}

/// Where `register` records the sessions that a person started: one file per pid, which the plugin's hooks look for.
fn registry() -> R<PathBuf> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(Path::new(&home).join(".config/s10x/sessions"))
}

/// When process `pid` started, which tells a reused pid apart also for a process in another locale or time zone.
fn start_mark(pid: &str) -> R<String> {
    // Field 22 of the stat file; the process name in field 2 can hold spaces and parentheses.
    let stat = fs::read_to_string(Path::new("/proc").join(pid).join("stat")).unwrap_or_default();
    match stat
        .rsplit_once(')')
        .and_then(|(_, r)| r.split_whitespace().nth(19))
    {
        Some(ticks) => Ok(ticks.to_string()),
        // macOS has no /proc.
        None => run(
            Path::new("/"),
            "env",
            &["LC_ALL=C", "TZ=UTC", "ps", "-o", "lstart=", "-p", pid],
        ),
    }
}

/// The record of the running session `pid`; None when a launcher started it.
fn registered(pid: &str) -> Option<Registered> {
    let text = fs::read_to_string(registry().ok()?.join(pid)).ok()?;
    let mut lines = text.lines();
    let mark = lines.next()?;
    let (skill, n) = lines.next()?.split_once(' ')?;
    let main = PathBuf::from(lines.next()?);
    (start_mark(pid).as_deref() == Ok(mark)).then(|| Registered {
        skill: skill.into(),
        n: n.into(),
        main,
    })
}

/// What the name of a session that a person started ends with.
fn by_hand_suffix(pid: &str) -> String {
    format!("-pid{pid}")
}

/// Whether a person started the running session `pid`. s10x never ends such a session, and no attach command reaches it.
pub(crate) fn by_hand(pid: &str) -> bool {
    registered(pid).is_some()
}

/// The pid of the Claude Code that runs this command.
pub(crate) fn own_pid() -> Option<String> {
    env::var("CLAUDE_PID")
        .ok()
        .filter(|p| issue_number(p).is_ok())
}

/// Whether this command runs in the session `s`.
pub(crate) fn is_own(s: &(String, String, bool)) -> bool {
    own_pid().as_ref() == Some(&s.0) || env::var("S10X_SESSION").as_ref() == Ok(&s.1)
}

/// The main working tree and the issue, or the board of the run, that the session running this command works on; None in any other session.
/// A person can open the session outside the repo, and its hooks then run there.
pub(crate) fn current() -> Option<(PathBuf, String)> {
    match own_pid().and_then(|pid| registered(&pid)) {
        Some(r) => runs(&r.main, &r.n, &r.skill).then_some((r.main, r.n)),
        None => Some((main_dir(&here().ok()?).ok()?, env::var("S10X_ISSUE").ok()?)),
    }
}

/// Whether the session running this command is the latest one of `/s10x:<skill> <n>`.
pub(crate) fn runs(main: &Path, n: &str, skill: &str) -> bool {
    sessions_of(main, n, skill)
        .pop()
        .is_some_and(|s| s.2 && is_own(&s))
}

/// The issue s10x started the session running this command for.
pub(crate) fn launched_issue() -> Option<String> {
    let n = env::var("S10X_ISSUE").ok()?;
    launched_for(&own_pid()?, &n, "next").then_some(n)
}

/// Records the session running this command, which a person started, as the latest one of `/s10x:<skill> <n>`, and returns its name.
/// A session works on one thing at a time, so this replaces what it worked on before.
pub(crate) fn register(main: &Path, repo: &str, n: &str, skill: &str) -> R<String> {
    let pid = own_pid().ok_or("cannot find the Claude Code session that runs this command")?;
    let mark = start_mark(&pid)
        .map_err(|_| format!("the Claude Code session with pid {pid} does not run"))?;
    let dir = registry()?;
    for old in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if old.file_name().to_str().is_none_or(|p| !by_hand(p)) {
            fs::remove_file(old.path()).ok();
        }
    }
    crate::worktree::ensure_excluded(main)?;
    write_file(
        &dir.join(&pid),
        &format!("{mark}\n{skill} {n}\n{}\n", path_str(main)?),
    )?;
    let name = issue_ops::session_prefix(repo, n) + &by_hand_suffix(&pid);
    if sessions_of(main, n, skill).pop().is_none_or(|s| s.0 != pid) {
        record(main, n, &pid, &name)?;
    }
    Ok(name)
}

/// Records the session that starts `/s10x:next <n>` as issue `n`'s session, unless s10x started it for that issue or it orchestrates a run.
pub(crate) fn register_next(main: &Path, repo: &str, n: &str) -> R<()> {
    let orchestrates = current().is_some_and(|(main, board)| runs(&main, &board, "run"));
    let Some(pid) = own_pid().filter(|_| !orchestrates) else {
        return Ok(());
    };
    if launched_issue().as_deref() == Some(n) {
        // It can have worked on another issue in between.
        fs::remove_file(registry()?.join(pid)).ok();
        return Ok(());
    }
    register(main, repo, n, "next").map(|_| ())
}

/// Adds a session to the records of issue or run `n`, as the latest one.
fn record(main: &Path, n: &str, pid: &str, name: &str) -> R<()> {
    let file = state_file(main, n, "session");
    fs::create_dir_all(file.parent().unwrap())
        .and_then(|_| fs::OpenOptions::new().create(true).append(true).open(&file))
        .and_then(|mut f| writeln!(f, "{pid} {name}"))
        .map_err(|e| e.to_string())
}

/// Ends the running sessions of `/s10x:<skill> <n>`, other than `new`, the one that runs this command and those a person started.
pub(crate) fn end_sessions(main: &Path, n: &str, skill: &str, new: Option<&str>) -> R<()> {
    let others = sessions_of(main, n, skill)
        .into_iter()
        .filter(|s| s.2 && !is_own(s) && Some(s.1.as_str()) != new && !by_hand(&s.0));
    for (pid, session, _) in others {
        run(main, "kill", &[&pid])?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while sessions_of(main, n, skill)
            .iter()
            .any(|s| s.0 == pid && s.2)
        {
            if Instant::now() > deadline {
                return Err(format!("the session {session} did not end"));
            }
            sleep(Duration::from_millis(100));
        }
        println!("ended session: {session}");
    }
    Ok(())
}

/// Starts a session in `dir` sending `prompt`. The prompt goes through a file, so issue text and replies never reach a shell.
/// `display` becomes the session's display name in Claude Code; the launcher's session name stays `<prefix>-<stamp>`.
/// The session's `.wait` file exists from before the launcher runs until its Claude Code receives the prompt. `config_dir` is the Claude Code config directory of the session's agent profile.
pub(crate) fn launch(
    main: &Path,
    dir: &Path,
    n: &str,
    prefix: &str,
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
    let session = format!("{prefix}-{stamp}");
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
pub(crate) const SESSION_VARS: &[&str] = &[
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
pub(crate) fn start_claude(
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
    record(&main, n, &std::process::id().to_string(), session)?;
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
