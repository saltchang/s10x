// Integration tests for `s10x update`.
mod common;
use common::{item, T};
use std::fs;

// Records every call with its config directory; the marketplace clone lives at $FAKE/../market.
// A config directory may hold its own plugins.json, and no_market or plugin_fail to break it.
// With add_fail, adding the beta marketplace exits 0 but adds nothing, as Claude Code does on some failures.
const CLAUDE: &str = r#"#!/bin/sh
echo "claude $* [$CLAUDE_CONFIG_DIR]" >> "$FAKE/log"
c=${CLAUDE_CONFIG_DIR:-$FAKE}
case "$*" in
"--version") echo "2.1.0 (Claude Code)" ;;
"plugin list --json") cat "$c/plugins.json" 2>/dev/null || cat "$FAKE/plugins.json" ;;
"plugin marketplace list --json") [ ! -f "$c/no_market" ] && cat "$FAKE/markets.json" 2>/dev/null || echo "[]" ;;
"plugin marketplace update s10x") git -C "$FAKE/../market" pull -q ;;
"plugin marketplace remove s10x") mv "$FAKE/markets.json" "$FAKE/markets.removed" 2>/dev/null; true ;;
"plugin marketplace add "*) [ -f "$FAKE/add_fail" ] && [ "${4##*#}" = beta ] || mv "$FAKE/markets.removed" "$FAKE/markets.json" 2>/dev/null; true ;;
"plugin install s10x@s10x --scope user") true ;;
"plugin update s10x@s10x --scope user") [ -f "$FAKE/plugin_fail" ] || [ -f "$c/plugin_fail" ] && { echo "plugin update failed" >&2; exit 1; }; true ;;
*) echo "unexpected: claude $*" >&2; exit 1 ;;
esac
"#;

/// A repo whose installed plugin is origin's first commit, with two newer commits on origin: one changes a skill.
fn setup() -> T {
    let t = T::new("update");
    t.tool("claude", CLAUDE);
    // The fake cargo "installs" the s10x under test as the s10x on PATH.
    t.tool(
        "cargo",
        &format!(
            "#!/bin/sh\necho \"cargo $* fetch-with-cli=$CARGO_NET_GIT_FETCH_WITH_CLI\" >> \"$FAKE/log\"\n[ -f \"$FAKE/cargo_fail\" ] && {{ echo 'error: could not compile' >&2; exit 101; }}\nln -sf '{}' \"$(dirname \"$0\")/s10x\"\n",
            env!("CARGO_BIN_EXE_s10x")
        ),
    );
    t.sh(&t.root, "git clone -q https://github.com/o/r.git market");
    let old = t.sh(&t.root, "git -C market rev-parse --short=12 HEAD");
    t.sh(&t.root, "git clone -q https://github.com/o/r.git up && cd up && mkdir -p skills/a && echo x > skills/a/SKILL.md && git add . && git commit -qm 'feat: change a skill' && echo y >> README.md && git commit -qam 'docs: readme only' && git push -q origin main main:stable main:beta");
    t.sh(&t.repo, "git pull -q --ff-only");
    fs::write(
        t.fake.join("markets.json"),
        format!(
            "[\n  {{\n    \"name\": \"s10x\",\n    \"source\": \"github\",\n    \"repo\": \"o/r\",\n    \"ref\": \"stable\",\n    \"installLocation\": \"{}\"\n  }}\n]\n",
            t.root.join("market").display()
        ),
    )
    .unwrap();
    installed(&t, &old);
    t
}

/// Records the s10x plugin at `version` in user scope.
fn installed(t: &T, version: &str) {
    fs::write(
        t.fake.join("plugins.json"),
        format!("[\n  {{\n    \"id\": \"s10x@s10x\",\n    \"version\": \"{version}\",\n    \"scope\": \"user\",\n    \"enabled\": true,\n    \"installPath\": \"x\"\n  }}\n]\n"),
    )
    .unwrap();
}

fn update(t: &T) -> (bool, String) {
    t.s10x_tty(&t.root, &["update"], "")
}

fn plugin_updated(t: &T) -> bool {
    t.log().contains("claude plugin update")
}

fn repo_list(t: &T, lines: &str) {
    let dir = t.root.join("home/.config/s10x");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("repos"), lines).unwrap();
}

// 更新來源

#[test]
fn needs_the_marketplace() {
    let t = setup();
    fs::remove_file(t.fake.join("markets.json")).unwrap();
    let (ok, out) = update(&t);
    assert!(!ok);
    assert!(out.contains("claude plugin marketplace add"), "{out}");
    assert!(!t.log().contains("cargo"), "{}", t.log());
    assert!(!plugin_updated(&t));
}

// 更新 CLI

#[test]
fn updates_the_cli_then_the_plugin_without_asking() {
    let t = setup();
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(
        t.log().contains(
            "cargo install --locked --git https://github.com/o/r.git --branch stable s10x fetch-with-cli=true"
        ),
        "{}",
        t.log()
    );
    assert!(out.contains("feat: change a skill"), "{out}");
    assert!(!out.contains("docs: readme only"), "{out}");
    assert!(!out.contains("[Y/n]"), "{out}");
    assert!(plugin_updated(&t));
    assert!(!out.contains("config directory"), "{out}");
    assert!(out.contains("restart Claude Code"), "{out}");
}

#[test]
fn installs_the_newest_beta_version_with_beta() {
    let t = setup();
    let (ok, out) = t.s10x_tty(&t.root, &["update", "--beta"], "");
    assert!(ok, "{out}");
    let log = t.log();
    let at = |line: &str| {
        log.find(line)
            .unwrap_or_else(|| panic!("no {line}:\n{log}"))
    };
    at("cargo install --locked --git https://github.com/o/r.git --branch beta s10x");
    assert!(
        at("claude plugin marketplace remove s10x") < at("claude plugin marketplace add o/r#beta")
            && at("claude plugin marketplace add o/r#beta")
                < at("claude plugin install s10x@s10x --scope user"),
        "{log}"
    );
    assert!(out.contains("from the beta channel"), "{out}");
}

#[test]
fn installs_any_branch_with_channel() {
    let t = setup();
    t.sh(&t.root, "git -C up push -q origin main:s10x/9-try");
    let (ok, out) = t.s10x_tty(&t.root, &["update", "--channel", "s10x/9-try"], "");
    assert!(ok, "{out}");
    let log = t.log();
    assert!(
        log.contains(
            "cargo install --locked --git https://github.com/o/r.git --branch s10x/9-try s10x"
        ),
        "{log}"
    );
    assert!(
        log.contains("claude plugin marketplace add o/r#s10x/9-try"),
        "{log}"
    );
    assert!(out.contains("from the s10x/9-try channel"), "{out}");
}

#[test]
fn channel_and_beta_cannot_be_used_together() {
    let t = setup();
    let (ok, out) = t.s10x_tty(&t.root, &["update", "--channel", "x", "--beta"], "");
    assert!(!ok, "{out}");
    assert!(out.contains("cannot be used with"), "{out}");
    assert!(!t.log().contains("cargo"), "{}", t.log());
}

#[test]
fn help_lists_channel() {
    let t = setup();
    let (ok, out) = t.s10x(&t.root, &["update", "--help"]);
    assert!(ok, "{out}");
    assert!(out.contains("--channel <BRANCH>"), "{out}");
}

#[test]
fn a_failed_channel_switch_restores_the_marketplace_and_the_plugin() {
    let t = setup();
    fs::write(t.fake.join("add_fail"), "").unwrap();
    let (ok, out) = t.s10x_tty(&t.root, &["update", "--beta"], "");
    assert!(!ok, "{out}");
    assert!(
        out.contains("cannot add the beta channel's marketplace"),
        "{out}"
    );
    let log = t.log();
    let at = |line: &str| {
        log.find(line)
            .unwrap_or_else(|| panic!("no {line}:\n{log}"))
    };
    assert!(
        at("claude plugin marketplace add o/r#beta")
            < at("claude plugin marketplace add o/r#stable")
            && at("claude plugin marketplace add o/r#stable")
                < at("claude plugin install s10x@s10x --scope user"),
        "{log}"
    );
    assert!(t.fake.join("markets.json").exists());
}

#[test]
fn moves_an_install_from_before_channels_to_stable() {
    let t = setup();
    let markets = fs::read_to_string(t.fake.join("markets.json")).unwrap();
    fs::write(
        t.fake.join("markets.json"),
        markets.replace("    \"ref\": \"stable\",\n", ""),
    )
    .unwrap();
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(
        t.log().contains("claude plugin marketplace add o/r#stable"),
        "{}",
        t.log()
    );
    assert!(
        !t.log().contains("claude plugin marketplace update"),
        "{}",
        t.log()
    );
}

#[test]
fn keeps_the_marketplace_while_the_channel_has_no_branch() {
    let t = setup();
    t.sh(&t.root, "git -C up push -q origin :stable");
    let markets = fs::read_to_string(t.fake.join("markets.json")).unwrap();
    fs::write(
        t.fake.join("markets.json"),
        markets.replace("    \"ref\": \"stable\",\n", ""),
    )
    .unwrap();
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("has no stable branch yet"), "{out}");
    assert!(
        !t.log().contains("claude plugin marketplace remove"),
        "{}",
        t.log()
    );
}

#[test]
fn a_failed_cli_update_stops() {
    let t = setup();
    fs::write(t.fake.join("cargo_fail"), "").unwrap();
    repo_list(&t, "/nowhere\n");
    let (ok, out) = update(&t);
    assert!(!ok);
    assert!(out.contains("could not compile"), "{out}");
    assert!(
        !t.log().contains("claude plugin marketplace update"),
        "{}",
        t.log()
    );
    assert!(
        !out.contains("s10x init") && !out.contains("doctor"),
        "{out}"
    );
}

#[test]
fn a_missing_cargo_stops() {
    let t = setup();
    t.missing("cargo");
    let (ok, out) = update(&t);
    assert!(!ok);
    assert!(out.contains("the CLI update failed"), "{out}");
    assert!(
        !t.log().contains("claude plugin marketplace update"),
        "{}",
        t.log()
    );
}

// 直接更新 plugin

#[test]
fn an_up_to_date_plugin_is_left_alone() {
    let t = setup();
    let new = t.sh(&t.root, "git -C origin.git rev-parse --short=12 main");
    installed(&t, &new);
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(out.contains("up to date"), "{out}");
    assert!(!out.contains("[Y/n]"), "{out}");
    assert!(!plugin_updated(&t));
}

#[test]
fn without_a_terminal_updates_the_plugin() {
    let t = setup();
    let (ok, out) = t.s10x(&t.root, &["update"]);
    assert!(ok, "{out}");
    assert!(out.contains("feat: change a skill"), "{out}");
    assert!(plugin_updated(&t));
}

#[test]
fn a_missing_plugin_prints_the_install_command() {
    let t = setup();
    fs::write(t.fake.join("plugins.json"), "[]\n").unwrap();
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(out.contains("claude plugin install s10x@s10x"), "{out}");
    assert!(!plugin_updated(&t));
}

#[test]
fn a_failed_plugin_update_carries_on_and_fails() {
    let t = setup();
    fs::write(t.fake.join("plugin_fail"), "").unwrap();
    let (ok, out) = update(&t);
    assert!(!ok);
    assert!(out.contains("plugin update failed"), "{out}");
    assert!(out.contains("no repo needs s10x init"), "{out}");
}

// 更新 profile 列出的每個設定目錄

/// Creates config directories `a` and `b` and returns their paths.
fn config_dirs(t: &T) -> (String, String) {
    let dir = |d: &str| {
        fs::create_dir_all(t.root.join(d)).unwrap();
        t.root.join(d).display().to_string()
    };
    (dir("a"), dir("home/b"))
}

fn updated_in(t: &T, dir: &str) -> bool {
    t.log().contains(&format!(
        "claude plugin update s10x@s10x --scope user [{dir}]"
    ))
}

#[test]
fn updates_every_listed_config_dir_and_no_other() {
    let t = setup();
    let (a, b) = config_dirs(&t);
    t.profile(&format!("[agent_profiles]\na = \"{a}\"\nb = \"~/b\"\n"));
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(updated_in(&t, &a) && updated_in(&t, &b), "{}", t.log());
    assert!(
        out.contains(&format!("config directory {a}:")) && out.contains("config directory ~/b:"),
        "{out}"
    );
    // The current config directory is not in the list.
    assert_eq!(t.log().matches("claude plugin update").count(), 2);
}

#[test]
fn a_failed_config_dir_does_not_stop_the_others() {
    for broken in ["plugin_fail", "no_market"] {
        let t = setup();
        let (a, b) = config_dirs(&t);
        fs::write(t.root.join("a").join(broken), "").unwrap();
        t.profile(&format!("[agent_profiles]\na = \"{a}\"\nb = \"{b}\"\n"));
        let (ok, out) = update(&t);
        assert!(!ok, "{out}");
        assert!(
            out.contains("plugin update failed") || out.contains("claude plugin marketplace add"),
            "{out}"
        );
        assert!(!updated_in(&t, &a) || broken == "plugin_fail");
        assert!(updated_in(&t, &b), "{}", t.log());
        assert!(out.contains("no repo needs s10x init"), "{out}");
    }
}

#[test]
fn a_missing_plugin_in_a_config_dir_prints_its_install_command() {
    let t = setup();
    let (a, _) = config_dirs(&t);
    fs::write(t.root.join("a/plugins.json"), "[]\n").unwrap();
    t.profile(&format!("[agent_profiles]\na = \"{a}\"\n"));
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(
        out.contains(&format!(
            "CLAUDE_CONFIG_DIR={a} claude plugin install s10x@s10x"
        )),
        "{out}"
    );
}

#[test]
fn a_bad_config_dir_path_fails_and_is_not_created() {
    let t = setup();
    let (_, b) = config_dirs(&t);
    let gone = t.root.join("gone");
    t.profile(&format!(
        "[agent_profiles]\ngone = \"{}\"\nrel = \"rel/dir\"\nb = \"{b}\"\n",
        gone.display()
    ));
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(
        out.contains(&gone.display().to_string()) && out.contains("rel/dir"),
        "{out}"
    );
    assert!(!gone.exists() && !t.root.join("rel").exists());
    assert!(updated_in(&t, &b), "{}", t.log());
    assert_eq!(t.log().matches("claude plugin update").count(), 1);
}

#[test]
fn an_empty_config_dir_list_updates_the_current_one() {
    let t = setup();
    t.profile("[agent_profiles]\n");
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(updated_in(&t, ""), "{}", t.log());
    assert!(!out.contains("config directory"), "{out}");
}

#[test]
fn a_malformed_config_dir_list_updates_no_plugin() {
    let t = setup();
    t.profile("[agent_profiles]\nx = \"/x\"\ny = 1\n");
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("agent_profiles"), "{out}");
    assert!(!plugin_updated(&t));
    assert!(out.contains("no repo needs s10x init"), "{out}");
}

// 列出段落過期的 repo

#[test]
fn lists_repos_with_a_stale_section_and_a_prompt_for_them() {
    let t = setup();
    // init writes the current section and adds the repo to the list.
    t.s10x_tty(&t.repo, &["init"], "y\n");
    t.sh(&t.root, "git clone -q https://github.com/o/r.git stale && printf '# A\\n\\n## s10x\\n\\nOld text.\\n' > stale/AGENTS.md && git clone -q https://github.com/o/r.git none");
    let path = |d: &str| t.root.join(d).canonicalize().unwrap().display().to_string();
    let list = fs::read_to_string(t.root.join("home/.config/s10x/repos")).unwrap();
    repo_list(
        &t,
        &format!(
            "{list}{}\n{}\n{}\n",
            path("stale"),
            t.root.join("deleted").display(),
            path("none")
        ),
    );
    let state = || {
        ["repo", "stale", "none"]
            .map(|d| {
                t.sh(
                    &t.root.join(d),
                    "git status --porcelain; cat AGENTS.md 2>/dev/null; true",
                )
            })
            .join("\n")
    };
    let before = state();
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(
        out.contains(&path("stale")) && out.contains(&path("none")),
        "{out}"
    );
    assert!(!out.lines().any(|l| l.trim() == path("repo")), "{out}");
    assert!(!out.contains("deleted"), "{out}");
    let prompt = out.split("---\n").nth(1).unwrap_or_default();
    let notes = t.root.join("market/docs/migrating.md");
    assert!(
        prompt.starts_with(&format!(
            "Read the migration notes {} and follow their steps for these repos:\n- {}\n- {}\n",
            notes.display(),
            path("stale"),
            path("none")
        )),
        "{out}"
    );
    assert_eq!(state(), before);
}

#[test]
fn prints_no_prompt_when_no_plugin_was_updated() {
    let t = setup();
    fs::write(t.fake.join("plugin_fail"), "").unwrap();
    t.sh(&t.root, "git clone -q https://github.com/o/r.git stale && printf '# A\\n\\n## s10x\\n\\nOld text.\\n' > stale/AGENTS.md");
    let stale = t.root.join("stale").canonicalize().unwrap();
    repo_list(&t, &format!("{}\n", stale.display()));
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(out.contains(&format!("  {}\n", stale.display())), "{out}");
    assert!(!out.contains("migrating.md"), "{out}");
}

#[test]
fn prints_no_prompt_without_a_stale_repo() {
    let t = setup();
    t.s10x_tty(&t.repo, &["init"], "y\n");
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(out.contains("no repo needs s10x init"), "{out}");
    assert!(!out.contains("migrating.md"), "{out}");
}

// 最後執行 doctor

#[test]
fn runs_doctor_in_an_initialised_repo() {
    let t = setup();
    t.configure();
    t.gh("logged_out", "x");
    let (ok, out) = t.s10x_tty(&t.repo, &["update"], "");
    assert!(!ok);
    assert!(item(&out, "gh login").starts_with("✗"), "{out}");
}

#[test]
fn skips_doctor_outside_an_initialised_repo() {
    let t = setup();
    let (ok, out) = t.s10x_tty(&t.repo, &["update"], "");
    assert!(ok, "{out}");
    assert!(out.contains("skipped s10x doctor"), "{out}");
}
