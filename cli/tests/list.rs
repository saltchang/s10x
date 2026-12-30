// Integration tests for `s10x list`: each test runs in a temporary git repo with a fake `gh` on PATH.
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

// Prints what `gh issue list --jq` would: number, url, labels and title, tab-separated.
const GH: &str = r#"#!/bin/sh
echo "$*" >> "$FAKE/gh.args"
case "$*" in *"--state closed"*) cat "$FAKE/closed" ;; *) cat "$FAKE/open" ;; esac
"#;

const OPEN: &str = "3\thttps://x/3\tstage:building\tThree
5\thttps://x/5\t\tFive
2\thttps://x/2\tstage:building,needs:human\tTwo
";

struct T {
    root: PathBuf,
}

impl Drop for T {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

impl T {
    fn new() -> T {
        let root = env::temp_dir().join(format!(
            "s10x-list-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("bin/gh"), GH).unwrap();
        fs::set_permissions(root.join("bin/gh"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(root.join("open"), OPEN).unwrap();
        fs::write(root.join("closed"), "1\thttps://x/1\tstage:shipping\tOne\n").unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q", "repo"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success());
        T { root }
    }

    fn s10x(&self, args: &[&str]) -> (bool, String) {
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            env::var("PATH").unwrap()
        );
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_s10x"))
            .arg("list")
            .args(args)
            .current_dir(self.root.join("repo"))
            .env("PATH", path)
            .env("FAKE", &self.root)
            .env("GIT_CEILING_DIRECTORIES", &self.root)
            .output()
            .unwrap();
        (
            o.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
        )
    }

    fn gh_args(&self) -> String {
        fs::read_to_string(self.root.join("gh.args")).unwrap_or_default()
    }
}

#[test]
fn lists_open_issues_waiting_first_then_newest() {
    let t = T::new();
    let (ok, out) = t.s10x(&[]);
    assert!(ok, "{out}");
    assert_eq!(out, "🟡 #2 building waiting for you Two\n   https://x/2\n🆕 #5 new      Five\n   https://x/5\n🔨 #3 building Three\n   https://x/3\n");
    assert!(!t.gh_args().contains("closed"), "{}", t.gh_args());
}

#[test]
fn lists_every_open_issue() {
    let t = T::new();
    let many: String = (1..=120)
        .map(|n| format!("{n}\thttps://x/{n}\t\tIssue {n}\n"))
        .collect();
    fs::write(t.root.join("open"), many).unwrap();
    let (ok, out) = t.s10x(&[]);
    assert!(ok, "{out}");
    assert_eq!(out.lines().filter(|l| !l.starts_with(' ')).count(), 120);
    assert!(
        out.contains("🆕 #1   new      Issue 1\n   https://x/1\n"),
        "{out}"
    );
    assert!(
        t.gh_args().contains("--state open --limit 10000"),
        "{}",
        t.gh_args()
    );
}

#[test]
fn filters_by_names() {
    let t = T::new();
    let (ok, out) = t.s10x(&["--status", "waiting,building"]);
    assert!(ok, "{out}");
    assert_eq!(
        out,
        "🟡 #2 building waiting for you Two\n   https://x/2\n🔨 #3 building Three\n   https://x/3\n"
    );
}

#[test]
fn lists_and_filters_the_design_stage() {
    let t = T::new();
    let open = format!("{OPEN}7\thttps://x/7\tstage:designing\tSeven\n");
    fs::write(t.root.join("open"), open).unwrap();
    let (ok, out) = t.s10x(&["-s", "db"]);
    assert!(ok, "{out}");
    assert_eq!(out, "🟡 #2 building  waiting for you Two\n   https://x/2\n🎨 #7 designing Seven\n   https://x/7\n🔨 #3 building  Three\n   https://x/3\n");
}

#[test]
fn filters_by_letters() {
    let t = T::new();
    let (ok, out) = t.s10x(&["-s", "wn"]);
    assert!(ok, "{out}");
    assert_eq!(
        out,
        "🟡 #2 building waiting for you Two\n   https://x/2\n🆕 #5 new      Five\n   https://x/5\n"
    );
}

#[test]
fn lists_the_latest_closed_issues() {
    let t = T::new();
    let (ok, out) = t.s10x(&["-s", "c"]);
    assert!(ok, "{out}");
    assert_eq!(out, "✅ #1 closed   One\n   https://x/1\n");
    assert!(
        t.gh_args().contains("--state closed --limit 30"),
        "{}",
        t.gh_args()
    );
    assert!(!t.gh_args().contains("--state open"), "{}", t.gh_args());
}

#[test]
fn says_when_nothing_matches() {
    let t = T::new();
    let (ok, out) = t.s10x(&["-s", "i"]);
    assert!(ok, "{out}");
    assert_eq!(out, "no issue matches\n");
}

#[test]
fn rejects_unknown_statuses() {
    let t = T::new();
    for args in [
        &["-s", "x"][..],
        &["--status", "done"],
        &["-s"],
        &["--bogus"],
    ] {
        let (ok, out) = t.s10x(args);
        assert!(!ok && out.contains("error:"), "{args:?}: {out}");
    }
    assert_eq!(t.gh_args(), "");
}
