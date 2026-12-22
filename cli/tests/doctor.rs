// Integration tests for `s10x doctor`.
mod common;
use common::{item, PROFILE, T};

fn configured() -> T {
    let t = T::new("doctor");
    t.configure();
    t
}

fn doctor(t: &T) -> (bool, String) {
    t.s10x(&t.repo, &["doctor"])
}

// 逐項顯示結果

#[test]
fn reports_a_failed_check_and_carries_on() {
    let t = configured();
    t.labels(&["stage:building", "stage:shipping", "stage:shipped"]);
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let label = item(&out, "label");
    assert!(label.starts_with("✗"), "{out}");
    assert!(label.contains("gh label create needs:human"), "{out}");
    assert!(!t.log().contains("label create"), "{}", t.log());
    assert!(item(&out, "secret scanner").starts_with("✓"), "{out}");
}

#[test]
fn reports_a_missing_shipped_label() {
    let t = configured();
    let rest: Vec<&str> = common::LABELS
        .into_iter()
        .filter(|l| *l != "stage:shipped")
        .collect();
    t.labels(&rest);
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let label = item(&out, "label");
    assert!(label.starts_with("✗"), "{out}");
    assert!(label.contains("gh label create stage:shipped"), "{out}");
}

#[test]
fn passes_when_every_check_passes() {
    let t = configured();
    let (ok, out) = doctor(&t);
    assert!(ok, "{out}");
    assert!(!out.contains("✗"), "{out}");
}

#[test]
fn reports_a_pre_push_hook_that_does_not_scan() {
    let t = configured();
    for change in ["chmod -x .git/hooks/pre-push", "rm .git/hooks/pre-push"] {
        t.sh(&t.repo, change);
        let (ok, out) = doctor(&t);
        let line = item(&out, "pre-push hook");
        assert!(!ok && line.starts_with('✗'), "{out}");
        assert!(line.contains("fix: s10x init"), "{out}");
    }
}

// 唯讀

#[test]
fn changes_nothing() {
    let t = T::new("doctor");
    t.write(".s10x.toml", "lint = [");
    t.gh("repo", "PUBLIC o ADMIN main");
    let before = t.snapshot();
    let (ok, out) = doctor(&t);
    assert!(!ok);
    assert!(out.matches('✗').count() > 2, "{out}");
    assert_eq!(t.snapshot(), before);
    for write in ["label create", "-X", "--method", "fetch"] {
        assert!(!t.log().contains(write), "{}", t.log());
    }
}

// 檢查設定與這台機器

#[test]
fn shows_where_the_repo_config_is_broken() {
    let t = configured();
    t.write(".s10x.toml", "[build]\nlint = \n");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "config file");
    assert!(line.starts_with("✗") && line.contains("line 2"), "{out}");
    assert!(item(&out, "label").starts_with("✓"), "{out}");
}

#[test]
fn uses_defaults_without_a_profile() {
    let t = configured();
    std::fs::remove_file(t.root.join("home/.config/s10x/profile.toml")).unwrap();
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let line = item(&out, "profile");
    assert!(line.starts_with("✓") && line.contains("defaults"), "{out}");
    assert!(item(&out, "launcher").starts_with("✗"), "{out}");
    assert!(item(&out, "send").starts_with("✗"), "{out}");
}

// 檢查 launcher 與 send 是否設定

const DOCS: &str = "docs/ai-dev-workflow.md";

/// Runs doctor with the environment variables `vars` set.
fn doctor_in(t: &T, vars: &[(&str, &str)]) -> (bool, String) {
    let o = t
        .cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
        .arg("doctor")
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    (o.status.success(), out)
}

const ZMX_SEND: &str =
    "launcher = '{command}'\nattach = 'zmx attach {session}'\nsend = 'zmx send \"$ZMX_SESSION\"'\n";

#[test]
fn passes_launcher_and_send_outside_claude_code() {
    let t = configured();
    t.profile(ZMX_SEND);
    let (ok, out) = doctor(&t);
    assert!(ok, "{out}");
    assert!(item(&out, "launcher").starts_with("✓"), "{out}");
    assert!(item(&out, "send").starts_with("✓"), "{out}");
}

#[test]
fn points_at_the_docs_without_a_launcher_outside_zmx_even_in_tmux() {
    let t = configured();
    t.profile("send = 'x'\n");
    let (ok, out) = doctor_in(&t, &[("TMUX", "/tmp/tmux-1/default,1,0")]);
    assert!(!ok, "{out}");
    let line = item(&out, "launcher");
    assert!(line.starts_with("✗") && line.contains(DOCS), "{out}");
    assert!(
        line.contains("appendix A") && line.contains("profile.toml"),
        "{out}"
    );
    assert!(item(&out, "send").starts_with("✓"), "{out}");
}

#[test]
fn a_launcher_that_is_not_a_string_fails() {
    let t = configured();
    t.profile("launcher = 1\nsend = 'x'\n");
    let (ok, out) = doctor_in(&t, &[("ZMX_SESSION", "s")]);
    assert!(!ok, "{out}");
    let line = item(&out, "launcher");
    assert!(
        line.starts_with("✗") && line.contains("not a string"),
        "{out}"
    );
    assert!(line.contains("fix: s10x init"), "{out}");
}

#[test]
fn suggests_init_without_send_in_zmx_even_in_tmux() {
    let t = configured();
    t.profile("launcher = '{command}'\n");
    let (ok, out) = doctor_in(&t, &[("ZMX_SESSION", "s"), ("TMUX", "x")]);
    assert!(!ok, "{out}");
    let line = item(&out, "send");
    assert!(
        line.starts_with("✗") && line.contains("fix: s10x init"),
        "{out}"
    );
}

#[test]
fn fails_send_when_its_variable_is_missing_in_claude_code() {
    for send in ["$ZMX_SESSION", "${ZMX_SESSION}", "${ZMX_SESSION:?}"] {
        let t = configured();
        t.profile(&format!(
            "launcher = '{{command}}'\nsend = 'zmx send \"{send}\"'\n"
        ));
        let (ok, out) = doctor_in(&t, &[("CLAUDECODE", "1")]);
        assert!(!ok, "{send}\n{out}");
        let line = item(&out, "send");
        assert!(
            line.starts_with("✗") && line.contains("ZMX_SESSION"),
            "{out}"
        );
        assert!(line.contains("launcher"), "{out}");
    }
}

#[test]
fn passes_send_when_its_variable_exists_in_claude_code() {
    let t = configured();
    t.profile(ZMX_SEND);
    let (ok, out) = doctor_in(&t, &[("CLAUDECODE", "1"), ("ZMX_SESSION", "s")]);
    assert!(ok, "{out}");
    assert!(item(&out, "send").starts_with("✓"), "{out}");
}

#[test]
fn passes_send_without_variables_in_claude_code() {
    let t = configured();
    t.profile("launcher = '{command}'\nattach = 'x'\nsend = 'cat > /dev/null; echo $1 $$'\n");
    let (ok, out) = doctor_in(&t, &[("CLAUDECODE", "1")]);
    assert!(ok, "{out}");
    assert!(item(&out, "send").starts_with("✓"), "{out}");
}

/// The send `s10x init` suggests in Kitty: into the zmx session, or else the Kitty window.
const KITTY_SEND: &str = r#"send = 'if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi'"#;

#[test]
fn passes_a_send_whose_variables_have_defaults_in_kitty() {
    let t = configured();
    t.profile(&format!(
        "launcher = '{{command}}'\nattach = 'x'\n{KITTY_SEND}\n"
    ));
    let (ok, out) = doctor_in(&t, &[("CLAUDECODE", "1"), ("KITTY_WINDOW_ID", "1")]);
    assert!(ok, "{out}");
    assert!(item(&out, "send").starts_with("✓"), "{out}");
}

#[test]
fn fails_attach_without_it_and_suggests_init_in_zmx() {
    let t = configured();
    t.profile("launcher = '{command}'\nsend = 'zmx send \"$ZMX_SESSION\"'\n");
    let (ok, out) = doctor_in(&t, &[("ZMX_SESSION", "s")]);
    assert!(!ok, "{out}");
    let line = item(&out, "attach");
    assert!(
        line.starts_with("✗") && line.contains("fix: s10x init"),
        "{out}"
    );
}

#[test]
fn passes_attach() {
    let t = configured();
    t.profile(ZMX_SEND);
    let (_, out) = doctor(&t);
    assert!(item(&out, "attach").starts_with("✓"), "{out}");
}

#[test]
fn a_claude_started_by_hand_outside_zmx_is_not_supported() {
    let t = configured();
    t.profile(&format!(
        "launcher = '{{command}}'\nattach = 'x'\n{KITTY_SEND}\n"
    ));
    let (ok, out) = doctor(&t);
    assert!(ok, "{out}");
    let line = item(&out, "manual claude handoff");
    assert!(
        line.starts_with("-") && line.contains("not supported"),
        "{out}"
    );
    assert!(line.contains("zmx") && line.contains("s10x next"), "{out}");
}

#[test]
fn a_claude_started_by_hand_in_zmx_is_supported() {
    let t = configured();
    t.profile(&format!(
        "launcher = '{{command}}'\nattach = 'x'\n{KITTY_SEND}\n"
    ));
    let (_, out) = doctor_in(&t, &[("ZMX_SESSION", "s")]);
    assert!(
        item(&out, "manual claude handoff").starts_with("✓"),
        "{out}"
    );
}

#[test]
fn a_claude_started_by_hand_in_kitty_needs_its_socket() {
    let t = configured();
    t.profile(&format!(
        "launcher = '{{command}}'\nattach = 'x'\n{KITTY_SEND}\n"
    ));
    let (_, out) = doctor_in(&t, &[("KITTY_WINDOW_ID", "1")]);
    let line = item(&out, "manual claude handoff");
    assert!(line.contains("not supported"), "{out}");
    assert_eq!(line.matches("ZMX_SESSION").count(), 1, "{out}");
    let (_, out) = doctor_in(
        &t,
        &[("KITTY_WINDOW_ID", "1"), ("KITTY_LISTEN_ON", "unix:/k")],
    );
    assert!(
        item(&out, "manual claude handoff").starts_with("✓"),
        "{out}"
    );
}

#[test]
fn needs_init_on_this_clone() {
    let t = configured();
    t.sh(
        &t.repo,
        "rm \"$(git rev-parse --git-common-dir)/s10x-init\"",
    );
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "init record");
    assert!(line.starts_with("✗") && line.contains("s10x init"), "{out}");
}

#[test]
fn fails_in_a_cloud_session() {
    let t = configured();
    let o = t
        .cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
        .arg("doctor")
        .env("CLAUDE_CODE_REMOTE", "true")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(!o.status.success());
    assert!(item(&out, "environment").starts_with("✗"), "{out}");
}

// 檢查帳號與 label

#[test]
fn needs_gh_to_use_origin() {
    let t = configured();
    t.gh("default_repo", "up/r");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "gh default repo");
    assert!(
        line.starts_with("✗") && line.contains("gh repo set-default github.com/o/r"),
        "{out}"
    );
}

#[test]
fn the_owner_approves_by_default() {
    let t = configured();
    let (_, out) = doctor(&t);
    assert!(item(&out, "approvers").starts_with("✓"), "{out}");
}

#[test]
fn an_organisation_repo_needs_approvers() {
    let t = configured();
    t.gh("repo", "PRIVATE org ADMIN main");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "approvers");
    assert!(line.starts_with("✗") && line.contains("approvers"), "{out}");
}

#[test]
fn listed_approvers_count() {
    let t = configured();
    t.gh("repo", "PRIVATE org ADMIN main");
    t.write(".s10x.toml", "approvers = [\"o\"]\n");
    let (_, out) = doctor(&t);
    assert!(item(&out, "approvers").starts_with("✓"), "{out}");
}

#[test]
fn needs_gh_login() {
    let t = configured();
    t.gh("logged_out", "x");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "gh login");
    assert!(
        line.starts_with("✗") && line.contains("gh auth login --hostname github.com"),
        "{out}"
    );
}

#[test]
fn needs_gh_login_on_the_origin_host() {
    let t = configured();
    t.on_ghe();
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "gh login");
    assert!(
        line.starts_with("✗") && line.contains("gh auth login --hostname ghe.example.com"),
        "{out}"
    );
}

#[test]
fn passes_login_without_a_default_branch() {
    let t = configured();
    t.gh("repo", "PUBLIC o ADMIN ");
    let (_, out) = doctor(&t);
    assert!(item(&out, "gh login").starts_with("✓"), "{out}");
}

#[test]
fn needs_write_access() {
    let t = configured();
    t.gh("repo", "PUBLIC o READ main");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "gh login");
    assert!(line.starts_with("✗"), "{out}");
    for part in [
        "github.com",
        "account o",
        "gh auth switch --hostname github.com",
    ] {
        assert!(line.contains(part), "{part}: {out}");
    }
}

// 檢查 s10x 檔案已進預設 branch

#[test]
fn uncommitted_files_need_init() {
    let t = T::new("doctor");
    t.labels(&common::LABELS);
    t.write(".s10x.toml", "");
    t.write("AGENTS.md", "## s10x\n");
    t.write("CLAUDE.md", "@AGENTS.md\n");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "s10x files on the default branch");
    assert!(line.starts_with("✗"), "{out}");
    assert!(line.contains("s10x init"), "{out}");
    for cmd in ["git push", "gh pr create", "git commit"] {
        assert!(!out.contains(cmd), "{out}");
    }
}

#[test]
fn another_branch_with_unpushed_commits_still_needs_init() {
    let t = T::new("doctor");
    t.sh(
        &t.repo,
        "git switch -qc work && echo x > x && git add x && git commit -qm x && touch .s10x.toml",
    );
    let (_, out) = doctor(&t);
    let line = item(&out, "s10x files on the default branch");
    assert!(line.starts_with("✗") && line.contains("s10x init"), "{out}");
    assert!(!line.contains("push"), "{out}");
}

#[test]
fn a_waiting_init_pr_needs_merging() {
    let t = T::new("doctor");
    t.gh(
        "prs",
        "s10x/init-abc false https://github.com/o/r/pull/3\ns10x/7 false https://github.com/o/r/pull/4",
    );
    let (_, out) = doctor(&t);
    let line = item(&out, "s10x files on the default branch");
    assert!(line.starts_with("✗"), "{out}");
    assert!(line.contains("https://github.com/o/r/pull/3"), "{out}");
    assert!(line.contains("git pull --ff-only"), "{out}");
}

#[test]
fn an_init_pr_from_a_fork_is_not_ours() {
    let t = T::new("doctor");
    t.gh("prs", "s10x/init-1 true https://github.com/o/r/pull/5");
    let (_, out) = doctor(&t);
    let line = item(&out, "s10x files on the default branch");
    assert!(
        !line.contains("pull/5") && line.contains("s10x init"),
        "{out}"
    );
}

#[test]
fn an_existing_claude_md_needs_the_reference() {
    let t = configured();
    t.write("CLAUDE.md", "# Mine\n");
    t.sh(&t.repo, "git commit -qam mine && git push -q origin main");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "s10x files on the default branch");
    assert!(
        line.starts_with("✗") && line.contains("@AGENTS.md"),
        "{out}"
    );
    assert!(
        !line.contains("s10x init") && !line.contains("pr create"),
        "{out}"
    );
}

#[test]
fn names_a_missing_claude_md() {
    let t = configured();
    t.sh(
        &t.repo,
        "git rm -q CLAUDE.md && git commit -qm rm && git push -q origin main",
    );
    let (_, out) = doctor(&t);
    let line = item(&out, "s10x files on the default branch");
    assert!(line.starts_with("✗") && line.contains("CLAUDE.md"), "{out}");
}

// 檢查 CI 的合併要求

fn with_workflow(t: &T, file: &str, text: &str) {
    t.write(&format!(".github/workflows/{file}"), text);
    t.sh(
        &t.repo,
        "git add . && git commit -qm ci && git push -q origin main",
    );
}

const CI: &str = "name: ci\non:\n  pull_request:\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - run: true\n";

#[test]
fn no_workflows_need_no_ci_rule() {
    let t = configured();
    let (_, out) = doctor(&t);
    let line = item(&out, "CI required to merge");
    assert!(
        line.starts_with("✓") && line.contains("does not apply"),
        "{out}"
    );
}

#[test]
fn free_private_repos_cannot_protect_branches() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    t.gh("upgrade", "x");
    let (ok, out) = doctor(&t);
    assert!(item(&out, "CI required to merge").starts_with("-"), "{out}");
    assert!(
        item(&out, "CI required to merge").contains("not supported"),
        "{out}"
    );
    assert!(ok, "{out}");
}

#[test]
fn free_private_repos_without_rules_api_errors_are_unsupported_too() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    t.gh("upgrade_protection", "x");
    let (_, out) = doctor(&t);
    assert!(item(&out, "CI required to merge").starts_with("-"), "{out}");
}

#[test]
fn the_settings_link_uses_the_origin_host() {
    let t = configured();
    t.gh("repo", "PUBLIC o ADMIN main");
    with_workflow(&t, "ci.yml", CI);
    t.on_ghe();
    t.gh("hosts", "ghe.example.com");
    let (_, out) = doctor(&t);
    assert!(item(&out, "gh login").starts_with("✓"), "{out}");
    let line = item(&out, "CI required to merge");
    assert!(
        line.starts_with("✗") && line.contains("https://ghe.example.com/o/r/settings/rules"),
        "{out}"
    );
}

#[test]
fn workflows_without_a_ci_rule_fail() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    let (ok, out) = doctor(&t);
    assert!(!ok);
    assert!(item(&out, "CI required to merge").starts_with("✗"), "{out}");
}

#[test]
fn an_empty_required_check_list_fails() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    t.gh("rules", "rule");
    let (_, out) = doctor(&t);
    let line = item(&out, "CI required to merge");
    assert!(
        line.starts_with("✗") && line.contains("no CI blocks"),
        "{out}"
    );
}

#[test]
fn a_required_check_passes() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    t.gh("rules", "rule\ntest");
    let (_, out) = doctor(&t);
    assert!(item(&out, "CI required to merge").starts_with("✓"), "{out}");
}

#[test]
fn branch_protection_counts_too() {
    let t = configured();
    with_workflow(&t, "ci.yml", CI);
    t.gh("branch", "rule\ntest");
    let (_, out) = doctor(&t);
    assert!(item(&out, "CI required to merge").starts_with("✓"), "{out}");
}

#[test]
fn a_required_workflow_with_path_filters_fails() {
    let t = configured();
    with_workflow(
        &t,
        "ci.yml",
        "on:\n  push:\n  pull_request:\n    paths-ignore:\n      - docs/**\njobs:\n  test:\n    name: Unit tests\n    runs-on: x\n",
    );
    t.gh("rules", "rule\nUnit tests");
    let (_, out) = doctor(&t);
    let line = item(&out, "CI required to merge");
    assert!(line.starts_with("✗") && line.contains("ci.yml"), "{out}");
}

// 檢查上線排隊

#[test]
fn no_release_or_deploy_needs_no_queue() {
    let t = configured();
    let (_, out) = doctor(&t);
    let line = item(&out, "release queue");
    assert!(
        line.starts_with("✓") && line.contains("does not apply"),
        "{out}"
    );
}

#[test]
fn a_deploy_without_concurrency_fails() {
    let t = configured();
    t.write(".s10x.toml", "[ship]\ndeploy = \"deploy.yml\"\n");
    with_workflow(
        &t,
        "deploy.yml",
        "on:\n  workflow_dispatch:\njobs:\n  d:\n    runs-on: x\n",
    );
    let (_, out) = doctor(&t);
    let line = item(&out, "release queue");
    assert!(
        line.starts_with("✗") && line.contains("concurrency"),
        "{out}"
    );
}

#[test]
fn a_deploy_that_cancels_runs_fails() {
    let t = configured();
    t.write(".s10x.toml", "[ship]\ndeploy = \"deploy.yml\"\n");
    with_workflow(
        &t,
        "deploy.yml",
        "on:\n  workflow_dispatch:\nconcurrency:\n  group: deploy\n  cancel-in-progress: true\njobs:\n  d:\n    runs-on: x\n",
    );
    let (_, out) = doctor(&t);
    let line = item(&out, "release queue");
    assert!(line.starts_with("✗") && line.contains("cancel"), "{out}");
}

#[test]
fn a_queued_deploy_passes() {
    let t = configured();
    t.write(".s10x.toml", "[ship]\ndeploy = \"deploy.yml\"\n");
    with_workflow(
        &t,
        "deploy.yml",
        "on:\n  workflow_dispatch:\nconcurrency: deploy\njobs:\n  d:\n    runs-on: x\n",
    );
    let (_, out) = doctor(&t);
    assert!(item(&out, "release queue").starts_with("✓"), "{out}");
}

// 在外人能留言的公開 repo 上檢查

#[test]
fn a_public_repo_open_to_comments_passes() {
    let t = configured();
    t.gh("repo", "PUBLIC o ADMIN main");
    let (_, out) = doctor(&t);
    assert!(!out.contains("comment permissions"), "{out}");
    assert!(!t.log().contains("interaction-limits"), "{}", t.log());
}

// 檢查工具與 AI 指示

#[test]
fn a_plugin_dir_launcher_counts_as_installed() {
    let t = configured();
    t.plugins(&[]);
    t.profile("launcher = \"{command} --plugin-dir /src/s10x\"\n");
    let (_, out) = doctor(&t);
    assert!(item(&out, "s10x plugin").starts_with("✓"), "{out}");
}

#[test]
fn a_missing_plugin_fails() {
    let t = configured();
    t.plugins(&[("s10x@s10x", false)]);
    let (ok, out) = doctor(&t);
    assert!(!ok);
    assert!(item(&out, "s10x plugin").starts_with("✗"), "{out}");
}

// 檢查 profile 列出的每個設定目錄的 s10x plugin

/// Config directories `a`, with the plugin enabled, and `b`, without it; returns their paths.
fn config_dirs(t: &T) -> (String, String) {
    let dir = |d: &str, plugins: &str| {
        std::fs::create_dir_all(t.root.join(d)).unwrap();
        std::fs::write(t.root.join(d).join("plugins.json"), plugins).unwrap();
        t.root.join(d).display().to_string()
    };
    (
        dir(
            "a",
            "[\n  {\n    \"id\": \"s10x@s10x\",\n    \"enabled\": true,\n    \"installPath\": \"x\"\n  }\n]\n",
        ),
        dir("b", "[]\n"),
    )
}

#[test]
fn reads_a_plugin_list_with_no_space_after_a_colon() {
    let t = configured();
    for (enabled, mark) in [(true, "✓"), (false, "✗")] {
        let list = format!(r#"[{{"id":"s10x@s10x","enabled":{enabled}}}]"#);
        std::fs::write(t.fake.join("plugins.json"), list).unwrap();
        let (_, out) = doctor(&t);
        let plugin = item(&out, "s10x plugin");
        assert!(plugin.starts_with(mark), "{enabled}: {out}");
        let disabled = out.contains("claude plugin enable s10x@s10x");
        assert_eq!(disabled, !enabled, "{out}");
    }
}

#[test]
fn checks_the_plugin_in_every_listed_config_dir() {
    let t = configured();
    let (a, b) = config_dirs(&t);
    let gone = t.root.join("gone");
    t.profile(&format!(
        "[agent_profiles]\na = \"{a}\"\nb = \"{b}\"\ngone = \"{}\"\n",
        gone.display()
    ));
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    assert!(
        item(&out, &format!("s10x plugin ({a})")).starts_with("✓"),
        "{out}"
    );
    let missing = item(&out, &format!("s10x plugin ({b})"));
    assert!(
        missing.starts_with("✗")
            && missing.contains(&format!("CLAUDE_CONFIG_DIR={b} claude plugin install")),
        "{out}"
    );
    let bad = item(&out, &format!("s10x plugin ({})", gone.display()));
    assert!(
        bad.starts_with("✗") && bad.contains("does not exist"),
        "{out}"
    );
    assert!(!gone.exists());
}

#[test]
fn an_empty_config_dir_list_checks_the_current_one() {
    let t = configured();
    t.profile("[agent_profiles]\n");
    let (_, out) = doctor(&t);
    assert_eq!(
        item(&out, "s10x plugin").trim_end(),
        "✓ s10x plugin",
        "{out}"
    );
}

#[test]
fn the_old_config_dir_list_fails_the_plugin_check() {
    let t = configured();
    t.profile("claude_config_dirs = [\"/x\"]\n");
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let line = item(&out, "s10x plugin");
    assert!(
        line.starts_with("✗") && line.contains("still has claude_config_dirs"),
        "{out}"
    );
}

#[test]
fn a_malformed_config_dir_list_fails_the_plugin_check() {
    let t = configured();
    t.profile("[agent_profiles]\nx = \"/x\"\ny = 1\n");
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let line = item(&out, "s10x plugin");
    assert!(
        line.starts_with("✗") && line.contains("agent_profiles"),
        "{out}"
    );
}

#[test]
fn a_plugin_dir_launcher_skips_the_config_dir_list() {
    let t = configured();
    let (a, b) = config_dirs(&t);
    t.profile(&format!(
        "launcher = \"{{command}} --plugin-dir /src/s10x\"\n[agent_profiles]\na = \"{a}\"\nb = \"{b}\"\n"
    ));
    let (_, out) = doctor(&t);
    assert!(item(&out, "s10x plugin").starts_with("✓"), "{out}");
    assert_eq!(out.matches("s10x plugin").count(), 1, "{out}");
}

#[test]
fn a_missing_secret_scanner_stops_posting() {
    let t = configured();
    t.missing("gitleaks");
    let (ok, out) = doctor(&t);
    assert!(!ok);
    let line = item(&out, "secret scanner");
    assert!(
        line.starts_with("✗") && line.contains("posts nothing"),
        "{out}"
    );
}

#[test]
fn a_claude_md_symlink_to_agents_md_counts() {
    let t = configured();
    t.sh(
        &t.repo,
        "rm CLAUDE.md && ln -s AGENTS.md CLAUDE.md && git add . && git commit -qm l && git push -q origin main",
    );
    let (_, out) = doctor(&t);
    assert!(
        item(&out, "s10x files on the default branch").starts_with("✓"),
        "{out}"
    );
}

// 檢查推播 webhook

/// Points the profile at a file with `mode` holding `url`.
fn with_webhook(t: &T, url: &str, mode: u32) -> String {
    use std::os::unix::fs::PermissionsExt;
    let file = t.root.join("home/webhook");
    std::fs::write(&file, format!("{url}\n")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    t.profile(&format!(
        "{PROFILE}push_webhook_file = \"{}\"\n",
        file.display()
    ));
    file.display().to_string()
}

fn curl(t: &T, file: &str) -> String {
    std::fs::read_to_string(t.fake.join(file)).unwrap_or_default()
}

#[test]
fn no_webhook_needs_no_push_check() {
    let t = configured();
    let (ok, out) = doctor(&t);
    assert!(ok, "{out}");
    let push = item(&out, "push webhook");
    assert!(
        push.starts_with("✓") && push.contains("push notifications are not set"),
        "{out}"
    );
    assert_eq!(curl(&t, "curl.args"), "");
}

#[test]
fn a_valid_webhook_passes_without_a_message() {
    // Discord answers a GET with 200; Slack answers an empty payload with 400 once it knows the webhook.
    for (url, code) in [
        ("https://discord.com/api/webhooks/123/TOKENTOKEN", "200"),
        ("https://hooks.slack.com/services/T0/B0/TOKENTOKEN", "400"),
    ] {
        let t = configured();
        with_webhook(&t, url, 0o600);
        std::fs::write(t.fake.join("curl.code"), code).unwrap();
        let (ok, out) = doctor(&t);
        assert!(ok, "{out}");
        assert!(item(&out, "push webhook").starts_with("✓"), "{out}");
        let sent = curl(&t, "curl.stdin");
        assert!(sent.contains(url), "{sent}");
        assert!(
            !sent.contains("content") && !sent.contains("text"),
            "{sent}"
        );
        assert!(!curl(&t, "curl.args").contains("TOKEN"));
    }
}

#[test]
fn a_webhook_file_others_can_read_fails() {
    let t = configured();
    let file = with_webhook(&t, "https://discord.com/api/webhooks/123/TOKENTOKEN", 0o644);
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let push = item(&out, "push webhook");
    assert!(push.starts_with("✗"), "{out}");
    assert!(push.contains(&format!("chmod 600 {file}")), "{out}");
    assert_eq!(curl(&t, "curl.args"), "");
}

#[test]
fn an_invalid_webhook_fails_without_showing_the_url() {
    for (url, code) in [
        ("https://discord.com/api/webhooks/123/TOKENTOKEN", "404"),
        ("https://hooks.slack.com/services/T0/B0/TOKENTOKEN", "404"),
        ("https://example.com/hook/TOKENTOKEN", "200"),
    ] {
        let t = configured();
        with_webhook(&t, url, 0o600);
        std::fs::write(t.fake.join("curl.code"), code).unwrap();
        let (ok, out) = doctor(&t);
        assert!(!ok, "{out}");
        assert!(item(&out, "push webhook").starts_with("✗"), "{out}");
        assert!(
            !out.contains("TOKEN") && !out.contains("example.com"),
            "{out}"
        );
    }
}

#[test]
fn a_missing_webhook_file_fails() {
    let t = configured();
    t.profile("push_webhook_file = \"~/none\"\n");
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    assert!(item(&out, "push webhook").starts_with("✗"), "{out}");
}

#[test]
fn a_busy_service_does_not_condemn_the_webhook() {
    let t = configured();
    with_webhook(&t, "https://discord.com/api/webhooks/123/TOKENTOKEN", 0o600);
    std::fs::write(t.fake.join("curl.code"), "503").unwrap();
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let push = item(&out, "push webhook");
    assert!(push.contains("503") && !push.contains("invalid"), "{out}");
}

// 缺少 agent profile 表

#[test]
fn a_missing_agent_profile_table_with_two_config_dirs_fails() {
    let t = configured();
    t.claude_home(".claude", true);
    t.claude_home(".claude-work", true);
    t.claude_home(".claude-shell", false);
    let (ok, out) = doctor(&t);
    assert!(!ok, "{out}");
    let line = item(&out, "agent profiles");
    assert!(
        line.starts_with("✗")
            && line.contains("~/.claude, ~/.claude-work")
            && line.contains("fix: s10x init"),
        "{out}"
    );
    assert!(!out.contains("claude-shell"), "{out}");
}

#[test]
fn one_config_dir_needs_no_agent_profile_table() {
    let t = configured();
    t.claude_home(".claude", true);
    t.claude_home(".claude-shell", false);
    let (_, out) = doctor(&t);
    assert!(item(&out, "agent profiles").starts_with("✓"), "{out}");
}

#[test]
fn checks_the_plugin_for_the_agent_profiles_init_writes() {
    let t = configured();
    t.claude_home(".claude", true);
    t.claude_home(".claude-work", true);
    t.profile(&format!(
        "{PROFILE}[agent_profiles]\ndefault = \"~/.claude\"\nwork = \"~/.claude-work\"\n"
    ));
    let (_, out) = doctor(&t);
    assert!(item(&out, "agent profiles").starts_with("✓"), "{out}");
    for d in ["~/.claude", "~/.claude-work"] {
        assert!(
            item(&out, &format!("s10x plugin ({d})")).starts_with("✓"),
            "{out}"
        );
    }
}

// PATH 上的 s10x

#[test]
fn reports_every_s10x_on_path() {
    let t = configured();
    let mut dirs = Vec::new();
    for d in ["a", "b"] {
        let dir = t.root.join(d);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_s10x"), dir.join("s10x")).unwrap();
        dirs.push(std::fs::canonicalize(dir).unwrap());
    }
    let first: Vec<&std::path::Path> = dirs.iter().map(|d| d.as_path()).collect();
    let (ok, out) = t.s10x_path_first(&first, &t.repo, &["doctor"]);
    assert!(!ok, "{out}");
    let (a, b) = (dirs[0].join("s10x"), dirs[1].join("s10x"));
    let line = item(&out, "s10x on PATH");
    assert!(
        line.starts_with(&format!(
            "✗ s10x on PATH: PATH has more than one s10x: {}, {}; PATH runs the first",
            a.display(),
            b.display()
        )),
        "{out}"
    );
    assert!(line.contains(&format!("rm {}", b.display())), "{out}");
}

#[test]
fn passes_with_one_s10x_on_path() {
    let t = configured();
    let dir = std::fs::canonicalize(t.root.join("bin")).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_s10x"), dir.join("s10x")).unwrap();
    let (ok, out) = doctor(&t);
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "s10x on PATH").trim_end(),
        format!("✓ s10x on PATH ({})", dir.join("s10x").display())
    );
}
