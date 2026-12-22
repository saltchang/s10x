// Integration tests for the secret scan, with the real gitleaks that scripts/check.sh requires: the plugin's PreToolUse
// hook `hooks/guard.sh`, which runs `s10x _guard`, and the git pre-push hook that `s10x init` writes.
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
    t.s10x_on_path();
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
    let (code, out) = hook(t, cwd, input.to_string().as_bytes());
    assert_eq!(code, 0, "{out}");
    out
}

/// Runs the hook as Claude Code does, in `cwd` with `input` on standard input; returns its exit code and output.
/// Exit code 2 blocks the command, and Claude Code shows the agent the standard error.
fn hook(t: &T, cwd: &std::path::Path, input: &[u8]) -> (i32, String) {
    let mut child = t
        .cmd("sh", cwd)
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../hooks/guard.sh"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let o = child.wait_with_output().unwrap();
    let text = [o.stdout, o.stderr].concat();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// The hook's input for a Bash call of `command`.
fn input(command: &str) -> Vec<u8> {
    serde_json::json!({"tool_input": {"command": command}})
        .to_string()
        .into_bytes()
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

#[test]
fn scans_a_file_that_is_not_utf8() {
    let t = repo();
    let text = format!("key {}\n", token());
    let latin = [b"caf\xe9 ", text.as_bytes()].concat();
    let utf16: Vec<u8> = std::iter::once(0xfeff)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    for bytes in [latin, utf16] {
        std::fs::write(t.repo.join("body.md"), bytes).unwrap();
        assert!(denied(&guard(&t, "gh pr create --body-file body.md")));
    }
    std::fs::write(t.repo.join("body.md"), b"caf\xe9\n").unwrap();
    assert_eq!(guard(&t, "gh pr create --body-file body.md"), "");
}

#[test]
fn blocks_a_file_it_cannot_scan() {
    let t = repo();
    let f = std::fs::File::create(t.repo.join("big.txt")).unwrap();
    f.set_len((10 << 20) + 1).unwrap();
    let out = guard(&t, "gh gist create big.txt");
    assert!(denied(&out) && out.contains("larger than 10 MB"), "{out}");
}

#[test]
fn blocks_when_s10x_cannot_run_the_scan() {
    let t = repo();
    let blocked = |cwd: &std::path::Path, command: &str| {
        let (code, out) = hook(&t, cwd, &input(command));
        assert!(
            code == 0 || out.contains("s10x blocked this command"),
            "{out}"
        );
        code == 2
    };
    // Not on PATH, then a version without `_guard`.
    std::fs::remove_file(t.root.join("bin/s10x")).unwrap();
    for _ in 0..2 {
        for command in [
            "git push",
            "git -C . push origin x",
            "ls\ngh issue comment 7 --body hi",
            "/usr/bin/gh pr list",
        ] {
            assert!(blocked(&t.repo, command), "{command}");
        }
        for command in ["ls", "git status", "cat high.txt ghost", "cargo test"] {
            assert!(!blocked(&t.repo, command), "{command}");
        }
        assert!(blocked(&t.root, "cd repo && git push"));
        assert!(blocked(&t.root, "git -C repo push"));
        // A directory that is not in a repo s10x init ran in.
        assert!(!blocked(&t.root, "git push && gh pr list"));
        t.tool(
            "s10x",
            "#!/bin/sh\necho 'unrecognized subcommand' >&2\nexit 2\n",
        );
    }
}

#[test]
fn blocks_input_it_cannot_parse() {
    let t = repo();
    for (text, code) in [
        (r#"{"tool_input":{"command":"gh pr create --title "x"#, 2),
        (r#"{"tool_input":{"command":"git push"#, 2),
        (r#"{"tool_input":{"command":"ls "x"#, 0),
    ] {
        let (got, out) = hook(&t, &t.repo, text.as_bytes());
        assert_eq!(got, code, "{text}: {out}");
        assert!(code == 0 || out.contains("cannot parse"), "{out}");
    }
    let (code, _) = hook(&t, &t.root, b"gh");
    assert_eq!(code, 0);
}

/// A repo with the git pre-push hook that `s10x init` writes, and `previous` as the hook that was there before.
fn with_pre_push(previous: Option<&str>) -> T {
    let t = repo();
    let hook = t.repo.join(".git/hooks/pre-push");
    std::fs::remove_file(&hook).unwrap();
    if let Some(text) = previous {
        std::fs::write(&hook, text).unwrap();
        t.sh(&t.repo, "chmod +x .git/hooks/pre-push");
    }
    // The real gitleaks reports a version as init needs it.
    t.s10x(&t.repo, &["init", "--noconfirm"]);
    assert!(std::fs::read_to_string(&hook)
        .unwrap()
        .contains("s10x _pre-push"));
    t
}

/// Runs a script that pushes `args`; returns whether the push succeeded, with its output.
fn push(t: &T, args: &str) -> (bool, String) {
    t.write("../push.sh", &format!("git push {args}\n"));
    let mut c = t.cmd("sh", &t.repo);
    c.arg("../push.sh");
    common::output(c)
}

#[test]
fn a_push_in_a_script_is_scanned() {
    let t = with_pre_push(None);
    t.sh(
        &t.repo,
        "git checkout -qb clean && git commit -q --allow-empty -m c",
    );
    t.sh(&t.repo, "git worktree add -q ../wt -b leak");
    t.write("../wt/config.txt", &format!("key = \"{}\"\n", token()));
    t.sh(&t.root.join("wt"), "git add . && git commit -qm 'my c'");
    for args in [
        "origin leak",
        "origin leak:other",
        "origin 'leak^{/my c}:refs/heads/x'",
    ] {
        let (ok, out) = push(&t, args);
        assert!(!ok && out.contains("s10x blocked this push"), "{out}");
        assert!(!out.contains(&token()), "{out}");
    }
    // A leak on another branch does not stop a push that leaves it out.
    let (ok, out) = push(&t, "origin clean");
    assert!(ok, "{out}");
    let (ok, out) = push(&t, "origin --delete clean");
    assert!(ok, "{out}");
    // Without s10x, nothing can scan the push.
    std::fs::remove_file(t.root.join("bin/s10x")).unwrap();
    let (ok, out) = push(&t, "origin clean");
    assert!(!ok && out.contains("s10x is not on PATH"), "{out}");
}

#[test]
fn a_push_still_runs_the_hook_that_was_there() {
    let t = with_pre_push(Some(
        "#!/bin/sh\necho \"$1 $(cat)\" > ../ran\n[ ! -f ../fail ]\n",
    ));
    t.sh(
        &t.repo,
        "git checkout -qb clean && git commit -q --allow-empty -m c",
    );
    t.write("../fail", "");
    assert!(!push(&t, "origin clean").0);
    std::fs::remove_file(t.root.join("fail")).unwrap();
    let (ok, out) = push(&t, "origin clean");
    assert!(ok, "{out}");
    let ran = t.read("../ran");
    assert!(ran.starts_with("origin refs/heads/clean "), "{ran}");
    // A second init leaves both hooks as they are.
    let (_, out) = t.s10x(&t.repo, &["init", "--noconfirm"]);
    assert!(!out.contains("pre-push (new)"), "{out}");
    assert!(push(&t, "origin clean:again").0);
}

#[test]
fn leaves_a_shared_hooks_directory_alone() {
    let t = repo();
    t.sh(
        &t.repo,
        "mkdir ../hooks && git config core.hooksPath ../hooks",
    );
    let (_, out) = t.s10x(&t.repo, &["init", "--noconfirm"]);
    assert!(!t.root.join("hooks/pre-push").exists());
    let line = common::item(&out, "pre-push hook");
    assert!(
        line.starts_with('✗') && line.contains("core.hooksPath"),
        "{out}"
    );
    // The line that doctor gives, in the user's own hook, scans the push.
    let fix = line.split_once("pre-push: ").unwrap().1;
    t.write("../hooks/pre-push", &format!("#!/bin/sh\n{fix}\n"));
    t.sh(&t.repo, "chmod +x ../hooks/pre-push");
    let (_, out) = t.s10x(&t.repo, &["doctor"]);
    assert!(
        common::item(&out, "pre-push hook").starts_with('✓'),
        "{out}"
    );
    t.write("config.txt", &format!("key = \"{}\"\n", token()));
    t.sh(
        &t.repo,
        "git checkout -qb leak && git add . && git commit -qm c",
    );
    assert!(!push(&t, "origin leak").0);
}

#[test]
fn a_shared_hook_scans_nothing_without_s10x_init() {
    let t = repo();
    std::fs::remove_file(t.repo.join(".git/s10x-init")).unwrap();
    t.write("config.txt", &format!("key = \"{}\"\n", token()));
    t.sh(
        &t.repo,
        "git checkout -qb leak && git add . && git commit -qm c",
    );
    let (ok, out) = t.s10x(&t.repo, &["_pre-push"]);
    assert!(ok, "{out}");
}
