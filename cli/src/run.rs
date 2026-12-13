//! `s10x run [--authorization <file>] <n>...`: start a run of the listed issues, with a board and an orchestrator session.
//! `s10x run`: start a new orchestrator session for the open run. `s10x run --stop`: stop the run.
//! `s10x board [--wait <n>]`: print the run, or hold issue <n> while the board stops it.
//! `s10x _run ...`: the orchestrator's commands.
//!
//! The board is one GitHub issue with the label `s10x-run`. Its body holds the list and the authorization and never changes.
//! Every later fact is a comment with a `<!-- s10x-run ... -->` marker, on the board or on a listed issue.
//! The state of each issue is computed on every read, from GitHub and from the session records of `s10x next` on this machine, so the run keeps no state of its own.
use crate::{
    issue_ops::{self, Repo},
    run, triage, R,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

/// The label of a board.
pub(crate) const LABEL: &str = "s10x-run";
const MARKER: &str = "<!-- s10x-run ";
const FIX_HEADING: &str = "## Fixes the orchestrator may make";
/// The kinds of card s10x has, which `reply` in the authorization may list.
const KINDS: [&str; 2] = ["gate", "exception"];
const INTERVAL: Duration = Duration::from_secs(60);

const COMMENT: &str = "databaseId url author { login } body createdAt updatedAt userContentEdits(first: 100) { nodes { editor { login } } }";

// shortcut: reads the latest 100 comments of each listed issue, so comments of other accounts can push a card out, which leaves the issue waiting for the requester; page them when that happens in real use.
fn comments() -> String {
    format!("comments(last: 100) {{ nodes {{ {COMMENT} }} }}")
}

/// Pages every comment of the board, so comments of other accounts cannot push a record such as the stop out of the read.
fn board_query() -> String {
    format!(
        "query RunBoard($owner: String!, $name: String!, $number: Int!, $endCursor: String) {{ repository(owner: $owner, name: $name) {{ issue(number: $number) {{ number url author {{ login }} body userContentEdits(first: 100) {{ nodes {{ editor {{ login }} }} }} comments(first: 100, after: $endCursor) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ {COMMENT} }} }} }} }} }}"
    )
}

/// One alias per listed issue, and one per issue branch, whose latest commit counts as progress.
fn issues_query(list: &[u64]) -> String {
    let mut q = "query RunIssues($owner: String!, $name: String!) { repository(owner: $owner, name: $name) {".to_string();
    for n in list {
        q += &format!(
            " i{n}: issue(number: {n}) {{ number title url state author {{ login }} labels(first: 50) {{ nodes {{ name }} }} blockedBy(first: 20) {{ nodes {{ number state }} }} {} timelineItems(itemTypes: LABELED_EVENT, last: 20) {{ nodes {{ ... on LabeledEvent {{ createdAt label {{ name }} }} }} }} }} b{n}: ref(qualifiedName: \"refs/heads/s10x/{n}\") {{ target {{ ... on Commit {{ committedDate }} }} }}",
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
    notes: Vec<Note>,
    /// The latest stage label, approver comment, commit on the issue branch, or session start or wait at the board on this machine.
    progress: Option<i64>,
    /// Whether this machine records a session for the issue, which can run before the issue has a stage label.
    started: bool,
}

impl Issue {
    fn has(&self, label: &str) -> bool {
        self.labels.iter().any(|l| l == label)
    }
}

fn issue(v: &Value, branch: &Value, repo: &Repo) -> Option<Issue> {
    let approved = repo.approves(&s(&v["author"]["login"]));
    let notes = notes(v, repo);
    let labeled = nodes(&v["timelineItems"])
        .iter()
        .filter(|e| s(&e["label"]["name"]).starts_with("stage:"))
        .filter_map(|e| epoch(&s(&e["createdAt"])));
    let progress = labeled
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
        notes,
        progress,
        started: false,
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
    /// Replied to; true when the orchestrator recorded the reply.
    Replied(bool),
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
    /// Whether the run does nothing more for the issue.
    fn done(&self) -> bool {
        matches!(
            self,
            State::Shipped | State::Closed | State::CannotStart(_) | State::Waiting(_)
        )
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
    list: Vec<u64>,
    /// The kinds of card the authorization lets the orchestrator reply to.
    reply: Vec<String>,
    /// The fixes the authorization lets the orchestrator make.
    fix: String,
    /// Whether an approver edited the board body, which stops the run.
    edited: bool,
    stopped: bool,
    ended: bool,
    order: Vec<u64>,
    blockers: String,
    issues: Vec<Issue>,
    now: i64,
    /// How long an issue in progress may go without progress, in minutes.
    stall: i64,
}

/// The body of a new board: the marker, then the same facts for a reader.
fn body(list: &[u64], reply: &[String], fix: &str) -> String {
    let mut b = format!(
        "{MARKER}issues={} reply={} -->\nThis issue is the board of an s10x run. `s10x board` prints the state of the run.\n\n- Issues: {}\n- The orchestrator may reply to: {}\n",
        join(list),
        reply.join(","),
        refs(list),
        cards(reply)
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

/// The open run's board number, or None when the repo has no open run.
fn find(dir: &Path, repo: &Repo) -> R<Option<u64>> {
    let out = run(
        dir,
        "gh",
        &[
            "issue",
            "list",
            "--label",
            LABEL,
            "--state",
            "open",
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
        .min())
}

fn read_issues(dir: &Path, repo: &Repo, list: &[u64]) -> R<Vec<Issue>> {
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
        let Some(n) = find(dir, &repo)? else {
            return Ok(None);
        };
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
        if !written_by_approvers(b, &repo) {
            return Err(format!(
                "an account that is not an approver wrote or edited the board #{n}: close it and start the run again"
            ));
        }
        // An edit could widen the authorization after the run started, so an edited board stops the run with no authorization.
        let edited = !nodes(&b["userContentEdits"]).is_empty();
        let text = s(&b["body"]);
        let words = mark(text.lines().next().unwrap_or_default())
            .ok_or(format!("the board #{n} has no s10x-run marker"))?;
        let get = |k: &str| {
            let v = words.iter().find_map(|w| w.strip_prefix(k));
            v.unwrap_or_default().split(',').filter(|x| !x.is_empty())
        };
        let list: Vec<u64> = get("issues=").filter_map(|x| x.parse().ok()).collect();
        let mut r = Run {
            dir: dir.to_path_buf(),
            n,
            url: s(&b["url"]),
            reply: get("reply=")
                .filter(|_| !edited)
                .map(String::from)
                .collect(),
            fix: text
                .split_once(FIX_HEADING)
                .filter(|_| !edited)
                .map(|(_, fix)| issue_ops::clean(fix).trim().to_string())
                .unwrap_or_default(),
            edited,
            stopped: edited,
            ended: false,
            order: Vec::new(),
            blockers: String::new(),
            issues: read_issues(dir, &repo, &list)?,
            list,
            now: crate::now()?.as_secs() as i64,
            stall: crate::profile()?
                .and_then(|p| p.get("stall_minutes")?.as_integer())
                .unwrap_or(60),
        };
        for i in &mut r.issues {
            let file = crate::state_file(dir, &i.n.to_string(), "session");
            let at = fs::metadata(&file).and_then(|m| m.modified()).ok();
            let at = at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            i.started = !crate::sessions(dir, &i.n.to_string()).is_empty();
            i.progress = i.progress.max(at.map(|t| t.as_secs() as i64));
        }
        for c in notes(b, &repo) {
            match mark(&c.body).unwrap_or_default().first().copied() {
                Some("stop") => r.stopped = true,
                Some("end") => r.ended = true,
                Some("blockers") => r.blockers = issue_ops::clean(&c.body).trim().to_string(),
                Some("blockers=none") => r.blockers.clear(),
                Some(w) if w.starts_with("order=") => {
                    r.order = w[6..].split(',').filter_map(|x| x.parse().ok()).collect()
                }
                _ => {}
            }
        }
        Ok(Some(r))
    }

    /// The open run, for a command that writes: fails without a run, or when gh's account is not an approver.
    fn open(dir: &Path) -> R<Run> {
        let r = Run::read(dir)?.ok_or("no run is open")?;
        approver(dir)?;
        Ok(r)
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
        let replied = later.iter().any(|c| c.body.contains(issue_ops::REPLY));
        // Only the exception card template starts with 🔴.
        let kind = KINDS[c.body.trim_start().starts_with('🔴') as usize];
        let handled = match (record("leave"), record("reply"), replied) {
            (Some(_), _, _) => Handled::Left,
            (_, Some(_), true) => Handled::Replied(true),
            (_, Some(r), false) => Handled::Interrupted(recorded_reply(&r.body, kind, &c.url)),
            (_, None, true) => Handled::Replied(false),
            (_, None, false) => Handled::No,
        };
        Some(Card {
            kind,
            url: c.url.clone(),
            id: c.id,
            handled,
        })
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
                Handled::Replied(by_orchestrator) => replied = Some(by_orchestrator),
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
            stage: ["building", "shipping"][i.has("stage:shipping") as usize],
            replied: replied == Some(true),
        };
        if replied.is_some() || i.labels.iter().any(|l| l.starts_with("stage:")) {
            return working;
        }
        path.push(n);
        for b in i.blockers.iter().filter(|b| b.1).map(|b| b.0) {
            let cannot = |why: &str| State::CannotStart(format!("#{b} blocks it and {why}"));
            if !self.list.contains(&b) {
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

    /// Whether every issue on the list is done.
    fn over(&self) -> bool {
        self.list.iter().all(|n| self.state(*n).done())
    }

    /// What the orchestrator must act on: cards within the authorization, and issues without progress.
    fn needs(&self) -> Vec<String> {
        if self.stopped {
            return Vec::new();
        }
        let mut v = Vec::new();
        for n in &self.list {
            match self.state(*n) {
                State::Judge(c) => v.push(match &c.handled {
                    Handled::Interrupted(r) => format!(
                        "#{n}: send again the recorded reply `{r}` to the {} card {}",
                        c.kind, c.url
                    ),
                    _ => format!("#{n}: judge the {} card {}", c.kind, c.url),
                }),
                // `s10x board --wait` counts as progress, so an issue that waits at the board is not reported.
                State::Working { .. } => {
                    let last = self.issue(*n).ok().and_then(|i| i.progress).unwrap_or(0);
                    let minutes = (self.now - last) / 60;
                    if minutes > self.stall {
                        v.push(format!("#{n}: no progress for {minutes} minutes"));
                    }
                }
                _ => {}
            }
        }
        v
    }

    /// The whole run as text; `needs` is what the orchestrator must act on.
    fn render(&self, needs: &[String]) -> String {
        let status = if self.stopped {
            "stopping"
        } else if self.over() {
            "done"
        } else {
            "running"
        };
        let mut out = format!("Run #{}: {status}\nBoard: {}\n", self.n, self.url);
        if self.edited {
            out += "The board body was edited after the run started, so the run stops and the authorization is void.\n";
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
        out += "Issues:\n";
        for n in &self.list {
            let title = self.issue(*n).map_or("", |i| &i.title);
            out += &format!("#{n} {title} | {}\n", self.state(*n).text());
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
        for (title, lines) in [
            ("Records of the orchestrator", &records[..]),
            ("Needs the orchestrator", needs),
        ] {
            if !lines.is_empty() {
                out += &format!("{title}:\n{}", indent(&lines.join("\n")));
            }
        }
        out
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
        // An earlier issue that waits for the requester holds no other issue, or the run could not end.
        let open = |b: &&u64| !self.state(**b).done();
        let b = before.filter(|_| self.order.contains(&n)).find(open)?;
        Some(format!(
            "#{b} is before #{n} in the merge order of run #{}",
            self.n
        ))
    }

    /// Starts the issues that can start, in list order, within the profile's `max_sessions`; returns the failures.
    fn start_issues(&self) -> R<Vec<String>> {
        let max = triage::max_sessions()?;
        let mut busy = triage::working()?;
        let mut failed = Vec::new();
        for n in &self.list {
            if !matches!(self.state(*n), State::NotStarted(None)) {
                continue;
            }
            let n = n.to_string();
            if busy >= max {
                break;
            }
            match crate::next(&n, "", false, None, None) {
                Ok(()) => busy += 1,
                Err(e) => failed.push(format!("#{n}: did not start: {e}")),
            }
        }
        Ok(failed)
    }

    /// Posts `text` with the marker `words` on issue `n`, after the secret scan.
    fn post(&self, n: u64, text: &str, words: &str) -> R<()> {
        let body = format!("{text}\n\n{MARKER}{words} -->\n");
        issue_ops::scan(&self.dir, &body)?;
        let url = issue_ops::comment(&self.dir, &n.to_string(), &body)?;
        println!("{url}");
        Ok(())
    }

    /// The orchestrator session that runs on this machine.
    fn orchestrator(&self) -> Option<String> {
        let (_, session, alive) =
            crate::sessions_of(&self.dir, &self.n.to_string(), "run").pop()?;
        alive.then_some(session)
    }

    /// Ends the run: posts the summary on the board, closes the board and removes the rules the run added.
    fn end(&self) -> R<()> {
        if !self.stopped && !self.over() {
            return Err(format!(
                "run #{} is not over: s10x board lists the issues that are not done",
                self.n
            ));
        }
        let summary = self.render(&[]);
        if !self.ended {
            self.post(self.n, &format!("```text\n{summary}```"), "end")?;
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
        fs::remove_file(crate::state_file(&self.dir, &n, "session")).ok();
        print!("{summary}");
        println!("run #{n} ended; its summary is on the board");
        Ok(())
    }
}

fn main_dir() -> R<PathBuf> {
    crate::main_dir(&crate::here()?)
}

/// Fails when the account gh is logged in as is not an approver.
fn approver(dir: &Path) -> R<Repo> {
    let repo = Repo::read(dir)?;
    let login = crate::gh_account(dir, &repo.host)?;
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
        .map_err(|e| format!("the authorization has a format error: {e}"))?;
    if let Some(k) = t.keys().find(|k| !["reply", "fix"].contains(&k.as_str())) {
        return Err(format!("the authorization has an unknown key: {k}"));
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

/// Starts the orchestrator session of run `n` in the main working tree.
fn launch(dir: &Path, repo: &Repo, n: u64) -> R<()> {
    crate::ensure_excluded(dir)?;
    let name = repo.slug.rsplit('/').next().unwrap_or_default();
    let n = n.to_string();
    let display = issue_ops::display(name, &n, "run");
    let prompt = format!("/s10x:run {n}");
    let s = crate::launch(dir, dir, &n, name, &display, &prompt, false)?;
    println!("started the orchestrator session: {}", s.session);
    if let Some(attach) = crate::attach_line(&s.session)? {
        println!("{attach}");
    }
    Ok(())
}

/// `s10x run`.
pub fn start(stop: bool, auth: Option<String>, issues: &[String]) -> R<()> {
    let dir = main_dir()?;
    if stop {
        let mut r = Run::open(&dir)?;
        if !r.stopped {
            r.post(r.n, "The requester stopped the run.", "stop")?;
            r.stopped = true;
        }
        return match r.orchestrator() {
            Some(session) => {
                print!("{}", r.render(&[]));
                println!("the orchestrator session {session} ends the run");
                Ok(())
            }
            None => r.end(),
        };
    }
    if !crate::init_record(&dir)?.exists() {
        return Err(crate::NOT_INIT.into());
    }
    let repo = approver(&dir)?;
    if crate::launcher()?.is_none() {
        return Err(format!(
            "the profile has no launcher, so the orchestrator session cannot start: {}",
            crate::PROFILE_DOCS
        ));
    }
    let open = Run::read(&dir)?;
    if issues.is_empty() {
        let r = open.ok_or("no run is open: start one with s10x run <issue>...")?;
        if let Some(session) = r.orchestrator() {
            return Err(format!(
                "run #{} already has a running orchestrator session: {session}",
                r.n
            ));
        }
        return launch(&dir, &repo, r.n);
    }
    if let Some(r) = open {
        return Err(format!(
            "run #{} is still open: stop it with s10x run --stop, or carry it on with s10x run",
            r.n
        ));
    }
    let mut list: Vec<u64> = Vec::new();
    for n in issues.iter().filter_map(|n| n.parse().ok()) {
        if !list.contains(&n) {
            list.push(n);
        }
    }
    let (reply, fix) = auth
        .as_deref()
        .map(authorization)
        .transpose()?
        .unwrap_or_default();
    // gh fails when a listed issue does not exist.
    read_issues(&dir, &repo, &list)?;
    let text = body(&list, &reply, &fix);
    issue_ops::scan(&dir, &text)?;
    triage::ensure_labels(&dir, &repo, &[LABEL])?;
    let title = format!("s10x run: {}", refs(&list));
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
    launch(&dir, &repo, n)
}

/// `s10x board [--wait <n>]`: prints the run; with `--wait`, returns once the board does not stop issue `n`, or fails after `minutes`.
pub fn board(wait: Option<&str>, minutes: u64) -> R<()> {
    let dir = main_dir()?;
    let Some(n) = wait.and_then(|n| n.parse().ok()) else {
        match Run::read(&dir)? {
            Some(r) => print!("{}", r.render(&r.needs())),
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
        let file = crate::state_file(&dir, &n.to_string(), "session");
        let now = std::time::SystemTime::now();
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

/// `s10x _run wait`: starts the issues that can start, then returns once the run is over or stopping, something needs the orchestrator, or `minutes` passed.
pub fn wait(minutes: u64) -> R<()> {
    let dir = main_dir()?;
    let end = Instant::now() + Duration::from_secs(minutes * 60);
    let mut first = true;
    loop {
        let r = if first {
            Run::open(&dir)?
        } else {
            Run::read(&dir)?.ok_or("no run is open")?
        };
        first = false;
        let over = r.stopped || r.over();
        let mut needs = Vec::new();
        if !over {
            needs = r.start_issues()?;
            needs.extend(r.needs());
        }
        let left = end.saturating_duration_since(Instant::now());
        if over || !needs.is_empty() || left.is_zero() {
            print!("{}", r.render(&needs));
            if over {
                println!("the run is over: end it with s10x _run end");
            } else if needs.is_empty() {
                println!("nothing needs the orchestrator after {minutes} minutes");
            }
            return Ok(());
        }
        sleep(INTERVAL.min(left));
    }
}

/// `s10x _run reply <n> <grounds file> <reply>`: records on the issue that the orchestrator replies and why, then replies as `s10x next` does.
pub fn reply(n: &str, file: &str, reply: &str) -> R<()> {
    let r = Run::open(&main_dir()?)?;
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
    match &c.handled {
        Handled::Left => {
            return Err(format!(
                "the orchestrator left the card of #{n} for the requester"
            ))
        }
        Handled::Replied(false) => {
            return Err(format!("the requester already replied to the card of #{n}"))
        }
        // Once any reply follows the record, the card has its reply, whoever sent it.
        Handled::Replied(true) => return Err(format!("the card of #{n} already has a reply")),
        // An interrupted reply is sent again without a second record.
        Handled::Interrupted(r) if r.as_str() != reply => {
            return Err(format!(
                "#{n} records the reply `{r}` to this card: send that reply again"
            ))
        }
        Handled::Interrupted(_) => println!("#{n} already records a reply to this card"),
        Handled::No => {
            let text = format!(
                "The orchestrator of run #{} replied `{reply}` to the {} card {}.\n\nGrounds: {}",
                r.n,
                c.kind,
                c.url,
                read_text(file)?
            );
            r.post(
                i_number(n),
                &text,
                &format!("run={} reply card={}", r.n, c.id),
            )?;
        }
    }
    crate::next(n, reply, false, None, None)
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
    let r = Run::open(&main_dir()?)?;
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
    let r = Run::open(&main_dir()?)?;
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
    let r = Run::open(&dir)?;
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
            crate::ensure_excluded(&dir)?;
            crate::write_file(&dir.join(&path), &text)?;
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
    let r = Run::open(&main_dir()?)?;
    match read_text(file)?.as_str() {
        "" => r.post(r.n, "No shared blocker is left.", "blockers=none"),
        text => r.post(r.n, text, "blockers"),
    }
}

/// `s10x _run order <n>...`: replaces the merge order on the board.
pub fn order(issues: &[String]) -> R<()> {
    let r = Run::open(&main_dir()?)?;
    let mut list = Vec::new();
    for n in issues {
        list.push(r.issue(i_number(n))?.n);
    }
    let text = format!("Merge order: {}", refs(&list));
    r.post(r.n, &text, &format!("order={}", join(&list)))
}

/// `s10x _run end`.
pub fn end() -> R<()> {
    Run::open(&main_dir()?)?.end()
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
