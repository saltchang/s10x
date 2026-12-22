//! `s10x _verification-report <n> [file]`: keeps issue `n`'s verification report in one comment on its open PR.
use crate::{
    issue_ops::{comment, piped, scan, Repo},
    util::{run, R},
};
use std::{fs, path::Path};

const MARKER: &str = "<!-- s10x-verification-report -->";

/// The number of the open PR from this repo's `s10x/<n>`; a fork can have a branch of the same name.
fn open_pr(dir: &Path, n: &str) -> R<String> {
    let head = format!("s10x/{n}");
    let out = run(
        dir,
        "gh",
        &[
            "pr",
            "list",
            "--head",
            &head,
            "--state",
            "open",
            "--json",
            "number,isCrossRepository",
            "--jq",
            ".[] | select(.isCrossRepository | not) | .number",
        ],
    )?;
    let pr = out.lines().next().map(String::from);
    pr.ok_or(format!("there is no open PR from {head}"))
}

/// The id and URL of the report comment that an approver posted on PR `pr`.
fn posted(dir: &Path, repo: &Repo, pr: &str) -> R<Option<(String, String)>> {
    let out = run(
        dir,
        "gh",
        &[
            "api",
            "--paginate",
            &format!("repos/{}/issues/{pr}/comments", repo.slug),
            "--jq",
            &format!(
                r#".[] | select(.body | startswith("{MARKER}")) | "\(.id) \(.user.login) \(.html_url)""#
            ),
            "--hostname",
            &repo.host,
        ],
    )?;
    Ok(out
        .lines()
        .find_map(|l| match l.split(' ').collect::<Vec<_>>()[..] {
            [id, login, url] if repo.approves(login) => Some((id.into(), url.into())),
            _ => None,
        }))
}

/// Posts the report in `file`, or replaces the one on the PR with it, and prints the comment's URL. Without `file`, only prints the URL.
pub fn report(dir: &Path, n: &str, file: Option<&str>) -> R<()> {
    let text = file
        .map(|f| fs::read_to_string(f).map_err(|e| format!("cannot read the report {f}: {e}")))
        .transpose()?;
    if let Some(text) = &text {
        scan(dir, text)?;
    }
    let repo = Repo::read(dir)?;
    let pr = open_pr(dir, n)?;
    let old = posted(dir, &repo, &pr)?;
    let body = text.map(|t| format!("{MARKER}\n{t}"));
    let url = match (body, old) {
        (None, None) => return Err(format!("PR #{pr} has no verification report")),
        (None, Some((_, url))) => url,
        (Some(body), None) => comment(dir, &pr, &body)?,
        (Some(body), Some((id, _))) => {
            let path = format!("repos/{}/issues/comments/{id}", repo.slug);
            let args = [
                "api",
                "-X",
                "PATCH",
                &path,
                "-F",
                "body=@-",
                "--jq",
                ".html_url",
                "--hostname",
                &repo.host,
            ];
            let o = piped(dir, "gh", &args, &body)?;
            if !o.status.success() {
                return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
            }
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
    };
    println!("{url}");
    Ok(())
}
