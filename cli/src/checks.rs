//! `s10x _wait-checks <pr>`: wait for a PR's checks to finish within a time limit.
use crate::R;
use serde_json::Value;
use std::{
    path::Path,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

/// The exit code when the time limit is reached, as `timeout` uses.
pub const TIMED_OUT: i32 = 124;
const INTERVAL: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Fail,
    Pending,
}

/// A check's name, its bucket from `gh pr checks` and its link.
pub struct Check {
    name: String,
    bucket: String,
    workflow: String,
    link: String,
}

fn parse(json: &str) -> R<Vec<Check>> {
    let v: Value =
        serde_json::from_str(json).map_err(|e| format!("cannot parse gh pr checks: {e}"))?;
    let s = |c: &Value, k: &str| c[k].as_str().unwrap_or_default().to_string();
    Ok(v.as_array()
        .ok_or("gh pr checks did not return a list")?
        .iter()
        .map(|c| Check {
            name: s(c, "name"),
            bucket: s(c, "bucket"),
            workflow: s(c, "workflow"),
            link: s(c, "link"),
        })
        .collect())
}

/// Pending until there is a check and each workflow in `workflows` has one; then any failed or cancelled check fails.
fn verdict(checks: &[Check], workflows: &[String]) -> Verdict {
    if checks.is_empty()
        || !workflows
            .iter()
            .all(|w| checks.iter().any(|c| &c.workflow == w))
        || checks.iter().any(|c| c.bucket == "pending")
    {
        Verdict::Pending
    } else if checks
        .iter()
        .any(|c| c.bucket == "fail" || c.bucket == "cancel")
    {
        Verdict::Fail
    } else {
        Verdict::Pass
    }
}

/// The checks on the PR head. A PR with no check yet has none.
fn fetch(dir: &Path, pr: &str) -> R<Vec<Check>> {
    let o = Command::new("gh")
        .args(["pr", "checks", pr, "--json", "name,bucket,workflow,link"])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run gh: {e}"))?;
    let err = String::from_utf8_lossy(&o.stderr);
    // gh exits with 8 while checks are pending, and fails when the head has no check yet.
    if err.contains("no checks reported") {
        return Ok(vec![]);
    }
    match o.status.code() {
        Some(0 | 8) => parse(&String::from_utf8_lossy(&o.stdout)),
        _ => Err(err.trim().to_string()),
    }
}

/// Waits at most `minutes`, prints each check's name and result, and returns the exit code: 0 when all pass, 1 when one fails, [`TIMED_OUT`] otherwise.
pub fn wait(dir: &Path, pr: &str, minutes: u64, workflows: &[String]) -> R<i32> {
    let end = Instant::now() + Duration::from_secs(minutes * 60);
    loop {
        let checks = fetch(dir, pr)?;
        let v = verdict(&checks, workflows);
        let left = end.saturating_duration_since(Instant::now());
        if v != Verdict::Pending || left.is_zero() {
            for c in &checks {
                println!("{}: {} {}", c.name, c.bucket, c.link);
            }
            for w in workflows {
                if !checks.iter().any(|c| &c.workflow == w) {
                    println!("{w}: no check");
                }
            }
            return Ok(match v {
                Verdict::Pass => 0,
                Verdict::Fail => 1,
                Verdict::Pending => {
                    println!("time limit of {minutes} minutes reached");
                    TIMED_OUT
                }
            });
        }
        sleep(INTERVAL.min(left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(json: &str) -> Vec<Check> {
        parse(json).unwrap()
    }

    #[test]
    fn passes_when_every_check_passes_or_skips() {
        let c = checks(
            r#"[{"name":"a","bucket":"pass","workflow":"ci","link":"l"},{"name":"b","bucket":"skipping","workflow":"ci","link":"l"}]"#,
        );
        assert_eq!(verdict(&c, &["ci".into()]), Verdict::Pass);
    }

    #[test]
    fn fails_when_a_check_fails_or_is_cancelled() {
        for b in ["fail", "cancel"] {
            let c = checks(&format!(
                r#"[{{"name":"a","bucket":"pass","workflow":"ci"}},{{"name":"b","bucket":"{b}","workflow":"ci"}}]"#
            ));
            assert_eq!(verdict(&c, &[]), Verdict::Fail);
        }
    }

    #[test]
    fn pending_while_a_check_runs_or_none_exists() {
        let c = checks(
            r#"[{"name":"a","bucket":"fail","workflow":"ci"},{"name":"b","bucket":"pending","workflow":"ci"}]"#,
        );
        assert_eq!(verdict(&c, &[]), Verdict::Pending);
        assert_eq!(verdict(&checks("[]"), &[]), Verdict::Pending);
    }

    #[test]
    fn pending_until_each_named_workflow_has_a_check() {
        let c = checks(r#"[{"name":"a","bucket":"pass","workflow":"ci"}]"#);
        assert_eq!(verdict(&c, &["ci".into(), "lint".into()]), Verdict::Pending);
    }
}
