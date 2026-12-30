//! `s10x run [options] <goal>`: start a run toward a goal, with a board and an orchestrator session.
//! `s10x run`: start a new orchestrator session for the open run. `s10x run --stop`: stop the run.
//! `s10x run --here`: make the Claude Code session that runs the command the orchestrator, of a new run or of the run on a board.
//! `s10x board [--wait <n>]`: print the run, or hold issue <n> while the board stops it.
//! `s10x _run ...`: the orchestrator's commands.
//!
//! The board is one GitHub issue with the label `s10x-run`. Its body holds the goal, the authorization and the settings of the sessions.
//! An approver may edit the body. The authorization stays the one of the first version, and a version that changes it stops the run.
//! The orchestrator records the list of issues on the board with `s10x _run list`.
//! Every later fact is a comment with a `<!-- s10x-run ... -->` marker, on the board or on a listed issue.
//! The state of each issue is computed on every read, from GitHub and from the session records of `s10x next` on this machine, so the run keeps no state of its own.
use crate::{
    issue_ops::{self, Repo},
    triage,
    triage::{Doing, Running},
    util::{run, R},
    Settings,
};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The label of a board.
pub(crate) const LABEL: &str = "s10x-run";
const MARKER: &str = "<!-- s10x-run ";
const FIX_HEADING: &str = "## Fixes the orchestrator may make";
const GOAL_HEADING: &str = "## Goal";
/// The start of the line that shows a reader the kinds of card the orchestrator may reply to.
const REPLY_LINE: &str = "- The orchestrator may reply to: ";
/// The authorization a run uses when `s10x run` names none.
pub(crate) const DEFAULT_AUTHORIZATION: &str = ".config/s10x/authorization.toml";
/// The kinds of card s10x has, which `reply` in the authorization may list.
const KINDS: [&str; 2] = ["gate", "exception"];
/// The kind of every card of the design stage. No authorization can list it, because only the requester decides about a design.
const DESIGN: &str = "design";
const INTERVAL: Duration = Duration::from_secs(60);

const COMMENT: &str = "databaseId url author { login } body createdAt updatedAt userContentEdits(first: 100) { nodes { editor { login } } }";

// shortcut: reads the latest 100 comments of each listed issue, so comments of other accounts can push a card out, which leaves the issue waiting for the requester; page them when that happens in real use.
fn comments() -> String {
    format!("comments(last: 100) {{ nodes {{ {COMMENT} }} }}")
}

/// Pages every comment of the board, so comments of other accounts cannot push a record such as the stop out of the read.
fn board_query() -> String {
    format!(
        "query RunBoard($owner: String!, $name: String!, $number: Int!, $endCursor: String) {{ repository(owner: $owner, name: $name) {{ issue(number: $number) {{ number url state labels(first: 50) {{ nodes {{ name }} }} author {{ login }} body userContentEdits(first: 100) {{ totalCount nodes {{ id diff editor {{ login }} }} }} comments(first: 100, after: $endCursor) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {COMMENT} }} }} }} }} }}"
    )
}

/// One alias per listed issue, and one per issue branch, whose latest commit counts as progress.
fn issues_query(list: &[u64]) -> String {
    let mut q = "query RunIssues($owner: String!, $name: String!) { repository(owner: $owner, name: $name) {".to_string();
    for n in list {
        q += &format!(
            " i{n}: issue(number: {n}) {{ number title url state closedAt author {{ login }} labels(first: 50) {{ nodes {{ name }} }} blockedBy(first: 20) {{ nodes {{ number state closedAt }} }} {} timelineItems(itemTypes: LABELED_EVENT, last: 20) {{ nodes {{ ... on LabeledEvent {{ createdAt label {{ name }} }} }} }} }} b{n}: ref(qualifiedName: \"refs/heads/s10x/{n}\") {{ target {{ ... on Commit {{ committedDate }} }} }}",
            comments()
        );
    }
    q + " } }"
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn nodes(v: &Value) -> &[Value] {
    v["nodes"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn refs(list: &[u64]) -> String {
    let v: Vec<String> = list.iter().map(|n| format!("#{n}")).collect();
    v.join(", ")
}

fn join(list: &[u64]) -> String {
    let v: Vec<String> = list.iter().map(u64::to_string).collect();
    v.join(",")
}

fn indent(text: &str) -> String {
    text.lines().map(|l| format!("  {l}\n")).collect()
}

/// Seconds since 1970 of a GitHub time such as `2026-01-02T03:04:05Z`.
fn epoch(t: &str) -> Option<i64> {
    let p = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (p(0, 4)?, p(5, 7)?, p(8, 10)?);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    Some(days * 86400 + p(11, 13)? * 3600 + p(14, 16)? * 60 + p(17, 19)?)
}

/// The words of the s10x-run marker in `body`, when a line starts with one.
fn mark(body: &str) -> Option<Vec<&str>> {
    // The CLI appends its marker after the text, so a marker line inside the text does not count.
    let line = body
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(MARKER))?;
    Some(line.strip_suffix("-->")?.split_whitespace().collect())
}

/// A comment that only approvers wrote and edited.
struct Note {
    id: u64,
    url: String,
    body: String,
    at: Option<i64>,
}

fn notes(v: &Value, repo: &Repo) -> Vec<Note> {
    nodes(&v["comments"])
        .iter()
        .filter(|c| written_by_approvers(c, repo))
        .map(|c| Note {
            id: c["databaseId"].as_u64().unwrap_or_default(),
            url: s(&c["url"]),
            body: s(&c["body"]),
            at: epoch(&s(&c["updatedAt"])),
        })
        .collect()
}

fn written_by_approvers(v: &Value, repo: &Repo) -> bool {
    repo.approves(&s(&v["author"]["login"]))
        && nodes(&v["userContentEdits"])
            .iter()
            .all(|e| repo.approves(&s(&e["editor"]["login"])))
}

struct Issue {
    n: u64,
    title: String,
    open: bool,
    /// Whether an approver opened it.
    approved: bool,
    labels: Vec<String>,
    /// Number and whether it is open, for each issue GitHub records as blocking this one.
    blockers: Vec<(u64, bool)>,
    /// When the last of its blockers closed.
    unblocked_at: Option<i64>,
    notes: Vec<Note>,
    /// The latest stage label, approver comment, commit on the issue branch, or session start or wait at the board on this machine.
    progress: Option<i64>,
    /// Whether this machine records a session for the issue, which can run before the issue has a stage label.
    started: bool,
    /// When the issue last got `stage:shipping`, which is when its Gate card was approved.
    shipping_at: Option<i64>,
    closed_at: Option<i64>,
}

impl Issue {
    fn has(&self, label: &str) -> bool {
        self.labels.iter().any(|l| l == label)
    }
}

fn issue(v: &Value, branch: &Value, repo: &Repo) -> Option<Issue> {
    let approved = repo.approves(&s(&v["author"]["login"]));
    let notes = notes(v, repo);
    let labeled = |prefix: &'static str| {
        nodes(&v["timelineItems"])
            .iter()
            .filter(move |e| s(&e["label"]["name"]).starts_with(prefix))
            .filter_map(|e| epoch(&s(&e["createdAt"])))
    };
    let progress = labeled("stage:")
        .chain(notes.iter().filter_map(|c| c.at))
        .chain(epoch(&s(&branch["target"]["committedDate"])))
        .max();
    Some(Issue {
        n: v["number"].as_u64()?,
        // shortcut: the title counts as the author's, as in `s10x _issue`.
        title: if approved {
            one_line(&issue_ops::clean(&s(&v["title"])))
        } else {
            "(the title is left out)".into()
        },
        open: v["state"] == "OPEN",
        approved,
        labels: nodes(&v["labels"]).iter().map(|l| s(&l["name"])).collect(),
        blockers: nodes(&v["blockedBy"])
            .iter()
            .filter_map(|b| Some((b["number"].as_u64()?, b["state"] == "OPEN")))
            .collect(),
        unblocked_at: nodes(&v["blockedBy"])
            .iter()
            .filter_map(|b| epoch(&s(&b["closedAt"])))
            .max(),
        notes,
        progress,
        started: false,
        shipping_at: labeled("stage:shipping").max(),
        closed_at: epoch(&s(&v["closedAt"])),
    })
}

/// The reply in an orchestrator's reply record, as `reply` writes it: "replied `<reply>` to the <kind> card <url>."
fn recorded_reply(body: &str, kind: &str, url: &str) -> String {
    body.split_once("replied `")
        .and_then(|(_, r)| r.rsplit_once(&format!("` to the {kind} card {url}.")))
        .map_or_else(String::new, |(r, _)| r.to_string())
}

/// What happened to a card after it was posted.
#[derive(PartialEq)]
enum Handled {
    No,
    Left,
    /// Recorded by the orchestrator, with no reply after the card yet: holds the recorded reply.
    Interrupted(String),
    /// Replied to, with the latest reply after the card.
    Replied {
        /// Whether the orchestrator recorded a reply.
        by_orchestrator: bool,
        reply: String,
    },
}

struct Card {
    kind: &'static str,
    url: String,
    id: u64,
    handled: Handled,
}

enum State {
    Shipped,
    Closed,
    CannotStart(String),
    /// Waits for the requester, with the reason.
    Waiting(String),
    /// Has a card the orchestrator may reply to.
    Judge(Card),
    Working {
        stage: &'static str,
        replied: bool,
    },
    /// Not started; waits for the issue that blocks it, or can start.
    NotStarted(Option<u64>),
}

impl State {
    /// Whether the run does nothing more for the issue. An issue that waits for the requester is not done, so the run stays open.
    fn done(&self) -> bool {
        matches!(self, State::Shipped | State::Closed | State::CannotStart(_))
    }

    fn text(&self) -> String {
        match self {
            State::Shipped => "shipped".into(),
            State::Closed => "closed".into(),
            State::CannotStart(why) => format!("cannot start: {why}"),
            State::Waiting(why) => format!("waits for the requester: {why}"),
            State::Judge(c) => format!("waits for the orchestrator: {} card {}", c.kind, c.url),
            State::Working { stage, replied } => {
                let replied = if *replied {
                    ", the orchestrator recorded a reply to its card"
                } else {
                    ""
                };
                format!("in progress: {stage}{replied}")
            }
            State::NotStarted(Some(b)) => format!("not started: waits for #{b}"),
            State::NotStarted(None) => "not started: can start".into(),
        }
    }
}

struct Run {
    dir: PathBuf,
    n: u64,
    url: String,
    goal: String,
    /// The comments approvers wrote on the board without a marker; each adds to the goal and to the fixes.
    added: Vec<Note>,
    /// The list the orchestrator recorded, in order; None before it recorded one.
    list: Option<Vec<u64>>,
    /// When the orchestrator recorded the list.
    listed_at: Option<i64>,
    /// The kinds of card the authorization lets the orchestrator reply to.
    reply: Vec<String>,
    /// The fixes the authorization lets the orchestrator make.
    fix: String,
    /// Why the authorization is void, which stops the run.
    void: Option<&'static str>,
    /// The id of the latest edit of the board body that changed the goal.
    goal_edit: Option<String>,
    stopped: bool,
    ended: bool,
    /// Whether the board is closed on GitHub.
    closed: bool,
    order: Vec<u64>,
    blockers: String,
    issues: Vec<Issue>,
    now: i64,
    /// How long an issue in progress may go without progress, in minutes.
    stall: i64,
    orchestrator: Settings,
    /// The settings of the issue sessions.
    sessions: Settings,
}

/// The marker words of `settings`, each with `prefix`.
fn words(prefix: &str, settings: &Settings) -> Vec<String> {
    let all = [
        ("agent", &settings.agent_profile),
        ("model", &settings.model),
        ("effort", &settings.effort),
    ];
    all.iter()
        .filter_map(|(k, v)| Some(format!("{prefix}{k}={}", v.as_ref()?)))
        .collect()
}

/// `settings` for a reader.
fn describe(settings: &Settings) -> String {
    let get = |v: &Option<String>| v.clone().unwrap_or_else(|| "Claude Code's default".into());
    let agent = match &settings.agent_profile {
        Some(a) => format!("agent profile {a}"),
        None => "the current Claude Code config directory".into(),
    };
    format!(
        "{agent}, model {}, effort {}",
        get(&settings.model),
        get(&settings.effort)
    )
}

/// The body of a new board: the marker, then the same facts for a reader, the goal and the fixes.
fn body(goal: &str, reply: &[String], fix: &str, orch: &Settings, sessions: &Settings) -> String {
    let mut marker = vec![format!("reply={}", reply.join(","))];
    marker.extend(words("orchestrator-", orch));
    marker.extend(words("", sessions));
    let mut b = format!(
        "{MARKER}{} -->\nThis issue is the board of an s10x run. `s10x board` prints the state of the run.\n\n{REPLY_LINE}{}\n- Orchestrator session: {}\n- Issue sessions: {}\n\n{GOAL_HEADING}\n\n{goal}\n",
        marker.join(" "),
        cards(reply),
        describe(orch),
        describe(sessions)
    );
    if !fix.is_empty() {
        b += &format!("\n{FIX_HEADING}\n\n{fix}\n");
    }
    b
}

fn cards(reply: &[String]) -> String {
    match reply {
        [] => "no card".into(),
        kinds => format!("{} cards", kinds.join(" and ")),
    }
}

/// The text before and after the line `heading`: its last line in `text` with `last`, or else its first.
fn around<'a>(text: &'a str, heading: &str, last: bool) -> Option<(&'a str, &'a str)> {
    let mut found = None;
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if l.trim_end() == heading && (last || found.is_none()) {
            found = Some((&text[..at], &text[at + l.len()..]));
        }
        at += l.len();
    }
    found
}

/// What an authorization allows, as one version of the board body states it.
#[derive(Clone, Default, PartialEq)]
struct Authorization {
    /// The kinds of card, from the marker.
    reply: Vec<String>,
    /// The kinds of card, from each line for a reader.
    shown: Vec<String>,
    fix: String,
}

/// One version of the board body.
struct Version {
    /// The words of the marker; None when an edit removed it.
    words: Option<Vec<String>>,
    goal: String,
    authorization: Authorization,
}

impl Version {
    fn parse(text: &str) -> Version {
        // `body` writes the fixes last, so the same heading inside the goal starts no fixes.
        let (rest, fix) = around(text, FIX_HEADING, true).unwrap_or((text, ""));
        let (head, goal) = around(rest, GOAL_HEADING, false).unwrap_or((rest, ""));
        let clean = |t: &str| issue_ops::clean(t).trim().to_string();
        let words: Option<Vec<String>> =
            mark(head).map(|w| w.into_iter().map(String::from).collect());
        Version {
            goal: clean(goal),
            authorization: Authorization {
                reply: list_of(words.as_deref().unwrap_or_default(), "reply="),
                shown: head
                    .lines()
                    .filter_map(|l| Some(l.strip_prefix(REPLY_LINE)?.trim().to_string()))
                    .collect(),
                fix: clean(fix),
            },
            words,
        }
    }
}

/// The value of the word that starts with `key`.
fn value<'a>(words: &'a [String], key: &str) -> Option<&'a str> {
    words.iter().find_map(|w| w.strip_prefix(key))
}

/// The settings that `words` wrote with `prefix`.
fn settings(words: &[String], prefix: &str) -> Settings {
    let get = |k: &str| value(words, &format!("{prefix}{k}=")).map(String::from);
    Settings {
        agent_profile: get("agent"),
        model: get("model"),
        effort: get("effort"),
    }
}

/// The items of the comma-separated value of `key`.
fn list_of(words: &[String], key: &str) -> Vec<String> {
    let v = value(words, key).unwrap_or_default().split(',');
    v.filter(|x| !x.is_empty()).map(String::from).collect()
}

/// The numbers of the boards in `state`, open or closed, newest first.
fn boards(dir: &Path, repo: &Repo, state: &str) -> R<Vec<u64>> {
    let out = run(
        dir,
        "gh",
        &[
            "issue",
            "list",
            "--label",
            LABEL,
            "--state",
            state,
            "--json",
            "number,author",
            "--jq",
            r#".[] | "\(.number) \(.author.login)""#,
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(_, author)| repo.approves(author))
        .filter_map(|(n, _)| n.parse().ok())
        .collect())
}

fn read_issues(dir: &Path, repo: &Repo, list: &[u64]) -> R<Vec<Issue>> {
    // GraphQL refuses a query with an empty selection.
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let v = repo.graphql(dir, &issues_query(list), &[])?;
    let r = &v["data"]["repository"];
    Ok(list
        .iter()
        .filter_map(|n| issue(&r[format!("i{n}")], &r[format!("b{n}")], repo))
        .collect())
}

impl Run {
    /// The open run as GitHub has it now, or None when the repo has no open run.
    fn read(dir: &Path) -> R<Option<Run>> {
        let repo = Repo::read(dir)?;
        let n = boards(dir, &repo, "open")?.into_iter().min();
        n.map(|n| Run::of_board(dir, &repo, n)).transpose()
    }

    /// The run on board `n`, open or closed.
    fn of_board(dir: &Path, repo: &Repo, n: u64) -> R<Run> {
        let pages = repo.graphql_pages(dir, &board_query(), &[format!("number={n}")])?;
        let mut b = pages
            .first()
            .map_or(Value::Null, |p| p["data"]["repository"]["issue"].clone());
        let all: Vec<Value> = pages
            .iter()
            .flat_map(|p| nodes(&p["data"]["repository"]["issue"]["comments"]).to_vec())
            .collect();
        b["comments"] = serde_json::json!({ "nodes": all });
        let b = &b;
        if !nodes(&b["labels"]).iter().any(|l| l["name"] == LABEL) {
            return Err(format!("#{n} is not the board of a run"));
        }
        if !written_by_approvers(b, repo) {
            return Err(format!(
                "an account that is not an approver wrote or edited the board #{n}: close it and start the run again"
            ));
        }
        // Newest first; GitHub keeps the first body as the last edit, and no edit for a body that never changed.
        let edits = nodes(&b["userContentEdits"]);
        // shortcut: reads the latest 100 versions of the body, so a run whose board has more stops; page them when that happens in real use.
        let all_read = b["userContentEdits"]["totalCount"].as_u64().unwrap_or(0)
            <= edits.len() as u64
            && edits.iter().all(|e| e["diff"].is_string());
        let now = Version::parse(&s(&b["body"]));
        let versions: Vec<Version> = edits
            .iter()
            .map(|e| Version::parse(&s(&e["diff"])))
            .collect();
        let first = versions.last().unwrap_or(&now);
        let void = if !all_read {
            Some("s10x cannot read every version of the board body")
        } else if versions
            .iter()
            .any(|v| v.authorization != first.authorization)
        {
            Some("The authorization in the board body was changed after the run started")
        } else {
            None
        };
        let goal_edit = versions
            .windows(2)
            .position(|w| w[0].goal != w[1].goal)
            .map(|i| s(&edits[i]["id"]));
        let words = now
            .words
            .as_ref()
            .or(first.words.as_ref())
            .ok_or(format!("the board #{n} has no s10x-run marker"))?;
        // A board from before goals lists its issues in the marker.
        let listed = value(words, "issues=").map(|_| {
            let l = list_of(words, "issues=");
            l.iter().filter_map(|x| x.parse().ok()).collect()
        });
        let allowed = match void {
            None => first.authorization.clone(),
            Some(_) => Authorization::default(),
        };
        let mut r = Run {
            dir: dir.to_path_buf(),
            n,
            url: s(&b["url"]),
            goal: now.goal.clone(),
            added: Vec::new(),
            list: listed,
            listed_at: None,
            reply: allowed.reply,
            fix: allowed.fix,
            void,
            goal_edit,
            stopped: void.is_some(),
            ended: false,
            closed: b["state"] == "CLOSED",
            order: Vec::new(),
            blockers: String::new(),
            issues: Vec::new(),
            now: crate::util::now()?.as_secs() as i64,
            stall: crate::profile::profile()?
                .and_then(|p| p.get("stall_minutes")?.as_integer())
                .unwrap_or(60),
            orchestrator: settings(words, "orchestrator-"),
            sessions: settings(words, ""),
        };
        for c in notes(b, repo) {
            let words: Vec<String> = mark(&c.body)
                .unwrap_or_default()
                .into_iter()
                .map(String::from)
                .collect();
            match words.first().map(String::as_str) {
                Some("stop") => r.stopped = true,
                Some("end") => r.ended = true,
                Some(w @ ("orchestrator" | "resume")) => {
                    r.orchestrator = settings(&words, "orchestrator-");
                    if w == "resume" {
                        (r.stopped, r.ended) = (void.is_some(), false);
                    }
                }
                Some("blockers") => r.blockers = issue_ops::clean(&c.body).trim().to_string(),
                Some("blockers=none") => r.blockers.clear(),
                Some(w) if w.starts_with("order=") => {
                    r.order = w[6..].split(',').filter_map(|x| x.parse().ok()).collect()
                }
                Some(w) if w.starts_with("list=") => {
                    r.list = Some(w[5..].split(',').filter_map(|x| x.parse().ok()).collect());
                    r.listed_at = c.at;
                }
                Some(_) => {}
                None => r.added.push(c),
            }
        }
        r.issues = read_issues(dir, repo, r.list())?;
        for i in &mut r.issues {
            let file = crate::session::state_file(dir, &i.n.to_string(), "session");
            let at = fs::metadata(&file).and_then(|m| m.modified()).ok();
            let at = at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            i.started = !crate::session::sessions(dir, &i.n.to_string()).is_empty();
            i.progress = i.progress.max(at.map(|t| t.as_secs() as i64));
        }
        Ok(r)
    }

    /// The list, or no issue before the orchestrator recorded one.
    fn list(&self) -> &[u64] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The open run, for a command that writes: fails without a run, or when gh's account is not an approver.
    fn open(dir: &Path) -> R<Run> {
        let r = Run::read(dir)?.ok_or("no run is open")?;
        approver(dir)?;
        Ok(r)
    }

    /// As `open`, for the orchestrator's commands: fails also in a Claude Code session that is not the orchestrator. A person can run them in a terminal.
    fn mine(dir: &Path) -> R<Run> {
        let r = Run::open(dir)?;
        let n = r.n.to_string();
        if crate::session::own_pid().is_none() || crate::session::runs(dir, &n, "run") {
            return Ok(r);
        }
        let was = crate::session::sessions_of(dir, &n, "run")
            .iter()
            .any(crate::session::is_own);
        Err(format!(
            "this session is {} the orchestrator of run #{n}",
            if was { "no longer" } else { "not" }
        ))
    }

    fn issue(&self, n: u64) -> R<&Issue> {
        let i = self.issues.iter().find(|i| i.n == n);
        i.ok_or(format!("#{n} is not on the list of run #{}", self.n))
    }

    /// The words after `run=<board>` in the marker of a record this run's orchestrator wrote.
    fn record<'a>(&self, c: &'a Note) -> Option<Vec<&'a str>> {
        let words = mark(&c.body)?;
        (words.first() == Some(&format!("run={}", self.n).as_str())).then(|| words[1..].to_vec())
    }

    /// The latest card of an issue that has `needs:human`.
    fn card(&self, i: &Issue) -> Option<Card> {
        let is_card = |c: &Note| c.body.lines().any(|l| l.starts_with(issue_ops::CARD));
        let at = i.notes.iter().rposition(is_card)?;
        let c = &i.notes[at];
        let ours = format!("card={}", c.id);
        let later = &i.notes[at + 1..];
        let record = |what: &str| {
            later
                .iter()
                .find(|c| self.record(c).is_some_and(|w| w == [what, ours.as_str()]))
        };
        // A reply anywhere after the card counts, also one sent before the orchestrator's record.
        let replied = later
            .iter()
            .rev()
            .find_map(|c| c.body.trim_end().strip_suffix(issue_ops::REPLY))
            .map(|reply| reply.trim().to_string());
        let design = format!("{} stage=design ", issue_ops::CARD);
        let kind = if c.body.lines().any(|l| l.starts_with(&design)) {
            DESIGN
        } else {
            // Only the exception card template starts with 🔴.
            KINDS[c.body.trim_start().starts_with('🔴') as usize]
        };
        let handled = match (record("leave"), record("reply"), replied) {
            (_, by, Some(reply)) => Handled::Replied {
                by_orchestrator: by.is_some(),
                reply,
            },
            (Some(_), _, None) => Handled::Left,
            (None, Some(r), None) => Handled::Interrupted(recorded_reply(&r.body, kind, &c.url)),
            (None, None, None) => Handled::No,
        };
        Some(Card {
            kind,
            url: c.url.clone(),
            id: c.id,
            handled,
        })
    }

    /// The reply to the latest card of issue `i`, also one that the orchestrator recorded and did not send, while no session has carried it out.
    /// A stage skill removes `needs:human` before it acts on a reply.
    fn pending_reply(&self, i: &Issue) -> Option<String> {
        match self.card(i).filter(|_| i.has("needs:human"))?.handled {
            Handled::Interrupted(reply) | Handled::Replied { reply, .. } => Some(reply),
            Handled::No | Handled::Left => None,
        }
    }

    fn covers(&self, kind: &str) -> bool {
        self.reply.iter().any(|k| k == kind)
    }

    fn state(&self, n: u64) -> State {
        self.state_from(n, &mut Vec::new())
    }

    /// `path` holds the issues whose blockers are being followed, so a cycle of blocked-by relations ends.
    fn state_from(&self, n: u64, path: &mut Vec<u64>) -> State {
        let Ok(i) = self.issue(n) else {
            return State::CannotStart("GitHub has no such issue".into());
        };
        if i.has("stage:shipped") {
            return State::Shipped;
        }
        if !i.open {
            return State::Closed;
        }
        if !i.approved {
            return State::CannotStart("an account that is not an approver opened it".into());
        }
        let mut replied = None;
        if i.has("needs:human") {
            let Some(c) = self.card(i) else {
                return State::Waiting("it has needs:human and no card".into());
            };
            let covered = self.covers(c.kind);
            let wait = |why: &str| State::Waiting(format!("{} card {}, {why}", c.kind, c.url));
            match c.handled {
                Handled::Replied {
                    by_orchestrator, ..
                } => replied = Some(by_orchestrator),
                Handled::Left => return wait("left by the orchestrator"),
                Handled::No | Handled::Interrupted(_) if !covered => {
                    return wait("outside the authorization")
                }
                Handled::No | Handled::Interrupted(_) if self.stopped => {
                    return wait("the run is stopping")
                }
                Handled::No | Handled::Interrupted(_) => return State::Judge(c),
            }
        }
        let working = State::Working {
            stage: ["designing", "shipping"]
                .into_iter()
                .find(|s| i.has(&format!("stage:{s}")))
                .unwrap_or("building"),
            replied: replied == Some(true),
        };
        if replied.is_some() || i.labels.iter().any(|l| l.starts_with("stage:")) {
            return working;
        }
        path.push(n);
        for b in i.blockers.iter().filter(|b| b.1).map(|b| b.0) {
            let cannot = |why: &str| State::CannotStart(format!("#{b} blocks it and {why}"));
            if !self.list().contains(&b) {
                return cannot("is not on the list");
            }
            if path.contains(&b) {
                return cannot("they block each other");
            }
            match self.state_from(b, path) {
                State::Shipped | State::Closed => {}
                State::CannotStart(_) => return cannot("cannot start"),
                State::Waiting(_) => return cannot("waits for the requester"),
                _ => return State::NotStarted(Some(b)),
            }
        }
        // After the blockers, so that a session record left by an earlier session does not start a blocked issue.
        if i.started {
            return working;
        }
        State::NotStarted(None)
    }

    /// How many closed issues on the list have a latest session that still runs and that s10x started.
    fn closing(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| {
                !i.open
                    && crate::session::sessions(&self.dir, &i.n.to_string())
                        .pop()
                        .is_some_and(|s| s.2 && !crate::session::by_hand(&s.0))
            })
            .count()
    }

    /// Whether `all_done()` holds and no closed issue still has a running session.
    fn over(&self) -> bool {
        self.all_done() && self.closing() == 0
    }

    /// Whether the orchestrator recorded the list and every issue on it is done.
    fn all_done(&self) -> bool {
        self.list.is_some() && self.list().iter().all(|n| self.state(*n).done())
    }

    /// What needs the orchestrator now, each with a key when it is reported once only. `running` holds the sessions on this machine.
    fn events(&self, running: &R<Vec<Running>>) -> Vec<Event> {
        let over = (
            None,
            "the run is over | next: follow the section \"End\"".to_string(),
        );
        if self.stopped {
            return vec![over];
        }
        let mut v: Vec<Event> = self
            .added
            .iter()
            .map(|c| {
                let line = format!(
                    "the requester commented on the board: {} | next: read the comment in s10x board; when it changes which issues the goal covers, record the new list with s10x _run list",
                    c.url
                );
                (Some(format!("comment {}", c.id)), line)
            })
            .collect();
        if let Some(id) = &self.goal_edit {
            let line = format!(
                "the requester edited the goal on the board: {} | next: read the goal in s10x board; when the list no longer matches the goal, record the new list with s10x _run list",
                self.url
            );
            v.push((Some(format!("goal {id}")), line));
        }
        for n in self.list() {
            let once = |key: String, line: String| (Some(key), format!("#{n}: {line}"));
            match self.state(*n) {
                State::Shipped => v.push(once(format!("shipped {n}"), format!("shipped | {START}"))),
                State::Closed => v.push(once(format!("closed {n}"), format!("closed | {START}"))),
                State::Waiting(why) => v.push(once(
                    format!("waiting {n} {why}"),
                    format!("waits for the requester: {why} | next: nothing; the run stays open"),
                )),
                State::Judge(c) => v.push((
                    None,
                    match &c.handled {
                        Handled::Interrupted(r) => format!(
                            "#{n}: send again the recorded reply `{r}` to the {} card {} | next: follow the section \"Cards\", and send the same reply unless you leave the card",
                            c.kind, c.url
                        ),
                        _ => format!(
                            "#{n}: judge the {} card {} | next: follow the section \"Cards\"",
                            c.kind, c.url
                        ),
                    },
                )),
                State::Working { .. } => {
                    if let Some(why) = self.issue(*n).ok().and_then(|i| self.stuck(i)) {
                        v.push((None, format!("#{n}: {why} | {STEP_IN}")));
                    }
                }
                State::NotStarted(None) => v.extend(self.unstarted(*n, running)),
                _ => {}
            }
        }
        for s in running.iter().flatten() {
            let listed = s.dir == self.dir && self.list().contains(&s.n);
            if matches!(s.doing, Doing::Closed) && !listed {
                let line = format!(
                    "{} is closed and not on the list, and its session {} still runs | next: nothing; never end that session, which takes no slot",
                    s.issue, s.session
                );
                v.push((Some(format!("left {} {}", s.issue, s.session)), line));
            }
        }
        // After the lines of the issues, so the last shipped issue is still reported.
        if self.over() {
            v.push(over);
        }
        v
    }

    /// That issue `n` can start and did not for `UNSTARTED`: reported once for each change between full and free slots.
    fn unstarted(&self, n: u64, running: &R<Vec<Running>>) -> Option<Event> {
        let since = self.listed_at.max(self.issue(n).ok()?.unblocked_at)?;
        let waited = self.now - since;
        if waited <= UNSTARTED {
            return None;
        }
        let (full, slots) = slots(running);
        let key = format!("unstarted {n} {}", if full { "full" } else { "free" });
        let minutes = waited / 60;
        let next = if full {
            "do nothing when this line names sessions and each works normally; otherwise follow the section \"Step in\""
        } else {
            "start the issue when the section \"Advance\" allows it"
        };
        let line = format!(
            "#{n}: can start but did not start for {minutes} minutes; {slots} | next: {next}"
        );
        Some((Some(key), line))
    }

    /// That no issue on the list changed for `QUIET`, unless each one is done or waits for the requester: reported once for each change.
    fn quiet(&self, running: &R<Vec<Running>>) -> Option<Event> {
        let waits = |n: &u64| {
            let s = self.state(*n);
            s.done() || matches!(s, State::Waiting(_))
        };
        if self.stopped || self.list().iter().all(waits) {
            return None;
        }
        let times = self.issues.iter().flat_map(|i| [i.progress, i.closed_at]);
        let last = times.flatten().chain(self.listed_at).max()?;
        let minutes = (self.now - last) / 60;
        (minutes >= QUIET / 60).then(|| {
            let line = format!(
                "no issue of the run changed for {minutes} minutes; {} | next: follow the section \"Step in\" for each issue that is in progress and makes no progress",
                slots(running).1
            );
            (Some(format!("quiet {last}")), line)
        })
    }

    /// Why issue `i`, which is in progress, needs the orchestrator, until the orchestrator records a step-in.
    fn stuck(&self, i: &Issue) -> Option<String> {
        let n = i.n.to_string();
        let mtime = |ext: &str| -> Option<i64> {
            let t = fs::metadata(crate::session::state_file(&self.dir, &n, ext))
                .and_then(|m| m.modified());
            Some(t.ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
        };
        let stepped_in = i
            .notes
            .iter()
            .filter(|c| {
                self.record(c)
                    .is_some_and(|w| w.first() == Some(&"stepped-in"))
            })
            .filter_map(|c| c.at)
            .max();
        let ended = crate::session::sessions(&self.dir, &n)
            .pop()
            .is_some_and(|s| !s.2);
        // The session file changes when a session starts, so a step-in before that is for an earlier session.
        if ended && stepped_in < mtime("session") {
            return Some("the session ended while the issue is open".into());
        }
        let last = i.progress.unwrap_or(0);
        if mtime("limited").is_some_and(|t| t >= last) {
            return Some("the session stopped at a rate limit".into());
        }
        if mtime(IDLE).is_some_and(|t| t >= last) {
            return Some(
                "the session ended its turn twice without a card, a handoff or a finished stage"
                    .into(),
            );
        }
        // `s10x board --wait` counts as progress, so an issue that waits at the board is not reported.
        let minutes = (self.now - last) / 60;
        (minutes > self.stall).then(|| format!("no progress for {minutes} minutes"))
    }

    /// Ends the sessions that s10x started of each closed issue on the list.
    fn end_closed(&self) {
        let ended = |i: &&Issue| !i.open && self.now - i.closed_at.unwrap_or(0) >= CLOSED_GRACE;
        for i in self.issues.iter().filter(ended) {
            for (pid, session, alive) in crate::session::sessions(&self.dir, &i.n.to_string()) {
                if alive
                    && !crate::session::by_hand(&pid)
                    && run(&self.dir, "kill", &[&pid]).is_ok()
                {
                    eprintln!(
                        "ended session {session}: #{} is closed | next: nothing",
                        i.n
                    );
                }
            }
        }
    }

    /// The whole run as text.
    fn render(&self) -> String {
        let status = if self.stopped {
            "stopping"
        } else if self.over() {
            "done"
        } else {
            "running"
        };
        let mut out = format!("Run #{}: {status}\nBoard: {}\n", self.n, self.url);
        if let Some(why) = self.void {
            out += &format!("{why}, so the run stops and the authorization is void.\n");
        }
        out += &format!("Goal:\n{}", indent(&self.goal));
        if !self.added.is_empty() {
            out += "Added by the requester on the board:\n";
            for c in &self.added {
                let text = one_line(&issue_ops::clean(&c.body));
                out += &format!("  {text} ({})\n", c.url);
            }
        }
        out += &format!(
            "Authorization: the orchestrator may reply to {}\n",
            cards(&self.reply)
        );
        if self.fix.is_empty() {
            out += "Fixes the orchestrator may make: none\n";
        } else {
            out += &format!("Fixes the orchestrator may make:\n{}", indent(&self.fix));
        }
        out += &format!("Orchestrator session: {}\n", describe(&self.orchestrator));
        out += &format!("Issue sessions: {}\n", describe(&self.sessions));
        match &self.list {
            None => out += "List: not chosen yet\n",
            Some(l) if l.is_empty() => out += "List: no open issue matches the goal\n",
            Some(l) => {
                out += "List, in order:\n";
                for n in l {
                    let title = self.issue(*n).map_or("", |i| &i.title);
                    out += &format!("#{n} {title} | {}\n", self.state(*n).text());
                }
            }
        }
        if !self.order.is_empty() {
            out += &format!("Merge order: {}\n", refs(&self.order));
        }
        if !self.blockers.is_empty() {
            out += &format!("Shared blockers:\n{}", indent(&self.blockers));
        }
        let records: Vec<String> = self
            .issues
            .iter()
            .flat_map(|i| i.notes.iter().map(move |c| (i.n, c)))
            .filter(|(_, c)| self.record(c).is_some())
            .map(|(n, c)| format!("#{n}: {}", one_line(&issue_ops::clean(&c.body))))
            .collect();
        if !records.is_empty() {
            out += &format!(
                "Records of the orchestrator:\n{}",
                indent(&records.join("\n"))
            );
        }
        out
    }

    /// The settings for a session of issue `n`: those of the issue sessions, except the ones the issue remembers.
    fn settings_for(&self, n: &str) -> Settings {
        let kept = crate::session::remembered_model(&self.dir, n);
        let has = |k: &str| kept.iter().any(|(key, _)| key == k);
        let s = &self.sessions;
        Settings {
            agent_profile: s
                .agent_profile
                .clone()
                .filter(|_| !has(crate::session::AGENT_KEY)),
            model: s.model.clone().filter(|_| !has("model")),
            effort: s.effort.clone().filter(|_| !has("effort")),
        }
    }

    /// After the Gate card of issue `n` is approved: when its PR shares a file with an open PR of another issue on the list,
    /// sets the merge order to the issues whose Gate card is already approved, in the order of approval, then `n`.
    fn merge_order(&self, n: u64) -> R<()> {
        // shortcut: gh lists the first 100 files of each PR; read the rest when a run has larger PRs.
        let out = run(
            &self.dir,
            "gh",
            &[
                "pr",
                "list",
                "--state",
                "open",
                "--limit",
                "1000",
                "--json",
                "headRefName,files",
                "--jq",
                r#".[] | .headRefName as $h | .files[] | "\($h) \(.path)""#,
            ],
        )?;
        let files = |m: u64| {
            let head = format!("s10x/{m} ");
            let v: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix(&head)).collect();
            v
        };
        let mine = files(n);
        let others = self.list().iter().filter(|m| **m != n);
        if !others.flat_map(|m| files(*m)).any(|f| mine.contains(&f)) {
            return Ok(());
        }
        let mut approved: Vec<(i64, u64)> = self
            .issues
            .iter()
            .filter(|i| i.n != n && i.open && i.has("stage:shipping"))
            .map(|i| (i.shipping_at.unwrap_or_default(), i.n))
            .collect();
        approved.sort();
        let order: Vec<u64> = approved.into_iter().map(|a| a.1).chain([n]).collect();
        if order == self.order {
            return Ok(());
        }
        let text = format!("Merge order: {}", refs(&order));
        self.post(self.n, &text, &format!("order={}", join(&order)))
    }

    /// Why the board stops issue `n` now, or None when it may go on.
    fn holds(&self, n: u64) -> Option<String> {
        let i = self.issue(n).ok()?;
        if !self.blockers.is_empty() {
            return Some(format!(
                "the board of run #{} lists shared blockers:\n{}",
                self.n,
                indent(&self.blockers)
            ));
        }
        // The merge order matters only once the issue ships.
        if !i.has("stage:shipping") {
            return None;
        }
        let before = self.order.iter().take_while(|b| **b != n);
        // An earlier issue that waits for the requester holds no other issue, so one card does not hold the whole run.
        let open = |b: &&u64| {
            let s = self.state(**b);
            !s.done() && !matches!(s, State::Waiting(_))
        };
        let b = before.filter(|_| self.order.contains(&n)).find(open)?;
        Some(format!(
            "#{b} is before #{n} in the merge order of run #{}",
            self.n
        ))
    }

    /// Posts `text` with the marker `words` on issue `n`, after the secret scan.
    fn post(&self, n: u64, text: &str, words: &str) -> R<()> {
        let body = format!("{text}\n\n{MARKER}{words} -->\n");
        issue_ops::scan(&self.dir, &body)?;
        let url = issue_ops::comment(&self.dir, &n.to_string(), &body)?;
        println!("{url}");
        Ok(())
    }

    /// The latest orchestrator session on this machine, and whether it runs.
    fn latest(&self) -> Option<(String, bool)> {
        let (_, session, alive) =
            crate::session::sessions_of(&self.dir, &self.n.to_string(), "run").pop()?;
        Some((session, alive))
    }

    /// The orchestrator session that runs on this machine.
    fn orchestrator(&self) -> Option<String> {
        self.latest().filter(|s| s.1).map(|s| s.0)
    }

    /// Makes the session that runs this command the orchestrator, with the settings `orch`; reopens a closed board.
    fn take_over(&self, repo: &Repo, orch: &Settings, replace: bool) -> R<()> {
        let n = self.n.to_string();
        let own = crate::session::runs(&self.dir, &n, "run");
        if own && !self.closed {
            println!("this session is the orchestrator of run #{n}");
            return Ok(());
        }
        if let Some(why) = &self.void {
            return Err(format!(
                "run #{n} cannot resume: {why}. {} with the goal instead",
                if self.closed {
                    "Start a new run"
                } else {
                    "Stop it with s10x run --stop, then start a new run"
                }
            ));
        }
        if let Some(session) = self.orchestrator().filter(|_| !replace && !own) {
            return Err(format!(
                "run #{n} already has a running orchestrator session: {session}\nboard: {}\nto make this session the orchestrator instead, add --replace",
                self.url
            ));
        }
        let (word, text) = if self.closed {
            (
                "resume",
                "The requester resumed the run in another session.",
            )
        } else {
            (
                "orchestrator",
                "The requester made another session the orchestrator.",
            )
        };
        let mut marker = vec![word.to_string()];
        marker.extend(words("orchestrator-", orch));
        self.post(self.n, text, &marker.join(" "))?;
        if self.closed {
            run(&self.dir, "gh", &["issue", "reopen", &n])?;
        }
        promote(&self.dir, repo, self.n)
    }

    /// Ends the run: posts the summary on the board with the problems `left` unfixed, closes the board and removes the rules the run added.
    fn end(&self, left: Option<&str>) -> R<()> {
        if !self.stopped && !self.over() {
            // Every issue is done, so only a closed issue's session keeps the run open.
            let why = if self.all_done() {
                "the sessions of closed issues may still finish their last steps, and s10x _run wait ends them within 10 minutes of the close: run s10x _run wait in the background, and end the run when it prints that the run is over"
            } else {
                "s10x board lists the issues that are not done"
            };
            return Err(format!("run #{} is not over: {why}", self.n));
        }
        let summary = self.render();
        let left = left.map(|l| format!("\n\n{l}")).unwrap_or_default();
        if !self.ended {
            self.post(self.n, &format!("```text\n{summary}```{left}"), "end")?;
        }
        let n = self.n.to_string();
        run(&self.dir, "gh", &["issue", "close", &n])?;
        let rules = self.dir.join(".s10x/rules");
        for name in fs::read_dir(&rules)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|f| f.starts_with(&format!("run-{n}-")))
        {
            fs::remove_file(rules.join(&name)).map_err(|e| e.to_string())?;
            println!("removed the rule .s10x/rules/{name}");
        }
        crate::session::forget_sessions(&self.dir, &n);
        for ext in ["model", "reported"] {
            fs::remove_file(crate::session::state_file(&self.dir, &n, ext)).ok();
        }
        println!("{summary}{left}");
        println!("run #{n} ended; its summary is on the board");
        Ok(())
    }
}

fn main_dir() -> R<PathBuf> {
    crate::repo::main_dir(&crate::util::here()?)
}

/// Fails when the account gh is logged in as is not an approver.
fn approver(dir: &Path) -> R<Repo> {
    let repo = Repo::read(dir)?;
    let login = crate::github::gh_account(dir, &repo.host)?;
    if !repo.approves(&login) {
        return Err(format!(
            "the account {login} that gh is logged in as is not an approver: add it to approvers in .s10x.toml on the default branch"
        ));
    }
    Ok(repo)
}

fn read_text(file: &str) -> R<String> {
    let text = fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    Ok(text.trim().to_string())
}

/// The kinds of card and the fixes in the authorization file.
fn authorization(file: &str) -> R<(Vec<String>, String)> {
    let t: toml::Table = fs::read_to_string(file)
        .map_err(|e| format!("cannot read the authorization {file}: {e}"))?
        .parse()
        .map_err(|e| format!("the authorization {file} has a format error: {e}"))?;
    if let Some(k) = t.keys().find(|k| !["reply", "fix"].contains(&k.as_str())) {
        return Err(format!("the authorization {file} has an unknown key: {k}"));
    }
    let reply = match t.get("reply") {
        None => Vec::new(),
        Some(v) => v
            .as_array()
            .and_then(|a| a.iter().map(|k| k.as_str()).collect::<Option<Vec<_>>>())
            .filter(|a| a.iter().all(|k| KINDS.contains(k)))
            .ok_or("reply in the authorization must be a list of gate or exception")?,
    };
    let fix = match t.get("fix") {
        None => "",
        Some(v) => v.as_str().ok_or("fix in the authorization must be text")?,
    };
    // In list order of KINDS, each once.
    let reply = KINDS.iter().filter(|k| reply.contains(k));
    Ok((reply.map(|k| k.to_string()).collect(), fix.trim().into()))
}

/// Starts the orchestrator session of run `n` in the main working tree, with the run's settings of the orchestrator.
fn launch(dir: &Path, repo: &Repo, n: u64, orch: &Settings) -> R<()> {
    crate::worktree::ensure_excluded(dir)?;
    let name = repo.slug.rsplit('/').next().unwrap_or_default();
    let n = n.to_string();
    // The board's `.model` file holds the orchestrator's model and effort, as an issue's file holds the issue's.
    let given = Settings {
        agent_profile: None,
        ..orch.clone()
    };
    crate::session::remember_model(dir, &n, given)?;
    let config = orch
        .agent_profile
        .as_deref()
        .map(crate::profile::agent_dir)
        .transpose()?;
    let display = issue_ops::display(name, &n, "orch");
    let prompt = format!("/s10x:run {n}");
    let s = crate::session::launch(dir, dir, &n, &display, &display, &prompt, config.as_deref())?;
    println!("started the orchestrator session: {}", s.session);
    if let Some(attach) = crate::profile::attach_line(&s.session)? {
        println!("{attach}");
    }
    Ok(())
}

/// Records the session that runs this command as the orchestrator of run `n`, and ends the one it replaces when s10x started that.
fn promote(dir: &Path, repo: &Repo, n: u64) -> R<()> {
    let name = repo.slug.rsplit('/').next().unwrap_or_default();
    let n = n.to_string();
    crate::session::register(dir, name, &n, "run")?;
    crate::session::end_sessions(dir, &n, "run", None)?;
    println!("this session is the orchestrator of run #{n}");
    Ok(())
}

/// The settings of the session that runs `s10x run --here`; Claude Code tells its commands the effort and not the model.
fn own_settings(given: Settings) -> R<Settings> {
    if let Some(n) = crate::session::launched_issue() {
        return Err(format!(
            "s10x started this session for issue #{n}, so it cannot become an orchestrator: use a session that you started"
        ));
    }
    if crate::session::own_pid().is_none() {
        return Err("--here works only in a Claude Code session".into());
    }
    if given.model.is_none() {
        return Err("--here needs --orchestrator-model with the model of this session".into());
    }
    Ok(Settings {
        agent_profile: crate::profile::own_agent_profile()?,
        effort: given.effort.or(env::var("CLAUDE_EFFORT").ok()),
        ..given
    })
}

/// What `s10x run` was given.
pub struct Start {
    pub stop: bool,
    /// Make the session that runs the command the orchestrator instead of starting one.
    pub here: bool,
    /// The board to take over; the open one by default.
    pub board: Option<String>,
    /// Take over also from an orchestrator session that still runs.
    pub replace: bool,
    pub authorization: Option<String>,
    pub goal_file: Option<String>,
    pub goal: String,
    pub orchestrator: Settings,
    /// The settings of the issue sessions.
    pub issues: Settings,
}

/// The authorization file in effect and what it allows: the named file, else the default file when it exists, else none.
fn authorization_in_effect(named: Option<String>) -> R<(Option<String>, Vec<String>, String)> {
    let file = match named {
        Some(f) => f,
        None => {
            let home = env::var_os("HOME").ok_or("HOME is not set")?;
            let path = Path::new(&home).join(DEFAULT_AUTHORIZATION);
            if !path.exists() {
                return Ok((None, Vec::new(), String::new()));
            }
            crate::util::path_str(&path)?.to_string()
        }
    };
    let (reply, fix) = authorization(&file)?;
    Ok((Some(file), reply, fix))
}

/// The first line of the goal, cut to a title's length.
fn title(goal: &str) -> String {
    let line = goal
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default();
    let mut t: String = line.trim().chars().take(60).collect();
    if line.trim().chars().count() > 60 {
        t += "...";
    }
    format!("s10x run: {t}")
}

/// `s10x run`.
pub fn start(mut a: Start) -> R<()> {
    let dir = main_dir()?;
    if a.stop {
        let mut r = Run::open(&dir)?;
        if !r.stopped {
            r.post(r.n, "The requester stopped the run.", "stop")?;
            r.stopped = true;
        }
        return match r.orchestrator() {
            Some(session) => {
                print!("{}", r.render());
                println!("the orchestrator session {session} ends the run");
                Ok(())
            }
            None => r.end(None),
        };
    }
    if !crate::repo::init_record(&dir)?.exists() {
        return Err(crate::repo::NOT_INIT.into());
    }
    if a.here {
        a.orchestrator = own_settings(a.orchestrator)?;
    }
    let repo = approver(&dir)?;
    if crate::profile::launcher()?.is_none() {
        return Err(format!(
            "the profile has no launcher, so {} cannot start: {}",
            if a.here {
                "the issue sessions"
            } else {
                "the orchestrator session"
            },
            crate::profile::PROFILE_DOCS
        ));
    }
    let goal = match &a.goal_file {
        Some(file) => read_text(file).and_then(|g| {
            if g.is_empty() {
                Err(format!("the goal file {file} is empty"))
            } else {
                Ok(g)
            }
        })?,
        None => a.goal.trim().to_string(),
    };
    let open = Run::read(&dir)?;
    let (o, i) = (&a.orchestrator, &a.issues);
    if let Some(m) = [&o.model, &i.model]
        .into_iter()
        .flatten()
        .find(|m| m.is_empty() || m.contains(char::is_whitespace))
    {
        return Err(format!("the model must be one word: {m:?}"));
    }
    if goal.is_empty() {
        let named = a.board.map(|n| i_number(&n));
        if let Some(n) = named.filter(|n| open.as_ref().is_none_or(|r| r.n != *n)) {
            let r = Run::of_board(&dir, &repo, n)?;
            if let Some(o) = open {
                return Err(format!(
                    "run #{} is open, and a repo has one open run at a time, so run #{n} does not resume\nboard: {}",
                    o.n, o.url
                ));
            }
            return r.take_over(&repo, o, a.replace);
        }
        let r = open.ok_or("no run is open: start one with s10x run <goal>")?;
        if a.here {
            return r.take_over(&repo, o, a.replace);
        }
        if let Some(session) = r.orchestrator() {
            return Err(format!(
                "run #{} already has a running orchestrator session: {session}",
                r.n
            ));
        }
        return launch(&dir, &repo, r.n, &r.orchestrator);
    }
    if let Some(r) = open {
        return Err(format!(
            "run #{} is still open: stop it with s10x run --stop, or carry it on with s10x run",
            r.n
        ));
    }
    let flags = [
        ("--orchestrator-model", &o.model),
        ("--orchestrator-effort", &o.effort),
        ("--model", &i.model),
        ("--effort", &i.effort),
    ];
    let missing: Vec<&str> = flags
        .iter()
        .filter(|f| f.1.is_none())
        .map(|f| f.0)
        .collect();
    if !missing.is_empty() {
        return Err(format!("a run with a goal needs {}", missing.join(", ")));
    }
    let sessions = Settings {
        agent_profile: crate::profile::agent_profile(i.agent_profile.as_deref(), None)?,
        ..i.clone()
    };
    let wanted = o
        .agent_profile
        .as_deref()
        .or(sessions.agent_profile.as_deref());
    let orch = Settings {
        agent_profile: crate::profile::agent_profile(wanted, None)?,
        ..o.clone()
    };
    for agent in [&orch.agent_profile, &sessions.agent_profile]
        .into_iter()
        .flatten()
    {
        crate::profile::agent_dir(agent)?;
    }
    let (file, reply, fix) = authorization_in_effect(a.authorization)?;
    println!("orchestrator session: {}", describe(&orch));
    println!("issue sessions: {}", describe(&sessions));
    println!("authorization: {}", file.as_deref().unwrap_or("none"));
    let text = body(&goal, &reply, &fix, &orch, &sessions);
    issue_ops::scan(&dir, &text)?;
    triage::ensure_labels(&dir, &repo, &[LABEL])?;
    let title = title(&goal);
    let args = [
        "issue",
        "create",
        "--title",
        &title,
        "--label",
        LABEL,
        "--body-file",
        "-",
    ];
    let o = issue_ops::piped(&dir, "gh", &args, &text)?;
    let url = String::from_utf8_lossy(&o.stdout).trim().to_string();
    let n = url.rsplit('/').next().and_then(|n| n.parse().ok());
    let Some(n) = n.filter(|_| o.status.success()) else {
        return Err(format!(
            "cannot create the board: {url}{}",
            String::from_utf8_lossy(&o.stderr)
        ));
    };
    println!("board: {url}");
    if a.here {
        return promote(&dir, &repo, n);
    }
    launch(&dir, &repo, n, &orch)
}

/// `s10x _run closed`: prints the closed boards that can resume and have an open issue on the list.
// shortcut: reads the latest 10 closed boards, because each costs two queries; read more when an older one matters.
pub fn closed() -> R<()> {
    let dir = main_dir()?;
    let repo = Repo::read(&dir)?;
    for n in boards(&dir, &repo, "closed")?.into_iter().take(10) {
        let r = match Run::of_board(&dir, &repo, n) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("skipped the board #{n}: {}", one_line(&e));
                continue;
            }
        };
        let open: Vec<String> = r
            .issues
            .iter()
            .filter(|i| i.open)
            .map(|i| format!("#{} {}", i.n, i.title))
            .collect();
        if r.void.is_none() && !open.is_empty() {
            print!(
                "Run #{n}: closed\nBoard: {}\nGoal:\n{}Open issues on its list:\n{}",
                r.url,
                indent(&r.goal),
                indent(&open.join("\n"))
            );
        }
    }
    Ok(())
}

/// `s10x board [--wait <n>]`: prints the run; with `--wait`, returns once the board does not stop issue `n`, or fails after `minutes`.
pub fn board(wait: Option<&str>, minutes: u64) -> R<()> {
    let dir = main_dir()?;
    let Some(n) = wait.and_then(|n| n.parse().ok()) else {
        match Run::read(&dir)? {
            Some(r) => print!("{}", r.render()),
            None => println!("no run is open"),
        }
        return Ok(());
    };
    let end = Instant::now() + Duration::from_secs(minutes * 60);
    loop {
        // Without a run, or for an issue that is not on its list, nothing holds the issue.
        let Some(why) = Run::read(&dir)?.and_then(|r| r.holds(n)) else {
            return Ok(());
        };
        // The session file's time is the issue's progress, so the orchestrator does not step in while the issue waits here.
        let file = crate::session::state_file(&dir, &n.to_string(), "session");
        let now = SystemTime::now();
        fs::File::options()
            .append(true)
            .open(file)
            .and_then(|f| f.set_modified(now))
            .ok();
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!(
                "{}\n#{n} still waits after {minutes} minutes: run s10x board --wait {n} again",
                why.trim_end()
            ));
        }
        sleep(INTERVAL.min(left));
    }
}

/// How long, in seconds, the sessions of a closed issue may run on, so ship can finish the steps after it closes the issue.
const CLOSED_GRACE: i64 = 10 * 60;

/// How long, in seconds, an issue may be able to start before `s10x _run wait` reports that it did not.
const UNSTARTED: i64 = 10 * 60;

/// How long, in seconds, a run may go without a change of any issue before `s10x _run wait` reports it.
const QUIET: i64 = 30 * 60;

/// How long, in seconds, a new session of a run may take to receive its first prompt.
const PROMPT_LIMIT: u64 = 3 * 60;

/// What the orchestrator does next after an issue closed.
const START: &str = "next: start each issue that can start now";

/// What the orchestrator does next for an issue that makes no progress.
const STEP_IN: &str = "next: follow the section \"Step in\"";

/// A line `s10x _run wait` prints, with a key when it is reported once only.
/// The line ends with `| next:` and what the orchestrator does next. A section it names is one of the `s10x:run` skill.
type Event = (Option<String>, String);

/// Whether the slots are full, and the limit with the sessions that take a slot, on one line.
fn slots(running: &R<Vec<Running>>) -> (bool, String) {
    let read = || -> R<(bool, String)> {
        let slots = triage::slots(running.as_ref().map_err(String::clone)?);
        let max = triage::max_sessions()?;
        let who = match slots.join("; ") {
            none if none.is_empty() => "no session takes a slot".into(),
            list => format!("these sessions take a slot: {list}"),
        };
        Ok((
            slots.len() >= max,
            format!("max_sessions is {max}, and {who}"),
        ))
    };
    read().unwrap_or_else(|e| {
        let why = format!("cannot read which sessions take a slot: {}", one_line(&e));
        (true, why)
    })
}

/// Opens the file that `session::wait_lock` names.
fn wait_lock(dir: &Path, pid: &str) -> R<fs::File> {
    let path = crate::session::wait_lock(dir, pid);
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::File::create(&path).map_err(|e| e.to_string())
}

/// How many reads of the run in a row may fail before `s10x _run wait` fails.
const READ_TRIES: u32 = 5;

/// The keys in `reported`, one per line, without those that start with one of `prefixes`.
fn drop_keys(reported: &str, prefixes: &[&str]) -> String {
    reported
        .lines()
        .filter(|l| !prefixes.iter().any(|p| l.starts_with(p)))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// `s10x _run wait`: prints nothing until something needs the orchestrator, then prints one line for each such thing and returns.
/// It reports an event with a key only once, until `drop_keys` drops the key; it ends the sessions of closed issues on the list; it starts no issue.
pub fn wait(minutes: Option<u64>) -> R<()> {
    let dir = main_dir()?;
    let end = minutes.map(|m| Instant::now() + Duration::from_secs(m * 60));
    // Before the first read, which takes seconds: the orchestrator can end its turn at once. A wait in a terminal wakes no session.
    let lock = crate::session::own_pid()
        .map(|pid| wait_lock(&dir, &pid))
        .transpose()?;
    if let Some(lock) = &lock {
        // Shared, so a second wait does not fail.
        lock.lock_shared().map_err(|e| e.to_string())?;
    }
    let mut r = Run::mine(&dir)?;
    let holder = r.latest().map(|s| s.0);
    let mut failed = 0;
    let mut unread = 0;
    loop {
        r.end_closed();
        let file = crate::session::state_file(&dir, &r.n.to_string(), "reported");
        let done = fs::read_to_string(&file).unwrap_or_default();
        let running = triage::running();
        unread = if running.is_err() { unread + 1 } else { 0 };
        // As below, one failed read does not wake the orchestrator. It does not show whether the slots changed.
        let unsure = (1..READ_TRIES).contains(&unread);
        let is_new = |(k, _): &Event| {
            k.as_ref().is_none_or(|k| {
                !(unsure && k.starts_with("unstarted ")) && !done.lines().any(|l| l == k)
            })
        };
        let mut new: Vec<Event> = r.events(&running).into_iter().filter(is_new).collect();
        // Another line already wakes the orchestrator and says more.
        if new.is_empty() {
            new.extend(r.quiet(&running).filter(is_new));
        }
        if r.latest().map(|s| s.0) != holder {
            return Err(format!(
                "another session is the orchestrator of run #{} now, so this wait ends",
                r.n
            ));
        }
        if !new.is_empty() {
            let keys: Vec<&str> = new.iter().filter_map(|e| e.0.as_deref()).collect();
            // An `unstarted` key replaces the last one of its issue, so each change between full and free slots is reported.
            let replaced: Vec<&str> = keys
                .iter()
                .filter(|k| k.starts_with("unstarted "))
                .filter_map(|k| Some(&k[..=k.rfind(' ')?]))
                .collect();
            let mut text = drop_keys(&done, &replaced);
            text.extend(keys.iter().map(|k| format!("{k}\n")));
            crate::util::write_file(&file, &text)?;
            for (_, line) in new {
                println!("{line}");
            }
            return Ok(());
        }
        let left = end.map(|e| e.saturating_duration_since(Instant::now()));
        if left.is_some_and(|l| l.is_zero()) {
            return Ok(());
        }
        sleep(left.map_or(INTERVAL, |l| INTERVAL.min(l)));
        // A failed read, such as a network error, does not wake the orchestrator unless it repeats.
        match Run::read(&dir) {
            Ok(Some(next)) => (r, failed) = (next, 0),
            Ok(None) => return Err("no run is open".into()),
            Err(e) if failed + 1 >= READ_TRIES => return Err(e),
            Err(_) => failed += 1,
        }
    }
}

/// `s10x _run list [<n>...]`: records the list of the run on the board, in order; with no issue, records that no open issue matches the goal.
pub fn list(issues: &[String]) -> R<()> {
    let r = Run::mine(&main_dir()?)?;
    let mut list: Vec<u64> = Vec::new();
    for n in issues.iter().map(|n| i_number(n)) {
        if !list.contains(&n) {
            list.push(n);
        }
    }
    // gh fails when a listed issue does not exist.
    read_issues(&r.dir, &Repo::read(&r.dir)?, &list)?;
    let text = if list.is_empty() {
        "No open issue matches the goal.".to_string()
    } else {
        format!("The list of the run, in order: {}", refs(&list))
    };
    r.post(r.n, &text, &format!("list={}", join(&list)))
}

/// The open run, for a command that starts a session of issue `n`: fails when the run is stopping or `n` is not on its list.
fn for_session(n: &str) -> R<Run> {
    let r = Run::mine(&main_dir()?)?;
    if r.stopped {
        return Err(format!("run #{} is stopping, so no session starts", r.n));
    }
    r.issue(i_number(n))?;
    Ok(r)
}

/// `s10x _run start <n>`: starts the session of issue `n` with the run's settings of the issue sessions.
pub fn start_issue(n: &str) -> R<()> {
    let r = for_session(n)?;
    if !r.issue(i_number(n))?.approved {
        return Err(format!(
            "#{n} was opened by an account that is not an approver, so it does not start"
        ));
    }
    let (max, slots) = (triage::max_sessions()?, triage::slots(&triage::running()?));
    if slots.len() >= max {
        // The orchestrator could not use the free slot, so `s10x _run wait` reports the next one.
        let file = crate::session::state_file(&r.dir, &r.n.to_string(), "reported");
        if let Ok(old) = fs::read_to_string(&file) {
            crate::util::write_file(&file, &drop_keys(&old, &[&format!("unstarted {n} free")]))?;
        }
        return Err(format!(
            "{} sessions already work and max_sessions is {max}, so #{n} does not start:\n{}",
            slots.len(),
            indent(&slots.join("\n")).trim_end()
        ));
    }
    start_session(&r, n, "")
}

/// Starts a session of issue `n` with the run's settings, and fails when it does not receive its first prompt within `PROMPT_LIMIT`.
fn start_session(r: &Run, n: &str, reply: &str) -> R<()> {
    let Some(s) = crate::session::start_auto(n, reply, r.settings_for(n))? else {
        return Ok(());
    };
    let secs = crate::session::wait_for_prompt(&s, PROMPT_LIMIT);
    if crate::session::state_file(&s.main, &s.session, "wait").exists() {
        let runs = crate::session::sessions(&s.main, n)
            .iter()
            .any(|(_, name, alive)| *alive && *name == s.session);
        let now = if runs {
            "still runs and takes a slot of max_sessions"
        } else {
            "ended, so it takes no slot of max_sessions"
        };
        let mut e = format!(
            "the session {} of #{n} received no first prompt within {secs} seconds; it {now}",
            s.session
        );
        if let Some(a) = crate::profile::attach_line(&s.session)? {
            e += &format!("\n  attach: {a}");
        }
        return Err(e);
    }
    crate::session::print_started(&s)
}

/// `s10x _run restart <n>`: ends the running sessions that issue `n`'s session records name, then starts a new one with the reply no session has carried out.
pub fn restart(n: &str) -> R<()> {
    let r = for_session(n)?;
    crate::session::end_sessions(&r.dir, n, "next", None)?;
    let reply = r.pending_reply(r.issue(i_number(n))?).unwrap_or_default();
    start_session(&r, n, &reply)
}

/// What a session of a run gets instead of a permission prompt.
const DECLINED: &str = "s10x declined this permission request, because no person answers permission prompts in the sessions of a run. Do this step in another way that needs no permission. To delete a file or a directory, run rm as its own Bash command with the full literal path, so that Claude Code can check the command: do not put rm inside bash -c, sh -c, a loop or a script file, and use no variable or wildcard in the path. When no other way exists, post an exception card with the s10x:post skill.";

/// The issue of the session that runs this hook, and the open run; None in a session without an issue or when no run is open.
fn of_session() -> R<Option<(u64, Run)>> {
    let Some((dir, n)) = crate::session::current() else {
        return Ok(None);
    };
    let Ok(n) = n.parse() else {
        return Ok(None);
    };
    Ok(Run::read(&dir)?.map(|r| (n, r)))
}

/// `s10x _permission`, the PermissionRequest hook: declines the request in the orchestrator session and in each session of an issue on the list of an open run.
/// A session that a person started asks that person again once its issue is closed.
/// Prints nothing in other sessions, or when the run cannot be read, so Claude Code asks as before.
pub fn permission() -> R<()> {
    let Some((n, r)) = of_session()? else {
        return Ok(());
    };
    let given_back = r.issue(n).is_ok_and(|i| !i.open)
        && crate::session::own_pid().is_some_and(|pid| crate::session::by_hand(&pid));
    if r.n == n || (r.list().contains(&n) && !given_back) {
        let decision = serde_json::json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "deny", "message": DECLINED, "interrupt": false },
        }});
        println!("{decision}");
    }
    Ok(())
}

/// The extension of the state file that records when a session of an issue stopped although the Stop hook had asked it to go on.
pub(crate) const IDLE: &str = "idle";

/// The part of `s10x _stop`, the Stop hook, for the latest session of an open run's orchestrator or of an issue on its list.
/// It asks the orchestrator once to go on when no `s10x _run wait` runs.
/// It asks the session of an issue once to go on when the turn ended while the issue is open and no card waits, unless the session `pauses` for background work or a scheduled prompt. With `again`, after the hook already asked, it records the stop for `s10x _run wait` instead.
/// Prints nothing in other sessions, or when the run cannot be read.
pub fn turn_ended(again: bool, pauses: bool) -> R<()> {
    let Some((n, r)) = of_session()? else {
        return Ok(());
    };
    let orchestrator = n == r.n;
    let skill = if orchestrator { "run" } else { "next" };
    // A Claude Code that the session started inherits its variables, so only the pid tells them apart.
    let latest = crate::session::sessions_of(&r.dir, &n.to_string(), skill).pop();
    let Some((pid, ..)) = latest.filter(|s| crate::session::own_pid().as_ref() == Some(&s.0))
    else {
        return Ok(());
    };
    if orchestrator {
        // Other background work does not report what needs the orchestrator, so `pauses` does not count.
        if !again && wait_lock(&r.dir, &pid)?.try_lock().is_ok() {
            block("The run is open and no s10x _run wait runs, so nothing wakes you. Run s10x _run wait in the background. When the run is over, end it as the s10x:run skill says.");
        }
        return Ok(());
    }
    let Ok(i) = r.issue(n) else {
        return Ok(());
    };
    let rests = matches!(
        r.state(n),
        State::Shipped | State::Closed | State::Waiting(_) | State::Judge(_)
    );
    if rests || pauses {
        return Ok(());
    }
    if again {
        return crate::util::write_file(
            &crate::session::state_file(&r.dir, &n.to_string(), IDLE),
            "",
        );
    }
    let reply = r.pending_reply(i).map_or(String::new(), |reply| {
        format!(
            " The recorded reply to its card, which no session has carried out yet, is `{reply}`."
        )
    });
    block(&format!("Issue #{n} is still open. No card waits for a reply and no other session took over.{reply} Go on with the work on #{n} from where you stopped. When you cannot go on without the requester, post an exception card with the s10x:post skill."));
    Ok(())
}

/// Prints the answer of a Stop hook that makes Claude Code go on for `reason`.
fn block(reason: &str) {
    println!(
        "{}",
        serde_json::json!({ "decision": "block", "reason": reason })
    );
}

/// `s10x _limited`, the StopFailure hook for `rate_limit`: records that the session of the issue stopped at a rate limit.
pub fn limited() -> R<()> {
    let (dir, n) = crate::session::current().ok_or("this session works on no issue")?;
    crate::util::issue_number(&n)?;
    crate::util::write_file(&crate::session::state_file(&dir, &n, "limited"), "")
}

/// `s10x _run reply <n> <grounds file> <reply>`: records on the issue that the orchestrator replies and why, then replies as `s10x next` does.
pub fn reply(n: &str, file: &str, reply: &str) -> R<()> {
    let r = Run::mine(&main_dir()?)?;
    if r.stopped {
        return Err(format!(
            "run #{} is stopping, so the orchestrator replies to no card",
            r.n
        ));
    }
    let c = waiting_card(&r, n)?;
    if !r.covers(c.kind) {
        return Err(format!(
            "the authorization of run #{} does not cover {} cards",
            r.n, c.kind
        ));
    }
    let approves = c.kind == "gate" && reply.trim().eq_ignore_ascii_case("approve");
    match &c.handled {
        Handled::Left => {
            return Err(format!(
                "the orchestrator left the card of #{n} for the requester"
            ))
        }
        Handled::Replied {
            by_orchestrator: false,
            ..
        } => return Err(format!("the requester already replied to the card of #{n}")),
        // Once any reply follows the record, the card has its reply, whoever sent it.
        Handled::Replied { .. } => return Err(format!("the card of #{n} already has a reply")),
        // An interrupted reply is sent again without a second record.
        Handled::Interrupted(r) if r.as_str() != reply => {
            return Err(format!(
                "#{n} records the reply `{r}` to this card: send that reply again"
            ))
        }
        Handled::Interrupted(_) => {
            println!("#{n} already records a reply to this card");
            if approves {
                r.merge_order(i_number(n))?;
            }
        }
        Handled::No => {
            let text = format!(
                "The orchestrator of run #{} replied `{reply}` to the {} card {}.\n\nGrounds: {}",
                r.n,
                c.kind,
                c.url,
                read_text(file)?
            );
            if approves {
                r.merge_order(i_number(n))?;
            }
            r.post(
                i_number(n),
                &text,
                &format!("run={} reply card={}", r.n, c.id),
            )?;
        }
    }
    start_session(&r, n, reply)
}

/// The latest card of issue `n`, which must be on the list and wait for a reply.
fn waiting_card(r: &Run, n: &str) -> R<Card> {
    let i = r.issue(i_number(n))?;
    let card = Some(i)
        .filter(|i| i.has("needs:human"))
        .and_then(|i| r.card(i));
    card.ok_or(format!("#{n} has no card that waits for a reply"))
}

/// `s10x _run leave <n> <grounds file>`: records on the issue that the orchestrator leaves its card for the requester.
pub fn leave(n: &str, file: &str) -> R<()> {
    let r = Run::mine(&main_dir()?)?;
    let c = waiting_card(&r, n)?;
    // An interrupted reply can still be left, and the leave record then wins.
    if !matches!(c.handled, Handled::No | Handled::Interrupted(_)) {
        return Err(format!("#{n} already records what happened to this card"));
    }
    let text = format!(
        "The orchestrator of run #{} left the {} card {} for the requester.\n\nGrounds: {}",
        r.n,
        c.kind,
        c.url,
        read_text(file)?
    );
    r.post(
        i_number(n),
        &text,
        &format!("run={} leave card={}", r.n, c.id),
    )
}

fn i_number(n: &str) -> u64 {
    n.parse().unwrap_or_default()
}

/// `s10x _run stepped-in <n> <note file>`: records on the issue what the orchestrator did about its lack of progress.
pub fn stepped_in(n: &str, file: &str) -> R<()> {
    let r = Run::mine(&main_dir()?)?;
    let n = r.issue(i_number(n))?.n;
    let text = format!(
        "The orchestrator of run #{} stepped in.\n\n{}",
        r.n,
        read_text(file)?
    );
    r.post(n, &text, &format!("run={} stepped-in", r.n))
}

/// `s10x _run rule <name> [file]`: writes the file as a standing rule of the run, or without a file removes that rule.
pub fn rule(name: &str, file: Option<&str>) -> R<()> {
    let dir = main_dir()?;
    let r = Run::mine(&dir)?;
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(ok) {
        return Err(format!(
            "the rule name must use only lowercase letters, digits and hyphens: {name}"
        ));
    }
    let path = format!(".s10x/rules/run-{}-{name}.md", r.n);
    match file {
        Some(file) => {
            let text = fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
            crate::worktree::ensure_excluded(&dir)?;
            crate::util::write_file(&dir.join(&path), &text)?;
            println!("wrote the rule {path}");
        }
        None => {
            fs::remove_file(dir.join(&path)).map_err(|e| format!("cannot remove {path}: {e}"))?;
            println!("removed the rule {path}");
        }
    }
    Ok(())
}

/// `s10x _run blockers <file>`: replaces the shared blockers on the board; an empty file clears them.
pub fn blockers(file: &str) -> R<()> {
    let r = Run::mine(&main_dir()?)?;
    match read_text(file)?.as_str() {
        "" => r.post(r.n, "No shared blocker is left.", "blockers=none"),
        text => r.post(r.n, text, "blockers"),
    }
}

/// `s10x _run end [file]`: ends the run, with the problems left unfixed in the file added to the summary.
pub fn end(file: Option<&str>) -> R<()> {
    let left = file.map(read_text).transpose()?;
    Run::mine(&main_dir()?)?.end(left.as_deref())
}

#[cfg(test)]
mod tests {
    use super::{authorization, epoch, mark};

    #[test]
    fn reads_github_times() {
        assert_eq!(epoch("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch("2000-03-01T00:00:00Z"), Some(951868800));
        assert_eq!(epoch("2026-12-13T01:02:03Z"), Some(1797123723));
        assert_eq!(epoch(""), None);
    }

    #[test]
    fn reads_a_marker_only_at_the_start_of_a_line() {
        assert_eq!(
            mark("text\n<!-- s10x-run run=4 reply card=7 -->"),
            Some(vec!["run=4", "reply", "card=7"])
        );
        assert_eq!(mark("quoted: <!-- s10x-run stop -->"), None);
    }

    #[test]
    fn the_authorization_lists_each_kind_once_in_a_fixed_order() {
        let file = std::env::temp_dir().join(format!("s10x-auth-{}.toml", std::process::id()));
        let read = |text: &str| {
            std::fs::write(&file, text).unwrap();
            authorization(file.to_str().unwrap())
        };
        let both = read("reply = [\"exception\", \"gate\", \"gate\"]\nfix = \" Restart it. \"\n");
        assert_eq!(
            both,
            Ok((
                vec!["gate".to_string(), "exception".to_string()],
                "Restart it.".to_string()
            ))
        );
        assert_eq!(read(""), Ok((vec![], String::new())));
        assert!(read("reply = \"gate\"").is_err());
        assert!(read("merge = true").is_err());
        std::fs::remove_file(&file).unwrap();
    }
}
