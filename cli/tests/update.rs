// Integration tests for `s10x update`.
mod common;
use common::{item, T};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
    process::Stdio,
};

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
"plugin marketplace add "*)
  [ -f "$FAKE/add_fail" ] && [ "${4##*#}" = beta ] && exit 0
  [ -f "$FAKE/markets.removed" ] && sed "s|\"ref\": \"[^\"]*\"|\"ref\": \"${4##*#}\"|" "$FAKE/markets.removed" > "$FAKE/markets.json" && rm "$FAKE/markets.removed"
  true ;;
"plugin install s10x@s10x --scope user") true ;;
"plugin update s10x@s10x --scope user") [ -f "$FAKE/plugin_fail" ] || [ -f "$c/plugin_fail" ] && { echo "plugin update failed" >&2; exit 1; }; true ;;
*) echo "unexpected: claude $*" >&2; exit 1 ;;
esac
"#;

// Serves every s10x-* asset as the s10x under test and SHA256SUMS with its checksum under each name; logs each URL.
// bad_sum makes the checksum wrong; curl_fail makes every download fail as a 404 does.
const CURL: &str = r#"#!/bin/sh
for a; do case "$a" in https://*) url=$a ;; esac; done
while [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done
echo "curl $url" >> "$FAKE/log"
[ -f "$FAKE/curl_fail" ] && { echo "curl: (22) The requested URL returned error: 404" >&2; exit 22; }
case "$url" in
*/SHA256SUMS)
  sum=$(sha256sum "$S10X_UNDER_TEST" | cut -d' ' -f1)
  [ -f "$FAKE/bad_sum" ] && sum=0000000000000000000000000000000000000000000000000000000000000000
  for t in x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
    echo "$sum  s10x-$t"
  done > "$out" ;;
*) cp "$S10X_UNDER_TEST" "$out" ;;
esac
"#;

/// A repo whose installed plugin is origin's first commit, with two newer commits on origin: one changes a skill.
/// The installed CLI is a copy of the s10x under test, which `s10x update` replaces.
fn setup() -> T {
    let t = T::new("update");
    t.tool("claude", CLAUDE);
    t.tool("curl", CURL);
    t.tool(
        "uname",
        "#!/bin/sh
case $1 in -s) cat \"$FAKE/os\" 2>/dev/null || echo Linux ;; -m) echo x86_64 ;; esac\n",
    );
    // The fake cargo "builds" the s10x under test into the --root it gets.
    t.tool(
        "cargo",
        "#!/bin/sh\necho \"cargo $* fetch-with-cli=$CARGO_NET_GIT_FETCH_WITH_CLI path=${PATH%%:*}\" >> \"$FAKE/log\"\n[ -f \"$FAKE/cargo_fail\" ] && { echo 'error: could not compile' >&2; exit 101; }\nwhile [ \"$1\" != --root ]; do shift; done\nmkdir -p \"$2/bin\" && cp \"$S10X_UNDER_TEST\" \"$2/bin/s10x\"\n",
    );
    fs::create_dir_all(t.root.join("inst")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_s10x"), cli(&t)).unwrap();
    t.sh(&t.root, "git clone -q https://github.com/o/r.git market");
    let old = t.sh(&t.root, "git -C market rev-parse --short=12 HEAD");
    t.sh(&t.root, "git clone -q https://github.com/o/r.git up && cd up && mkdir -p skills/a && echo x > skills/a/SKILL.md && git add . && git commit -qm 'feat: change a skill' && echo y >> README.md && git commit -qam 'docs: readme only' && git tag v0.5.0 && git push -q origin main main:stable main:beta main:canary v0.5.0");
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

/// The installed CLI.
fn cli(t: &T) -> std::path::PathBuf {
    t.root.join("inst/s10x")
}

/// Runs the installed CLI with `args` in `dir`.
fn run_in(t: &T, dir: &Path, args: &[&str]) -> (bool, String) {
    run_path_first(t, &[], dir, args)
}

/// Runs the installed CLI with `args` in `dir` and `first` before the rest of PATH.
fn run_path_first(t: &T, first: &[&Path], dir: &Path, args: &[&str]) -> (bool, String) {
    let mut c = t.cmd(cli(t).to_str().unwrap(), dir);
    common::path_first(&mut c, first);
    let o = c
        .args(args)
        .env("S10X_UNDER_TEST", env!("CARGO_BIN_EXE_s10x"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.success(), out)
}

fn run(t: &T, args: &[&str]) -> (bool, String) {
    run_in(t, &t.root, args)
}

fn update(t: &T) -> (bool, String) {
    run(t, &["update"])
}

/// The channel and source flag in the install record of the installed CLI.
fn recorded(t: &T) -> String {
    recorded_for(t, &cli(t))
}

fn recorded_for(t: &T, exe: &Path) -> String {
    let name = fs::canonicalize(exe)
        .unwrap()
        .to_string_lossy()
        .replace('/', "%");
    fs::read_to_string(
        t.root
            .join(format!("home/.config/s10x/installs/{name}.json")),
    )
    .unwrap_or_default()
}

const ASSET: &str = "s10x-x86_64-unknown-linux-musl";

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

/// Asserts that `line` comes before `next` in the log.
fn before(log: &str, line: &str, next: &str) {
    let at = |l: &str| log.find(l).unwrap_or_else(|| panic!("no {l}:\n{log}"));
    assert!(at(line) < at(next), "{line} before {next}:\n{log}");
}

#[test]
fn downloads_the_stable_binary_then_updates_the_plugin() {
    let t = setup();
    let ino = fs::metadata(cli(&t)).unwrap().ino();
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    let log = t.log();
    assert!(
        log.contains(&format!(
            "curl https://github.com/o/r/releases/latest/download/{ASSET}\ncurl https://github.com/o/r/releases/latest/download/SHA256SUMS\n"
        )),
        "{log}"
    );
    assert!(!log.contains("cargo"), "{log}");
    // The rename put a new file in place of the running binary.
    assert_ne!(fs::metadata(cli(&t)).unwrap().ino(), ino);
    assert!(
        recorded(&t).contains("\"channel\":\"stable\""),
        "{}",
        recorded(&t)
    );
    assert!(
        recorded(&t).contains("\"source\":false"),
        "{}",
        recorded(&t)
    );
    assert!(out.contains("feat: change a skill"), "{out}");
    assert!(!out.contains("docs: readme only"), "{out}");
    assert!(plugin_updated(&t));
    assert!(!out.contains("config directory"), "{out}");
    assert!(out.contains("restart Claude Code"), "{out}");
}

#[test]
fn installs_the_newest_beta_release_with_beta() {
    let t = setup();
    let (ok, out) = run(&t, &["update", "--beta"]);
    assert!(ok, "{out}");
    let log = t.log();
    assert!(
        log.contains(&format!(
            "curl https://github.com/o/r/releases/download/v0.5.0/{ASSET}"
        )),
        "{log}"
    );
    before(
        &log,
        "claude plugin marketplace remove s10x",
        "claude plugin marketplace add o/r#beta",
    );
    before(
        &log,
        "claude plugin marketplace add o/r#beta",
        "claude plugin install s10x@s10x --scope user",
    );
    assert!(out.contains("from the beta channel"), "{out}");
}

#[test]
fn canary_stays_until_another_channel_is_picked() {
    let t = setup();
    let (ok, out) = run(&t, &["update", "--canary"]);
    assert!(ok, "{out}");
    assert!(out.contains("from the canary channel"), "{out}");
    assert!(
        recorded(&t).contains("\"channel\":\"canary\""),
        "{}",
        recorded(&t)
    );
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    let log = t.log();
    assert_eq!(
        log.matches(&format!(
            "curl https://github.com/o/r/releases/download/canary/{ASSET}"
        ))
        .count(),
        2,
        "{log}"
    );
    assert!(!log.contains("releases/latest"), "{log}");
    assert!(!log.contains("o/r#stable"), "{log}");
    let (ok, out) = run(&t, &["update", "--stable"]);
    assert!(ok, "{out}");
    assert!(t.log().contains("releases/latest/download"), "{}", t.log());
    assert!(out.contains("from the stable channel"), "{out}");
    assert!(recorded(&t).contains("\"channel\":\"stable\""));
}

#[test]
fn builds_any_branch_from_source_with_channel_and_keeps_it() {
    let t = setup();
    t.sh(&t.root, "git -C up push -q origin main:s10x/9-try");
    let (ok, out) = run(&t, &["update", "--channel", "s10x/9-try"]);
    assert!(ok, "{out}");
    let log = t.log();
    assert!(
        log.contains("cargo install --locked --git https://github.com/o/r.git --branch s10x/9-try s10x --root "),
        "{log}"
    );
    assert!(log.contains("fetch-with-cli=true"), "{log}");
    // cargo finds its --root's bin on PATH, so it does not tell the user to add that staging directory.
    let line = log
        .lines()
        .find(|l| l.starts_with("cargo install"))
        .unwrap();
    let root = line
        .split(" --root ")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap();
    assert!(line.ends_with(&format!("path={root}/bin")), "{line}");
    assert!(!log.contains("curl"), "{log}");
    assert!(
        log.contains("claude plugin marketplace add o/r#s10x/9-try"),
        "{log}"
    );
    assert!(out.contains("from the s10x/9-try channel"), "{out}");
    assert!(recorded(&t).contains("\"source\":true"), "{}", recorded(&t));
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert_eq!(
        t.log().matches("--branch s10x/9-try").count(),
        2,
        "{}",
        t.log()
    );
    assert!(!t.log().contains("curl"), "{}", t.log());
}

#[test]
fn channel_flags_cannot_be_used_together() {
    let t = setup();
    for flags in [["--stable", "--canary"], ["--channel=x", "--beta"]] {
        let (ok, out) = run(&t, &["update", flags[0], flags[1]]);
        assert!(!ok, "{out}");
        assert!(out.contains("cannot be used with"), "{out}");
    }
    assert!(
        !t.log().contains("cargo") && !t.log().contains("curl"),
        "{}",
        t.log()
    );
}

#[test]
fn help_lists_the_channels() {
    let t = setup();
    let (ok, out) = run(&t, &["update", "--help"]);
    assert!(ok, "{out}");
    for flag in ["--stable", "--beta", "--canary", "--channel <BRANCH>"] {
        assert!(out.contains(flag), "{out}");
    }
}

#[test]
fn a_wrong_checksum_keeps_the_binary() {
    let t = setup();
    fs::write(t.fake.join("bad_sum"), "").unwrap();
    let before = fs::read(cli(&t)).unwrap();
    let ino = fs::metadata(cli(&t)).unwrap().ino();
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!("the checksum of {ASSET} does not match")),
        "{out}"
    );
    assert!(out.contains("the CLI was not updated"), "{out}");
    assert_eq!(fs::metadata(cli(&t)).unwrap().ino(), ino);
    assert_eq!(fs::read(cli(&t)).unwrap(), before);
    assert!(recorded(&t).is_empty());
    assert!(!plugin_updated(&t));
    // The staging directory is gone.
    assert_eq!(fs::read_dir(t.root.join("inst")).unwrap().count(), 1);
}

#[test]
fn an_unsupported_platform_prints_the_source_build_command() {
    let t = setup();
    fs::write(t.fake.join("os"), "FreeBSD\n").unwrap();
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(
        out.contains("there is no prebuilt s10x binary for FreeBSD x86_64; build it from source with: cargo install --locked --git https://github.com/o/r.git --branch stable s10x"),
        "{out}"
    );
    assert!(!t.log().contains("curl"), "{}", t.log());
    assert!(!plugin_updated(&t));
}

#[test]
fn a_failed_download_stops() {
    let t = setup();
    fs::write(t.fake.join("curl_fail"), "").unwrap();
    repo_list(&t, "/nowhere\n");
    let (ok, out) = update(&t);
    assert!(!ok, "{out}");
    assert!(
        out.contains("cannot download https://github.com/o/r/releases/latest/download/"),
        "{out}"
    );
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
fn a_cli_from_cargo_keeps_its_channel_as_a_binary() {
    let t = setup();
    let cargo = t.root.join("cargo");
    fs::create_dir_all(cargo.join("bin")).unwrap();
    fs::rename(cli(&t), cargo.join("bin/s10x")).unwrap();
    fs::write(
        cargo.join(".crates2.json"),
        "{\"installs\":{\"s10x 0.4.0 (git+https://github.com/o/r.git?branch=beta#0123456789abcdef)\":{\"bins\":[\"s10x\"]}}}",
    )
    .unwrap();
    let o = t
        .cmd(cargo.join("bin/s10x").to_str().unwrap(), &t.root)
        .args(["update"])
        .env("CARGO_HOME", &cargo)
        .env("S10X_UNDER_TEST", env!("CARGO_BIN_EXE_s10x"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(t.log().contains("releases/download/v0.5.0/"), "{}", t.log());
    assert!(!t.log().contains("cargo install"), "{}", t.log());
    assert!(recorded_for(&t, &cargo.join("bin/s10x")).contains("\"channel\":\"beta\""));
}

#[test]
fn a_failed_channel_switch_restores_the_marketplace_and_the_plugin() {
    let t = setup();
    fs::write(t.fake.join("add_fail"), "").unwrap();
    let (ok, out) = run(&t, &["update", "--beta"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("cannot add the beta channel's marketplace"),
        "{out}"
    );
    let log = t.log();
    before(
        &log,
        "claude plugin marketplace add o/r#beta",
        "claude plugin marketplace add o/r#stable",
    );
    before(
        &log,
        "claude plugin marketplace add o/r#stable",
        "claude plugin install s10x@s10x --scope user",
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
fn a_failed_source_build_stops() {
    let t = setup();
    fs::write(t.fake.join("cargo_fail"), "").unwrap();
    let (ok, out) = run(&t, &["update", "--channel", "main"]);
    assert!(!ok);
    assert!(out.contains("could not compile"), "{out}");
    assert!(out.contains("the CLI was not updated"), "{out}");
    assert!(
        !t.log().contains("claude plugin marketplace update"),
        "{}",
        t.log()
    );
}

#[test]
fn a_missing_cargo_stops_a_source_build() {
    let t = setup();
    t.missing("cargo");
    let (ok, out) = run(&t, &["update", "--channel", "main"]);
    assert!(!ok);
    assert!(out.contains("the CLI build failed"), "{out}");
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
fn reads_the_plugin_lists_with_no_space_after_a_colon() {
    let t = setup();
    for name in ["markets.json", "plugins.json"] {
        let file = t.fake.join(name);
        let list = fs::read_to_string(&file).unwrap();
        fs::write(&file, list.replace("\": ", "\":")).unwrap();
    }
    let (ok, out) = update(&t);
    assert!(ok, "{out}");
    assert!(out.contains("feat: change a skill"), "{out}");
    assert!(plugin_updated(&t), "{out}");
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
    let (ok, out) = run_in(&t, &t.repo, &["update"]);
    assert!(!ok);
    assert!(item(&out, "gh login").starts_with("✗"), "{out}");
}

#[test]
fn skips_doctor_outside_an_initialised_repo() {
    let t = setup();
    let (ok, out) = run_in(&t, &t.repo, &["update"]);
    assert!(ok, "{out}");
    assert!(out.contains("skipped s10x doctor"), "{out}");
}

// PATH 上的另一個 s10x

/// An older s10x in its own directory, which `s10x update` does not touch; returns its path.
fn other_s10x(t: &T) -> std::path::PathBuf {
    let dir = t.root.join("old");
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("s10x");
    fs::write(&p, "#!/bin/sh\necho old s10x\n").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    fs::canonicalize(p).unwrap()
}

#[test]
fn names_another_s10x_after_the_updated_one_and_keeps_it() {
    let t = setup();
    let other = other_s10x(&t);
    let exe = fs::canonicalize(cli(&t)).unwrap();
    let (ok, out) = run_path_first(
        &t,
        &[exe.parent().unwrap(), other.parent().unwrap()],
        &t.root,
        &["update"],
    );
    assert!(ok, "{out}");
    let before = format!(
        "another s10x is on PATH: {}; s10x update replaces only {}",
        other.display(),
        exe.display()
    );
    let after = format!(
        "{} is still there; s10x update does not remove it. To remove it, run: rm {}",
        other.display(),
        other.display()
    );
    let at = |l: &str| out.find(l).unwrap_or_else(|| panic!("no {l}:\n{out}"));
    assert!(at(&before) < at(&after), "{out}");
    assert!(
        at(&after) < at("the s10x plugin has a new version"),
        "{out}"
    );
    assert!(!out.contains("PATH runs"), "{out}");
    assert_eq!(
        fs::read_to_string(&other).unwrap(),
        "#!/bin/sh\necho old s10x\n"
    );
}

#[test]
fn asks_to_change_path_when_another_s10x_comes_first() {
    let t = setup();
    let other = other_s10x(&t);
    let exe = fs::canonicalize(cli(&t)).unwrap();
    let (ok, out) = run_path_first(
        &t,
        &[other.parent().unwrap(), exe.parent().unwrap()],
        &t.root,
        &["update"],
    );
    assert!(ok, "{out}");
    assert!(
        out.contains(&format!(
            "PATH runs {}, not the updated {}; put {} before {} in PATH",
            other.display(),
            exe.display(),
            exe.parent().unwrap().display(),
            other.parent().unwrap().display()
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!("{} is still there", other.display())),
        "{out}"
    );
}

#[test]
fn says_nothing_about_path_with_one_s10x() {
    let t = setup();
    let exe = fs::canonicalize(cli(&t)).unwrap();
    let (ok, out) = run_path_first(&t, &[exe.parent().unwrap()], &t.root, &["update"]);
    assert!(ok, "{out}");
    assert!(!out.contains("another s10x"), "{out}");
    assert!(!out.contains("PATH runs"), "{out}");
    assert!(!out.contains("is still there"), "{out}");
}
