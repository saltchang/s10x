//! The machine's profile: the launcher, `attach` and `send` templates, and the agent profiles.
use crate::util::{read_json, run, R};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

/// The profile's `attach` for `session`, when it has one.
pub(crate) fn attach_line(session: &str) -> R<Option<String>> {
    Ok(profile()?
        .and_then(|p| p.get("attach")?.as_str().map(String::from))
        .map(|a| a.replace("{session}", session)))
}

/// Sends each piece through the `send` template, a second apart, and stops at the first that fails.
pub(crate) fn send_pieces(send: &str, pieces: &[&str]) -> R<()> {
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 {
            // Claude Code does not submit text that arrives together with its Enter.
            sleep(Duration::from_secs(1));
        }
        send_piece(send, piece)?;
    }
    Ok(())
}

/// Runs the `send` template with `piece` on standard input, so a reply never reaches a shell.
fn send_piece(send: &str, piece: &str) -> R<()> {
    let mut child = Command::new("sh")
        .args(["-c", send])
        .stdin(Stdio::piped())
        // The handoff skill reads what s10x prints, so the template's own output stays out of it.
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // A template that does not read its input closes the pipe; its exit status decides.
    let _ = child.stdin.take().unwrap().write_all(piece.as_bytes());
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(status.to_string())
    }
}

/// The machine's profile, or None when it has none.
pub(crate) fn profile() -> R<Option<toml::Table>> {
    let Some(home) = env::var_os("HOME") else {
        return Ok(None);
    };
    let Ok(text) = fs::read_to_string(Path::new(&home).join(".config/s10x/profile.toml")) else {
        return Ok(None);
    };
    text.parse()
        .map(Some)
        .map_err(|e| format!("the profile has a format error: {e}"))
}

/// The profile's `send` command line, when it has one.
pub(crate) fn send_template() -> R<Option<String>> {
    Ok(profile()?.and_then(|p| p.get("send")?.as_str().map(String::from)))
}

/// The profile's `[agent_profiles]`: each name with its Claude Code config directory as written, in the order of the file.
fn agent_profiles() -> R<Vec<(String, String)>> {
    let profile = profile()?;
    if profile
        .as_ref()
        .is_some_and(|p| p.contains_key("claude_config_dirs"))
    {
        return Err("the profile still has claude_config_dirs: replace it with an [agent_profiles] table of names and config directories".into());
    }
    let Some(value) = profile.and_then(|p| p.get("agent_profiles").cloned()) else {
        return Ok(Vec::new());
    };
    let bad = "agent_profiles in the profile must be a table of names and config directories";
    let table = value.as_table().ok_or(bad)?;
    table
        .iter()
        .map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect::<Option<_>>()
        .ok_or(bad.into())
}

/// The Claude Code config directories of the profile's agent profiles, as written; empty when it lists none.
pub(crate) fn agent_profile_dirs() -> R<Vec<String>> {
    Ok(agent_profiles()?.into_iter().map(|(_, d)| d).collect())
}

/// The Claude Code config directories with the s10x plugin installed, each with the name `s10x init` gives its agent profile and its path as the profile writes it.
/// They are `~/.claude`, each `~/.claude-*` and the directory in `CLAUDE_CONFIG_DIR`.
pub(crate) fn config_dirs() -> Vec<(String, String)> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = fs::read_dir(&home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".claude-"))
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths.insert(0, home.join(".claude"));
    paths.extend(
        env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
    );
    let mut found: Vec<(String, String)> = Vec::new();
    for path in paths {
        // shortcut: reads Claude Code's record of installed plugins instead of running `claude plugin list` for each directory; switch if Claude Code moves that file.
        let plugin = read_json(&path.join("plugins/installed_plugins.json"))["plugins"]
            .as_object()
            .is_some_and(|p| p.keys().any(|k| k.starts_with("s10x@")));
        let raw = match path.strip_prefix(&home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        };
        if !plugin || found.iter().any(|(_, r)| *r == raw) {
            continue;
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let base = match file.strip_prefix(".claude-") {
            Some(suffix) => suffix,
            None if file == ".claude" => "default",
            None => file.trim_start_matches('.'),
        };
        // A CLAUDE_CONFIG_DIR outside the home directory can have the base name of one inside it.
        let mut name = base.to_string();
        for i in 2.. {
            if !found.iter().any(|(n, _)| *n == name) {
                break;
            }
            name = format!("{base}-{i}");
        }
        found.push((name, raw));
    }
    found
}

/// Fails when the profile has no `[agent_profiles]` table and at least two config directories have the s10x plugin, naming them.
pub(crate) fn agent_profiles_setup() -> R<()> {
    if profile()?.is_some_and(|p| p.contains_key("agent_profiles")) {
        return Ok(());
    }
    let dirs: Vec<String> = config_dirs().into_iter().map(|(_, d)| d).collect();
    if dirs.len() < 2 {
        return Ok(());
    }
    Err(format!(
        "the profile has no [agent_profiles] table, and the s10x plugin is installed in more than one Claude Code config directory: {}\n  fix: s10x init",
        dirs.join(", ")
    ))
}

/// Whether `dir` is `~/.claude`, the config directory Claude Code uses while `CLAUDE_CONFIG_DIR` is not set.
pub(crate) fn default_config_dir(dir: &Path) -> bool {
    let Some(home) = env::var_os("HOME") else {
        return false;
    };
    let default = Path::new(&home).join(".claude");
    dir == default
        || (dir.canonicalize().ok().zip(default.canonicalize().ok())).is_some_and(|(a, b)| a == b)
}

/// A config directory as the profile writes it, with `~/` as the home directory.
pub(crate) fn config_path(raw: &str) -> PathBuf {
    match (raw.strip_prefix("~/"), env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(raw),
    }
}

/// The agent profile a session uses: `wanted`, else `remembered`, else the only one the profile lists; None when the profile lists none.
/// Fails when the profile lists at least two and neither names one, or when the name is not in the profile.
pub(crate) fn agent_profile(wanted: Option<&str>, remembered: Option<&str>) -> R<Option<String>> {
    let all = agent_profiles()?;
    if all.is_empty() {
        agent_profiles_setup()?;
    }
    let names: Vec<&str> = all.iter().map(|(k, _)| k.as_str()).collect();
    let name = match (wanted.or(remembered), &names[..]) {
        (None, []) => return Ok(None),
        (None, [one]) => one,
        (None, _) => {
            return Err(format!(
            "the profile lists more than one agent profile, so name one with --agent-profile: {}",
            names.join(", ")
        ))
        }
        (Some(n), _) => n,
    };
    if !names.contains(&name) {
        return Err(format!(
            "the profile has no agent profile {name}: it lists [{}]",
            names.join(", ")
        ));
    }
    Ok(Some(name.to_string()))
}

/// The agent profile whose config directory the Claude Code that runs this command uses; None when the profile lists none for it.
pub(crate) fn own_agent_profile() -> R<Option<String>> {
    let own = env::var("CLAUDE_CONFIG_DIR").unwrap_or("~/.claude".into());
    let own = config_path(&own).canonicalize().ok();
    Ok(agent_profiles()?
        .into_iter()
        .find(|(_, d)| own.is_some() && config_path(d).canonicalize().ok() == own)
        .map(|(name, _)| name))
}

/// The config directory of agent profile `name`, which must exist.
pub(crate) fn agent_dir(name: &str) -> R<PathBuf> {
    let all = agent_profiles()?;
    let raw = all.iter().find(|(k, _)| k == name).map(|(_, d)| d.as_str());
    let raw = raw.ok_or(format!("the profile has no agent profile {name}"))?;
    let path = config_path(raw);
    if path.is_absolute() && path.is_dir() {
        Ok(path)
    } else {
        Err(format!(
            "the config directory of agent profile {name} does not exist: {raw}"
        ))
    }
}

/// Calls `f` for each listed directory with `CLAUDE_CONFIG_DIR` pointing at it, then restores the variable.
/// A path that is not an existing absolute or `~/` directory reaches `f` as an error instead.
pub(crate) fn each_config_dir(dirs: &[String], mut f: impl FnMut(&str, R<()>)) {
    const VAR: &str = "CLAUDE_CONFIG_DIR";
    let old = env::var_os(VAR);
    for raw in dirs {
        let path = config_path(raw);
        let found = path.is_absolute() && path.is_dir();
        if found {
            env::set_var(VAR, &path);
        }
        f(
            raw,
            found
                .then_some(())
                .ok_or(format!("the config directory does not exist: {raw}")),
        );
    }
    match old {
        Some(v) => env::set_var(VAR, v),
        None => env::remove_var(VAR),
    }
}

pub(crate) fn launcher() -> R<Option<String>> {
    Ok(profile()?.and_then(|p| p.get("launcher")?.as_str().map(String::from)))
}

/// Where the s10x docs explain the profile's keys.
pub(crate) const PROFILE_DOCS: &str =
    "write it to ~/.config/s10x/profile.toml as docs/configuration.md in the s10x repo says";

const ZMX: [(&str, &str); 3] = [
    // zmx only creates a session from an attached client, so attach through a throwaway pty and drop it after 15 seconds.
    (
        "launcher",
        r#"env -u ZMX_SESSION setsid timeout 15 script -qfc "exec zmx attach {session} {command}" /dev/null </dev/null >/dev/null 2>&1 &"#,
    ),
    // zmx attach does nothing inside a zmx session unless ZMX_SESSION is unset.
    ("attach", "env -u ZMX_SESSION zmx attach {session}"),
    ("send", r#"zmx send "${ZMX_SESSION:?}""#),
];

/// A `send` into the zmx session, or else, through Kitty's socket, into the Kitty window; ZMX_SESSION and KITTY_LISTEN_ON have a default form, so either may be missing, and printenv keeps KITTY_WINDOW_ID from counting as a third choice.
const KITTY_SEND: &str = r#"if [ -n "${ZMX_SESSION:-}" ]; then zmx send "${ZMX_SESSION:-}"; elif [ -n "${KITTY_LISTEN_ON:-}" ]; then kitty @ --to "${KITTY_LISTEN_ON:-}" send-text --match "id:$(printenv KITTY_WINDOW_ID)" --stdin; else exit 1; fi"#;

/// What `s10x init` suggests for the profile here: zmx's keys in a zmx session, or its `launcher` and `attach` when zmx is installed; in Kitty, the Kitty `send`.
pub(crate) fn suggestion() -> Option<Vec<(&'static str, &'static str)>> {
    let mut keys = if env::var_os("ZMX_SESSION").is_some() {
        ZMX.to_vec()
    } else if run(Path::new("/"), "zmx", &["version"]).is_ok() {
        ZMX[..2].to_vec()
    } else {
        return None;
    };
    if env::var_os("KITTY_WINDOW_ID").is_some() {
        keys.retain(|k| k.0 != "send");
        keys.push(("send", KITTY_SEND));
    }
    Some(keys)
}

/// How to fix a `send` whose variables are missing.
pub(crate) const SEND_FIX: &str =
    "run Claude Code in a session the launcher started, or fix send in the profile";

/// The variables `send` expands, written `$NAME` or `${NAME...`, each with whether it has a default form such as `${NAME:-...}`.
fn send_vars(send: &str) -> Vec<(&str, bool)> {
    let mut vars = Vec::new();
    for part in send.split('$').skip(1) {
        let braced = part.strip_prefix('{');
        let part = braced.unwrap_or(part);
        let end = part
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(part.len());
        let name = &part[..end];
        let rest = &part[end..];
        let defaulted =
            braced.is_some() && [":-", "-", ":+", "+"].iter().any(|d| rest.starts_with(d));
        if name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            vars.push((name, defaulted));
        }
    }
    vars
}

/// Why `send` cannot reach its session: the variables it requires, those without a default form, that this environment lacks.
pub(crate) fn missing_send(send: &str) -> Option<String> {
    let mut missing: Vec<&str> = Vec::new();
    for (name, defaulted) in send_vars(send) {
        if !defaulted && env::var_os(name).is_none() && !missing.contains(&name) {
            missing.push(name);
        }
    }
    (!missing.is_empty()).then(|| {
        format!(
            "send cannot find its session: {} does not exist",
            missing.join(", ")
        )
    })
}

/// Whether `send` finds its target here: every required variable exists, and when it has variables with a default form, at least one of them does.
pub(crate) fn send_target(send: &str) -> R<()> {
    if let Some(why) = missing_send(send) {
        return Err(why);
    }
    let mut optional: Vec<&str> = Vec::new();
    for (name, defaulted) in send_vars(send) {
        if defaulted && !optional.contains(&name) {
            optional.push(name);
        }
    }
    if !optional.is_empty() && optional.iter().all(|v| env::var_os(v).is_none()) {
        return Err(format!(
            "send cannot find its session: none of {} exists",
            optional.join(", ")
        ));
    }
    Ok(())
}
