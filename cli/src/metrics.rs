//! `s10x metrics [--json]`: compute, read-only, the flow metrics of every issue of this repo from what GitHub already records.
use crate::{
    github::origin,
    inbox::json_string,
    info::tsv,
    repo::main_dir,
    util::{run, R},
};
use std::{collections::BTreeMap, env};

const STAGES: [&str; 3] = ["designing", "building", "shipping"];
/// The stage skills, in the order of `STAGES`; a card's marker names one of them.
const SKILLS: [&str; 3] = ["design", "build", "ship"];
const DEFECT_WINDOW: u64 = 14 * 86400;

pub struct Issue {
    pub n: u64,
    pub title: String,
    pub closed: Option<u64>,
    pub created: u64,
    pub author: String,
    pub labels: Vec<String>,
    /// Only kept for an issue whose title starts with `fix`, the only ones that can point back at another.
    pub body: String,
}

/// A stage or `needs:human` label added (`added`) or removed on issue `n`.
pub struct Event {
    pub n: u64,
    pub label: String,
    pub added: bool,
    pub at: u64,
}

/// A card by an approver, by the marker's `stage=`.
pub struct Card {
    pub n: u64,
    pub skill: String,
    pub exception: bool,
}

/// A PR merged into the default branch.
pub struct Pr {
    pub merged: u64,
    pub sha: String,
    pub body: String,
}

#[derive(Default)]
pub struct Data {
    pub issues: Vec<Issue>,
    pub events: Vec<Event>,
    pub cards: Vec<Card>,
    pub prs: Vec<Pr>,
    /// When a commit on the default branch was made, and the commit it reverts.
    pub reverts: Vec<(u64, String)>,
    /// When each run of the rollback workflow started.
    pub rollbacks: Vec<u64>,
    pub approvers: Vec<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Outcome {
    Done,
    NotStarted,
    Unfinished,
    InProgress,
}

impl Outcome {
    fn key(&self) -> &'static str {
        ["done", "not_started", "unfinished", "in_progress"][self.index()]
    }
    fn name(&self) -> &'static str {
        ["done", "not started", "unfinished", "in progress"][self.index()]
    }
    fn index(&self) -> usize {
        *self as usize
    }
}

/// One issue's metrics; times in seconds.
pub struct Row {
    pub n: u64,
    pub title: String,
    pub outcome: Outcome,
    pub stopped: Option<String>,
    pub stages: [u64; 3],
    pub waiting: u64,
    pub total: u64,
    pub closed: bool,
    /// Gate cards after the first.
    pub gate_rounds: u64,
    pub exceptions: [u64; 3],
    pub ship_back: u64,
    pub cards: u64,
    pub defect: bool,
}

/// Whether `text` mentions `#n` with no digit right after it, so `#2` does not match `#20`.
fn mentions(text: &str, prefix: &str, n: u64) -> bool {
    let want = format!("{prefix}#{n}");
    text.match_indices(&want).any(|(i, _)| {
        !text[i + want.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    })
}

pub fn compute(d: &Data, now: u64) -> Vec<Row> {
    let shipped_since = d
        .events
        .iter()
        .filter(|e| e.added && e.label == "stage:shipped")
        .map(|e| e.at)
        .min();
    let approver = |a: &str| d.approvers.iter().any(|x| x.eq_ignore_ascii_case(a));
    let mut rows = Vec::new();
    for i in &d.issues {
        let end = i.closed.unwrap_or(now);
        let mut events: Vec<&Event> = d.events.iter().filter(|e| e.n == i.n).collect();
        events.sort_by_key(|e| e.at);

        let (mut stages, mut ship_back, mut waiting) = ([0; 3], 0, 0);
        let (mut current, mut since): (Option<&str>, u64) = (None, 0);
        let mut waiting_since = None;
        for e in &events {
            if let Some(stage) = e.label.strip_prefix("stage:") {
                if !e.added {
                    continue;
                }
                if let Some(k) = current.and_then(|c| STAGES.iter().position(|s| *s == c)) {
                    stages[k] += e.at.min(end).saturating_sub(since);
                }
                ship_back += u64::from(
                    current == Some("shipping") && matches!(stage, "designing" | "building"),
                );
                (current, since) = (Some(stage), e.at);
            } else if e.added {
                waiting_since = waiting_since.or(Some(e.at));
            } else if let Some(s) = waiting_since.take() {
                waiting += e.at.min(end).saturating_sub(s);
            }
        }
        if let Some(k) = current.and_then(|c| STAGES.iter().position(|s| *s == c)) {
            stages[k] += end.saturating_sub(since);
        }
        waiting += waiting_since.map_or(0, |s| end.saturating_sub(s));

        let label_stage = i.labels.iter().find_map(|l| l.strip_prefix("stage:"));
        let stopped = current.or(label_stage).map(String::from);
        let prs: Vec<&Pr> = d
            .prs
            .iter()
            .filter(|p| mentions(&p.body, "Refs ", i.n))
            .collect();
        let done = i.closed.is_some_and(|closed| {
            i.labels.iter().any(|l| l == "stage:shipped")
                || (shipped_since.is_none_or(|s| closed < s) && !prs.is_empty())
        });
        let outcome = if done {
            Outcome::Done
        } else if stopped.is_none() {
            Outcome::NotStarted
        } else if i.closed.is_some() {
            Outcome::Unfinished
        } else {
            Outcome::InProgress
        };

        let defect = i.closed.filter(|_| done).is_some_and(|closed| {
            let window = |at: u64| at >= closed && at <= closed + DEFECT_WINDOW;
            let reverted = d.reverts.iter().any(|(at, sha)| {
                window(*at) && prs.iter().any(|p| p.sha.starts_with(sha.as_str()))
            });
            let rolled_back = d.rollbacks.iter().any(|at| {
                window(*at)
                    && d.prs
                        .iter()
                        .filter(|p| p.merged < *at)
                        .max_by_key(|p| p.merged)
                        .is_some_and(|p| mentions(&p.body, "Refs ", i.n))
            });
            let fixed = d.issues.iter().any(|f| {
                window(f.created)
                    && f.title.starts_with("fix")
                    && approver(&f.author)
                    && mentions(&f.body, "", i.n)
            });
            reverted || rolled_back || fixed
        });

        let cards: Vec<&Card> = d.cards.iter().filter(|c| c.n == i.n).collect();
        let count = |skill: &str, exception: bool| {
            let same = |c: &&&Card| c.skill == skill && c.exception == exception;
            cards.iter().filter(same).count() as u64
        };
        rows.push(Row {
            n: i.n,
            title: i.title.clone(),
            outcome,
            stopped,
            stages,
            waiting,
            total: end.saturating_sub(i.created),
            closed: i.closed.is_some(),
            gate_rounds: count("build", false).saturating_sub(1),
            exceptions: SKILLS.map(|s| count(s, true)),
            ship_back,
            cards: cards.len() as u64,
            defect,
        });
    }
    rows
}

fn hours(secs: u64) -> String {
    format!("{:.1}", secs as f64 / 3600.0)
}

fn median(mut v: Vec<u64>) -> Option<u64> {
    v.sort();
    let m = v.len() / 2;
    match v.len() {
        0 => None,
        l if l % 2 == 1 => Some(v[m]),
        _ => Some((v[m - 1] + v[m]) / 2),
    }
}

pub struct Summary {
    pub counts: [u64; 4],
    pub stopped: BTreeMap<String, u64>,
    pub rate: Option<u64>,
    pub median_total: Option<u64>,
    pub median_waiting: Option<u64>,
    pub stages: [u64; 3],
    /// Gate cards after the first.
    pub gate_rounds: u64,
    pub exceptions: [u64; 3],
    pub ship_back: u64,
    pub cards: u64,
    pub defects: u64,
}

pub fn summarize(rows: &[Row]) -> Summary {
    let mut s = Summary {
        counts: [0; 4],
        stopped: BTreeMap::new(),
        rate: None,
        median_total: median(rows.iter().filter(|r| r.closed).map(|r| r.total).collect()),
        median_waiting: median(
            rows.iter()
                .filter(|r| r.closed)
                .map(|r| r.waiting)
                .collect(),
        ),
        stages: [0; 3],
        gate_rounds: 0,
        exceptions: [0; 3],
        ship_back: 0,
        cards: 0,
        defects: 0,
    };
    for r in rows {
        s.counts[r.outcome.index()] += 1;
        if r.outcome == Outcome::Unfinished {
            *s.stopped
                .entry(r.stopped.clone().unwrap_or_default())
                .or_default() += 1;
        }
        (0..3).for_each(|k| s.stages[k] += r.stages[k]);
        (0..3).for_each(|k| s.exceptions[k] += r.exceptions[k]);
        s.gate_rounds += r.gate_rounds;
        s.ship_back += r.ship_back;
        s.cards += r.cards;
        s.defects += u64::from(r.defect);
    }
    let finished = s.counts[0] + s.counts[2];
    s.rate = (finished > 0).then(|| (s.counts[0] * 200 + finished) / (finished * 2));
    s
}

fn table(rows: &[Row], s: &Summary) -> String {
    let mut out = String::from("Times are in hours\n");
    for r in rows {
        let stages: Vec<String> = (0..3)
            .map(|k| format!("{} {}", STAGES[k], hours(r.stages[k])))
            .collect();
        let exceptions: Vec<String> = (0..3)
            .map(|k| format!("{} {}", SKILLS[k], r.exceptions[k]))
            .collect();
        out += &format!(
            "#{} {} stopped at {} | total {} waiting {} | {} | Gate rounds back {} | exception cards {} | returned from ship {} | cards {} | defect after ship {} | {}\n",
            r.n,
            r.outcome.name(),
            r.stopped.as_deref().unwrap_or("none"),
            hours(r.total),
            hours(r.waiting),
            stages.join(" "),
            r.gate_rounds,
            exceptions.join(" "),
            r.ship_back,
            r.cards,
            if r.defect { "yes" } else { "no" },
            r.title,
        );
    }
    let stopped: Vec<String> = s.stopped.iter().map(|(k, v)| format!("{k} {v}")).collect();
    let opt = |v: Option<u64>| v.map_or("none".into(), hours);
    out += &format!(
        "\nSummary\nissues {}: done {}, unfinished {} (stopped at: {}), not started {}, in progress {}\nCompletion rate: {}\nMedians of closed issues: total time {}, waiting for the requester {}\nTime in each stage, summed: {}\nGate rounds back, summed: {}\nexception cards, summed: {}\nreturned from ship {}, cards {}, defects after ship {}\n",
        rows.len(),
        s.counts[0],
        s.counts[2],
        if stopped.is_empty() { "none".into() } else { stopped.join(", ") },
        s.counts[1],
        s.counts[3],
        s.rate.map_or("none".into(), |r| format!("{r}%")),
        opt(s.median_total),
        opt(s.median_waiting),
        (0..3).map(|k| format!("{} {}", STAGES[k], hours(s.stages[k]))).collect::<Vec<_>>().join(" "),
        s.gate_rounds,
        (0..3).map(|k| format!("{} {}", SKILLS[k], s.exceptions[k])).collect::<Vec<_>>().join(" "),
        s.ship_back,
        s.cards,
        s.defects,
    );
    out
}

/// A JSON object of numbers keyed by `keys`.
fn object<T: std::fmt::Display>(keys: &[&str], values: &[T]) -> String {
    let pairs: Vec<String> = keys
        .iter()
        .zip(values)
        .map(|(k, v)| format!("\"{k}\":{v}"))
        .collect();
    format!("{{{}}}", pairs.join(","))
}

fn json(rows: &[Row], s: &Summary) -> String {
    let null = |v: Option<String>| v.unwrap_or("null".into());
    let issues: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{{\"number\":{},\"title\":{},\"outcome\":\"{}\",\"stopped_stage\":{},\"stage_hours\":{},\"waiting_hours\":{},\"total_hours\":{},\"gate_rounds\":{},\"exception_cards\":{},\"ship_back\":{},\"cards\":{},\"defect\":{}}}",
                r.n,
                json_string(&r.title),
                r.outcome.key(),
                null(r.stopped.as_deref().map(json_string)),
                object(&STAGES, &r.stages.map(hours)),
                hours(r.waiting),
                hours(r.total),
                r.gate_rounds,
                object(&SKILLS, &r.exceptions),
                r.ship_back,
                r.cards,
                r.defect,
            )
        })
        .collect();
    let stopped: Vec<String> = s
        .stopped
        .iter()
        .map(|(k, v)| format!("{}:{v}", json_string(k)))
        .collect();
    format!(
        "{{\"issues\":[{}],\"summary\":{{\"issues\":{},\"done\":{},\"unfinished\":{},\"unfinished_stopped\":{{{}}},\"not_started\":{},\"in_progress\":{},\"completion_rate\":{},\"median_total_hours\":{},\"median_waiting_hours\":{},\"stage_hours\":{},\"gate_rounds\":{},\"exception_cards\":{},\"ship_back\":{},\"cards\":{},\"defects\":{}}}}}",
        issues.join(","),
        rows.len(),
        s.counts[0],
        s.counts[2],
        stopped.join(","),
        s.counts[1],
        s.counts[3],
        null(s.rate.map(|r| r.to_string())),
        null(s.median_total.map(hours)),
        null(s.median_waiting.map(hours)),
        object(&STAGES, &s.stages.map(hours)),
        s.gate_rounds,
        object(&SKILLS, &s.exceptions),
        s.ship_back,
        s.cards,
        s.defects,
    )
}

/// Each line ends with a field that is never empty, since `run` trims the output.
const ISSUES_JQ: &str = r#".[] | select(.pull_request == null)
| ["I", .number, (.created_at | fromdateiso8601), (if .closed_at then (.closed_at | fromdateiso8601) else "" end),
   (.user.login // ""), ([.labels[].name] | join(",")),
   (if (.title | startswith("fix")) then (.body // "") else "" end), .title] | @tsv"#;
const EVENTS_JQ: &str = r#".[] | select((.event == "labeled" or .event == "unlabeled")
  and (.label.name | startswith("stage:") or . == "needs:human"))
| ["L", .issue.number, .event, .label.name, (.created_at | fromdateiso8601)] | @tsv"#;
/// A card is a comment with a line that starts with the marker `skills/post/SKILL.md` defines; read as `issue_ops` reads it.
const CARDS_JQ: &str = r#".[] | (.body // "" | split("\n") | map(select(startswith("<!-- s10x-card"))) | last) as $card
| select($card)
| ["C", (.issue_url | split("/") | last), (.user.login // ""), (.body | test("^\\s*🔴")), $card] | @tsv"#;
const PRS_JQ: &str = r#".[] | select(.merged_at)
| ["P", (.merged_at | fromdateiso8601), (.body // ""), (.merge_commit_sha // "")] | @tsv"#;
const REVERTS_JQ: &str = r#".[] | (.commit.committer.date | fromdateiso8601) as $at
| .commit.message | scan("This reverts commit ([0-9a-f]{7,40})") | ["V", $at, .[0]] | @tsv"#;
const RUNS_JQ: &str =
    r#".workflow_runs[] | ["R", ((.run_started_at // .created_at) | fromdateiso8601)] | @tsv"#;

/// Reads everything `compute` needs from GitHub, without changing anything there or in the repo.
fn read() -> R<Data> {
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let (host, slug) = origin(&main)?;
    let owner = slug.split('/').next().unwrap_or_default();
    let api = |path: &str, jq: &str| {
        let out = run(
            &main,
            "gh",
            &[
                "api",
                "--paginate",
                "--hostname",
                &host,
                &format!("repos/{slug}/{path}"),
                "--jq",
                jq,
            ],
        )
        .map_err(|e| format!("cannot read {path}: {e}"))?;
        Ok::<_, String>(tsv(&out))
    };
    let default = run(
        &main,
        "gh",
        &[
            "api",
            "--hostname",
            &host,
            &format!("repos/{slug}"),
            "--jq",
            ".default_branch",
        ],
    )
    .map_err(|e| format!("cannot read {slug}: {e}"))?;
    let config: toml::Table =
        crate::util::git(&main, &["show", &format!("origin/{default}:.s10x.toml")])
            .unwrap_or_default()
            .parse()
            .map_err(|e| format!(".s10x.toml has a format error: {e}"))?;
    let rollback = config
        .get("ship")
        .and_then(|s| s.get("rollback"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let num = |s: &str| s.parse::<u64>().ok();
    let approvers = crate::repo::approvers(&config).unwrap_or(vec![owner]);
    let mut d = Data {
        approvers: approvers.into_iter().map(String::from).collect(),
        ..Default::default()
    };
    let mut rows = api("issues?state=all&per_page=100", ISSUES_JQ)?;
    rows.extend(api("issues/events?per_page=100", EVENTS_JQ)?);
    rows.extend(api("issues/comments?per_page=100", CARDS_JQ)?);
    rows.extend(api(
        &format!("pulls?state=closed&base={default}&per_page=100"),
        PRS_JQ,
    )?);
    rows.extend(api(
        &format!("commits?sha={default}&per_page=100"),
        REVERTS_JQ,
    )?);
    if let Some(file) = rollback {
        rows.extend(api(
            &format!("actions/workflows/{file}/runs?per_page=100"),
            RUNS_JQ,
        )?);
    }
    for f in rows {
        let at = |i: usize| f.get(i).and_then(|s| num(s));
        match (f[0].as_str(), f.len()) {
            ("I", 8) => d.issues.extend(at(1).zip(at(2)).map(|(n, created)| {
                Issue {
                    n,
                    created,
                    closed: at(3),
                    author: f[4].clone(),
                    labels: f[5]
                        .split(',')
                        .filter(|l| !l.is_empty())
                        .map(String::from)
                        .collect(),
                    body: f[6].clone(),
                    title: f[7].clone(),
                }
            })),
            ("L", 5) => d.events.extend(at(1).zip(at(4)).map(|(n, at)| Event {
                n,
                label: f[3].clone(),
                added: f[2] == "labeled",
                at,
            })),
            ("C", 5) if d.approvers.iter().any(|a| a.eq_ignore_ascii_case(&f[2])) => {
                let skill = f[4]
                    .split_whitespace()
                    .find_map(|w| w.strip_prefix("stage="));
                d.cards.extend(at(1).map(|n| Card {
                    n,
                    skill: skill.unwrap_or_default().to_string(),
                    exception: f[3] == "true",
                }))
            }
            ("P", 4) => d.prs.extend(at(1).map(|merged| Pr {
                merged,
                body: f[2].clone(),
                sha: f[3].clone(),
            })),
            ("V", 3) => d.reverts.extend(at(1).map(|t| (t, f[2].clone()))),
            ("R", 2) => d.rollbacks.extend(at(1)),
            _ => {}
        }
    }
    Ok(d)
}

pub fn metrics(as_json: bool) -> R<()> {
    let now = crate::util::now()?.as_secs();
    let data = read()?;
    let mut rows = compute(&data, now);
    rows.sort_by_key(|r| r.n);
    let summary = summarize(&rows);
    if as_json {
        println!("{}", json(&rows, &summary));
    } else {
        print!("{}", table(&rows, &summary));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: u64 = 3600;
    const DAY: u64 = 86400;

    fn issue(n: u64, closed: Option<u64>, labels: &[&str]) -> Issue {
        Issue {
            n,
            title: format!("Issue {n}"),
            closed,
            created: 0,
            author: "o".into(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
            body: String::new(),
        }
    }
    fn ev(n: u64, label: &str, added: bool, at: u64) -> Event {
        Event {
            n,
            label: label.into(),
            added,
            at,
        }
    }
    fn card(n: u64, skill: &str, exception: bool) -> Card {
        Card {
            n,
            skill: skill.into(),
            exception,
        }
    }
    fn pr(merged: u64, sha: &str, body: &str) -> Pr {
        Pr {
            merged,
            sha: sha.into(),
            body: body.into(),
        }
    }
    fn data(issues: Vec<Issue>) -> Data {
        Data {
            issues,
            approvers: vec!["O".into()],
            ..Default::default()
        }
    }
    fn row(d: &Data, n: u64, now: u64) -> Row {
        compute(d, now).into_iter().find(|r| r.n == n).unwrap()
    }
    /// #48 shipped and closed at day 10, with PR merge commit `abc123`.
    fn shipped_48() -> Data {
        let mut d = data(vec![issue(48, Some(10 * DAY), &["stage:shipped"])]);
        d.events = vec![ev(48, "stage:shipped", true, 10 * DAY)];
        d.prs = vec![pr(10 * DAY - H, "abc123", "Refs #48")];
        d
    }

    #[test]
    fn times_a_shipped_issue() {
        let mut d = data(vec![issue(42, Some(8 * H), &["stage:shipped"])]);
        d.events = vec![
            ev(42, "stage:building", true, 0),
            ev(42, "needs:human", true, H),
            ev(42, "needs:human", false, 3 * H),
            ev(42, "needs:human", true, 7 * H),
            ev(42, "stage:shipping", true, 7 * H),
            ev(42, "stage:shipped", true, 8 * H),
        ];
        let r = row(&d, 42, 100 * H);
        assert_eq!(r.stages, [0, 7 * H, H]);
        assert_eq!(r.waiting, 3 * H);
        assert_eq!(r.total, 8 * H);
        assert_eq!(r.outcome, Outcome::Done);
        assert_eq!(r.stopped.as_deref(), Some("shipped"));
    }

    #[test]
    fn adds_up_stays_and_counts_ship_back() {
        let mut d = data(vec![issue(43, None, &["stage:building"])]);
        d.events = vec![
            ev(43, "stage:building", true, 0),
            ev(43, "stage:shipping", true, 4 * H),
            ev(43, "stage:shipping", false, 5 * H),
            ev(43, "stage:building", true, 5 * H),
        ];
        let r = row(&d, 43, 7 * H);
        assert_eq!(r.stages, [0, 6 * H, H]);
        assert_eq!(r.ship_back, 1);
        assert_eq!(r.outcome, Outcome::InProgress);
        assert_eq!(r.total, 7 * H);
    }

    #[test]
    fn times_the_design_stage_and_leaves_its_cards_out_of_the_gate_rounds() {
        let mut d = data(vec![issue(46, None, &["stage:designing"])]);
        d.events = vec![
            ev(46, "stage:designing", true, 0),
            ev(46, "stage:shipping", true, 3 * H),
            ev(46, "stage:designing", true, 4 * H),
        ];
        d.cards = vec![
            card(46, "design", false),
            card(46, "design", false),
            card(46, "design", true),
        ];
        let r = row(&d, 46, 6 * H);
        assert_eq!(r.stages, [5 * H, 0, H]);
        assert_eq!(r.stopped.as_deref(), Some("designing"));
        assert_eq!(r.ship_back, 1);
        assert_eq!((r.gate_rounds, r.exceptions), (0, [1, 0, 0]));
    }

    #[test]
    fn a_shipping_label_added_again_is_no_return_from_ship() {
        let mut d = data(vec![issue(47, None, &["stage:shipping"])]);
        d.events = vec![
            ev(47, "stage:shipping", true, 0),
            ev(47, "stage:shipping", false, H),
            ev(47, "stage:shipping", true, 2 * H),
        ];
        assert_eq!(row(&d, 47, 3 * H).ship_back, 0);
    }

    #[test]
    fn counts_gate_rounds_and_exception_cards() {
        let mut d = data(vec![
            issue(44, None, &["stage:building"]),
            issue(45, None, &["stage:building"]),
        ]);
        d.cards = vec![
            card(44, "build", false),
            card(44, "build", false),
            card(44, "build", false),
            card(44, "ship", true),
            card(45, "build", true),
            card(45, "ship", true),
        ];
        let r = row(&d, 44, 0);
        assert_eq!(r.gate_rounds, 2);
        assert_eq!(r.cards, 4);
        assert_eq!(row(&d, 45, 0).exceptions, [0, 1, 1]);
    }

    #[test]
    fn judges_outcomes() {
        let mut d = data(vec![
            issue(47, Some(20 * DAY), &["stage:building"]),
            issue(20, Some(DAY), &[]),
            issue(2, Some(DAY), &["stage:building"]),
            issue(30, Some(DAY), &[]),
            issue(31, None, &[]),
        ]);
        d.events = vec![
            ev(47, "stage:building", true, 15 * DAY),
            ev(2, "stage:building", true, 0),
            ev(99, "stage:shipped", true, 10 * DAY),
        ];
        d.prs = vec![pr(DAY, "", "Refs #20")];
        let r = row(&d, 47, 30 * DAY);
        assert_eq!(
            (r.outcome, r.stopped.as_deref()),
            (Outcome::Unfinished, Some("building"))
        );
        assert_eq!(row(&d, 20, 30 * DAY).outcome, Outcome::Done);
        assert_eq!(row(&d, 2, 30 * DAY).outcome, Outcome::Unfinished);
        let r = row(&d, 30, 30 * DAY);
        assert_eq!((r.outcome, r.stopped), (Outcome::NotStarted, None));
        assert_eq!(row(&d, 31, 30 * DAY).outcome, Outcome::NotStarted);
    }

    #[test]
    fn marks_a_fix_issue_within_the_window_as_a_defect() {
        let mut d = shipped_48();
        let mut fix = issue(60, None, &[]);
        (fix.title, fix.body, fix.created) = ("fix: broken".into(), "see #48".into(), 13 * DAY);
        d.issues.push(fix);
        assert!(row(&d, 48, 30 * DAY).defect);

        // A mention from a feature issue, or a fix opened by someone else, does not count.
        d.issues[1].title = "feat: more".into();
        assert!(!row(&d, 48, 30 * DAY).defect);
        d.issues[1].title = "fix: broken".into();
        d.issues[1].author = "stranger".into();
        assert!(!row(&d, 48, 30 * DAY).defect);
    }

    #[test]
    fn marks_a_revert_within_the_window_as_a_defect() {
        let mut d = shipped_48();
        d.reverts = vec![(30 * DAY, "abc123".into())];
        assert!(!row(&d, 48, 40 * DAY).defect);
        d.reverts = vec![(15 * DAY, "abc123".into())];
        assert!(row(&d, 48, 40 * DAY).defect);
    }

    #[test]
    fn marks_a_rollback_after_its_pr_as_a_defect() {
        let mut d = shipped_48();
        d.rollbacks = vec![10 * DAY + H];
        assert!(row(&d, 48, 40 * DAY).defect);
        // A later PR moves the blame off #48.
        d.prs.push(pr(10 * DAY, "def", "Refs #50"));
        assert!(!row(&d, 48, 40 * DAY).defect);
    }

    #[test]
    fn summarizes_the_completion_rate() {
        let mut issues = Vec::new();
        let mut events = Vec::new();
        for n in 1..=13 {
            let (closed, labels): (Option<u64>, &[&str]) = match n {
                1..=6 => (Some(DAY), &["stage:shipped"]),
                7..=8 => (Some(DAY), &["stage:building"]),
                9..=10 => (Some(DAY), &[]),
                _ => (None, &["stage:building"]),
            };
            if !labels.is_empty() {
                events.push(ev(n, labels[0], true, 0));
            }
            issues.push(issue(n, closed, labels));
        }
        let mut d = data(issues);
        d.events = events;
        let s = summarize(&compute(&d, 2 * DAY));
        assert_eq!(s.rate, Some(75));
        assert_eq!(s.counts, [6, 2, 2, 3]);
        assert_eq!(s.stopped.get("building"), Some(&2));
        assert_eq!(summarize(&[]).rate, None);
    }

    #[test]
    fn mentions_match_whole_numbers_only() {
        assert!(mentions("Refs #2", "Refs ", 2));
        assert!(mentions("Refs #2.", "Refs ", 2));
        assert!(!mentions("Refs #20", "Refs ", 2));
    }
}
