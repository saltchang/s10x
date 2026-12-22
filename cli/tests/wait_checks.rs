//! `s10x _wait-checks`, run with a fake `gh` on PATH and no `jq`.
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
    time::{Duration, Instant},
};

/// Runs `s10x _wait-checks 7 <args>` with a fake `gh` whose body is `gh`, and a PATH that holds only it and `sh`.
fn run(tag: &str, gh: &str, args: &[&str]) -> Output {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("wait-checks-{tag}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("gh");
    fs::write(&p, format!("#!/bin/sh\n{gh}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    for tool in ["sh", "sleep"] {
        let found = ["/bin", "/usr/bin"]
            .iter()
            .map(|d| PathBuf::from(d).join(tool))
            .find(|p| p.exists())
            .unwrap();
        std::os::unix::fs::symlink(found, dir.join(tool)).unwrap();
    }
    Command::new(env!("CARGO_BIN_EXE_s10x"))
        .args(["_wait-checks", "7"])
        .args(args)
        .current_dir(&dir)
        .env("PATH", &dir)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

const PASS: &str =
    r#"echo '[{"name":"test","bucket":"pass","workflow":"ci","link":"https://x/1"}]'"#;

#[test]
fn exits_0_and_prints_each_check_when_every_check_passes() {
    let o = run("pass", PASS, &["--workflow", "ci"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), "test: pass https://x/1\n");
}

#[test]
fn exits_1_when_a_check_fails() {
    let o = run(
        "fail",
        r#"echo '[{"name":"test","bucket":"fail","workflow":"ci","link":"https://x/1"},{"name":"lint","bucket":"pass","workflow":"ci","link":"https://x/2"}]'"#,
        &[],
    );
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stdout(&o),
        "test: fail https://x/1\nlint: pass https://x/2\n"
    );
}

#[test]
fn exits_124_when_the_time_limit_runs_out() {
    let o = run(
        "timeout",
        r#"echo '[{"name":"test","bucket":"pending","workflow":"ci","link":"https://x/1"}]'; exit 8"#,
        &["--timeout", "0", "--workflow", "ci", "--workflow", "lint"],
    );
    assert_eq!(o.status.code(), Some(124));
    assert_eq!(
        stdout(&o),
        "test: pending https://x/1\nlint: no check\ntime limit reached after 0 min\n"
    );
}

#[test]
fn a_head_with_no_check_yet_is_pending() {
    let o = run(
        "none",
        "echo \"no checks reported on the 's10x/7' branch\" >&2; exit 1",
        &["--timeout", "0"],
    );
    assert_eq!(o.status.code(), Some(124));
}

#[test]
fn a_gh_error_on_the_first_call_ends_the_wait() {
    let o = run("error", "echo 'HTTP 401' >&2; exit 1", &[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("HTTP 401"));
}

#[test]
fn a_hung_gh_call_is_killed() {
    let t = Instant::now();
    let o = run("hung", "exec sleep 60", &["--timeout", "0"]);
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("did not answer"));
}

/// A `gh` that reports the checks a draft PR skipped on the first call, and a finished new check with result `bucket` after it.
fn skipped_then(bucket: &str) -> String {
    format!(
        r#"if [ -e seen ]; then b={bucket}; else b=skipping; : > seen; fi
echo "[{{\"name\":\"test\",\"bucket\":\"$b\",\"workflow\":\"ci\",\"link\":\"https://x/1\"}}]""#
    )
}

#[test]
fn waits_for_the_new_check_after_a_draft_skipped_it() {
    let o = run("ready-pass", &skipped_then("pass"), &["--workflow", "ci"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), "test: pass https://x/1\n");
}

#[test]
fn exits_1_when_the_new_check_fails_after_a_draft_skipped_it() {
    let o = run("ready-fail", &skipped_then("fail"), &["--workflow", "ci"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stdout(&o), "test: fail https://x/1\n");
}
