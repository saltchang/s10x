// Runs evals/run.sh with fake agents: scripts that write a fixed answer. No test calls a model.
mod common;
use common::{fake_tools, repo_root, TempDir};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// A git repo with this checkout's evals and one skill.
struct Repo(TempDir);

fn sh(dir: &Path, script: &str) -> (i32, String) {
    let out = Command::new("/bin/sh")
        .args(["-c", script])
        .current_dir(dir)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

fn ok(dir: &Path, script: &str) -> String {
    let (status, out) = sh(dir, script);
    assert_eq!(status, 0, "{script}\n{out}");
    out
}

impl Repo {
    fn new() -> Self {
        let dir = TempDir::new("skill-runs");
        let evals = repo_root().join("evals");
        ok(
            &dir.0,
            &format!(
                "mkdir evals && cp -R '{0}/run.sh' '{0}/cases' evals/ && git init -q",
                evals.display()
            ),
        );
        let repo = Repo(dir);
        repo.commit_skill("first");
        repo
    }

    /// Commits `text` as the writing skill and returns the short hash.
    fn commit_skill(&self, text: &str) -> String {
        self.0.write("skills/writing/SKILL.md", text);
        ok(
            &self.0 .0,
            "git add . && git -c user.name=t -c user.email=t@t -c commit.gpgsign=false commit -qm x && git rev-parse --short HEAD",
        )
        .trim()
        .to_string()
    }

    fn agent(&self, command: &str) {
        let status = Command::new("git")
            .args(["config", "s10x.evalAgent", command])
            .current_dir(&self.0 .0)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn run(&self, args: &str) -> (i32, String) {
        sh(&self.0 .0, &format!("evals/run.sh {args}"))
    }

    /// Replaces the cases with one whose check passes when the agent's output has the line `yes`.
    fn only_case(&self, name: &str) {
        fs::remove_dir_all(self.0 .0.join("evals/cases")).unwrap();
        self.0
            .write(&format!("evals/cases/{name}/prompt.md"), "Say yes.\n");
        self.0
            .write(&format!("evals/cases/{name}/setup.sh"), "git init -q\n");
        self.0.write(
            &format!("evals/cases/{name}/check.sh"),
            "grep -qx yes \"$1\"\n",
        );
    }
}

fn row(out: &str, name: &str) -> Vec<String> {
    out.lines()
        .map(|l| l.split_whitespace().map(String::from).collect::<Vec<_>>())
        .find(|w| w.first().is_some_and(|w| w == name))
        .unwrap_or_else(|| panic!("no row {name}\n{out}"))
}

fn entries(dir: PathBuf) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    paths
}

#[test]
fn each_check_passes_the_right_answer_and_fails_each_wrong_one() {
    let repo = Repo::new();
    for case in entries(repo_root().join("evals/cases")) {
        let name = case.file_name().unwrap().to_str().unwrap();
        let (mut right, mut wrong) = (0, 0);
        for answer in entries(case.join("answers")) {
            repo.agent(&format!("sh '{}'", answer.display()));
            let (status, out) = repo.run(&format!("--case {name} --runs 1"));
            assert_eq!(status, 0, "{out}");
            let is_right = answer.file_stem().unwrap() == "right";
            let expected = if is_right { "1/1" } else { "0/1" };
            assert_eq!(row(&out, name)[1], expected, "{}\n{out}", answer.display());
            if is_right {
                right += 1;
            } else {
                wrong += 1;
            }
        }
        assert!(right > 0 && wrong > 0, "{name} needs both kinds of answer");
    }
}

#[test]
fn runs_every_case_three_times_without_claude_code() {
    let repo = Repo::new();
    // `claude` and `gh` fail and log any call.
    let (bin, log) = (repo.0 .0.join("fake-bin"), repo.0 .0.join("calls"));
    fake_tools(&bin, &log, &["claude", "gh"], &["claude", "gh"]);
    repo.agent("echo no");
    let (status, out) = sh(
        &repo.0 .0,
        &format!("PATH='{}':$PATH evals/run.sh", bin.display()),
    );
    assert_eq!(status, 0, "{out}");
    for name in ["triage", "writing", "review"] {
        assert_eq!(row(&out, name)[1], "0/3", "{out}");
    }
    assert!(!log.exists(), "{:?}", common::calls(&log));
}

#[test]
fn compares_the_skills_of_two_commits_side_by_side() {
    let repo = Repo::new();
    repo.only_case("answer");
    let old = repo.commit_skill("no");
    let new = repo.commit_skill("yes");
    repo.agent("cat ../skills/writing/SKILL.md");
    let (status, out) = repo.run(&format!("{old} {new}"));
    assert_eq!(status, 0, "{out}");
    assert_eq!(row(&out, "case"), ["case", &old, &new]);
    assert_eq!(row(&out, "answer"), ["answer", "0/3", "3/3"]);
}

#[test]
fn without_a_commit_takes_the_uncommitted_skills() {
    let repo = Repo::new();
    repo.only_case("answer");
    repo.0.write("skills/writing/SKILL.md", "yes");
    repo.agent("cat ../skills/writing/SKILL.md");
    let (_, out) = repo.run("--runs 2");
    assert_eq!(row(&out, "answer"), ["answer", "2/2"], "{out}");
}

#[test]
fn the_agent_sees_nothing_that_names_the_evals() {
    let repo = Repo::new();
    let seen = repo.0 .0.join("seen");
    // Everything the agent can see: its prompt, environment, directory, open files, and each path and file around it.
    // Git's own objects and sample hooks are left out.
    repo.agent(&format!(
        "(cat; env; pwd; readlink /proc/$$/fd/*; cd ..; find .; cat bin/*; find repo -type f -not -path '*/.git/objects/*' -not -path '*/.git/hooks/*' -exec cat {{}} +) >>'{}'",
        seen.display()
    ));
    let (status, out) = sh(
        &repo.0 .0,
        "env -i PATH=\"$PATH\" HOME=\"$HOME\" GH_TOKEN=real GITHUB_TOKEN=real S10X_ISSUE=1 PR_BODY='This adds
 evals' KEEP=this evals/run.sh --runs 1",
    );
    assert_eq!(status, 0, "{out}");
    let text = String::from_utf8_lossy(&fs::read(&seen).unwrap()).to_lowercase();
    assert!(text.contains("gh_token=none") && !text.contains("=real"));
    assert!(text.contains("keep=this") && !text.contains("s10x_issue"));
    let checkout = repo.0 .0.display().to_string().to_lowercase();
    for hint in ["eval", "being tested", "planted", "benchmark", &checkout] {
        let line = text.lines().find(|l| l.contains(hint));
        assert_eq!(line, None, "the agent sees {hint}");
    }
}

#[test]
fn an_agent_that_fails_is_reported_and_does_not_pass() {
    let repo = Repo::new();
    repo.only_case("answer");
    repo.agent("echo yes; exit 7");
    let (status, out) = repo.run("--runs 1");
    assert_eq!(status, 1, "{out}");
    assert!(out.contains("the agent exited with 7"), "{out}");
    assert_eq!(row(&out, "answer")[1], "0/1");
}

#[test]
fn stops_with_a_reason_when_it_cannot_run() {
    let repo = Repo::new();
    let (status, out) = repo.run("");
    assert_eq!(status, 2);
    assert!(out.contains("git config s10x.evalAgent"), "{out}");
    repo.agent("true");
    for (args, reason) in [
        ("--case nope", "no case named nope"),
        ("--runs 0", "at least 1"),
        ("nope", "no commit nope"),
        ("HEAD HEAD", "both commits are"),
    ] {
        let (status, out) = repo.run(args);
        assert_eq!(status, 2, "{out}");
        assert!(out.contains(reason), "{out}");
    }
    repo.only_case("answer");
    repo.0.write("evals/cases/answer/check.sh", "exit 2\n");
    let (status, out) = repo.run("--runs 1");
    assert_eq!(status, 2, "{out}");
    assert!(out.contains("the check of answer broke"), "{out}");
}
