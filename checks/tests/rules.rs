mod common;
use common::TempDir;
use regex::Regex;
use std::process::Command;

fn skill(name: &str, body: &str, description: &str) -> String {
    format!("---\nname: {name}\ndescription: {description}\n---\n\n{body}")
}

#[derive(Default)]
struct Case<'a> {
    files: &'a [(&'a str, &'a str)],
    message: Option<&'a str>,
    env: &'a [(&'a str, &'a str)],
    /// Runs the checks without a base.
    text_only: bool,
}

// Builds a repo with skill `a` on main, commits `files` on a branch with `message`, and runs the rule check.
fn run(case: Case) -> (i32, String) {
    let dir = TempDir::new("check-rules");
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .args(args)
            .current_dir(&dir.0)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "test"]);
    dir.write(
        "skills/a/SKILL.md",
        &skill("a", "Run the `s10x:a` skill.\n", "Does a thing."),
    );
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "chore: init"]);
    git(&["checkout", "-q", "-b", "topic"]);
    for (path, text) in case.files {
        dir.write(path, text);
    }
    git(&["add", "."]);
    git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        case.message.unwrap_or("feat: change\n\nRefs #1"),
    ]);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_s10x-checks"));
    if !case.text_only {
        cmd.arg("main");
    }
    cmd.current_dir(&dir.0)
        .env_remove("PR_TITLE")
        .env_remove("PR_BODY");
    for (k, v) in case.env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

fn assert_match(out: &str, pattern: &str) {
    assert!(
        Regex::new(pattern).unwrap().is_match(out),
        "/{pattern}/ not in:\n{out}"
    );
}

#[test]
fn passes_when_everything_follows_the_rules() {
    let (status, out) = run(Case {
        message: Some("fix: typo\n\nfixes the typo\n\nRefs #99999"),
        env: &[
            ("PR_TITLE", "feat(ci): add repo checks"),
            ("PR_BODY", "Adds checks.\n\nRefs #1"),
        ],
        ..Case::default()
    });
    assert_eq!(status, 0, "{out}");
}

#[test]
fn fails_when_the_name_differs_from_the_directory() {
    let text = skill("bar", "Run the `s10x:a` skill.\n", "Does a thing.");
    let (status, out) = run(Case {
        files: &[("skills/foo/SKILL.md", &text)],
        ..Case::default()
    });
    assert_eq!(status, 1);
    assert_match(&out, r"skills/foo/SKILL\.md");
}

#[test]
fn fails_when_the_description_is_missing_or_empty() {
    for text in [
        "---\nname: foo\n---\n".to_string(),
        skill("foo", "", ""),
        skill("foo", "", "\"\""),
    ] {
        let (status, out) = run(Case {
            files: &[("skills/foo/SKILL.md", &text)],
            ..Case::default()
        });
        assert_eq!(status, 1, "{text}");
        assert_match(&out, r"skills/foo/SKILL\.md.*description");
    }
}

#[test]
fn fails_on_a_reference_to_a_missing_skill_naming_file_and_line() {
    let text = skill("foo", "ok\nRun the `s10x:nope` skill.\n", "Does a thing.");
    let (status, out) = run(Case {
        files: &[("skills/foo/SKILL.md", &text)],
        ..Case::default()
    });
    assert_eq!(status, 1);
    assert_match(&out, r"skills/foo/SKILL\.md:7: .*s10x:nope");
}

#[test]
fn accepts_slash_command_references_and_placeholders() {
    let text = skill(
        "foo",
        "Run /s10x:a 1, or the `s10x:<name>` skill.\n",
        "Does a thing.",
    );
    let (status, out) = run(Case {
        files: &[("skills/foo/SKILL.md", &text)],
        ..Case::default()
    });
    assert_eq!(status, 0, "{out}");
}

#[test]
fn fails_on_chinese_characters_in_skills_naming_file_and_line() {
    let (status, out) = run(Case {
        files: &[("skills/a/notes.md", "ok\n中文\n")],
        ..Case::default()
    });
    assert_eq!(status, 1);
    assert_match(&out, r"skills/a/notes\.md:2: ");
}

#[test]
fn fails_on_local_absolute_paths_in_skills() {
    for path in ["/home/me/x", "/root/x", "/Users/me/x"] {
        let text = format!("see {path}\n");
        let (status, out) = run(Case {
            files: &[("skills/a/notes.md", &text)],
            ..Case::default()
        });
        assert_eq!(status, 1, "{path}");
        assert_match(&out, r"skills/a/notes\.md:1: ");
    }
}

#[test]
fn accepts_relative_paths_that_contain_home() {
    let files = [("skills/a/notes.md", "see docs/home/x and ~/home/x\n")];
    let (status, out) = run(Case {
        files: &files,
        ..Case::default()
    });
    assert_eq!(status, 0, "{out}");
}

#[test]
fn fails_on_a_closing_keyword_in_a_commit_message() {
    for message in [
        "fix: x\n\nFixes #99999",
        "fix: x\n\ncloses: owner/repo#2",
        "fix: x\n\nResolved https://github.com/o/r/issues/3",
    ] {
        let (status, out) = run(Case {
            message: Some(message),
            ..Case::default()
        });
        assert_eq!(status, 1, "{message}");
        assert_match(&out, r"commit [0-9a-f]{7}");
    }
}

#[test]
fn fails_on_a_closing_keyword_in_the_pr_body() {
    let (status, out) = run(Case {
        env: &[("PR_BODY", "Done.\n\nFixes #99999")],
        ..Case::default()
    });
    assert_eq!(status, 1);
    assert_match(&out, "PR body");
}

#[test]
fn fails_on_a_pr_title_that_is_not_a_conventional_commit() {
    for title in ["Add lint", "feat add lint", "Feat: x", "feat(): x"] {
        let (status, out) = run(Case {
            env: &[("PR_TITLE", title)],
            ..Case::default()
        });
        assert_eq!(status, 1, "{title}");
        assert_match(&out, "PR title");
    }
}

#[test]
fn accepts_conventional_commit_pr_titles() {
    for title in [
        "feat(ci): add repo checks",
        "fix!: drop x",
        "docs(open-spec)!: x",
    ] {
        let (status, out) = run(Case {
            env: &[("PR_TITLE", title)],
            ..Case::default()
        });
        assert_eq!(status, 0, "{title}\n{out}");
    }
}

#[test]
fn skips_the_pr_title_check_when_the_title_is_empty() {
    let (status, out) = run(Case {
        env: &[("PR_TITLE", ""), ("PR_BODY", "")],
        ..Case::default()
    });
    assert_eq!(status, 0, "{out}");
}

#[test]
fn checks_only_the_pr_title_and_body_without_a_base() {
    let files = [("skills/a/notes.md", "Run the `s10x:nope` skill.\n")];
    for (title, expected) in [("feat: x", 0), ("Add x", 1)] {
        let (status, out) = run(Case {
            files: &files,
            message: Some("feat: x\n\nFixes #1"),
            env: &[("PR_TITLE", title)],
            text_only: true,
        });
        assert_eq!(status, expected, "{title}\n{out}");
        assert!(!out.contains("nope") && !out.contains("commit"), "{out}");
    }
}

#[test]
fn accepts_a_long_sentence_in_a_skill_and_in_agents_md() {
    let long = format!("{}.\n", "word ".repeat(60).trim_end());
    let text = skill("a", &long, "Does a thing.");
    let (status, out) = run(Case {
        files: &[("skills/a/SKILL.md", &text), ("AGENTS.md", &long)],
        ..Case::default()
    });
    assert_eq!(status, 0, "{out}");
}

#[test]
fn matches_word_characters_as_ascii_only() {
    let files = [("skills/a/notes.md", "see é/home/me/x\n")];
    let (status, out) = run(Case {
        files: &files,
        ..Case::default()
    });
    assert_eq!(status, 1, "{out}");
    assert_match(&out, r"skills/a/notes\.md:1: ");
    let (status, out) = run(Case {
        env: &[("PR_TITLE", "feat(é): x")],
        ..Case::default()
    });
    assert_eq!(status, 1, "{out}");
    assert_match(&out, "PR title");
}
