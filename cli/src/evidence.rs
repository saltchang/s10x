//! Internal commands for an issue's evidence release, a GitHub draft release named `s10x evidence #<n>`.
use crate::{
    issue_ops::repo_view,
    util::{path_str, run, R},
};
use std::{fs, path::Path, process::Command};

const REPORT: &str = "verification-report.md";

fn name(n: &str) -> String {
    format!("s10x evidence #{n}")
}

fn api(dir: &Path, host: &str, args: &[&str]) -> R<String> {
    let mut all = vec!["api"];
    all.extend(args);
    all.extend(["--hostname", host]);
    run(dir, "gh", &all)
}

/// The releases named `s10x evidence #<n>`, as id and whether it is a draft.
/// It asks GraphQL, because the REST list can miss a release created moments before; ordering by creation keeps drafts, which have no tag, in the list.
fn releases(dir: &Path, host: &str, slug: &str, n: &str) -> R<Vec<(String, bool)>> {
    let (owner, repo) = slug
        .split_once('/')
        .ok_or(format!("cannot read the repo: {slug}"))?;
    let jq = format!(
        r#".data.repository.releases.nodes[] | select(.name == "{}") | "\(.databaseId) \(.isDraft)""#,
        name(n)
    );
    let out = api(
        dir,
        host,
        &[
            "graphql",
            "--paginate",
            "-f",
            "query=query($owner:String!,$repo:String!,$endCursor:String){repository(owner:$owner,name:$repo){releases(first:100,after:$endCursor,orderBy:{field:CREATED_AT,direction:DESC}){nodes{databaseId name isDraft} pageInfo{hasNextPage endCursor}}}}",
            "-f",
            &format!("owner={owner}"),
            "-f",
            &format!("repo={repo}"),
            "--jq",
            &jq,
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(id, draft)| (id.to_string(), draft == "true"))
        .collect())
}

/// The rule and location of each finding in gitleaks' verbose report, never the secret; files are shown relative to `base`.
fn findings(report: &str, base: &str) -> String {
    report
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            let v = v.trim();
            match k {
                "RuleID" => Some(format!("rule: {v}")),
                "File" => Some(format!(
                    "file: {}",
                    v.strip_prefix(base)
                        .map_or(v, |r| r.trim_start_matches('/'))
                )),
                "Line" => Some(format!("line: {v}")),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `s` in a URL query: letters, digits and `.-_` stay, every other byte is percent-encoded.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The media type GitHub serves the asset with, so a browser shows images and text inline.
fn media_type(file: &str) -> &'static str {
    let ext = file.rsplit('.').next().unwrap_or_default().to_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// The files under `dir`, as paths relative to it joined with `/`.
fn walk(dir: &Path, prefix: &str, files: &mut Vec<String>) -> R<()> {
    for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let name = e.file_name();
        let name = name.to_str().ok_or(format!(
            "a file name is not UTF-8; published nothing: {prefix}{}",
            name.to_string_lossy()
        ))?;
        let rel = format!("{prefix}{name}");
        let kind = e.file_type().map_err(|e| e.to_string())?;
        // gitleaks does not follow links, so a linked file would be uploaded unscanned.
        if kind.is_symlink() {
            return Err(format!(
                "the evidence holds a link; published nothing: {rel}"
            ));
        }
        if kind.is_dir() {
            walk(&e.path(), &format!("{rel}/"), files)?;
        } else {
            files.push(rel);
        }
    }
    Ok(())
}

/// `s10x _evidence-publish <n> <dir>`: makes issue `n`'s evidence release hold the files in `dir`, with `verification-report.md` as its text.
pub fn publish(dir: &Path, n: &str, evidence: &str) -> R<()> {
    let ev = dir.join(evidence);
    if !ev.join(REPORT).is_file() {
        return Err(format!(
            "{evidence}/{REPORT} does not exist; published nothing"
        ));
    }
    let mut files = Vec::new();
    walk(&ev, "", &mut files)?;
    files.sort();
    let o = Command::new("gitleaks")
        .args([
            "dir",
            path_str(&ev)?,
            "--no-banner",
            "--no-color",
            "--redact",
            "--ignore-gitleaks-allow",
            "-v",
        ])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run gitleaks; published nothing: {e}"))?;
    if !o.status.success() {
        let f = findings(&String::from_utf8_lossy(&o.stdout), path_str(&ev)?);
        return Err(if f.is_empty() {
            format!(
                "gitleaks cannot run; published nothing: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            )
        } else {
            format!("gitleaks found a secret in the evidence; published nothing:\n{f}")
        });
    }
    let [host, slug, ..] = repo_view(dir)?;
    let found = releases(dir, &host, &slug, n)?;
    let body = format!("body=@{}", path_str(&ev.join(REPORT))?);
    let id = match found.iter().find(|r| r.1) {
        Some((id, _)) => {
            api(
                dir,
                &host,
                &[
                    "-X",
                    "PATCH",
                    &format!("repos/{slug}/releases/{id}"),
                    "-F",
                    &body,
                ],
            )?;
            id.clone()
        }
        None if !found.is_empty() => {
            return Err(format!(
                "a release that is not a draft is already named \"{}\"; published nothing: rename or delete it first",
                name(n)
            ))
        }
        None => api(
            dir,
            &host,
            &[
                "-X",
                "POST",
                &format!("repos/{slug}/releases"),
                "-f",
                &format!("name={}", name(n)),
                "-f",
                &format!("tag_name=s10x-evidence-{n}"),
                "-F",
                "draft=true",
                "-F",
                &body,
                "--jq",
                ".id",
            ],
        )?,
    };
    let out = api(
        dir,
        &host,
        &[
            &format!("repos/{slug}/releases/{id}"),
            "--jq",
            r#".html_url, .upload_url, (.assets[] | "\(.id) \(.label // "")")"#,
        ],
    )?;
    let mut lines = out.lines();
    let page = lines.next().unwrap_or_default().to_string();
    let upload = lines
        .next()
        .and_then(|u| u.split('{').next())
        .ok_or_else(|| format!("cannot read the release's upload URL: {out}"))?
        .to_string();
    let old: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(' ')).collect();
    let remove = |asset: &str| {
        api(
            dir,
            &host,
            &[
                "-X",
                "DELETE",
                &format!("repos/{slug}/releases/assets/{asset}"),
            ],
        )
    };
    // Files are replaced one at a time, so a failed upload leaves at most that file missing.
    for f in &files {
        // GitHub may rename the asset, so its label keeps the file name to find it by.
        for (asset, _) in old.iter().filter(|(_, label)| label == f) {
            remove(asset)?;
        }
        let path = ev.join(f);
        api(
            dir,
            &host,
            &[
                "-X",
                "POST",
                // An asset name cannot hold `/`; the label keeps the path.
                &format!(
                    "{upload}?name={}&label={}",
                    encode(&f.replace('/', "-")),
                    encode(f)
                ),
                "-H",
                &format!("Content-Type: {}", media_type(f)),
                "--input",
                path_str(&path)?,
            ],
        )
        .map_err(|e| format!("uploading {f} failed: {e}"))?;
    }
    for (asset, _) in old
        .iter()
        .filter(|(_, label)| !files.iter().any(|f| f == label))
    {
        remove(asset)?;
    }
    println!(
        "published the evidence release ({} files): {page}",
        files.len()
    );
    Ok(())
}

/// `s10x _evidence-list <n>`: prints the evidence release's page, then each file name and its asset's current URL.
pub fn list(dir: &Path, n: &str) -> R<()> {
    let [host, slug, ..] = repo_view(dir)?;
    let (id, _) = releases(dir, &host, &slug, n)?
        .into_iter()
        .find(|r| r.1)
        .ok_or(format!("#{n} has no evidence release"))?;
    let out = api(
        dir,
        &host,
        &[
            &format!("repos/{slug}/releases/{id}"),
            "--jq",
            r#".html_url, (.assets[] | (.label // .name) + " " + .browser_download_url)"#,
        ],
    )?;
    println!("{out}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{encode, findings};

    #[test]
    fn reports_rule_and_location_without_the_secret() {
        let report = "Finding:     key = REDACTED\nSecret:      REDACTED\nRuleID:      aws-access-token\nEntropy:     3.7\nFile:        /x/evidence/round1/out.txt\nLine:        1\nFingerprint: /x/evidence/out.txt:aws-access-token:1\n";
        assert_eq!(
            findings(report, "/x/evidence"),
            "rule: aws-access-token\nfile: round1/out.txt\nline: 1"
        );
    }

    #[test]
    fn encodes_file_names_for_the_upload_url() {
        assert_eq!(encode("a b#1.png"), "a%20b%231.png");
        assert_eq!(encode("é.txt"), "%C3%A9.txt");
    }
}
