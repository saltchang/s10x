//! `s10x update [--beta | --channel <branch>]`: update the CLI and the s10x plugin to the newest version of the stable
//! channel, of the beta channel with `--beta`, or of any branch with `--channel`, from the s10x marketplace's source. A
//! channel is a branch of that repo. Then list repos whose `## s10x` section is stale with a prompt that has a coding
//! agent update them, then run `s10x doctor`.
//! Changes no file in any repo.
use crate::{
    agent_profile_dirs, doctor, each_config_dir, field, git, init, init_record, json_objects,
    main_dir, path_str, repo_list_text, run, R,
};
use std::{
    env, fs,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const PLUGIN: &str = "s10x@s10x";

pub fn update(channel: &str) -> R<()> {
    let m = marketplace(&crate::here()?)?;
    let status = Command::new("cargo")
        .args([
            "install", "--locked", "--git", &m.url, "--branch", channel, "s10x",
        ])
        // Fetch with the system git, which follows the user's git config such as an https-to-ssh rewrite.
        .env("CARGO_NET_GIT_FETCH_WITH_CLI", "true")
        .status()
        .map_err(|e| format!("cannot run cargo; the CLI was not updated: {e}"))?;
    if !status.success() {
        return Err(format!("the CLI update failed ({status})"));
    }
    // The new CLI does the rest, so the sections it compares are its own.
    let e = Command::new("s10x").args(["_update", channel]).exec();
    Err(format!("cannot run the new s10x: {e}"))
}

/// `s10x _update <channel>`: the steps after the CLI update, run by the new CLI.
pub fn after_cli(channel: &str) -> R<()> {
    let cwd = crate::here()?;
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
    let text = run(dir, "claude", &["plugin", "marketplace", "list", "--json"]).unwrap_or_default();
    let m = json_objects(&text)
        .find(|o| field(o, "name") == "s10x")
        .ok_or(
            "Claude Code has no s10x marketplace: run claude plugin marketplace add <the s10x GitHub repo>, or install s10x as the Install section of the s10x README says",
        )?;
    let (url, source) = match field(m, "source").as_str() {
        "github" => (
            format!("https://github.com/{}.git", field(m, "repo")),
            field(m, "repo"),
        ),
        _ => (field(m, "url"), field(m, "url")),
    };
    let location = field(m, "installLocation");
    if url.is_empty() || location.is_empty() {
        return Err("cannot read the source of the s10x marketplace".into());
    }
    Ok(Market {
        url,
        source,
        reference: field(m, "ref"),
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
    let list = run(dir, "claude", &["plugin", "list", "--json"]).unwrap_or_default();
    let Some(current) = json_objects(&list)
        .find(|o| field(o, "id") == PLUGIN && field(o, "scope") == "user")
        .map(|o| field(o, "version"))
    else {
        println!("the s10x plugin is not installed at user scope: {env}claude plugin install {PLUGIN} --scope user");
        return Ok(location);
    };
    let short = &latest[..12.min(latest.len())];
    if !current.is_empty() && latest.starts_with(&current) {
        println!("the s10x plugin is up to date ({short})");
        return Ok(location);
    }
    println!("the s10x plugin has a new version: {current} -> {short}");
    for title in titles(&url, &current, &latest) {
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
