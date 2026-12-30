//! The repo on GitHub as `gh` sees it: host, account, labels, `s10x init` PRs and issue lines.
use crate::util::{git, run, R};
use std::path::Path;

pub(crate) const LABELS: [&str; 5] = [
    "stage:designing",
    "stage:building",
    "stage:shipping",
    "stage:shipped",
    "needs:human",
];

/// The host and `owner/name` of origin, from origin's URL as configured.
pub(crate) fn origin(main: &Path) -> R<(String, String)> {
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
pub(crate) fn gh_account(dir: &Path, host: &str) -> R<String> {
    run(dir, "gh", &["api", "user", "--hostname", host, "--jq", ".login"]).map_err(|_| {
        format!("gh is not logged in to {host}; s10x supports only GitHub and GitHub Enterprise\n  fix: gh auth login --hostname {host}")
    })
}

/// The repo on GitHub: visibility (PUBLIC, PRIVATE or INTERNAL), owner, and default branch, empty when it has none.
/// Fails naming the account when gh's account on `host` cannot write to it.
pub(crate) fn repo_info(main: &Path, host: &str, slug: &str) -> R<(String, String, String)> {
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

pub(crate) fn gh_default_check(main: &Path, host: &str, slug: &str) -> R<()> {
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

/// The s10x labels `repo` (`host/owner/name`) lacks; GitHub matches label names without case.
pub(crate) fn missing_labels(main: &Path, repo: &str) -> R<Vec<&'static str>> {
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
pub(crate) fn init_prs(main: &Path, repo: &str) -> R<Vec<String>> {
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

/// The heading is the one the template in `skills/create-issue/SKILL.md` has.
const ISSUE_JQ: &str = r###"[.labels[].name] as $labels
| (.body | test("(^|\n)## Design questions\\s*(\n|$)")) as $design
| .state + " " + .author.login + " "
  + ($labels + (if $design and ($labels | any(startswith("stage:")) | not) then ["stage:designing"] else [] end) | join(","))"###;

/// Issue `n`'s state, author and comma-joined labels, as `<state> <author> <labels>`.
/// An issue with no stage label that has design questions gets `stage:designing` here, because `s10x:next` starts it with the design stage.
pub(crate) fn issue_line(main: &Path, n: &str) -> R<String> {
    run(
        main,
        "gh",
        &[
            "issue",
            "view",
            n,
            "--json",
            "state,author,labels,body",
            "--jq",
            ISSUE_JQ,
        ],
    )
    .map_err(|e| format!("cannot find issue #{n}: {e}"))
}

/// The state, author and labels in `issue_line`'s output.
pub(crate) fn issue_fields(issue: &str) -> [&str; 3] {
    let mut f = issue.splitn(3, ' ');
    [(); 3].map(|_| f.next().unwrap_or_default())
}

/// The repo's name, default branch and owner, as `<name> <default> <owner>`.
pub(crate) fn repo_line(main: &Path) -> R<String> {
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

#[cfg(test)]
mod tests {
    use super::url_parts;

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
