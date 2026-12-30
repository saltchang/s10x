//! `s10x inbox [--push]`: list, read-only, the started issues of every repo in the repo list.
//! `--push` also sends the items newly waiting for you to the profile's Discord or Slack webhook.
use crate::{
    github::origin,
    profile::profile,
    repo::{repo_config, repo_list_text},
    util::{now, run, R},
};
use std::{
    collections::HashMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

// shortcut: reads the first 100 open issues, and 100 comments and label events of each; add paging when a repo outgrows that.
const QUERY: &str = r#"query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    issues(states: OPEN, first: 100, orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes {
        number title url
        labels(first: 50) { nodes { name } }
        comments(first: 100) { nodes { author { login } updatedAt body } }
        timelineItems(itemTypes: LABELED_EVENT, last: 100) {
          nodes { ... on LabeledEvent { createdAt label { name } } }
        }
      }
    }
    refs(refPrefix: "refs/heads/s10x/", first: 100) {
      nodes { name target { ... on Commit { committedDate } } }
    }
  }
}"#;

/// One line per issue (I), status comment (C), triage comment (T), label event (L) and issue branch (B); times in epoch seconds.
/// A status comment starts with the marker that `skills/post/SKILL.md` defines, and a triage comment with `triage::MARKER`.
const JQ: &str = r#".data.repository as $r
| ($r.issues.nodes[] | . as $i
  | (["I", .number, .url, ([.labels.nodes[].name] | join(",")), .title] | @tsv),
    (.comments.nodes[] | select(.body | startswith("<!-- s10x-status"))
      | ["C", $i.number, (.author.login // ""), (.updatedAt | fromdateiso8601), .body] | @tsv),
    (.comments.nodes[] | select(.body | startswith("<!-- s10x-triage"))
      | ["T", $i.number, (.author.login // ""), (.updatedAt | fromdateiso8601), .body] | @tsv),
    (.timelineItems.nodes[] | ["L", $i.number, .label.name, (.createdAt | fromdateiso8601)] | @tsv)),
  ($r.refs.nodes[] | ["B", .name, (.target.committedDate | fromdateiso8601)] | @tsv)"#;

/// The reasons an issue waits for you because of a card or its status comment.
const CARD: &str = "card waits for your reply";
const STATUS: &str = "status comment";

struct Item {
    slug: String,
    n: u64,
    title: String,
    url: String,
    stage: String,
    /// The status comment without its marker line.
    status: Option<String>,
    /// Why the issue waits for you, and since when.
    waiting: Option<(String, u64)>,
    /// The command that attaches to the issue's running session on this machine.
    attach: Option<String>,
}

pub fn inbox(push: bool) -> R<()> {
    let now = now()?.as_secs();
    let profile = profile()?.unwrap_or_default();
    let hours = profile
        .get("stale_hours")
        .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
        .unwrap_or(2.0);
    // As in `s10x next`, only a session a launcher started can be attached to.
    let text = |k| profile.get(k).and_then(|v| v.as_str());
    let attach = text("launcher").and(text("attach"));
    let (mut items, mut unread) = (Vec::new(), 0);
    let list = repo_list_text();
    for dir in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match read_repo(Path::new(dir), now, (hours * 3600.0) as u64, attach) {
            Ok(i) => items.extend(i),
            Err(e) => {
                unread += 1;
                eprintln!("cannot read {dir}: {e}");
            }
        }
    }
    let (mut waiting, doing): (Vec<&Item>, Vec<&Item>) =
        items.iter().partition(|i| i.waiting.is_some());
    waiting.sort_by_key(|i| i.waiting.as_ref().map(|w| w.1));

    println!("Waiting for you ({})", waiting.len());
    for i in &waiting {
        println!("  {}\n    {}", line(i, now), i.url);
        i.attach.iter().for_each(|a| println!("    {a}"));
    }
    println!("In progress ({})", doing.len());
    for i in &doing {
        println!("  {} #{} {}", i.slug, i.n, i.title);
        match &i.status {
            Some(s) => s.lines().for_each(|l| println!("    {l}")),
            None => println!("    [{}]", i.stage),
        }
        i.attach.iter().for_each(|a| println!("    {a}"));
    }

    if push {
        send_new(&profile, &waiting, now)?;
    }
    if unread > 0 {
        return Err(format!("cannot read {unread} repos"));
    }
    Ok(())
}

/// A waiting item on one line, without its link.
fn line(i: &Item, now: u64) -> String {
    let (reason, since) = i.waiting.clone().unwrap_or_default();
    let minutes = now.saturating_sub(since) / 60;
    let waited = match minutes {
        0..60 => format!("{minutes} min"),
        60..2880 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    };
    format!(
        "{} #{} {} | {} | {reason} | waited {waited}",
        i.slug, i.n, i.title, i.stage
    )
}

/// Undoes jq's `@tsv` escaping, and drops control characters so issue text cannot drive the terminal.
pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(match (c == '\\').then(|| chars.next()).flatten() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some(other) => other,
            None => c,
        });
    }
    out.retain(|c| c == '\n' || !c.is_control());
    out
}

/// The started issues of the repo in `dir`; `stale` is in seconds, and `attach` is the profile's template.
fn read_repo(dir: &Path, now: u64, stale: u64, attach: Option<&str>) -> R<Vec<Item>> {
    if !dir.is_dir() {
        return Err("the directory does not exist".into());
    }
    let (host, slug) = origin(dir)?;
    let (owner, name) = slug.split_once('/').unwrap_or_default();
    let config = repo_config(dir)?.unwrap_or_default();
    let approvers = crate::repo::approvers(&config).unwrap_or(vec![owner]);
    let out = run(
        dir,
        "gh",
        &[
            "api",
            "graphql",
            "--hostname",
            &host,
            "-f",
            &format!("owner={owner}"),
            "-f",
            &format!("name={name}"),
            "-f",
            &format!("query={QUERY}"),
            "--jq",
            JQ,
        ],
    )?;

    let mut issues = Vec::new();
    let mut status: HashMap<u64, (u64, String)> = HashMap::new();
    let mut triage: HashMap<u64, (u64, String)> = HashMap::new();
    let mut labeled: Vec<(u64, String, u64)> = Vec::new();
    let mut branch: HashMap<u64, u64> = HashMap::new();
    for l in out.lines() {
        let f: Vec<String> = l.split('\t').map(unescape).collect();
        let num = |i: usize| f.get(i).and_then(|s| s.parse::<u64>().ok());
        match (f[0].as_str(), f.len()) {
            ("I", 5) => {
                issues.extend(num(1).map(|n| (n, f[2].clone(), f[3].clone(), f[4].clone())))
            }
            (kind @ ("C" | "T"), 5) => {
                // Only an approver's comment counts, so nobody else can fake one on a public repo.
                if let (Some(n), Some(at)) = (num(1), num(3)) {
                    let ours = approvers.iter().any(|a| a.eq_ignore_ascii_case(&f[2]));
                    let map = if kind == "C" {
                        &mut status
                    } else {
                        &mut triage
                    };
                    if ours && map.get(&n).is_none_or(|s| s.0 < at) {
                        map.insert(n, (at, f[4].clone()));
                    }
                }
            }
            ("L", 4) => labeled.extend(num(1).zip(num(3)).map(|(n, at)| (n, f[2].clone(), at))),
            ("B", 3) => branch.extend(num(1).zip(num(2))),
            _ => {}
        }
    }

    let mut items = Vec::new();
    for (n, url, labels, title) in issues {
        let labels: Vec<&str> = labels.split(',').collect();
        let stage = labels.iter().find_map(|l| l.strip_prefix("stage:"));
        let comment = status.get(&n);
        if labels.contains(&crate::run::LABEL) {
            if let Some(since) = orchestrator_ended(dir, n) {
                items.push(Item {
                    slug: slug.clone(),
                    n,
                    title,
                    url,
                    stage: "run".into(),
                    status: None,
                    waiting: Some((ORCHESTRATOR_ENDED.into(), since)),
                    attach: None,
                });
            }
            continue;
        }
        if stage.is_none() && comment.is_none() {
            // A judgement that the issue cannot start waits for you, unless the issue is on hold.
            let judged = triage.get(&n).filter(|_| !labels.contains(&"s10x-hold"));
            if let Some((at, body)) =
                judged.filter(|t| crate::triage::mark(&t.1).is_some_and(|m| m.verdict != "ready"))
            {
                let reason = body.lines().nth(1).unwrap_or_default().to_string();
                items.push(Item {
                    slug: slug.clone(),
                    n,
                    title,
                    url,
                    stage: "not started".into(),
                    status: None,
                    waiting: Some((reason, *at)),
                    attach: None,
                });
            }
            continue;
        }
        let last_label = |want: &dyn Fn(&str) -> bool| {
            let times = labeled.iter().filter(|l| l.0 == n && want(&l.1));
            times.map(|l| l.2).max()
        };
        let needs_you = comment.is_some_and(|(_, body)| {
            body.lines()
                .next()
                .is_some_and(|l| l.contains("needs_you=true"))
        });
        let waiting = if labels.contains(&"needs:human") {
            let since = last_label(&|l| l == "needs:human").unwrap_or(now);
            Some((CARD.to_string(), since))
        } else if needs_you {
            comment.map(|c| (STATUS.to_string(), c.0))
        } else {
            let active = branch.get(&n).copied().max(comment.map(|c| c.0));
            active
                .or_else(|| last_label(&|l| l.starts_with("stage:")))
                .filter(|at| now.saturating_sub(*at) > stale)
                .map(|at| ("stuck".to_string(), at))
        };
        items.push(Item {
            slug: slug.clone(),
            n,
            title,
            url,
            // Build runs an issue with no stage label.
            stage: stage.unwrap_or("building").to_string(),
            status: comment.map(|(_, body)| {
                let rest: Vec<&str> = body.lines().skip(1).collect();
                rest.join("\n")
            }),
            waiting,
            // Only the latest record counts, as in `s10x next`.
            attach: attach.and_then(|t| {
                let (pid, session, alive) = crate::session::sessions(dir, &n.to_string()).pop()?;
                (alive && !crate::session::by_hand(&pid)).then(|| t.replace("{session}", &session))
            }),
        });
    }
    Ok(items)
}

const ORCHESTRATOR_ENDED: &str = "the orchestrator session ended while the run is open";

/// When the latest orchestrator session of run <n> on this machine has ended, the time its session file last changed.
/// shortcut: that is when the session started, since the end leaves no trace; it keeps the push key the same for one session, so each ended session is pushed once.
fn orchestrator_ended(dir: &Path, n: u64) -> Option<u64> {
    let n = n.to_string();
    let (_, _, alive) = crate::session::sessions_of(dir, &n, "run").pop()?;
    if alive {
        return None;
    }
    let changed = fs::metadata(crate::session::state_file(dir, &n, "session"))
        .and_then(|m| m.modified())
        .ok()?;
    Some(
        changed
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs(),
    )
}

/// The open, started issues of the repo in `dir`: number, stage, and whether it waits for your reply to a card or its status comment says it needs you.
pub fn started(dir: &Path) -> R<Vec<(u64, String, bool)>> {
    let items = read_repo(dir, now()?.as_secs(), u64::MAX, None)?;
    Ok(items
        .into_iter()
        .map(|i| {
            let waits = i.waiting.is_some_and(|w| w.0 == CARD || w.0 == STATUS);
            (i.n, i.stage, waits)
        })
        .collect())
}

/// The file the profile's `push_webhook_file` names, or None when it is not set.
pub fn webhook_file(profile: &toml::Table) -> Option<PathBuf> {
    let path = profile.get("push_webhook_file")?.as_str()?;
    Some(match (path.strip_prefix("~/"), env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    })
}

/// The webhook URL in `file` and its service name. Errors never contain the URL.
pub fn webhook(file: &Path) -> R<(String, &'static str)> {
    let text = fs::read_to_string(file)
        .map_err(|e| format!("cannot read the webhook file {}: {e}", file.display()))?;
    let url = text.trim();
    let service = if ["https://discord.com/", "https://discordapp.com/"]
        .iter()
        .any(|p| {
            url.strip_prefix(p)
                .is_some_and(|r| r.starts_with("api/webhooks/"))
        }) {
        "Discord"
    } else if url.starts_with("https://hooks.slack.com/services/") {
        "Slack"
    } else {
        return Err("the URL in the webhook file is not a Discord or Slack webhook".into());
    };
    // The URL goes into a quoted curl config value.
    if !url
        .chars()
        .all(|c| c.is_ascii_graphic() && c != '"' && c != '\\')
    {
        return Err("the URL in the webhook file has characters that are not allowed".into());
    }
    Ok((url.to_string(), service))
}

/// Requests `url` with curl, posting `body` as JSON when there is one; returns the HTTP status.
/// The URL goes through stdin, so no other process sees it, and curl's own messages are dropped.
pub fn request(url: &str, body: Option<&str>) -> R<u16> {
    let mut config = format!("url = \"{url}\"\n");
    if let Some(body) = body {
        let body = body.replace('\\', "\\\\").replace('"', "\\\"");
        config += &format!("header = \"Content-Type: application/json\"\ndata = \"{body}\"\n");
    }
    let mut child = Command::new("curl")
        .args(["-s", "-o", "/dev/null", "-w", "%{http_code}"])
        .args(["--max-time", "20", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    let wrote = child.stdin.take().unwrap().write_all(config.as_bytes());
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if wrote.is_err() || !o.status.success() {
        let code = o.status.code().map_or("?".into(), |c| c.to_string());
        return Err(format!("the connection failed (curl exit code {code})"));
    }
    String::from_utf8_lossy(&o.stdout)
        .trim()
        .parse()
        .map_err(|_| "cannot read the HTTP status".to_string())
}

pub fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Where this machine records the items already pushed, one per line.
fn pushed_file() -> R<PathBuf> {
    let base = match env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&env::var_os("HOME").ok_or("HOME is not set")?).join(".local/state"),
    };
    Ok(base.join("s10x/pushed"))
}

/// Sends the waiting items not pushed before as one message, then records them.
fn send_new(profile: &toml::Table, waiting: &[&Item], now: u64) -> R<()> {
    let file = webhook_file(profile)
        .ok_or("push notifications are not set: set push_webhook_file in the profile to the file that holds the webhook URL")?;
    let (url, service) = webhook(&file)?;
    let record = pushed_file()?;
    let pushed = fs::read_to_string(&record).unwrap_or_default();
    // A reposted card or a new stall has a new start time, so it is a new item.
    let key = |i: &Item| {
        format!(
            "{}#{}@{}",
            i.slug,
            i.n,
            i.waiting.as_ref().map_or(0, |w| w.1)
        )
    };
    let new: Vec<&&Item> = waiting
        .iter()
        .filter(|i| !pushed.lines().any(|l| l == key(i)))
        .collect();
    if new.is_empty() {
        return Ok(());
    }

    let mut text = format!("s10x: {} items wait for you", new.len());
    let mut listed = 0;
    for i in &new {
        // Discord refuses a message over 2000 characters; the items left out go in the next push.
        if text.chars().count() > 1500 {
            text += &format!("\n…and {} more", new.len() - listed);
            break;
        }
        text += &format!("\n• {}\n  {}", line(i, now), i.url);
        if let Some(a) = &i.attach {
            text += &format!("\n  {a}");
        }
        listed += 1;
    }
    let body = if service == "Discord" {
        format!(
            r#"{{"content":{},"allowed_mentions":{{"parse":[]}}}}"#,
            json_string(&text)
        )
    } else {
        // Slack reads `<!everyone>` as a mention; escaped, it is plain text.
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(r#"{{"text":{}}}"#, json_string(&text))
    };
    let code = request(&url, Some(&body)).map_err(|e| format!("the push failed: {service} {e}"))?;
    if !(200..300).contains(&code) {
        return Err(format!("the push failed: {service} answered HTTP {code}"));
    }

    // shortcut: the record only grows, about 40 bytes an item; prune it if it ever gets large.
    let mut lines = pushed;
    if !lines.is_empty() && !lines.ends_with('\n') {
        lines.push('\n');
    }
    for i in &new[..listed] {
        lines += &format!("{}\n", key(i));
    }
    crate::util::write_file(&record, &lines)
}
