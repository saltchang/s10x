//! `s10x update [--stable | --beta | --canary | --channel <branch>]`: update the CLI and the s10x plugin to the newest
//! version of the current channel, or switch to another one. A channel is a GitHub release with prebuilt binaries and a
//! branch of the s10x marketplace's source repo, which the plugin installs from. `--channel` builds the CLI of any
//! branch from source instead. The new binary replaces the running one. Then list repos whose `## s10x` section is
//! stale with a prompt that has a coding agent update them, then run `s10x doctor`.
//! Changes no file in any repo.
use crate::{
    agent::claude_list,
    doctor, init,
    profile::{agent_profile_dirs, each_config_dir},
    repo::{init_record, main_dir, repo_list_text},
    util::{git, path_str, run, R},
};
use serde_json::{json, Value};
use std::{
    env, fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};

const PLUGIN: &str = "s10x@s10x";

/// What the last `s10x update` or install recorded for one binary.
pub struct Install {
    pub channel: String,
    /// Built from source with `--channel` rather than downloaded.
    pub source: bool,
}

/// The record of the binary at `exe`, a canonical path: `~/.config/s10x/installs/<exe with each / as %>.json`.
/// install.sh writes the same file.
fn record_path(exe: &Path) -> Option<PathBuf> {
    let name = format!("{}.json", exe.to_string_lossy().replace('/', "%"));
    Some(
        Path::new(&env::var_os("HOME")?)
            .join(".config/s10x/installs")
            .join(name),
    )
}

/// The install record of the binary at `exe`, or None when there is none or it cannot be read.
pub fn installed(exe: &Path) -> Option<Install> {
    let text = fs::read_to_string(record_path(exe)?).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    Some(Install {
        channel: v["channel"].as_str().filter(|c| !c.is_empty())?.into(),
        source: v["source"].as_bool().unwrap_or(false),
    })
}

/// `release` is `--stable`, `--beta` or `--canary`; `branch` is `--channel`. With neither, the current channel stays.
pub fn update(release: Option<&str>, branch: Option<String>) -> R<()> {
    let m = marketplace(&crate::util::here()?)?;
    let exe = env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("cannot find the running s10x: {e}"))?;
    let (channel, source) = match (release, branch) {
        (Some(c), _) => (c.to_string(), false),
        (None, Some(b)) => (b, true),
        (None, None) => match installed(&exe) {
            Some(i) => (i.channel, i.source),
            // A CLI that cargo installed before binaries existed: stable and beta move to binaries.
            None => match crate::version::cargo_channel() {
                Some(c) => {
                    let source = c != "stable" && c != "beta";
                    (c, source)
                }
                None => ("stable".into(), false),
            },
        },
    };
    let others: Vec<PathBuf> = on_path().into_iter().filter(|p| *p != exe).collect();
    for p in &others {
        println!(
            "another s10x is on PATH: {}; s10x update replaces only {}",
            p.display(),
            exe.display()
        );
    }
    let dir = exe.parent().ok_or("the running s10x has no directory")?;
    // The new binary is staged in the same directory, so the rename that replaces the running one is atomic.
    let stage = dir.join(format!(".s10x-update-{}", std::process::id()));
    fs::create_dir_all(&stage).map_err(|e| format!("cannot write to {}: {e}", dir.display()))?;
    let new = if source {
        build(&m.url, &channel, &stage)
    } else {
        download(&m, &channel, &stage)
    };
    let done = new.and_then(|new| {
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755))
            .and_then(|_| fs::rename(&new, &exe))
            .map_err(|e| format!("cannot replace {}: {e}", exe.display()))
    });
    fs::remove_dir_all(&stage).ok();
    done.map_err(|e| format!("{e}; the CLI was not updated"))?;
    record(&channel, source, &exe);
    if let Some(first) = on_path().into_iter().next().filter(|f| *f != exe) {
        println!(
            "PATH runs {}, not the updated {}; put {} before {} in PATH",
            first.display(),
            exe.display(),
            dir.display(),
            first.parent().unwrap_or(&first).display()
        );
    }
    for p in &others {
        println!(
            "{} is still there; s10x update does not remove it. To remove it, run: {}",
            p.display(),
            removal(p)
        );
    }
    // The new CLI does the rest, so the sections it compares are its own.
    let e = Command::new(&exe).args(["_update", &channel]).exec();
    Err(format!("cannot run the new s10x: {e}"))
}

/// Every `s10x` executable on PATH, canonical and without repeats, in PATH order.
pub fn on_path() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        let Ok(p) = fs::canonicalize(dir.join("s10x")) else {
            continue;
        };
        let runs =
            fs::metadata(&p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if runs && !found.contains(&p) {
            found.push(p);
        }
    }
    found
}

/// The command that removes the s10x at `p`: `cargo uninstall s10x` for the one cargo installed.
pub fn removal(p: &Path) -> String {
    let cargo = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(Path::new(&env::var_os("HOME")?).join(".cargo")))
        .and_then(|c| fs::canonicalize(c.join("bin")).ok());
    if cargo.is_some_and(|c| p.parent() == Some(c.as_path())) {
        "cargo uninstall s10x".into()
    } else {
        format!("rm {}", p.display())
    }
}

fn record(channel: &str, source: bool, exe: &Path) {
    let Some(path) = record_path(exe) else { return };
    let text = json!({ "channel": channel, "source": source });
    if let Err(e) = fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))
        .and_then(|_| fs::write(&path, format!("{text}\n")))
    {
        println!("cannot record the channel in {}: {e}", path.display());
    }
}

/// Builds the CLI of `branch` from source into `stage` and returns the binary.
fn build(url: &str, branch: &str, stage: &Path) -> R<PathBuf> {
    let root = stage.join("root");
    let status = Command::new("cargo")
        .args([
            "install", "--locked", "--git", url, "--branch", branch, "s10x", "--root",
        ])
        .arg(&root)
        // With the staging directory on PATH, cargo does not tell the user to add it.
        .env(
            "PATH",
            env::join_paths(
                std::iter::once(root.join("bin"))
                    .chain(env::split_paths(&env::var_os("PATH").unwrap_or_default())),
            )
            .map_err(|e| e.to_string())?,
        )
        // Fetch with the system git, which follows the user's git config such as an https-to-ssh rewrite.
        .env("CARGO_NET_GIT_FETCH_WITH_CLI", "true")
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!("the CLI build failed ({status})"));
    }
    Ok(root.join("bin/s10x"))
}

/// The release asset suffix for a platform as `uname -s` and `uname -m` print it. install.sh has the same table.
fn target(os: &str, arch: &str) -> Option<&'static str> {
    Some(match (os, arch) {
        ("Linux", "x86_64") => "x86_64-unknown-linux-musl",
        ("Linux", "aarch64" | "arm64") => "aarch64-unknown-linux-musl",
        ("Darwin", "x86_64") => "x86_64-apple-darwin",
        ("Darwin", "arm64" | "aarch64") => "aarch64-apple-darwin",
        _ => return None,
    })
}

/// Downloads the binary of `channel` for this platform into `stage`, checks it against the release's SHA256SUMS and
/// returns it.
fn download(m: &Market, channel: &str, stage: &Path) -> R<PathBuf> {
    let uname = |flag| run(stage, "uname", &[flag]).unwrap_or_default();
    let (os, arch) = (uname("-s"), uname("-m"));
    let target = target(&os, &arch).ok_or_else(|| {
        format!(
            "there is no prebuilt s10x binary for {os} {arch}; build it from source with: cargo install --locked --git {} --branch {channel} s10x",
            m.url
        )
    })?;
    let repo = github_repo(m).ok_or(
        "the s10x marketplace's source is not on GitHub, so there is no binary to download; build from a branch with s10x update --channel <branch>",
    )?;
    let base = match channel {
        "stable" => format!("https://github.com/{repo}/releases/latest/download"),
        "beta" => format!(
            "https://github.com/{repo}/releases/download/{}",
            beta_tag(&m.url)?
        ),
        tag => format!("https://github.com/{repo}/releases/download/{tag}"),
    };
    let asset = format!("s10x-{target}");
    let get = |name: &str| {
        let url = format!("{base}/{name}");
        run(stage, "curl", &["-fsSL", "--retry", "2", "-o", name, &url])
            .map_err(|e| format!("cannot download {url}: {e}"))
    };
    get(&asset)?;
    get("SHA256SUMS")?;
    let sums = fs::read_to_string(stage.join("SHA256SUMS")).map_err(|e| e.to_string())?;
    let want = sums
        .lines()
        .find_map(|l| l.strip_suffix(&format!("  {asset}")))
        .ok_or(format!(
            "SHA256SUMS of the {channel} channel has no {asset}"
        ))?;
    let got = sha256(stage, &asset)?;
    if got != want {
        return Err(format!(
            "the checksum of {asset} does not match SHA256SUMS of the {channel} channel"
        ));
    }
    Ok(stage.join(asset))
}

/// The SHA-256 of `file` in `dir`, with sha256sum on Linux or shasum on macOS.
fn sha256(dir: &Path, file: &str) -> R<String> {
    run(dir, "sha256sum", &[file])
        .or_else(|_| run(dir, "shasum", &["-a", "256", file]))
        .map_err(|e| format!("cannot compute the checksum of {file}: {e}"))
        .map(|out| {
            out.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        })
}

/// The newest beta release: the tag at the head of the beta branch, which the release workflow moves after it attaches
/// the binaries. install.sh does the same.
fn beta_tag(url: &str) -> R<String> {
    let refs = git(
        Path::new("/"),
        &["ls-remote", url, "refs/heads/beta", "refs/tags/v*"],
    )
    .map_err(|e| format!("cannot read the beta channel from {url}: {e}"))?;
    let lines: Vec<(&str, &str)> = refs.lines().filter_map(|l| l.split_once('\t')).collect();
    let head = lines
        .iter()
        .find(|(_, r)| *r == "refs/heads/beta")
        .ok_or(format!("{url} has no beta branch yet"))?
        .0;
    lines
        .iter()
        .filter(|(sha, _)| *sha == head)
        .find_map(|(_, r)| r.strip_prefix("refs/tags/"))
        .map(|t| t.trim_end_matches("^{}").to_string())
        .ok_or(format!("no release tag points at the beta branch of {url}"))
}

/// `owner/name` of the marketplace's source on github.com, or None when it is elsewhere.
fn github_repo(m: &Market) -> Option<String> {
    let rest = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|p| m.url.strip_prefix(p))?;
    Some(
        rest.trim_end_matches('/')
            .trim_end_matches(".git")
            .to_string(),
    )
}

/// `s10x _update <channel>`: the steps after the CLI update, run by the new CLI.
pub fn after_cli(channel: &str) -> R<()> {
    let cwd = crate::util::here()?;
    let mut failed = Vec::new();
    // A marketplace clone this run updated: its docs match the new CLI.
    let mut source = None;
    let mut one = |r: R<PathBuf>, name: String| match r {
        Ok(location) => source = Some(location),
        Err(e) => {
            println!("{name} was not updated: {e}");
            failed.push(format!("{name} was not updated"));
        }
    };
    match agent_profile_dirs() {
        Ok(dirs) if dirs.is_empty() => one(plugin(&cwd, "", channel), "s10x plugin".into()),
        Ok(dirs) => each_config_dir(&dirs, |raw, found| {
            println!("config directory {raw}:");
            one(
                found.and_then(|_| plugin(&cwd, &format!("CLAUDE_CONFIG_DIR={raw} "), channel)),
                format!("the s10x plugin of {raw}"),
            );
        }),
        Err(e) => one(Err(e), "s10x plugin".into()),
    }
    stale_repos(source.as_deref());
    println!();
    if main_dir(&cwd).is_ok_and(|m| init_record(&m).is_ok_and(|r| r.exists())) {
        if let Err(e) = doctor::doctor() {
            failed.push(e);
        }
    } else {
        println!("skipped s10x doctor: s10x init has not run in the current directory's repo");
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

/// The s10x marketplace as Claude Code lists it.
struct Market {
    /// The source as a git URL.
    url: String,
    /// The source as `claude plugin marketplace add` takes it, without a ref.
    source: String,
    /// The branch the marketplace follows; empty when it follows the default branch.
    reference: String,
    /// The path of Claude Code's clone.
    location: PathBuf,
}

fn marketplace(dir: &Path) -> R<Market> {
    let list = claude_list(dir, &["plugin", "marketplace", "list", "--json"]);
    let m = list
        .iter()
        .find(|m| m["name"] == "s10x")
        .ok_or(
            "Claude Code has no s10x marketplace: run claude plugin marketplace add <the s10x GitHub repo>, or install s10x as the Install section of the s10x README says",
        )?;
    let text = |k: &str| m[k].as_str().unwrap_or_default().to_string();
    let (url, source) = match text("source").as_str() {
        "github" => (
            format!("https://github.com/{}.git", text("repo")),
            text("repo"),
        ),
        _ => (text("url"), text("url")),
    };
    let location = text("installLocation");
    if url.is_empty() || location.is_empty() {
        return Err("cannot read the source of the s10x marketplace".into());
    }
    Ok(Market {
        url,
        source,
        reference: text("ref"),
        location: location.into(),
    })
}

/// Shows the plugin's version difference, then updates it. `env` goes before the install command it prints.
/// A marketplace that follows another branch than `channel` is added again on `channel`, and the plugin installed from it.
/// Returns the path of the marketplace clone.
fn plugin(dir: &Path, env: &str, channel: &str) -> R<PathBuf> {
    let Market {
        url,
        source,
        reference,
        location,
    } = marketplace(dir)?;
    if reference != channel {
        // With no matching branch, ls-remote --exit-code fails without a message.
        git(dir, &["ls-remote", "--exit-code", "--heads", &url, channel]).map_err(|e| match e.as_str() {
            "" => format!("{url} has no {channel} branch yet, so the s10x plugin stays on its current channel"),
            _ => format!("cannot read {url}, so the s10x plugin stays on its current channel: {e}"),
        })?;
        // Claude Code adds a marketplace again only from the same source, so it is removed first.
        let claude = |args: &[&str]| run(dir, "claude", args).map(|_| ());
        // `marketplace add` can exit 0 when it fails, so the marketplace list tells whether it worked.
        let add = |spec: &str| {
            claude(&["plugin", "marketplace", "add", spec])
                .and_then(|_| marketplace(dir).map(|_| ()))
        };
        claude(&["plugin", "marketplace", "remove", "s10x"])?;
        if let Err(e) = add(&format!("{source}#{channel}")) {
            let old = if reference.is_empty() {
                source
            } else {
                format!("{source}#{reference}")
            };
            // Removing the marketplace uninstalled the plugin, so it is installed again from the old one.
            add(&old)
                .and_then(|_| claude(&["plugin", "install", PLUGIN, "--scope", "user"]))
                .ok();
            return Err(format!(
                "cannot add the {channel} channel's marketplace: {e}"
            ));
        }
        claude(&["plugin", "install", PLUGIN, "--scope", "user"])?;
        println!("installed the s10x plugin from the {channel} channel: restart Claude Code");
        return Ok(location);
    }
    run(dir, "claude", &["plugin", "marketplace", "update", "s10x"])
        .map_err(|e| format!("cannot update the s10x marketplace: {e}"))?;
    let latest = git(&location, &["rev-parse", "HEAD"])?;
    let list = claude_list(dir, &["plugin", "list", "--json"]);
    let Some(current) = list
        .iter()
        .find(|p| p["id"] == PLUGIN && p["scope"] == "user")
        .map(|p| p["version"].as_str().unwrap_or_default())
    else {
        println!("the s10x plugin is not installed at user scope: {env}claude plugin install {PLUGIN} --scope user");
        return Ok(location);
    };
    let short = &latest[..12.min(latest.len())];
    if !current.is_empty() && latest.starts_with(current) {
        println!("the s10x plugin is up to date ({short})");
        return Ok(location);
    }
    println!("the s10x plugin has a new version: {current} -> {short}");
    for title in titles(&url, current, &latest) {
        println!("  {title}");
    }
    run(
        dir,
        "claude",
        &["plugin", "update", PLUGIN, "--scope", "user"],
    )?;
    println!("updated the s10x plugin: restart Claude Code");
    Ok(location)
}

/// Titles of the commits from `old` to `new` that change the plugin; empty when they cannot be read.
fn titles(url: &str, old: &str, new: &str) -> Vec<String> {
    // Claude Code's clone is shallow and its own, so read history from a temporary one.
    let tmp = env::temp_dir().join(format!("s10x-update-{}", std::process::id()));
    let log = path_str(&tmp).and_then(|t| {
        git(
            Path::new("/"),
            &["clone", "--quiet", "--bare", "--filter=blob:none", url, t],
        )?;
        git(
            &tmp,
            &[
                "log",
                "--format=%s",
                &format!("{old}..{new}"),
                "--",
                "skills",
                "hooks",
                ".claude-plugin",
            ],
        )
    });
    fs::remove_dir_all(&tmp).ok();
    log.unwrap_or_default().lines().map(String::from).collect()
}

/// Prints the repos in the repo list whose `## s10x` section differs from what this CLI writes.
/// With `source`, a marketplace clone, also prints a prompt for a coding agent that points to its migration notes.
fn stale_repos(source: Option<&Path>) {
    let stale: Vec<String> = repo_list_text()
        .lines()
        .filter(|l| main_dir(Path::new(l)).is_ok())
        .filter(|l| {
            let text = fs::read_to_string(Path::new(l).join("AGENTS.md")).unwrap_or_default();
            init::with_section(&text) != text
        })
        .map(String::from)
        .collect();
    if stale.is_empty() {
        println!("no repo needs s10x init");
        return;
    }
    println!("the ## s10x section of these repos is out of date; run s10x init in each:");
    for r in &stale {
        println!("  {r}");
    }
    let Some(source) = source else { return };
    let repos: Vec<String> = stale.iter().map(|r| format!("- {r}")).collect();
    println!(
        "\nTo have a coding agent handle these repos, give it the prompt between the two --- lines:\n---\nRead the migration notes {} and follow their steps for these repos:\n{}\n---",
        source.join("docs/migrating.md").display(),
        repos.join("\n")
    );
}
