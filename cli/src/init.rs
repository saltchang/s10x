//! `s10x init`: set up s10x for this repo and machine, after showing every change and asking once.
use crate::{
    doctor,
    github::{gh_account, gh_default_check, init_prs, missing_labels, origin, repo_info},
    guard,
    profile::{suggestion, PROFILE_DOCS},
    repo::{init_record, main_dir, repo_config, repo_list, repo_list_text},
    util::{base36, confirm, git, has_terminal, now, path_str, quote, run, write_file, R},
    worktree::exclude,
};
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

const SECTION: &str = "## s10x

This repo uses s10x. Each issue moves through build and ship. The design stage before build is optional and runs with `/s10x:design <issue number>`. The AI stops only at cards that need a person. Run an issue with `/s10x:next <issue number>`. Before you write docs, commit messages or code comments, or post text to an issue or PR, run the `s10x:writing` skill and follow it. Add instructions for one stage under a `## s10x: <stage>` heading, such as `## s10x: build`. `s10x init` leaves those sections alone. A standing rule for the sessions that work on issues is one file in `.s10x/rules/` of the repo's main working tree. Only the requester, or a session that manages several issues for the requester, adds one. Such a session deletes only the files it added.
";

/// The repo config template, with every key set.
const CONFIG: &str =
    "# s10x settings for this repo. Every key is optional; remove the # to use one.
# Run /s10x:setup in Claude Code to propose lint and smoke and to check this file.

[build]
# A command build runs in the issue's worktree before each review.
lint = \"npm run lint\"

[ship]
# Workflow files under .github/workflows/ that ship triggers, each with workflow_dispatch.
release = \"release.yml\"
deploy = \"deploy.yml\"
rollback = \"rollback.yml\"
# A read-only command ship runs after deploying.
smoke = \"curl --fail --silent https://example.com/healthz\"
";

/// The default authorization of `s10x run`, which init writes once.
const AUTHORIZATION: &str = r#"# What the orchestrator of an s10x run may do without asking you.
# s10x run uses this file unless you name another with --authorization.
# To turn it off, empty this file. s10x init writes it only when it does not exist.

# Remove the # to let the orchestrator reply to Gate cards.
# reply = ["gate"]

fix = """
Fix only problems on this machine. To fix a problem, change nothing on GitHub, in CI or in production.

Limits:
- Before you stop, restart or delete something, name it by its process ID, its container name or its file path. Write the full path in the command, without a variable or a wildcard. Leave each process, container and file that another project or production also uses.
- Do not delete or reset a commit that is not pushed, or a change that is not committed.
- Do not install or update software outside the repo. This includes the coding agent and s10x.
- To find a cause, do not run a build or the tests, and do not scan a worktree with `du` or `find`. Read the free disk space with `df`.
- When the same problem comes back after you fixed it twice, do not fix it a third time.

You may fix these cases:
- A dev server, test service or container that this repo uses has stopped or hangs: restart it.
- A leftover process from this repo holds a port that a dev server or test service needs: stop that process.
- The disk is full: delete build caches and temporary files that the build or the tests create again on their own.
- The installed dependencies are broken: install them again with the repo's own install command.
- A lock file left by a crashed process blocks a build or a test: delete it.
- A session of an issue on the list ended or handed off and left processes, containers or temporary files: stop those processes and containers, and delete those files.
- A session of an issue on the list still runs, makes no progress and did not stop at a rate limit: end that session and start the issue again.
"""
"#;

/// The `[ship]` keys init fills from `.github/workflows/`; a file's name says which one it is for.
const WORKFLOW_KEYS: [&str; 3] = ["release", "deploy", "rollback"];

/// What the setup agent must return: a value or null for `lint` and `smoke`, each with its source or why it proposes none.
const SETUP_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["lint","lint_source","smoke","smoke_source"],"properties":{"lint":{"type":["string","null"]},"lint_source":{"type":"string"},"smoke":{"type":["string","null"]},"smoke_source":{"type":"string"}}}"#;
const SETUP_LIMIT: Duration = Duration::from_secs(5 * 60);

/// Repo files s10x init writes; they reach the default branch only through the user's PR.
const REPO_FILES: [&str; 3] = [".s10x.toml", "AGENTS.md", "CLAUDE.md"];

pub fn init(noconfirm: bool) -> R<()> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    check_tools(&cwd)?;
    let main = main_dir(&cwd)?;
    let (host, slug) = origin(&main)?;
    let repo = format!("{host}/{slug}");
    git(&main, &["fetch", "--quiet", "origin"]).map_err(|e| format!("cannot fetch origin: {e}"))?;
    let (_, _, default) = repo_info(&main, &host, &slug)?;
    if default.is_empty() {
        return Err("origin has no default branch yet: push the first commit first".into());
    }
    gh_default_check(&main, &host, &slug)?;
    let (m, d) = (quote(&main.to_string_lossy()), quote(&default));
    let branch = git(&main, &["symbolic-ref", "--short", "-q", "HEAD"]).unwrap_or_default();
    if branch != default {
        return Err(format!(
            "the repo's main working tree is not on {default}: switch back to {default} first\n  fix: git -C {m} switch {d}"
        ));
    }
    let origin = format!("origin/{default}");
    if git(&main, &["rev-parse", "HEAD"])? != git(&main, &["rev-parse", &origin])? {
        let behind = git(&main, &["merge-base", "--is-ancestor", "HEAD", &origin]).is_ok();
        return Err(if behind {
            format!("{default} is behind {origin}\n  fix: git -C {m} pull --ff-only")
        } else {
            format!("{default} has commits that {origin} lacks: make the two match first")
        });
    }

    // Plan every change.
    let mut files = Vec::new();
    let new_config = repo_config(&main)?.is_none();
    let agents = fs::read_to_string(main.join("AGENTS.md")).unwrap_or_default();
    let new = with_section(&agents);
    if new != agents {
        // The diff starts from the last commit, so it also shows uncommitted edits, which the PR will carry too.
        let committed = git(&main, &["show", "HEAD:AGENTS.md"]).unwrap_or_default();
        files.push(("AGENTS.md", committed, new));
    }
    if !main.join("CLAUDE.md").exists() {
        files.push(("CLAUDE.md", String::new(), "@AGENTS.md\n".into()));
    }
    let missing = missing_labels(&main, &repo)?;
    let (ex_path, ex_old, ex_new) = exclude(&main)?;
    // doctor, which runs at the end, says what to do when only the user can add the scan.
    let new_hook = match guard::pre_push_hook(&main)? {
        guard::PrePush::Missing(path) => Some(path),
        _ => None,
    };
    let prs = init_prs(&main, &repo)?;
    if (new_config || !files.is_empty()) && !prs.is_empty() {
        return Err(format!(
            "the init PR is not merged yet: {}\n  merge it, then run git -C {m} pull --ff-only, or close the PR, then run s10x init again",
            prs.join(", ")
        ));
    }
    let profile = profile_keys()?;
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let auth = Path::new(&home).join(crate::run::DEFAULT_AUTHORIZATION);
    // symlink_metadata, so a link that points nowhere counts as a file the requester keeps.
    let new_auth = fs::symlink_metadata(&auth).is_err();
    let mut sources = Vec::new();
    if new_config {
        let mut set = workflows(&main);
        // Runs last, once every check that stops init has passed; without a terminal or --noconfirm, init writes nothing anyway.
        if !noconfirm && !has_terminal() {
            println!("no terminal, so the setup agent does not start: the changes below propose no lint or smoke");
        } else {
            match propose(&main, &mut set) {
                Ok(s) => sources = s,
                Err(e) => println!("the setup agent cannot propose lint and smoke, so the commented examples stay: {e}"),
            }
        }
        println!();
        files.insert(0, (".s10x.toml", String::new(), config(&set)));
    }

    if files.is_empty()
        && missing.is_empty()
        && ex_new == ex_old
        && new_hook.is_none()
        && profile.is_none()
        && !new_auth
    {
        println!("nothing to write");
    } else {
        println!("s10x init makes these changes:");
        for (name, old, new) in &files {
            diff(name, old, new);
            if *name == ".s10x.toml" && !sources.is_empty() {
                println!(
                    "sources of the setup agent's proposals:\n- {}",
                    sources.join("\n- ")
                );
            }
        }
        if !missing.is_empty() {
            println!("== create labels in {repo}");
            for l in &missing {
                println!("+{l}");
            }
        }
        if ex_new != ex_old {
            let shown = ex_path.strip_prefix(&main).unwrap_or(&ex_path);
            diff(&shown.to_string_lossy(), &ex_old, &ex_new);
        }
        if let Some(path) = &new_hook {
            let shown = path.strip_prefix(&main).unwrap_or(path).to_string_lossy();
            if fs::symlink_metadata(path).is_ok() {
                println!(
                    "== rename {shown} to {shown}{}; the new hook runs it after the scan",
                    guard::PREVIOUS
                );
            }
            diff(&shown, "", guard::PRE_PUSH);
        }
        if let Some((_, old, new)) = &profile {
            diff("~/.config/s10x/profile.toml", old, new);
            if new.contains("kitty @") && !old.contains("kitty @") {
                println!("send goes through Kitty's remote control: add allow_remote_control socket-only and listen_on unix:/tmp/kitty to kitty.conf; s10x does not change it");
            }
        }
        if new_auth {
            diff("~/.config/s10x/authorization.toml", "", AUTHORIZATION);
        }
        if !noconfirm {
            if !has_terminal() {
                return Err(
                    "no terminal, so nothing was written: run s10x init in a terminal, or run s10x init --noconfirm"
                        .into(),
                );
            }
            if !confirm("Write these changes?")? {
                return Err("wrote no changes".into());
            }
        }
        if ex_new != ex_old {
            write_file(&ex_path, &ex_new)?;
        }
        if let Some(path) = &new_hook {
            guard::write_pre_push(path)?;
        }
        if let Some((path, _, new)) = &profile {
            write_file(path, new)?;
        }
        if new_auth {
            write_file(&auth, AUTHORIZATION)?;
        }
        for (name, _, new) in &files {
            write_file(&main.join(name), new)?;
        }
        for l in &missing {
            run(&main, "gh", &["label", "create", l, "-R", &repo])
                .map_err(|e| format!("cannot create the label {l}: {e}"))?;
        }
    }
    let (mut text, path) = (repo_list_text(), path_str(&main)?);
    if !text.lines().any(|l| l == path) {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        write_file(&repo_list()?, &format!("{text}{path}\n"))?;
    }
    write_file(&init_record(&main)?, "")?;

    let mut changed = Vec::new();
    for cmd in [
        &["diff", "--name-only", "HEAD", "--"][..],
        &["ls-files", "--others", "--exclude-standard", "--"],
    ] {
        let mut args = cmd.to_vec();
        args.extend(REPO_FILES);
        changed.extend(git(&main, &args)?.lines().map(String::from));
    }
    if !changed.is_empty() {
        println!(
            "\nthese files are not on {default} yet, and s10x does not commit them: {}",
            changed.join(", ")
        );
        if prs.is_empty() {
            let b = format!("s10x/init-{}", base36(now()?.as_millis()));
            let paths: Vec<String> = changed.iter().map(|f| quote(f)).collect();
            let paths = paths.join(" ");
            println!("The PR carries the whole content of these files, with your own uncommitted changes. Check them with git -C {m} status and git -C {m} diff HEAD, then run this line to merge them into {default} through a new branch and PR:");
            // gitleaks scans the staged files before anything leaves the machine, as s10x does before every push.
            println!("cd {m} && git add -- {paths} && gitleaks git --staged --no-banner --redact && git switch -c {b} && git commit -m 'chore: set up s10x' -- {paths} && git push -u origin {b} && gh pr create --fill --head {b} && git switch {d} && git branch -D {b}");
        } else {
            println!(
                "after {} merges, run git -C {m} pull --ff-only",
                prs.join(", ")
            );
        }
    }
    println!();
    doctor::doctor()
}

/// CONFIG with the keys in `set` given their values; every other key, and each section without a set key, is commented out.
fn config(set: &[(&str, String)]) -> String {
    let value = |l: &str| {
        let key = l.split(" = ").next()?;
        let (_, v) = set.iter().find(|(k, _)| *k == key)?;
        // toml quotes the value, so quotes and backslashes in it stay valid.
        Some(format!("{key} = {}", toml::Value::from(v.as_str())))
    };
    let blocks = CONFIG.split("\n\n").map(|block| {
        if !block.starts_with('[') {
            return block.to_string();
        }
        let used = block.lines().any(|l| value(l).is_some());
        let lines: Vec<String> = block
            .lines()
            .map(|l| match value(l) {
                Some(v) => v,
                None if !used || !(l.starts_with('#') || l.starts_with('[')) => format!("# {l}"),
                None => l.to_string(),
            })
            .collect();
        lines.join("\n")
    });
    blocks.collect::<Vec<_>>().join("\n\n") + "\n"
}

/// Each `[ship]` key with the one workflow in `.github/workflows/` for it: named for that use alone, and with `workflow_dispatch`.
fn workflows(main: &Path) -> Vec<(&'static str, String)> {
    let dir = main.join(".github/workflows");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|f| f.ends_with(".yml") || f.ends_with(".yaml"))
        .collect();
    names.sort();
    let mut found = Vec::new();
    for key in WORKFLOW_KEYS {
        let fits: Vec<&String> = names
            .iter()
            .filter(|f| {
                let lower = f.to_lowercase();
                WORKFLOW_KEYS
                    .iter()
                    .all(|k| lower.contains(k) == (*k == key))
                    && fs::read_to_string(dir.join(f)).is_ok_and(|t| doctor::dispatchable(&t))
            })
            .collect();
        if let [f] = fits[..] {
            found.push((key, f.clone()));
        }
    }
    found
}

/// Adds the setup agent's values for `lint` and `smoke` to `set`, all or none; returns a line on the source of each, or on why it proposes none.
fn propose(main: &Path, set: &mut Vec<(&'static str, String)>) -> Result<Vec<String>, String> {
    let plugin = crate::agent::plugin_dir(main)?;
    if !Path::new(&plugin).join("skills/setup/SKILL.md").exists() {
        return Err("the s10x plugin has no setup skill: run s10x update".into());
    }
    println!("reading the repo to propose lint and smoke (setup agent, at most 5 minutes)");
    // A new directory of its own, so no file another user placed in the shared temp directory is written through.
    let tmp = env::temp_dir().join(format!(
        "s10x-setup-{}-{}",
        process::id(),
        now()?.as_nanos()
    ));
    fs::create_dir(&tmp).map_err(|e| e.to_string())?;
    let o = crate::agent::ask(
        main,
        &plugin,
        // The agent does not see the messages of init, so the prompt names their language.
        "/s10x:setup --propose English",
        SETUP_SCHEMA,
        SETUP_LIMIT,
        "setup agent",
        &tmp.join("agent"),
    );
    fs::remove_dir_all(&tmp).ok();
    let o = o?;
    let (mut values, mut sources) = (Vec::new(), Vec::new());
    for key in ["lint", "smoke"] {
        let value = match &o[key] {
            Value::Null => None,
            Value::String(v) if !v.trim().is_empty() && !v.contains(['\n', '\r']) => {
                Some(v.clone())
            }
            _ => return Err(format!("the proposed {key} is not one line of text")),
        };
        let source = o[format!("{key}_source")]
            .as_str()
            .ok_or(format!("the output lacks {key}_source"))?;
        match value {
            Some(v) => {
                sources.push(format!("{key}: {source}"));
                values.push((key, v));
            }
            None => sources.push(format!("{key} left unset: {source}")),
        }
    }
    set.extend(values);
    Ok(sources)
}

/// The text with its `## s10x` section, which runs to the next H1 or H2, replaced by the current one, or added at the end.
pub fn with_section(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(i) = lines.iter().position(|l| l.trim_end() == "## s10x") else {
        let sep = match text {
            "" => "",
            t if t.ends_with("\n\n") => "",
            t if t.ends_with('\n') => "\n",
            _ => "\n\n",
        };
        return format!("{text}{sep}{SECTION}");
    };
    let end = lines[i + 1..]
        .iter()
        .position(|l| l.starts_with("# ") || l.starts_with("## "))
        .map_or(lines.len(), |j| i + 1 + j);
    let after = lines[end..].concat();
    let sep = if after.is_empty() { "" } else { "\n" };
    format!("{}{SECTION}{sep}{after}", lines[..i].concat())
}

/// The profile's path, text, and text with the suggested `launcher`, `attach` and `send` it lacks and, on a machine with more than one config directory, an `[agent_profiles]` table it lacks.
/// None when it lacks none or init cannot suggest them, saying why.
fn profile_keys() -> R<Option<(PathBuf, String, String)>> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let path = Path::new(&home).join(".config/s10x/profile.toml");
    // A symlinked profile, such as one from dotfiles, is written where it points.
    let path = path.canonicalize().unwrap_or(path);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            println!("cannot read the profile, so launcher, attach, send and agent_profiles are not added: fix ~/.config/s10x/profile.toml first ({e})\n");
            return Ok(None);
        }
    };
    let table: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            println!("the profile has a format error, so launcher, attach, send and agent_profiles are not added: fix ~/.config/s10x/profile.toml first ({e})\n");
            return Ok(None);
        }
    };
    let mut lacking = Vec::new();
    for key in ["launcher", "attach", "send"] {
        match table.get(key) {
            Some(v) if v.is_str() => {}
            Some(_) => {
                println!("{key} in the profile is not a string, so launcher, attach, send and agent_profiles are not added: fix {key} in ~/.config/s10x/profile.toml first\n");
                return Ok(None);
            }
            None => lacking.push(key),
        }
    }
    // Top-level keys must come before any table, so they go first; the rest of the text stays as it is.
    let mut new = String::new();
    match suggestion() {
        _ if lacking.is_empty() => {}
        Some(suggested) => {
            for (key, value) in suggested.iter().filter(|(k, _)| lacking.contains(k)) {
                new += &format!("{key} = {}\n", toml::Value::from(*value));
            }
        }
        None => println!("the profile lacks {}: {PROFILE_DOCS}\n", lacking.join(", ")),
    }
    new += &text;
    let dirs = crate::profile::config_dirs();
    if !table.contains_key("agent_profiles") && dirs.len() > 1 {
        if !new.is_empty() {
            new += if new.ends_with('\n') { "\n" } else { "\n\n" };
        }
        let mut list = toml::Table::new();
        for (name, dir) in dirs {
            list.insert(name, dir.into());
        }
        let mut wrap = toml::Table::new();
        wrap.insert("agent_profiles".into(), list.into());
        new += &wrap.to_string();
    }
    Ok((new != text).then_some((path, text, new)))
}

/// Prints the lines that differ between `old` and `new`, which share a prefix and a suffix.
fn diff(name: &str, old: &str, new: &str) {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let s = a[p..]
        .iter()
        .rev()
        .zip(b[p..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    println!("== {name}{}", if old.is_empty() { " (new)" } else { "" });
    for l in &a[p..a.len() - s] {
        println!("-{l}");
    }
    for l in &b[p..b.len() - s] {
        println!("+{l}");
    }
}

/// Fails listing every missing required tool. Installs nothing.
fn check_tools(dir: &Path) -> R<()> {
    let ok = |prog: &str, arg: &str| run(dir, prog, &[arg]).ok();
    let mut missing = Vec::new();
    for (prog, arg, name, link) in [
        (
            "claude",
            "--version",
            "Claude Code",
            "https://code.claude.com/docs/en/setup",
        ),
        ("git", "--version", "git", "https://git-scm.com/downloads"),
        (
            "gitleaks",
            "version",
            "gitleaks",
            "https://github.com/gitleaks/gitleaks#installing",
        ),
    ] {
        if ok(prog, arg).is_none() {
            missing.push(format!("{name}: {link}"));
        }
    }
    if ok("gh", "--version").is_none() {
        missing.push("GitHub CLI (gh): https://cli.github.com/".into());
    } else if let Ok((host, _)) = origin(dir) {
        // Without an origin, init stops later and says why.
        if let Err(e) = gh_account(dir, &host) {
            missing.push(e.replace("\n  fix: ", ": "));
        }
    }

    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "required dependencies are missing, and s10x does not install them:\n- {}",
            missing.join("\n- ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_the_section() {
        let text = "# A\n\n## s10x\n\nOld.\n\n## s10x: build\n\nMine.\n";
        assert_eq!(
            with_section(text),
            format!("# A\n\n{SECTION}\n## s10x: build\n\nMine.\n")
        );
        assert_eq!(with_section(&with_section(text)), with_section(text));
        assert_eq!(with_section("x"), format!("x\n\n{SECTION}"));
    }

    #[test]
    fn config_comments_out_what_is_not_set() {
        let text = config(&[("deploy", "d.yml".into())]);
        assert!(text.contains("\n[ship]\n# Workflow files"), "{text}");
        assert!(
            text.contains("\n# release = \"release.yml\"\ndeploy = \"d.yml\"\n"),
            "{text}"
        );
        assert!(text.ends_with("healthz\"\n"), "{text}");
    }

    #[test]
    fn section_runs_writing_without_its_rules() {
        assert!(SECTION.contains("run the `s10x:writing` skill"));
        assert!(!SECTION.contains("one instruction or one fact"));
    }
}
