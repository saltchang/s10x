//! `s10x _wait-checks <pr>`: wait for a PR's checks to finish within a time limit.
use crate::R;
use serde_json::Value;
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread::{self, sleep},
    time::{Duration, Instant},
};

/// The exit code when the time limit is reached, as `timeout` uses.
const TIMED_OUT: i32 = 124;
const INTERVAL: Duration = Duration::from_secs(15);
/// The limit of the first `gh` call, and the least any later call gets, so the wait ends at most this long after the time limit.
const MIN_CALL: Duration = Duration::from_secs(10);
/// How long a skipped check stays pending. CI may skip a check on a draft PR and run it a few seconds after the PR becomes ready.
/// The time a check was skipped cannot tell the two apart: the skip of a push made just before `gh pr ready` can appear after it.
const SKIP_GRACE: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
enum Verdict {
    Pass,
    Fail,
    Pending,
}

/// One check from `gh pr checks`.
struct Check {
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
/// `waited` is the time since the wait started. Before [`SKIP_GRACE`], a skipped check is pending too.
fn verdict(checks: &[Check], workflows: &[String], waited: Duration) -> Verdict {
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
    } else if waited < SKIP_GRACE && checks.iter().any(|c| c.bucket == "skipping") {
        Verdict::Pending
    } else {
        Verdict::Pass
    }
}

/// The checks on the PR head. A PR with no check yet has none. A `gh` call that runs past `limit` is killed.
fn fetch(dir: &Path, pr: &str, limit: Duration) -> R<Vec<Check>> {
    let mut child = Command::new("gh")
        .args(["pr", "checks", pr, "--json", "name,bucket,workflow,link"])
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run gh: {e}"))?;
    // Reading stdout while waiting keeps a long list from filling the pipe and stopping gh.
    let mut stdout = child.stdout.take().expect("piped");
    let out = thread::spawn(move || {
        let mut s = String::new();
        stdout.read_to_string(&mut s).map(|_| s)
    });
    let end = Instant::now() + limit;
    let ok = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            // gh may exit with 8 while checks are pending.
            Some(status) => break matches!(status.code(), Some(0 | 8)),
            None if Instant::now() >= end => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("gh did not answer within {} s", limit.as_secs()));
            }
            None => sleep(Duration::from_millis(100)),
        }
    };
    let mut err = String::new();
    let _ = child.stderr.take().expect("piped").read_to_string(&mut err);
    if err.contains("no checks reported") {
        return Ok(vec![]);
    }
    if !ok {
        return Err(err.trim().to_string());
    }
    parse(
        &out.join()
            .map_err(|_| "cannot read gh")?
            .map_err(|e| e.to_string())?,
    )
}

/// Waits at most `minutes`, prints each check's name and result, and returns the exit code: 0 when all pass, 1 when one fails, [`TIMED_OUT`] otherwise.
/// An error on the first `gh` call ends the wait; a later one is retried until the time limit.
pub fn wait(dir: &Path, pr: &str, minutes: u64, workflows: &[String]) -> R<i32> {
    let start = Instant::now();
    let end = start + Duration::from_secs(minutes * 60);
    let call_limit = || end.saturating_duration_since(Instant::now()).max(MIN_CALL);
    let mut checks = fetch(dir, pr, MIN_CALL)?;
    let mut error = None;
    loop {
        let v = verdict(&checks, workflows, start.elapsed());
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
            if let Some(e) = error {
                println!("last gh error: {e}");
            }
            return Ok(match v {
                Verdict::Pass => 0,
                Verdict::Fail => 1,
                Verdict::Pending => {
                    println!("time limit reached after {minutes} min");
                    TIMED_OUT
                }
            });
        }
        sleep(INTERVAL.min(left));
        match fetch(dir, pr, call_limit()) {
            Ok(c) => (checks, error) = (c, None),
            Err(e) => error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(json: &str) -> Vec<Check> {
        parse(json).unwrap()
    }

    #[test]
    fn passes_at_once_when_every_check_passes() {
        let c = checks(r#"[{"name":"a","bucket":"pass","workflow":"ci"}]"#);
        assert_eq!(verdict(&c, &["ci".into()], Duration::ZERO), Verdict::Pass);
    }

    #[test]
    fn a_skipped_check_passes_only_after_the_grace_time() {
        let c = checks(
            r#"[{"name":"a","bucket":"pass","workflow":"ci","link":"l"},{"name":"b","bucket":"skipping","workflow":"ci","link":"l"}]"#,
        );
        let v = |waited| verdict(&c, &["ci".into()], waited);
        assert_eq!(v(SKIP_GRACE - Duration::from_secs(1)), Verdict::Pending);
        assert_eq!(v(SKIP_GRACE), Verdict::Pass);
    }

    #[test]
    fn fails_when_a_check_fails_or_is_cancelled() {
        for b in ["fail", "cancel"] {
            let c = checks(&format!(
                r#"[{{"name":"a","bucket":"pass","workflow":"ci"}},{{"name":"b","bucket":"{b}","workflow":"ci"}}]"#
            ));
            assert_eq!(verdict(&c, &[], SKIP_GRACE), Verdict::Fail);
        }
    }

    #[test]
    fn pending_while_a_check_runs_or_none_exists() {
        let c = checks(
            r#"[{"name":"a","bucket":"fail","workflow":"ci"},{"name":"b","bucket":"pending","workflow":"ci"}]"#,
        );
        assert_eq!(verdict(&c, &[], SKIP_GRACE), Verdict::Pending);
        assert_eq!(verdict(&checks("[]"), &[], SKIP_GRACE), Verdict::Pending);
    }

    #[test]
    fn pending_until_each_named_workflow_has_a_check() {
        let c = checks(r#"[{"name":"a","bucket":"pass","workflow":"ci"}]"#);
        assert_eq!(
            verdict(&c, &["ci".into(), "lint".into()], SKIP_GRACE),
            Verdict::Pending
        );
    }
}
