mod common;
use common::{calls, fake_tools, repo_root, TempDir};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

// Runs install.sh with only fake `tools` on PATH.
fn run(tools: &[&str]) -> (i32, String, Vec<String>) {
    let dir = TempDir::new("install-sh");
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    fake_tools(&bin, &log, tools, &[]);
    let out = Command::new("/bin/sh")
        .arg(repo_root().join("install.sh"))
        .env_clear()
        .env("PATH", &bin)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code().unwrap_or(-1), stderr, calls(&log))
}

#[test]
fn installs_the_cli_and_the_plugin_at_user_scope() {
    let script = fs::read_to_string(repo_root().join("install.sh")).unwrap();
    let repo = script
        .lines()
        .find_map(|l| l.strip_prefix("repo="))
        .unwrap();
    let (status, stderr, calls) = run(&["git", "cargo", "claude"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(
        calls,
        [
            format!("cargo install --locked --git https://github.com/{repo} --branch stable s10x"),
            format!("claude plugin marketplace add {repo}#stable"),
            "claude plugin marketplace update s10x".into(),
            "claude plugin install s10x@s10x --scope user".into(),
            "claude plugin update s10x@s10x --scope user".into(),
        ]
    );
}

#[test]
fn adds_the_marketplace_again_when_it_has_another_source() {
    let dir = TempDir::new("install-sh");
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    fake_tools(&bin, &log, &["git", "cargo"], &[]);
    // A claude whose first `marketplace add` fails, as when the marketplace follows another branch.
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\necho \"claude $*\" >> \"{0}\"\ncase \"$*\" in \"plugin marketplace add\"*) [ -f \"{0}.added\" ] || {{ : > \"{0}.added\"; exit 1; }} ;; esac\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new("/bin/sh")
        .arg(repo_root().join("install.sh"))
        .env_clear()
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = calls(&log);
    let adds: Vec<&String> = calls
        .iter()
        .filter(|c| c.contains("marketplace add"))
        .collect();
    assert_eq!(adds.len(), 2, "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|c| c == "claude plugin marketplace remove s10x"),
        "{calls:?}"
    );
}

#[test]
fn stops_before_changing_anything_when_a_tool_is_missing() {
    for (missing, link) in [
        ("git", "https://git-scm.com/downloads"),
        ("cargo", "https://www.rust-lang.org/tools/install"),
        ("claude", "https://code.claude.com/docs/en/setup"),
    ] {
        let tools: Vec<_> = ["git", "cargo", "claude"]
            .into_iter()
            .filter(|t| *t != missing)
            .collect();
        let (status, stderr, calls) = run(&tools);
        assert_ne!(status, 0, "{missing}");
        let line = stderr
            .lines()
            .find(|l| l.contains(missing) && l.contains(link));
        assert!(line.is_some(), "{missing}: {stderr}");
        assert!(calls.is_empty(), "{missing}: {calls:?}");
    }
}
