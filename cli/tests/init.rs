// Integration tests for `s10x init`.
mod common;
use common::{item, LABELS, PROFILE, T};
use std::fs;

fn init(t: &T, input: &str) -> (bool, String) {
    // The pre-push hook that init writes runs s10x.
    t.s10x_on_path();
    t.s10x_tty(&t.repo, &["init"], input)
}

fn record(t: &T) -> bool {
    t.repo.join(".git/s10x-init").exists()
}

fn repos(t: &T) -> String {
    fs::read_to_string(t.root.join("home/.config/s10x/repos")).unwrap_or_default()
}

fn labels(t: &T) -> String {
    fs::read_to_string(t.fake.join("gh/labels")).unwrap_or_default()
}

/// The one-line command init prints to merge its files through a PR.
fn commands(out: &str) -> String {
    out.lines()
        .find(|l| l.starts_with("cd "))
        .unwrap_or_else(|| panic!("no commands:\n{out}"))
        .to_string()
}

/// Nothing init writes is there: repo files, labels, exclude entry and init record.
fn untouched(t: &T) {
    assert_eq!(t.sh(&t.repo, "git status --porcelain --ignored"), "");
    assert_eq!(labels(t), "");
    assert!(!t.read(".git/info/exclude").contains(".worktrees/"));
    assert!(!record(t));
}

/// The files the pushed `s10x/init-*` branch changes from origin's main.
fn pushed_files(t: &T) -> String {
    let pushed = t.sh(
        &t.root,
        "git -C origin.git for-each-ref --format='%(refname:short)' 'refs/heads/s10x/init-*'",
    );
    t.sh(
        &t.root,
        &format!("git -C origin.git diff --name-only main {pushed}"),
    )
}

/// Merges init's files into origin's main as a PR would, then updates the clone.
fn merge(t: &T, out: &str) {
    t.sh(&t.repo, &commands(out));
    t.sh(&t.root, "cd origin.git && b=$(git for-each-ref --sort=-creatordate --count=1 --format='%(refname:short)' 'refs/heads/s10x/init-*') && git update-ref refs/heads/main \"refs/heads/$b\" && git update-ref -d \"refs/heads/$b\"");
    t.sh(&t.repo, "git pull -q --ff-only");
}

// 執行前的檢查

#[test]
fn needs_a_github_origin() {
    let t = T::new("init");
    t.sh(
        &t.repo,
        "git remote set-url origin https://gitlab.com/o/r.git",
    );
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("GitHub Enterprise"), "{out}");
    assert!(out.contains("gh auth login --hostname gitlab.com"), "{out}");
    untouched(&t);
}

#[test]
fn needs_gh_to_use_origin() {
    let t = T::new("init");
    t.gh("default_repo", "up/r");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("gh repo set-default github.com/o/r"), "{out}");
    assert!(!t.log().contains("label create"), "{}", t.log());
    untouched(&t);
}

#[test]
fn needs_the_default_branch_up_to_date() {
    let t = T::new("init");
    t.sh(&t.root, "git clone -q https://github.com/o/r.git other && cd other && touch .s10x.toml && git add . && git commit -qm s && git push -q origin main");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("pull --ff-only"), "{out}");
    assert!(!t.repo.join(".s10x.toml").exists());
    untouched(&t);
}

#[test]
fn needs_the_default_branch_checked_out() {
    let t = T::new("init");
    t.sh(&t.repo, "git switch -qc work");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("switch 'main'"), "{out}");
    untouched(&t);
}

// 檢查依賴

#[test]
fn lists_every_missing_dependency() {
    let t = T::new("init");
    t.missing("gitleaks");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("gitleaks: https://"), "{out}");
    untouched(&t);
}

#[test]
fn needs_gh_login() {
    let t = T::new("init");
    t.gh("logged_out", "x");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("gh auth login --hostname github.com"), "{out}");
    untouched(&t);
}

#[test]
fn sets_up_a_github_enterprise_repo() {
    let t = T::new("init");
    t.on_ghe();
    t.gh("hosts", "github.com\nghe.example.com");
    init(&t, "y\n");
    let log = t.log();
    assert!(log.contains("api user --hostname ghe.example.com"), "{log}");
    assert!(
        log.contains("label create needs:human -R ghe.example.com/o/r"),
        "{log}"
    );
}

#[test]
fn needs_write_access() {
    let t = T::new("init");
    t.gh("repo", "PRIVATE o READ main");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    for part in [
        "github.com",
        "account o",
        "gh auth switch --hostname github.com",
    ] {
        assert!(out.contains(part), "{part}: {out}");
    }
    assert!(!t.log().contains("label create"), "{}", t.log());
    untouched(&t);
}

#[test]
fn needs_a_default_branch() {
    let t = T::new("init");
    // gh prints a trailing space when origin has no default branch.
    t.gh("repo", "PRIVATE o ADMIN ");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(
        out.contains("origin has no default branch yet: push the first commit first"),
        "{out}"
    );
    assert!(!out.contains("cannot write"), "{out}");
    untouched(&t);
}

// 寫入前確認

#[test]
fn writes_after_approval() {
    let t = T::new("init");
    let head = t.sh(&t.repo, "git rev-parse HEAD");
    let (ok, out) = init(&t, "y\n");
    assert!(
        !ok,
        "doctor still fails before the files reach main:\n{out}"
    );
    assert!(out.contains("+## s10x") && out.contains("[Y/n]"), "{out}");
    for l in LABELS {
        assert!(labels(&t).lines().any(|x| x == l), "{out}");
    }
    assert!(t.read("AGENTS.md").contains("## s10x\n"));
    assert_eq!(t.read("CLAUDE.md"), "@AGENTS.md\n");
    assert!(t
        .read(".git/info/exclude")
        .lines()
        .any(|l| l == ".worktrees/"));
    assert!(record(&t));
    assert_eq!(t.sh(&t.repo, "git rev-parse HEAD"), head);
    assert!(
        item(&out, "s10x files on the default branch").starts_with("✗"),
        "{out}"
    );
}

#[test]
fn a_refusal_writes_nothing() {
    let t = T::new("init");
    let (ok, out) = init(&t, "n\n");
    assert!(!ok);
    assert!(out.contains("+## s10x"), "{out}");
    untouched(&t);
    assert!(!t.log().contains("label create"));
}

#[test]
fn enter_alone_approves() {
    let t = T::new("init");
    let (_, out) = init(&t, "\n");
    assert!(t.read("AGENTS.md").contains("## s10x\n"), "{out}");
    for l in LABELS {
        assert!(labels(&t).lines().any(|x| x == l), "{out}");
    }
    assert!(record(&t), "{out}");
}

#[test]
fn end_of_input_writes_nothing() {
    let t = T::new("init");
    let (ok, out) = init(&t, "\x04");
    assert!(!ok);
    assert!(out.contains("[Y/n]"), "{out}");
    untouched(&t);
    assert!(!t.log().contains("label create"));
}

#[test]
fn prints_the_changes_without_a_terminal() {
    let t = T::new("init");
    let (ok, out) = t.s10x(&t.repo, &["init"]);
    assert!(!ok);
    assert!(
        out.contains("+## s10x") && out.contains("s10x init --noconfirm"),
        "{out}"
    );
    untouched(&t);
}

#[test]
fn noconfirm_writes_without_a_terminal() {
    let t = T::new("init");
    let (_, out) = t.s10x(&t.repo, &["init", "--noconfirm"]);
    assert!(out.contains("+## s10x") && !out.contains("[Y/n]"), "{out}");
    assert!(t.read("AGENTS.md").contains("## s10x\n"), "{out}");
    for l in LABELS {
        assert!(labels(&t).lines().any(|x| x == l), "{out}");
    }
    assert!(record(&t), "{out}");
}

#[test]
fn noconfirm_asks_nothing_on_a_terminal() {
    let t = T::new("init");
    let (_, out) = t.s10x_tty(&t.repo, &["init", "--noconfirm"], "");
    assert!(out.contains("+## s10x") && !out.contains("[Y/n]"), "{out}");
    assert!(t.read("AGENTS.md").contains("## s10x\n"), "{out}");
    assert!(record(&t), "{out}");
}

#[test]
fn lists_noconfirm_in_the_help() {
    let t = T::new("init");
    let (ok, out) = t.s10x(&t.repo, &["init", "--help"]);
    assert!(ok && out.contains("--noconfirm"), "{out}");
}

#[test]
fn asks_nothing_when_there_is_nothing_to_do() {
    let t = T::new("init");
    t.profile(PROFILE);
    let (_, out) = init(&t, "y\n");
    merge(&t, &out);
    let (ok, out) = init(&t, "");
    assert!(out.contains("nothing to write"), "{out}");
    assert!(!out.contains("[Y/n]"), "{out}");
    assert!(item(&out, "label").starts_with("✓"), "{out}");
    assert!(ok, "{out}");
}

// repo 設定檔

const DISPATCH: &str = "on:\n  workflow_dispatch:\njobs:\n  go:\n    runs-on: x\n";

/// Makes the fake setup agent propose `lint` and `smoke`; None proposes leaving the key out.
fn propose(t: &T, lint: Option<&str>, smoke: Option<&str>) {
    let o = serde_json::json!({
        "lint": lint, "lint_source": "package.json 的 lint script",
        "smoke": smoke, "smoke_source": "repo 沒有正式環境的網址",
    });
    let out = serde_json::json!({"type": "result", "is_error": false, "result": "", "structured_output": o});
    fs::write(t.fake.join("agent.json"), out.to_string()).unwrap();
}

fn config(t: &T) -> toml::Table {
    t.read(".s10x.toml").parse().unwrap()
}

#[test]
fn a_new_repo_config_has_only_comments() {
    let t = T::new("init");
    propose(&t, None, None);
    init(&t, "y\n");
    let text = t.read(".s10x.toml");
    assert!(
        text.contains("# lint =") && text.contains("# smoke ="),
        "{text}"
    );
    assert!(text.contains("/s10x:setup"), "{text}");
    assert!(text.lines().all(|l| l.is_empty() || l.starts_with('#')));
    assert!(!text.contains("approvers"), "{text}");
}

#[test]
fn keeps_the_repo_config() {
    let t = T::new("init");
    t.write(".s10x.toml", "[build]\nlint = \"make lint\"\n");
    t.write(".github/workflows/release.yml", DISPATCH);
    init(&t, "y\n");
    assert_eq!(t.read(".s10x.toml"), "[build]\nlint = \"make lint\"\n");
    assert!(!t.fake.join("agent_prompt").exists());
}

// 填入 workflow

#[test]
fn fills_the_one_dispatchable_workflow() {
    let t = T::new("init");
    t.write(".github/workflows/release.yml", DISPATCH);
    t.write(".github/workflows/deploy.yml", DISPATCH);
    t.write(".github/workflows/deploy-preview.yaml", DISPATCH);
    t.write(".github/workflows/rollback.yml", "on: push\n");
    let (_, out) = init(&t, "y\n");
    assert!(out.contains("+[ship]\n"), "{out}");
    assert!(out.contains("+release = \"release.yml\""), "{out}");
    let text = t.read(".s10x.toml");
    assert!(
        text.contains("# deploy = ") && text.contains("# rollback = "),
        "{text}"
    );
    assert!(text.contains("# [build]"), "{text}");
    assert_eq!(config(&t)["ship"]["release"].as_str(), Some("release.yml"));
}

#[test]
fn skips_a_workflow_named_for_two_uses() {
    let t = T::new("init");
    t.write(".github/workflows/Deploy-Rollback.yml", DISPATCH);
    init(&t, "y\n");
    let text = t.read(".s10x.toml");
    assert!(
        text.contains("# deploy = ") && text.contains("# rollback = "),
        "{text}"
    );
    assert!(config(&t).is_empty(), "{text}");
}

// 呼叫 setup agent

#[test]
fn fills_what_the_setup_agent_proposes() {
    let t = T::new("init");
    propose(&t, Some("npm run lint"), None);
    let (_, out) = init(&t, "y\n");
    assert!(out.contains("+lint = \"npm run lint\""), "{out}");
    assert!(out.contains("package.json 的 lint script"), "{out}");
    assert!(out.contains("repo 沒有正式環境的網址"), "{out}");
    assert_eq!(config(&t)["build"]["lint"].as_str(), Some("npm run lint"));
    assert!(t.read(".s10x.toml").contains("# smoke = "));
    assert_eq!(
        fs::read_to_string(t.fake.join("agent_prompt")).unwrap(),
        "/s10x:setup --propose English"
    );
    let args = fs::read_to_string(t.fake.join("agent_args")).unwrap();
    assert!(
        args.contains("Read,Grep,Glob\n--strict-mcp-config\n"),
        "{args}"
    );
    // The agent's files stay outside the repo.
    assert!(!t
        .sh(&t.repo, "git status --porcelain --ignored")
        .contains("setup"));
}

#[test]
fn reads_the_result_from_verbose_output() {
    let t = T::new("init");
    propose(&t, Some("make lint"), None);
    let result = fs::read_to_string(t.fake.join("agent.json")).unwrap();
    fs::write(
        t.fake.join("agent.json"),
        format!("[{{\"type\":\"system\"}},{result}]"),
    )
    .unwrap();
    init(&t, "y\n");
    assert_eq!(config(&t)["build"]["lint"].as_str(), Some("make lint"));
}

#[test]
fn writes_a_proposal_with_quotes_as_valid_toml() {
    let t = T::new("init");
    let smoke = r#"curl --fail -H "Accept: application/json" https://example.com/healthz \x"#;
    propose(&t, None, Some(smoke));
    init(&t, "y\n");
    assert_eq!(config(&t)["ship"]["smoke"].as_str(), Some(smoke));
}

#[test]
fn keeps_comments_when_the_setup_agent_fails() {
    let t = T::new("init");
    t.plugins(&[("s10x@s10x", false)]);
    t.write(".github/workflows/release.yml", DISPATCH);
    let (_, out) = init(&t, "y\n");
    assert!(
        out.contains("the setup agent cannot propose") && out.contains("s10x plugin"),
        "{out}"
    );
    let text = t.read(".s10x.toml");
    assert!(
        text.contains("# lint =") && text.contains("# smoke ="),
        "{text}"
    );
    assert_eq!(config(&t)["ship"]["release"].as_str(), Some("release.yml"));
    assert_eq!(t.read("CLAUDE.md"), "@AGENTS.md\n");
}

#[test]
fn needs_the_setup_skill_in_the_plugin() {
    let t = T::new("init");
    propose(&t, Some("make lint"), None);
    fs::remove_file(t.fake.join("plugin/skills/setup/SKILL.md")).unwrap();
    let (_, out) = init(&t, "y\n");
    assert!(out.contains("has no setup skill: run s10x update"), "{out}");
    assert!(!out.contains("reading the repo"), "{out}");
    assert!(config(&t).is_empty());
}

#[test]
fn starts_no_setup_agent_without_a_terminal() {
    let t = T::new("init");
    propose(&t, Some("make lint"), None);
    let (ok, out) = t.s10x(&t.repo, &["init"]);
    assert!(!ok);
    assert!(
        out.contains("no terminal, so the setup agent does not start"),
        "{out}"
    );
    assert!(!t.fake.join("agent_prompt").exists());
}

#[test]
fn rejects_a_proposal_that_is_not_one_line() {
    let t = T::new("init");
    propose(&t, Some("npm run lint\nrm -rf /"), None);
    let (_, out) = init(&t, "y\n");
    assert!(out.contains("is not one line of text"), "{out}");
    assert!(config(&t).is_empty());
}

#[test]
fn stops_on_a_broken_repo_config() {
    let t = T::new("init");
    t.write(".s10x.toml", "lint = [");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("format error"), "{out}");
    assert_eq!(t.read(".s10x.toml"), "lint = [");
    assert!(!t.repo.join("AGENTS.md").exists());
    assert_eq!(labels(&t), "");
}

// 建立 label

#[test]
fn creates_only_missing_labels() {
    let t = T::new("init");
    t.labels(&["needs:human"]);
    init(&t, "y\n");
    assert!(!t.log().contains("label create needs:human"), "{}", t.log());
    assert_eq!(t.log().matches("label create stage:").count(), 3);
    assert!(t.log().contains("-R github.com/o/r"), "{}", t.log());
}

// AGENTS.md 的 s10x 段落

#[test]
fn adds_the_section_after_the_users_text() {
    let t = T::new("init");
    t.write("AGENTS.md", "# Mine\n\nRules.\n");
    init(&t, "y\n");
    let text = t.read("AGENTS.md");
    assert!(text.starts_with("# Mine\n\nRules.\n\n## s10x\n"), "{text}");
}

#[test]
fn a_rerun_leaves_agents_md_alone() {
    let t = T::new("init");
    init(&t, "y\n");
    let text = format!("{}\n## s10x: build\n\nRun make.\n", t.read("AGENTS.md"));
    t.write("AGENTS.md", &text);
    let (_, out) = init(&t, "");
    assert!(out.contains("nothing to write"), "{out}");
    assert_eq!(t.read("AGENTS.md"), text);
}

#[test]
fn updates_only_a_stale_section() {
    let t = T::new("init");
    t.write("AGENTS.md", "# A\n\n## s10x\n\nOld.\n\n## Other\n\nKeep.\n");
    init(&t, "y\n");
    let text = t.read("AGENTS.md");
    assert!(text.starts_with("# A\n\n## s10x\n"), "{text}");
    assert!(text.ends_with("\n\n## Other\n\nKeep.\n"), "{text}");
    assert!(!text.contains("Old."), "{text}");
}

#[test]
fn leaves_an_existing_claude_md_alone() {
    let t = T::new("init");
    t.write("CLAUDE.md", "# Mine\n");
    let (_, out) = init(&t, "y\n");
    assert_eq!(t.read("CLAUDE.md"), "# Mine\n");
    let line = item(&out, "s10x files on the default branch");
    assert!(
        line.starts_with("✗") && line.contains("@AGENTS.md"),
        "{out}"
    );
}

// 本機排除清單

#[test]
fn adds_worktrees_evidence_and_rules_to_the_exclude_list() {
    let t = T::new("init");
    t.write(".git/info/exclude", "*.log\n");
    init(&t, "y\n");
    assert_eq!(
        t.read(".git/info/exclude"),
        "*.log\n.worktrees/\n.s10x/evidence/\n.s10x/rules/\n"
    );
}

// 不 commit

#[test]
fn the_printed_commands_open_a_pr_and_leave_main_clean() {
    let t = T::new("init");
    let head = t.sh(&t.repo, "git rev-parse HEAD");
    let (_, out) = init(&t, "y\n");
    assert_eq!(t.sh(&t.repo, "git rev-parse HEAD"), head);
    t.sh(&t.repo, &commands(&out));
    assert_eq!(t.sh(&t.repo, "git branch --show-current"), "main");
    assert_eq!(t.sh(&t.repo, "git status --porcelain"), "");
    assert_eq!(t.sh(&t.repo, "git rev-parse HEAD"), head);
    assert_eq!(t.sh(&t.repo, "git branch --list 's10x/init-*'"), "");
    let files = pushed_files(&t);
    assert_eq!(files, ".s10x.toml\nAGENTS.md\nCLAUDE.md");
    assert!(t.log().contains("gh pr create"), "{}", t.log());
}

#[test]
fn the_commands_include_a_fixed_claude_md() {
    let t = T::new("init");
    t.write("CLAUDE.md", "# Mine\n");
    t.sh(
        &t.repo,
        "git add . && git commit -qm c && git push -q origin main",
    );
    init(&t, "y\n");
    t.write("CLAUDE.md", "# Mine\n\n@AGENTS.md\n");
    let (_, out) = init(&t, "");
    assert!(commands(&out).contains("'CLAUDE.md'"), "{out}");
}

#[test]
fn the_commands_from_an_issue_worktree_leave_it_alone() {
    let t = T::new("init");
    t.s10x_on_path();
    let wt = t.repo.join(".worktrees/s10x/5");
    t.sh(
        &t.repo,
        "git worktree add -q -b s10x/5 .worktrees/s10x/5 && echo wip > .worktrees/s10x/5/wip.txt",
    );
    let (_, out) = t.s10x_tty(&wt, &["init"], "y\n");
    assert!(!wt.join("AGENTS.md").exists());
    t.sh(&wt, &commands(&out));
    assert_eq!(t.sh(&wt, "git branch --show-current"), "s10x/5");
    assert_eq!(t.sh(&wt, "git status --porcelain"), "?? wip.txt");
    let files = pushed_files(&t);
    assert!(
        !files.contains("wip.txt") && files.contains("AGENTS.md"),
        "{files}"
    );
}

#[test]
fn waits_for_an_open_init_pr() {
    let t = T::new("init");
    t.gh("prs", "s10x/init-abc false https://github.com/o/r/pull/3");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(
        out.contains("https://github.com/o/r/pull/3") && out.contains("pull --ff-only"),
        "{out}"
    );
    assert!(!t.repo.join("AGENTS.md").exists());
    assert_eq!(labels(&t), "");
}

#[test]
fn ignores_an_init_pr_from_a_fork() {
    let t = T::new("init");
    t.gh("prs", "s10x/init-1 true https://github.com/o/r/pull/5");
    let (_, out) = init(&t, "y\n");
    assert!(t.repo.join("AGENTS.md").exists(), "{out}");
    assert!(!out.contains("pull/5"), "{out}");
}

#[test]
fn a_later_update_uses_a_new_branch() {
    let t = T::new("init");
    let (_, out) = init(&t, "y\n");
    let first = commands(&out);
    merge(&t, &out);
    let stale = t
        .read("AGENTS.md")
        .replace("## s10x\n\n", "## s10x\n\nOld.\n\n");
    t.write("AGENTS.md", &stale);
    t.sh(&t.repo, "git commit -qam stale && git push -q origin main");
    let (_, out) = init(&t, "y\n");
    let second = commands(&out);
    let branch = |c: &str| {
        c.split("git switch -c ")
            .nth(1)
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .to_string()
    };
    assert_ne!(branch(&first), branch(&second));
    t.sh(&t.repo, &second);
    let pushed = t.sh(
        &t.root,
        &format!("git -C origin.git show {}:AGENTS.md", branch(&second)),
    );
    assert!(!pushed.contains("Old."), "{pushed}");
}

// 記錄這個 clone 已執行 init

#[test]
fn a_failed_write_is_not_recorded_and_resumes() {
    let t = T::new("init");
    t.gh("label_fail", "x");
    let (ok, out) = init(&t, "y\n");
    assert!(!ok);
    assert!(out.contains("HTTP 500"), "{out}");
    assert!(!record(&t));
    assert_eq!(repos(&t), "");
    t.gh("label_fail", "");
    let (_, out) = init(&t, "y\n");
    assert!(
        !out.contains("+## s10x") && out.contains("stage:building"),
        "{out}"
    );
    assert!(record(&t));
}

#[test]
fn records_a_new_clone_of_a_set_up_repo() {
    let t = T::new("init");
    t.profile(PROFILE);
    let (_, out) = init(&t, "y\n");
    merge(&t, &out);
    let other = t.root.join("other");
    t.sh(&t.root, "git clone -q https://github.com/o/r.git other");
    fs::write(t.fake.join("log"), "").unwrap();
    let (ok, out) = t.s10x_tty(&other, &["init"], "y\n");
    assert!(ok, "{out}");
    assert_eq!(t.sh(&other, "git status --porcelain"), "");
    assert!(!t.log().contains("label create"), "{}", t.log());
    assert!(other.join(".git/s10x-init").exists());
    t.s10x_tty(&other, &["init"], "y\n");
    let canon = |p: &std::path::Path| p.canonicalize().unwrap().display().to_string();
    assert_eq!(
        repos(&t),
        format!("{}\n{}\n", canon(&t.repo), canon(&other))
    );
}

// 寫入前確認：PR 會帶上的改動；建立 label：名稱不分大小寫

#[test]
fn shows_uncommitted_edits_the_pr_will_carry() {
    let t = T::new("init");
    t.write("AGENTS.md", "# A\n");
    t.sh(
        &t.repo,
        "git add . && git commit -qm a && git push -q origin main",
    );
    t.write("AGENTS.md", "# A\n\nmy note\n");
    let (_, out) = init(&t, "y\n");
    assert!(out.contains("+my note"), "{out}");
    let c = commands(&out);
    let scan = c.find("gitleaks git --staged").expect(&c);
    assert!(scan < c.find("git switch -c").unwrap(), "{c}");
}

#[test]
fn label_names_match_without_case() {
    let t = T::new("init");
    t.labels(&["Needs:Human"]);
    init(&t, "y\n");
    assert!(!t.log().contains("label create needs:human"), "{}", t.log());
}

// 協助設定 zmx 的 launcher 與 send

const ZMX: (&str, &str) = ("ZMX_SESSION", "s");

fn profile_path(t: &T) -> std::path::PathBuf {
    t.root.join("home/.config/s10x/profile.toml")
}

fn profile(t: &T) -> toml::Table {
    fs::read_to_string(profile_path(t))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn the_suggested_send_fails_without_its_variable_and_sends_nothing() {
    let t = T::new("init");
    // tmux around the zmx session changes nothing.
    t.s10x_tty_env(&[ZMX, ("TMUX", "x")], &t.repo, &["init"], "y\n");
    let send = profile(&t)["send"].as_str().unwrap().to_string();
    t.tool("zmx", "#!/bin/sh\necho \"$@\" >> \"$FAKE/sent\"\n");
    let o = t
        .cmd("sh", &t.repo)
        .args(["-c", &send])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!o.status.success(), "{send}");
    assert!(!t.fake.join("sent").exists(), "{send}");
}

#[test]
fn writes_no_profile_without_zmx_even_in_tmux() {
    let t = T::new("init");
    let (_, out) = t.s10x_tty_env(
        &[("TMUX", "/tmp/tmux-1/default,1,0")],
        &t.repo,
        &["init"],
        "y\n",
    );
    assert!(!profile_path(&t).exists(), "{out}");
    assert!(out.contains("lacks launcher, attach, send"), "{out}");
    assert!(out.contains("docs/ai-dev-workflow.md"), "{out}");
}

#[test]
fn adds_only_the_missing_send_in_zmx() {
    let t = T::new("init");
    let old = "# mine\nlauncher = '{command}'\nstale_hours = 3\n\n[x]\ny = 1\n";
    t.profile(old);
    let (_, out) = t.s10x_tty_env(&[ZMX], &t.repo, &["init"], "y\n");
    let text = fs::read_to_string(profile_path(&t)).unwrap();
    assert!(text.ends_with(old), "{text}");
    let p = profile(&t);
    assert_eq!(p["launcher"].as_str(), Some("{command}"));
    assert_eq!(
        p["send"].as_str(),
        Some(r#"zmx send "${ZMX_SESSION:?}""#),
        "{out}"
    );
    assert!(!out.contains("+launcher"), "{out}");
}

#[test]
fn adds_only_the_missing_attach_in_zmx() {
    let t = T::new("init");
    let old = "launcher = '{command}'\nsend = 'x'\n";
    t.profile(old);
    let (_, out) = t.s10x_tty_env(&[ZMX], &t.repo, &["init"], "y\n");
    let text = fs::read_to_string(profile_path(&t)).unwrap();
    assert_eq!(
        text,
        format!("attach = \"env -u ZMX_SESSION zmx attach {{session}}\"\n{old}"),
        "{out}"
    );
}

const ZMX_VERSION: &str = "#!/bin/sh\necho zmx 1.0.2\n";

#[test]
fn suggests_zmx_on_a_terminal_with_zmx_installed() {
    let t = T::new("init");
    t.tool("zmx", ZMX_VERSION);
    let (_, out) = init(&t, "y\n");
    let p = profile(&t);
    assert!(
        p["launcher"]
            .as_str()
            .unwrap()
            .contains("zmx attach {session}"),
        "{out}"
    );
    assert_eq!(
        p["attach"].as_str(),
        Some("env -u ZMX_SESSION zmx attach {session}")
    );
    assert!(!p.contains_key("send"), "{p}");
}

#[test]
fn suggests_the_kitty_send_in_kitty() {
    let t = T::new("init");
    t.tool("zmx", ZMX_VERSION);
    let (_, out) = t.s10x_tty_env(&[("KITTY_WINDOW_ID", "1")], &t.repo, &["init"], "y\n");
    let send = profile(&t)["send"].as_str().unwrap().to_string();
    assert!(
        send.contains("kitty @") && send.contains("${ZMX_SESSION:-}"),
        "{send}"
    );
    assert!(
        out.contains("allow_remote_control socket-only")
            && out.contains("listen_on unix:/tmp/kitty"),
        "{out}"
    );
    // Only the window it runs in gets the text.
    t.tool("kitty", "#!/bin/sh\necho \"$@\" >> \"$FAKE/sent\"\n");
    let run = |vars: &[(&str, &str)]| {
        t.cmd("sh", &t.repo)
            .args(["-c", &send])
            .envs(vars.iter().copied())
            .stdin(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    assert!(!run(&[]) && !t.fake.join("sent").exists());
    assert!(run(&[
        ("KITTY_WINDOW_ID", "3"),
        ("KITTY_LISTEN_ON", "unix:/k")
    ]));
    assert_eq!(
        fs::read_to_string(t.fake.join("sent")).unwrap(),
        "@ --to unix:/k send-text --match id:3 --stdin\n"
    );
}

#[test]
fn writes_through_a_symlinked_profile() {
    let t = T::new("init");
    let target = t.root.join("dotfiles-profile.toml");
    fs::write(&target, "stale_hours = 3\n").unwrap();
    fs::create_dir_all(profile_path(&t).parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, profile_path(&t)).unwrap();
    t.s10x_tty_env(&[ZMX], &t.repo, &["init"], "y\n");
    assert!(fs::symlink_metadata(profile_path(&t)).unwrap().is_symlink());
    assert!(fs::read_to_string(&target).unwrap().contains("zmx send"));
}

#[test]
fn leaves_a_profile_whose_send_is_not_a_string() {
    let t = T::new("init");
    t.profile("send = 1\n");
    let (_, out) = t.s10x_tty_env(&[ZMX], &t.repo, &["init"], "y\n");
    assert_eq!(fs::read_to_string(profile_path(&t)).unwrap(), "send = 1\n");
    assert!(out.contains("first") && out.contains("send"), "{out}");
}

#[test]
fn leaves_a_profile_it_cannot_read() {
    let t = T::new("init");
    t.profile("");
    fs::write(profile_path(&t), b"stale_hours = 3\n# \xff\n").unwrap();
    let (_, out) = t.s10x_tty_env(&[ZMX], &t.repo, &["init"], "y\n");
    assert_eq!(
        fs::read(profile_path(&t)).unwrap(),
        b"stale_hours = 3\n# \xff\n"
    );
    assert!(out.contains("cannot read the profile"), "{out}");
}

// The default authorization of s10x run

fn authorization_path(t: &T) -> std::path::PathBuf {
    t.root.join("home/.config/s10x/authorization.toml")
}

#[test]
fn writes_the_default_authorization_after_approval() {
    let t = T::new("init");
    let (_, out) = init(&t, "n\n");
    assert!(
        out.contains("== ~/.config/s10x/authorization.toml (new)\n"),
        "{out}"
    );
    assert!(!authorization_path(&t).exists());
    let (_, out) = init(&t, "y\n");
    let text = fs::read_to_string(authorization_path(&t)).unwrap();
    assert!(text.contains("\n# reply = [\"gate\"]\n"), "{text}");
    let a: toml::Table = text.parse().unwrap();
    assert!(a.get("reply").is_none(), "{text}");
    let fix = a["fix"].as_str().unwrap();
    assert!(
        fix.starts_with("Fix only problems on this machine.")
            && fix.contains("You may fix these cases:"),
        "{out}"
    );
}

#[test]
fn leaves_an_existing_authorization_alone_even_when_it_is_empty() {
    let t = T::new("init");
    let path = authorization_path(&t);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "").unwrap();
    let (_, out) = init(&t, "y\n");
    assert!(!out.contains("authorization.toml"), "{out}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
}

// 列出 agent profile

#[test]
fn lists_each_config_dir_as_an_agent_profile_in_the_one_confirmation() {
    let t = T::new("init");
    t.profile(PROFILE);
    t.claude_home(".claude", true);
    t.claude_home(".claude-work", true);
    // A directory without the s10x plugin, such as one that holds only a shell entry, does not count.
    t.claude_home(".claude-shell", false);
    let (_, out) = init(&t, "y\n");
    assert!(
        out.contains("+[agent_profiles]\n+default = \"~/.claude\"\n+work = \"~/.claude-work\"\n"),
        "{out}"
    );
    assert!(!out.contains("claude-shell"), "{out}");
    assert_eq!(out.matches("[Y/n]").count(), 1, "{out}");
    let p = profile(&t);
    let table = p["agent_profiles"].as_table().unwrap();
    assert_eq!(table["default"].as_str(), Some("~/.claude"));
    assert_eq!(table["work"].as_str(), Some("~/.claude-work"));
    assert_eq!(p["launcher"].as_str(), Some("{command}"));
    assert!(item(&out, "agent profiles").starts_with("✓"), "{out}");
}

#[test]
fn lists_no_agent_profile_with_one_config_dir() {
    let t = T::new("init");
    t.profile(PROFILE);
    t.claude_home(".claude", true);
    t.claude_home(".claude-shell", false);
    let (_, out) = init(&t, "y\n");
    assert!(!out.contains("agent_profiles"), "{out}");
    assert!(!profile(&t).contains_key("agent_profiles"));
}

#[test]
fn keeps_an_existing_agent_profile_table() {
    let t = T::new("init");
    let old = format!("{PROFILE}\n[agent_profiles]\nmine = \"~/.claude-work\"\n");
    t.profile(&old);
    t.claude_home(".claude", true);
    t.claude_home(".claude-work", true);
    let (_, out) = init(&t, "y\n");
    assert!(!out.contains("profile.toml"), "{out}");
    assert_eq!(fs::read_to_string(profile_path(&t)).unwrap(), old);
}

#[test]
fn gives_each_agent_profile_its_own_name() {
    let t = T::new("init");
    t.profile(PROFILE);
    t.claude_home(".claude", true);
    t.claude_home(".claude-work", true);
    let other = t.claude_home("other/.claude-work", true);
    let var = other.display().to_string();
    t.s10x_tty_env(&[("CLAUDE_CONFIG_DIR", &var)], &t.repo, &["init"], "y\n");
    let p = profile(&t);
    let table = p["agent_profiles"].as_table().unwrap();
    assert_eq!(table["work"].as_str(), Some("~/.claude-work"));
    assert_eq!(table["work-2"].as_str(), Some("~/other/.claude-work"));
}
