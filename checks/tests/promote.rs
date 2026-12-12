mod common;
use common::{calls, fake_tools, repo_root, TempDir};
use std::{path::Path, process::Command};

fn sh(dir: &Path, script: &str) -> String {
    let out = Command::new("/bin/sh")
        .args(["-c", script])
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{script}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// An origin with releases v0.2.0, v0.10.0 and v0.11.0 and a stable branch at `stable`, if given, and a clone of it.
fn setup(dir: &TempDir, stable: Option<&str>) -> std::path::PathBuf {
    sh(
        &dir.0,
        "git init -q --bare -b main origin.git && git clone -q origin.git work 2>/dev/null",
    );
    let work = dir.0.join("work");
    for v in ["0.2.0", "0.10.0", "0.11.0"] {
        sh(
            &work,
            &format!("git commit -q --allow-empty -m {v} && git tag v{v}"),
        );
    }
    sh(&work, "git push -q origin main --tags");
    if let Some(v) = stable {
        sh(
            &work,
            &format!("git push -q origin v{v}^{{commit}}:refs/heads/stable && git fetch -q"),
        );
    }
    work
}

/// Runs promote.sh with a fake `gh`; returns the exit status, the output and gh's calls.
fn promote(dir: &TempDir, work: &Path, version: &str) -> (i32, String, Vec<String>) {
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    fake_tools(&bin, &log, &["gh"], &[]);
    let out = Command::new("/bin/sh")
        .arg(repo_root().join("scripts/promote.sh"))
        .arg(version)
        .current_dir(work)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text, calls(&log))
}

fn stable(work: &Path) -> String {
    sh(
        work,
        "git fetch -q && git describe --tags --exact-match origin/stable",
    )
}

#[test]
fn points_the_stable_channel_at_a_newer_release() {
    let dir = TempDir::new("promote");
    let work = setup(&dir, Some("0.2.0"));
    let (status, out, calls) = promote(&dir, &work, "0.10.0");
    assert_eq!(status, 0, "{out}");
    assert_eq!(stable(&work), "v0.10.0");
    assert_eq!(
        calls,
        ["gh release edit v0.10.0 --prerelease=false --latest"]
    );
}

#[test]
fn makes_the_first_stable_version() {
    let dir = TempDir::new("promote");
    let work = setup(&dir, None);
    let (status, out, _) = promote(&dir, &work, "v0.2.0");
    assert_eq!(status, 0, "{out}");
    assert_eq!(stable(&work), "v0.2.0");
}

#[test]
fn refuses_a_version_older_than_the_stable_one() {
    let dir = TempDir::new("promote");
    let work = setup(&dir, Some("0.10.0"));
    // 0.2.0 sorts after 0.10.0 as text, but is older.
    let (status, out, calls) = promote(&dir, &work, "0.2.0");
    assert_eq!(status, 1, "{out}");
    assert!(
        out.contains("v0.2.0 is older than the stable version v0.10.0"),
        "{out}"
    );
    assert_eq!(stable(&work), "v0.10.0");
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn refuses_a_version_without_a_release_or_in_another_format() {
    let dir = TempDir::new("promote");
    let work = setup(&dir, Some("0.2.0"));
    for (version, why) in [
        ("0.9.0", "there is no release v0.9.0"),
        ("1.0", "the version must be X.Y.Z"),
    ] {
        let (status, out, calls) = promote(&dir, &work, version);
        assert_eq!(status, 1, "{out}");
        assert!(out.contains(why), "{out}");
        assert!(calls.is_empty(), "{calls:?}");
    }
    assert_eq!(stable(&work), "v0.2.0");
}
