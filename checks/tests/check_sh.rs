mod common;
use common::{calls, fake_tools, repo_root, TempDir};
use std::{os::unix::fs::symlink, process::Command};

const TOOLS: [&str; 6] = ["git", "cargo", "rumdl", "shellcheck", "gitleaks", "jq"];

// Runs check.sh with only fake `tools` (plus dirname and xargs) on PATH.
fn run(tools: &[&str], failing: &[&str]) -> (i32, String, Vec<String>) {
    let dir = TempDir::new("check-sh");
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    fake_tools(&bin, &log, tools, failing);
    for cmd in ["dirname", "xargs"] {
        let path = Command::new("/bin/sh")
            .args(["-c", &format!("command -v {cmd}")])
            .output()
            .unwrap();
        symlink(
            String::from_utf8(path.stdout).unwrap().trim(),
            bin.join(cmd),
        )
        .unwrap();
    }
    let out = Command::new("/bin/sh")
        .arg(repo_root().join("scripts/check.sh"))
        .env_clear()
        .env("PATH", &bin)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text, calls(&log))
}

#[test]
fn passes_when_every_check_passes_without_node() {
    let (status, out, calls) = run(&TOOLS, &[]);
    assert_eq!(status, 0, "{out}");
    for tool in ["rumdl", "gitleaks"] {
        assert!(
            calls.iter().any(|c| c.starts_with(&format!("{tool} "))),
            "{tool} not run\n{calls:?}"
        );
    }
    let rules = calls
        .iter()
        .any(|c| c.starts_with("cargo run") && c.contains("checks/Cargo.toml"));
    assert!(rules, "the rule check did not run\n{calls:?}");
    for manifest in ["cli/Cargo.toml", "checks/Cargo.toml"] {
        for sub in ["test", "fmt", "clippy"] {
            let ran = calls
                .iter()
                .any(|c| c.starts_with(&format!("cargo {sub} ")) && c.contains(manifest));
            assert!(ran, "cargo {sub} not run on {manifest}\n{calls:?}");
        }
    }
    for call in &calls {
        assert!(
            !call.starts_with("node ") && !call.starts_with("npx "),
            "{call}"
        );
    }
}

#[test]
fn fails_and_names_the_missing_tool_without_running_checks() {
    let tools: Vec<_> = TOOLS.into_iter().filter(|t| *t != "shellcheck").collect();
    let (status, out, calls) = run(&tools, &[]);
    assert_eq!(status, 1);
    assert!(out.contains("shellcheck"), "{out}");
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn runs_every_check_and_names_the_ones_that_failed() {
    let (status, out, calls) = run(&TOOLS, &["shellcheck"]);
    assert_eq!(status, 1);
    assert!(
        out.lines()
            .any(|l| l.starts_with("failed:") && l.contains("shellcheck")),
        "{out}"
    );
    assert!(
        calls.iter().any(|c| c.starts_with("gitleaks ")),
        "checks after the failure still run"
    );
}
