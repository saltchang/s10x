// Integration tests for `s10x --version`.
mod common;
use common::T;
use std::{fs, os::unix::fs::symlink, path::Path};

const COMMIT: &str = env!("S10X_COMMIT");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Runs `s10x <flag>` with `$CARGO_HOME` at `cargo`.
fn version(t: &T, cargo: &Path, flag: &str) -> (bool, String) {
    let mut c = t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo);
    c.arg(flag).env("CARGO_HOME", cargo);
    let o = c.output().unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    )
}

/// A cargo home whose `bin/s10x` is the s10x under test, installed from `branch`.
fn installed(t: &T, branch: &str) -> std::path::PathBuf {
    let cargo = t.root.join("cargo");
    fs::create_dir_all(cargo.join("bin")).unwrap();
    symlink(env!("CARGO_BIN_EXE_s10x"), cargo.join("bin/s10x")).unwrap();
    fs::write(
        cargo.join(".crates2.json"),
        format!("{{\"installs\":{{\"s10x 0.1.0 (git+https://github.com/o/r.git?branch={branch}#0123456789abcdef)\":{{\"bins\":[\"s10x\"]}}}}}}"),
    )
    .unwrap();
    cargo
}

/// Records the s10x plugin at `sha` in config directory `dir`, from a marketplace that follows `reference`.
fn plugin(dir: &Path, sha: &str, reference: &str) {
    fs::create_dir_all(dir.join("plugins")).unwrap();
    fs::write(
        dir.join("plugins/installed_plugins.json"),
        format!("{{\"version\":2,\"plugins\":{{\"s10x@s10x\":[{{\"scope\":\"user\",\"gitCommitSha\":\"{sha}\"}}]}}}}"),
    )
    .unwrap();
    fs::write(
        dir.join("plugins/known_marketplaces.json"),
        format!("{{\"s10x\":{{\"source\":{{\"source\":\"github\",\"repo\":\"o/r\",\"ref\":\"{reference}\"}}}}}}"),
    )
    .unwrap();
}

#[test]
fn stable_and_beta_installs_name_their_channel() {
    for branch in ["stable", "beta"] {
        let t = T::new("version");
        let cargo = installed(&t, branch);
        let (ok, out) = version(&t, &cargo, "--version");
        assert!(ok, "{out}");
        assert_eq!(
            out.lines().next().unwrap(),
            format!("s10x CLI {VERSION} ({branch} channel, {COMMIT})")
        );
    }
}

#[test]
fn a_local_build_names_no_channel() {
    let t = T::new("version");
    let cargo = installed(&t, "beta");
    // The binary under test is not the one cargo installed.
    fs::remove_file(cargo.join("bin/s10x")).unwrap();
    fs::write(cargo.join("bin/s10x"), "").unwrap();
    let (ok, out) = version(&t, &cargo, "--version");
    assert!(ok, "{out}");
    assert_eq!(
        out.lines().next().unwrap(),
        format!("s10x CLI {VERSION} ({COMMIT}, not installed from a channel)")
    );
}

#[test]
fn lists_the_plugin_of_each_agent_profile() {
    let t = T::new("version");
    let home = t.root.join("home");
    plugin(
        &home.join(".claude-work"),
        "076c996843637366a9214b091567ab34ac4409b9",
        "beta",
    );
    fs::create_dir_all(home.join(".claude")).unwrap();
    t.profile("[agent_profiles]\nwork = '~/.claude-work'\npersonal = '~/.claude'\n");
    let (ok, out) = version(&t, &t.root.join("cargo"), "--version");
    assert!(ok, "{out}");
    let rest: Vec<_> = out.lines().skip(1).collect();
    assert_eq!(
        rest,
        [
            "",
            "Claude Code Plugin",
            // The profile's table lists its names in alphabetical order.
            "- Profile ~/.claude: not installed",
            "- Profile ~/.claude-work: beta channel, 076c996",
        ]
    );
}

#[test]
fn without_agent_profiles_lists_the_default_config_directory() {
    let t = T::new("version");
    plugin(&t.root.join("home/.claude"), "abcdef0123456789", "");
    let (ok, out) = version(&t, &t.root.join("cargo"), "--version");
    assert!(ok, "{out}");
    assert!(
        out.ends_with("Claude Code Plugin\n- Profile ~/.claude: default branch, abcdef0\n"),
        "{out}"
    );
}

#[test]
fn shows_claude_config_dir_under_home_with_a_tilde() {
    let t = T::new("version");
    let dir = t.root.join("home/.claude-x");
    plugin(&dir, "abcdef0123456789", "beta");
    let mut c = t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo);
    c.arg("--version").env("CLAUDE_CONFIG_DIR", &dir);
    let out = String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned();
    assert!(
        out.ends_with("- Profile ~/.claude-x: beta channel, abcdef0\n"),
        "{out}"
    );
}

#[test]
fn cargo_install_root_takes_precedence_over_cargo_home() {
    let t = T::new("version");
    let root = installed(&t, "beta");
    let mut c = t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo);
    c.arg("--version")
        .env("CARGO_HOME", t.root.join("elsewhere"))
        .env("CARGO_INSTALL_ROOT", &root);
    let out = String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned();
    assert!(
        out.starts_with(&format!("s10x CLI {VERSION} (beta channel, {COMMIT})\n")),
        "{out}"
    );
}

#[test]
fn shows_the_user_scope_copy_of_the_plugin() {
    let t = T::new("version");
    let dir = t.root.join("home/.claude");
    plugin(&dir, "2222222222", "beta");
    fs::write(
        dir.join("plugins/installed_plugins.json"),
        "{\"plugins\":{\"s10x@s10x\":[{\"scope\":\"project\",\"gitCommitSha\":\"1111111111\"},{\"scope\":\"user\",\"gitCommitSha\":\"2222222222\"}]}}",
    )
    .unwrap();
    let (ok, out) = version(&t, &t.root.join("cargo"), "--version");
    assert!(ok);
    assert!(
        out.ends_with("- Profile ~/.claude: beta channel, 2222222\n"),
        "{out}"
    );
}

#[test]
fn short_flag_prints_the_same() {
    let t = T::new("version");
    let cargo = installed(&t, "stable");
    plugin(&t.root.join("home/.claude"), "abcdef0123456789", "stable");
    let (ok, long) = version(&t, &cargo, "--version");
    assert!(ok);
    assert_eq!(version(&t, &cargo, "-V"), (true, long));
}

#[test]
fn a_downloaded_binary_names_the_channel_it_recorded() {
    let t = T::new("version");
    let dir = t.root.join("home/.config/s10x/installs");
    fs::create_dir_all(&dir).unwrap();
    let record = |path: &str| {
        let name = path.replace('/', "%");
        fs::write(
            dir.join(format!("{name}.json")),
            "{\"channel\":\"canary\",\"source\":false}\n",
        )
        .unwrap();
    };
    let exe = fs::canonicalize(env!("CARGO_BIN_EXE_s10x")).unwrap();
    record(exe.to_str().unwrap());
    let (ok, out) = version(&t, &t.root.join("cargo"), "--version");
    assert!(ok, "{out}");
    assert_eq!(
        out.lines().next().unwrap(),
        format!("s10x CLI {VERSION} (canary channel, {COMMIT})")
    );
    // A record of another binary says nothing about this one.
    fs::remove_dir_all(&dir).unwrap();
    fs::create_dir_all(&dir).unwrap();
    record("/elsewhere/s10x");
    let (_, out) = version(&t, &t.root.join("cargo"), "--version");
    assert!(out.contains("not installed from a channel"), "{out}");
}
