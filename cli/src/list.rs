//! `s10x list`: the issue statuses and the list of the repo's issues.
use crate::{
    repo::main_dir,
    util::{run, R},
};
use std::{
    env,
    io::{self, IsTerminal},
    path::Path,
};

/// Each status: name, letter, icon and ANSI color. An issue waiting for you shows the `waiting` icon.
pub(crate) const STATUSES: [(&str, char, &str, &str); 6] = [
    ("designing", 'd', "🎨", "34"),
    ("building", 'b', "🔨", "35"),
    ("shipping", 'i', "🚀", "32"),
    ("waiting", 'w', "🟡", "1;33"),
    ("new", 'n', "🆕", "36"),
    ("closed", 'c', "✅", "90"),
];

/// `s10x list [--status <names> | -s <letters>]`: list the repo's issues with their s10x status, read from labels.
pub(crate) fn list(wanted: Vec<&str>) -> R<()> {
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
    let status_width = rows.iter().map(|r| r.1.len()).max().unwrap_or(0).max(8);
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
            paint(code, &format!("{status:<status_width$}")),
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
