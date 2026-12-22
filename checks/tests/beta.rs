mod common;
use common::{calls, fake_tools, repo_root, TempDir};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

/// Runs beta.sh on a repo with a feat commit and an open release PR. The fake `gh` gives the next of
/// `states` each time the script reads the checks. A state in JSON goes through the script's own jq filter. It refuses the merge until the commit has a status, as the ruleset does.
fn beta(states: &str, args: &[&str]) -> (i32, String, Vec<String>) {
    let dir = TempDir::new("beta");
    let (bin, log, left) = (dir.0.join("bin"), dir.0.join("log"), dir.0.join("states"));
    dir.write("states", &states.replace(' ', "\n"));
    dir.write(
        "bin/gh",
        &format!(
            r#"#!/bin/sh
echo "gh $*" >> "{log}"
case "$1 $2" in
"pr list") echo "7 release-branch abc123 chore: release 0.2.0" ;;
"repo view") echo "https://example.com/r" ;;
"pr merge") [ -e "{status}" ] ;;
"api repos/{{owner}}/{{repo}}/statuses/abc123") touch "{status}" ;;
"api "*)
  state=$(head -n 1 "{left}")
  case $state in {{*) echo "$state" | jq -r "$4" ;; *) echo "$state" ;; esac
  [ "$(wc -l < "{left}")" -eq 0 ] || sed -i.bak 1d "{left}" ;;
esac
"#,
            log = log.display(),
            left = left.display(),
            status = dir.0.join("status").display()
        ),
    );
    fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
    fake_tools(&bin, &log, &["sleep"], &[]);
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg(
            "git init -q --bare -b main origin.git && git clone -q origin.git work 2>/dev/null && cd work &&
             git commit -q --allow-empty -m 'feat: a' && git push -q origin main && exec \"$0\" \"$@\"",
        )
        .arg(repo_root().join("scripts/beta.sh"))
        .args(args)
        .current_dir(&dir.0)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text, calls(&log))
}

fn ran(calls: &[String], call: &str) -> bool {
    calls.iter().any(|c| c.starts_with(call))
}

#[test]
fn runs_the_checks_by_hand_waits_for_them_and_releases() {
    let (status, out, calls) = beta("none none pending passed", &[]);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("beta: merged release PR #7"), "{out}");
    let runs = calls.iter().filter(|c| c.contains("run checks.yml"));
    assert_eq!(runs.count(), 1, "{calls:?}");
    assert!(
        ran(&calls, "gh pr merge 7 --squash --match-head-commit abc123"),
        "{calls:?}"
    );
    assert!(ran(&calls, "gh workflow run release.yml"), "{calls:?}");
    assert!(ran(&calls, "gh workflow run canary.yml"), "{calls:?}");
}

#[test]
fn runs_the_checks_by_hand_when_the_commit_has_only_other_checks() {
    let run = |name: &str| {
        format!(r#"{{"id":1,"name":"{name}","status":"completed","conclusion":"success"}}"#)
    };
    let only_text = format!(r#"{{"check_runs":[{}]}}"#, run("pr-text"));
    let both = format!(r#"{{"check_runs":[{},{}]}}"#, run("pr-text"), run("checks"));
    let (status, out, calls) = beta(&format!("{only_text} {both}"), &[]);
    assert_eq!(status, 0, "{out}");
    assert!(ran(&calls, "gh workflow run checks.yml"), "{calls:?}");
    assert!(out.contains("beta: merged release PR #7"), "{out}");
}

#[test]
fn uses_the_checks_the_commit_already_has_and_merges_nothing_in_a_dry_run() {
    let (status, out, calls) = beta("passed", &["--dry-run"]);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("beta: would merge release PR #7"), "{out}");
    assert!(!ran(&calls, "gh workflow run"), "{calls:?}");
    assert!(!calls.iter().any(|c| c.contains("/statuses/")), "{calls:?}");
    assert!(!ran(&calls, "gh pr merge"), "{calls:?}");
}

#[test]
fn skips_when_the_checks_fail_or_do_not_finish() {
    for state in ["failed", "pending", "none"] {
        let (status, out, calls) = beta(state, &[]);
        assert_eq!(status, 0, "{out}");
        assert!(
            out.contains("beta: skipped: the checks of release PR #7 did not pass"),
            "{out}"
        );
        assert!(out.contains(&format!("({state})")), "{out}");
        assert!(!calls.iter().any(|c| c.contains("/statuses/")), "{calls:?}");
        assert!(!ran(&calls, "gh pr merge"), "{calls:?}");
    }
}
