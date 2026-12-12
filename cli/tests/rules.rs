//! `s10x _rules`, run against a real git repo with a worktree.
use std::{fs, path::PathBuf, process::Command};

fn git(dir: &PathBuf, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(ok.success(), "git {args:?}");
}

#[test]
fn prints_only_the_readable_rule_files_that_git_does_not_track() {
    let main = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rules-main");
    let _ = fs::remove_dir_all(&main);
    fs::create_dir_all(main.join(".s10x/rules")).unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    for (k, v) in [
        ("user.email", "test@example.com"),
        ("user.name", "test"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(&main, &["config", k, v]);
    }
    fs::write(main.join(".s10x/rules/tracked.md"), "from a commit\n").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-qm", "base"]);
    // The local exclude list ignores the directory; an ignored file is still a rule.
    fs::write(main.join(".git/info/exclude"), ".s10x/rules/\n").unwrap();
    fs::write(main.join(".s10x/rules/mine.md"), "from this machine\n").unwrap();
    fs::write(main.join(".s10x/rules/規則.md"), "任何檔名都可以\n").unwrap();
    fs::write(main.join(".s10x/rules/.mine.md.swp"), [0xff, 0xfe]).unwrap();
    git(
        &main,
        &["worktree", "add", "-q", ".worktrees/s10x/7", "-b", "s10x/7"],
    );

    let o = Command::new(env!("CARGO_BIN_EXE_s10x"))
        .arg("_rules")
        .current_dir(main.join(".worktrees/s10x/7"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "== .s10x/rules/mine.md\nfrom this machine\n== .s10x/rules/規則.md\n任何檔名都可以\n"
    );
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("skipped .s10x/rules/.mine.md.swp"), "{err}");
}
