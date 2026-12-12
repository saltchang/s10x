// Integration tests for `s10x _guard`, the plugin's PreToolUse hook, with the real gitleaks that scripts/check.sh requires.
mod common;
use common::T;
use std::{io::Write, process::Stdio};

/// A token gitleaks reports, built at run time so the repo's own scan does not find it.
fn token() -> String {
    format!("glpat-{}", "Ab3Xy9Qw2Er7Ty1Ui4Op")
}

/// A configured repo whose gitleaks is the real one.
fn repo() -> T {
    let t = T::new("guard");
    t.configure();
    let real = std::process::Command::new("sh")
        .args(["-c", "command -v gitleaks"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    assert!(!real.trim().is_empty(), "the tests need gitleaks on PATH");
    t.tool(
        "gitleaks",
        &format!("#!/bin/sh\nexec {} \"$@\"\n", real.trim()),
    );
    t
}

/// Runs the hook on a Bash call of `command` in the repo; returns its standard output.
fn guard(t: &T, command: &str) -> String {
    guard_in(t, &t.repo, command)
}

/// Runs the hook on a Bash call of `command` whose working directory is `cwd`.
fn guard_in(t: &T, cwd: &std::path::Path, command: &str) -> String {
    let input = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {"command": command},
        "cwd": cwd,
    });
    let mut c = t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo);
    let mut child = c
        .arg("_guard")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.to_string().as_bytes()).unwrap();
    drop(stdin);
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success());
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn denied(out: &str) -> bool {
    out.contains(r#""permissionDecision":"deny""#)
}

#[test]
fn blocks_a_comment_with_a_token_in_the_command() {
    let t = repo();
    let out = guard(&t, &format!("gh issue comment 7 --body 'key {}'", token()));
    assert!(denied(&out) && out.contains("gitleaks"), "{out}");
    assert!(!out.contains(&token()), "{out}");
}

#[test]
fn blocks_a_pr_whose_body_file_has_a_token() {
    let t = repo();
    t.write("../body.md", &format!("key {}\n", token()));
    for command in [
        "gh pr create --title t --body-file ../body.md",
        "gh pr edit 9 --body-file=../body.md",
        "gh api -X PATCH repos/o/r/issues/comments/1 -F body=@../body.md",
    ] {
        assert!(denied(&guard(&t, command)), "{command}");
    }
}

#[test]
fn blocks_a_push_of_a_commit_with_a_token() {
    let t = repo();
    t.write("config.txt", &format!("key = \"{}\"\n", token()));
    t.sh(
        &t.repo,
        "git checkout -qb s10x/7 && git add . && git commit -qm c",
    );
    for command in [
        "git push -u origin s10x/7",
        "git push",
        "git --no-pager push origin s10x/7",
        "/usr/bin/git -c push.default=current -C . push",
    ] {
        assert!(denied(&guard(&t, command)), "{command}");
    }
    // A push of another branch also sends this one, as `git push --all` does.
    t.sh(&t.repo, "git checkout -q main");
    assert!(denied(&guard(&t, "git push --all origin")));
    // A commit on a detached HEAD is on no branch.
    t.sh(
        &t.repo,
        "git checkout -q --detach s10x/7 && git branch -qD s10x/7",
    );
    assert!(denied(&guard(&t, "git push origin HEAD:refs/heads/s10x/8")));
}

#[test]
fn blocks_commands_that_cd_into_the_repo() {
    let t = repo();
    let outside = &t.root;
    let repo = t.repo.display().to_string();
    for command in [
        format!("cd repo && gh issue comment 7 --body 'key {}'", token()),
        format!("cd {repo} && gh issue comment 7 --body 'key {}'", token()),
    ] {
        assert!(denied(&guard_in(&t, outside, &command)), "{command}");
    }
    t.write("config.txt", &format!("key = \"{}\"\n", token()));
    t.sh(
        &t.repo,
        "git checkout -qb s10x/7 && git add . && git commit -qm c",
    );
    assert!(denied(&guard_in(&t, outside, "cd repo && git push")));
}

#[test]
fn blocks_a_body_file_named_by_a_glob() {
    let t = repo();
    t.write("../to1.md", &format!("key {}\n", token()));
    for command in [
        "gh issue comment 7 --body-file ../to?.md",
        "gh issue comment 7 --body-file ../t*.md",
        "gh issue comment 7 --body-file=../to[0-9].md",
        "gh gist create ../to?.md",
        "gh pr create --title x --body \"$(cat ../to?.md)\"",
        "gh issue comment 7 --body-file \"../to\"?.md",
        "gh issue comment 7 --body it\\'s --body-file ../to?.md",
        "gh pr create --title x --body \"`cat ../to?.md`\"",
    ] {
        assert!(denied(&guard(&t, command)), "{command}");
    }
}

#[test]
fn lets_clean_commands_through() {
    let t = repo();
    // A glob in the text of a post names no file, as in a shell, where it is quoted.
    t.write("fixture.txt", &format!("key {}\n", token()));
    for command in [
        "gh issue comment 7 --body '* done'",
        "gh issue comment 7 --body 'Can you check, @fix*?'",
        "gh issue comment 7 --body \\*.txt",
        // A here-document's text is not expanded, also inside a quoted `$(`.
        "gh pr create --title x --body \"$(cat <<'EOF'\n## Summary\n* done\nEOF\n)\"",
        "gh issue comment 7 --body-file - <<-EOF\n\t* done\n\tEOF\ngh issue comment 7 --body '* done'",
    ] {
        assert_eq!(guard(&t, command), "", "{command}");
    }
    std::fs::remove_file(t.repo.join("fixture.txt")).unwrap();
    t.write("../body.md", "plain text\n");
    t.write("a.txt", "plain\n");
    t.sh(
        &t.repo,
        "git checkout -qb s10x/7 && git add . && git commit -qm c",
    );
    for command in [
        "gh pr create --title t --body-file ../body.md",
        "git push -u origin s10x/7",
        "ls",
    ] {
        assert_eq!(guard(&t, command), "", "{command}");
    }
    for command in [
        "cd repo && gh pr create --title t --body-file ../body.md",
        "cd repo && git push -u origin s10x/7",
    ] {
        assert_eq!(guard_in(&t, &t.root, command), "", "{command}");
    }
}

#[test]
fn blocks_when_gitleaks_cannot_run() {
    let t = repo();
    t.missing("gitleaks");
    assert!(denied(&guard(&t, "gh issue comment 7 --body hi")));
    // Other commands need no gitleaks.
    assert_eq!(guard(&t, "ls"), "");
}

#[test]
fn leaves_repos_without_s10x_alone() {
    let t = T::new("guard");
    let out = guard(&t, &format!("gh issue comment 7 --body '{}'", token()));
    assert_eq!(out, "");
}
