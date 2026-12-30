//! `s10x info <n>`: print, read-only, where issue <n> of this repo stands.
use crate::{
    github::origin,
    inbox::unescape,
    profile::profile,
    repo::{main_dir, origin_approvers},
    session::{by_hand, sessions},
    util::{run, R},
};
use std::env;

const QUERY: &str = r#"query($owner: String!, $name: String!, $n: Int!, $head: String!) {
  repository(owner: $owner, name: $name) {
    defaultBranchRef { name }
    issue(number: $n) { title url state labels(first: 50) { nodes { name } } }
    pullRequests(headRefName: $head, first: 100, orderBy: {field: CREATED_AT, direction: DESC}) {
      nodes { number isCrossRepository state isDraft url }
    }
  }
}"#;

/// One line for the default branch (D), the issue (I) and each PR of the issue's branch (P).
const JQ: &str = r#".data.repository as $r
| (["D", ($r.defaultBranchRef.name // "")] | @tsv),
  ($r.issue | ["I", .url, .state, ([.labels.nodes[].name] | join(",")), .title] | @tsv),
  ($r.pullRequests.nodes[] | ["P", .number, .isCrossRepository, .state, .isDraft, .url] | @tsv)"#;

/// One line per comment, oldest first: author, last update, link and body.
const COMMENTS_JQ: &str = r#".[] | [(.user.login // ""), .updated_at, .html_url, .body] | @tsv"#;

pub fn info(n: &str) -> R<()> {
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let (host, slug) = origin(&main)?;
    let (owner, name) = slug.split_once('/').unwrap_or_default();
    let api = |args: &[&str]| {
        let args = [&["api"], args, &["--hostname", &host]].concat();
        Ok::<_, String>(tsv(&run(&main, "gh", &args)?))
    };
    let rows = api(&[
        "graphql",
        "-f",
        &format!("owner={owner}"),
        "-f",
        &format!("name={name}"),
        "-F",
        &format!("n={n}"),
        "-f",
        &format!("head=s10x/{n}"),
        "-f",
        &format!("query={QUERY}"),
        "--jq",
        JQ,
    ])
    .map_err(|e| format!("cannot find issue #{n}: {e}"))?;
    let row = |kind: &str| rows.iter().find(|f| f[0] == kind);
    let (Some([_, url, state, labels, title]), Some([_, default])) =
        (row("I").map(Vec::as_slice), row("D").map(Vec::as_slice))
    else {
        return Err(format!("cannot read issue #{n}"));
    };
    let labels: Vec<&str> = labels.split(',').collect();
    let stages: Vec<&str> = labels
        .iter()
        .filter_map(|l| l.strip_prefix("stage:"))
        .collect();
    let stage = match (state.as_str(), stages.is_empty()) {
        ("CLOSED", _) => "closed".to_string(),
        (_, true) => "new".to_string(),
        _ => stages.join(","),
    };
    println!("#{n} {title}\n{url}\nstage: {stage}");

    let approvers = origin_approvers(&main, default, owner)?;
    // Only an approver's comment counts, so nobody else can fake one on a public repo.
    let comments: Vec<Vec<String>> = api(&[
        "--paginate",
        &format!("repos/{slug}/issues/{n}/comments"),
        "--jq",
        COMMENTS_JQ,
    ])?
    .into_iter()
    .filter(|f| f.len() == 4 && approvers.iter().any(|a| a.eq_ignore_ascii_case(&f[0])))
    .collect();

    let status = comments
        .iter()
        .filter(|f| f[3].starts_with("<!-- s10x-status"))
        .max_by_key(|f| &f[1]);
    match status {
        Some(f) => {
            println!("status comment:");
            f[3].lines().skip(1).for_each(|l| println!("  {l}"));
        }
        None => println!("status comment: none"),
    }

    let wt = format!(".worktrees/s10x/{n}");
    let has = main.join(&wt).exists();
    println!("worktree: {}", if has { &wt } else { "none" });

    let pr = rows
        .iter()
        .filter(|f| f[0] == "P" && f.len() == 6 && f[2] == "false")
        .max_by_key(|f| f[1].parse::<u64>().unwrap_or(0));
    match pr {
        Some(f) => {
            let state = match (f[3].as_str(), f[4].as_str()) {
                ("OPEN", "true") => "draft",
                ("OPEN", _) => "open",
                ("MERGED", _) => "merged",
                _ => "closed",
            };
            println!("PR: {} ({state})", f[5]);
        }
        None => println!("PR: none"),
    }

    let is_card = |f: &&Vec<String>| f[3].lines().any(|l| l.starts_with(crate::issue_ops::CARD));
    let card = labels
        .contains(&"needs:human")
        .then(|| comments.iter().rfind(is_card))
        .flatten();
    match card {
        Some(f) => println!(
            "card waiting for a reply: {}\n  {}",
            f[3].lines().next().unwrap_or_default(),
            f[2]
        ),
        None => println!("card waiting for a reply: none"),
    }

    // As in `s10x inbox`: only a session a launcher started can be attached to, and only the latest record counts.
    let profile = profile()?.unwrap_or_default();
    let text = |k| profile.get(k).and_then(|v| v.as_str());
    if let Some(template) = text("launcher").and(text("attach")) {
        if let Some((_, session, true)) = sessions(&main, n).pop().filter(|s| !by_hand(&s.0)) {
            println!("session: {}", template.replace("{session}", &session));
        }
    }
    Ok(())
}

/// The fields of each line of jq `@tsv` output.
pub fn tsv(out: &str) -> Vec<Vec<String>> {
    out.lines()
        .map(|l| l.split('\t').map(unescape).collect())
        .collect()
}
