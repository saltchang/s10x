//! `s10x --version`: the CLI's version, channel and commit, then the s10x plugin's channel and commit in each Claude Code
//! config directory.
use crate::{agent_profile_dirs, config_path};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub fn print() {
    let commit = env!("S10X_COMMIT");
    let from = match cli_channel() {
        Some(channel) => format!("{channel} channel, {commit}"),
        None => format!("{commit}, not installed from a channel"),
    };
    println!("s10x CLI {} ({from})", env!("CARGO_PKG_VERSION"));
    println!("\nClaude Code Plugin");
    let dirs = match agent_profile_dirs() {
        Ok(dirs) if !dirs.is_empty() => dirs,
        _ => vec![current_dir()],
    };
    for raw in dirs {
        println!("- Profile {raw}: {}", plugin(&config_path(&raw)));
    }
}

/// The config directory Claude Code uses without an agent profile, with the home directory as `~`.
fn current_dir() -> String {
    let Ok(dir) = env::var("CLAUDE_CONFIG_DIR") else {
        return "~/.claude".into();
    };
    match env::var("HOME")
        .ok()
        .and_then(|h| dir.strip_prefix(&format!("{h}/")).map(String::from))
    {
        Some(rest) => format!("~/{rest}"),
        None => dir,
    }
}

/// The channel this binary was installed from; None when it is not the binary that was installed.
fn cli_channel() -> Option<String> {
    let exe = fs::canonicalize(env::current_exe().ok()?).ok()?;
    match crate::update::installed() {
        Some(i) if fs::canonicalize(&i.path).is_ok_and(|p| p == exe) => Some(i.channel),
        _ => cargo_channel(),
    }
}

/// The branch cargo installed this binary from, as `s10x update` did before binaries; None when the binary is not the
/// one cargo installed.
pub fn cargo_channel() -> Option<String> {
    // shortcut: ignores install.root in cargo's config; read it when someone installs there.
    let root = ["CARGO_INSTALL_ROOT", "CARGO_HOME"]
        .into_iter()
        .find_map(env::var_os)
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| Path::new(&h).join(".cargo")))?;
    let installed = fs::canonicalize(root.join("bin/s10x")).ok()?;
    if fs::canonicalize(env::current_exe().ok()?).ok()? != installed {
        return None;
    }
    // A key reads like `s10x 0.4.0 (git+https://github.com/o/r.git?branch=beta#<sha>)`.
    let records = json(&root.join(".crates2.json"));
    let key = records["installs"]
        .as_object()?
        .keys()
        .find(|k| k.starts_with("s10x "))?;
    Some(key.split("?branch=").nth(1)?.split('#').next()?.to_string())
}

/// The s10x plugin's channel and commit in config directory `dir`.
fn plugin(dir: &Path) -> String {
    let plugins = json(&dir.join("plugins/installed_plugins.json"));
    // `s10x update` installs the user-scope copy; another scope may also have one.
    let copies = plugins["plugins"]["s10x@s10x"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let copy = copies
        .iter()
        .find(|c| c["scope"] == "user")
        .or(copies.first());
    let Some(sha) = copy.and_then(|c| c["gitCommitSha"].as_str()) else {
        return "not installed".into();
    };
    let markets = json(&dir.join("plugins/known_marketplaces.json"));
    let channel = match markets["s10x"]["source"]["ref"].as_str() {
        Some(r) if !r.is_empty() => format!("{r} channel"),
        _ => "default branch".into(),
    };
    format!("{channel}, {}", &sha[..sha.len().min(7)])
}

/// The JSON in `path`, or null when it cannot be read.
fn json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}
