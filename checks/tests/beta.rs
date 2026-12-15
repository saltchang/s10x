mod common;
use common::{calls, repo_root, TempDir};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

/// Runs beta.sh on a repo with a feat commit and an open release PR. The fake `gh` sees no check on the PR itself, as on
/// GitHub for a run started by hand, and gives the next of `states` each time the script reads the checks of the commit.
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
"pr checks") echo "no required checks reported on the 'release-branch' branch" >&2; exit 1 ;;
"pr view") echo "https://example.com/pull/7" ;;
"api "*) head -n 1 "{left}"; [ "$(wc -l < "{left}")" -eq 0 ] || sed -i.bak 1d "{left}" ;;
esac
"#,
            log = log.display(),
            left = left.display()
        ),
    );
    dir.write("bin/sleep", "#!/bin/sh\n");
    for tool in ["gh", "sleep"] {
        fs::set_permissions(bin.join(tool), fs::Permissions::from_mode(0o755)).unwrap();
    }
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
fn uses_the_checks_the_commit_already_has_and_merges_nothing_in_a_dry_run() {
    let (status, out, calls) = beta("passed", &["--dry-run"]);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("beta: would merge release PR #7"), "{out}");
    assert!(!ran(&calls, "gh workflow run"), "{calls:?}");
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
        assert!(out.contains(state), "{out}");
        assert!(!ran(&calls, "gh pr merge"), "{calls:?}");
    }
}
