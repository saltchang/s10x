//! `s10x doctor`: check, read-only, that s10x is set up for this repo and machine.
use crate::{
    agent::claude_list,
    github::{gh_account, gh_default_check, init_prs, missing_labels, origin, repo_info},
    guard, inbox,
    profile::{
        agent_profile_dirs, agent_profiles_setup, each_config_dir, launcher, missing_send, profile,
        send_template, suggestion, PROFILE_DOCS, SEND_FIX,
    },
    repo::{init_record, main_dir, repo_config},
    session::manual_attach,
    util::{run, R},
};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path};

enum Res {
    Pass(String),
    /// What is wrong, and the command or step that fixes it.
    Fail(String, String),
    Unsupported(String),
}
use Res::*;

fn fail(what: impl Into<String>, fix: impl Into<String>) -> Res {
    Fail(what.into(), fix.into())
}

pub fn doctor() -> R<()> {
    let main = main_dir(&env::current_dir().map_err(|e| e.to_string())?)?;
    let config = repo_config(&main);
    let mut failed = 0;
    let mut show = |name: &str, r: Res| match r {
        Pass(note) if note.is_empty() => println!("✓ {name}"),
        Pass(note) => println!("✓ {name} ({note})"),
        Fail(what, fix) => {
            failed += 1;
            println!("✗ {name}: {what}");
            if !fix.is_empty() {
                println!("  fix: {fix}");
            }
        }
        Unsupported(why) => println!("- {name}: not supported ({why})"),
    };

    show(
        "config file",
        match &config {
            Ok(Some(_)) => Pass(String::new()),
            Ok(None) => Pass("no .s10x.toml".into()),
            Err(e) => fail(e, "fix the format of .s10x.toml"),
        },
    );
    show(
        "profile",
        match profile() {
            Ok(Some(_)) => Pass(String::new()),
            Ok(None) => Pass("no profile; using the defaults".into()),
            Err(e) => fail(e, "fix the format of ~/.config/s10x/profile.toml"),
        },
    );
    show("launcher", key_check("launcher"));
    show("attach", key_check("attach"));
    show("send", send_check());
    show("manual claude handoff", manual_check());
    show(
        "environment",
        if env::var("CLAUDE_CODE_REMOTE").as_deref() == Ok("true") {
            fail(
                "this is a Claude Code cloud session, which s10x does not support",
                "clone the repo on your own machine, then run s10x init",
            )
        } else {
            Pass(String::new())
        },
    );
    show(
        "init record",
        if init_record(&main).is_ok_and(|p| p.exists()) {
            Pass(String::new())
        } else {
            fail("s10x init has not run in this clone", "s10x init")
        },
    );
    show(
        "pre-push hook",
        match guard::pre_push_hook(&main) {
            Ok(guard::PrePush::Installed) => Pass(String::new()),
            Ok(guard::PrePush::Missing(_)) => fail(
                "git does not scan the commits that a script pushes",
                "s10x init",
            ),
            Ok(guard::PrePush::Manual(why, fix)) => fail(why, fix),
            Err(e) => fail(e, ""),
        },
    );
    let config = config.ok().flatten().unwrap_or_default();
    let github = origin(&main).and_then(|(host, slug)| {
        gh_account(&main, &host)?;
        repo_info(&main, &host, &slug).map(|info| (host, slug, info))
    });
    show(
        "gh login",
        match &github {
            Ok(_) => Pass(String::new()),
            Err(e) => fix_from(e),
        },
    );
    match github {
        Ok((host, slug, (visibility, owner, default))) => {
            let repo = format!("{host}/{slug}");
            let g = Github {
                main: &main,
                host: &host,
                slug: &slug,
                default: &default,
            };
            show(
                "gh default repo",
                match gh_default_check(&main, &host, &slug) {
                    Ok(()) => Pass(String::new()),
                    Err(e) => fix_from(&e),
                },
            );
            show("approvers", approver(&main, &host, &config, &owner));
            show("label", label_check(&main, &repo));
            show("s10x files on the default branch", g.files());
            show("CI required to merge", g.ci(&visibility));
            show("release queue", g.queue(&config));
        }
        Err(e) => {
            for name in [
                "gh default repo",
                "approvers",
                "label",
                "s10x files on the default branch",
                "CI required to merge",
                "release queue",
            ] {
                // The full error and its fix show under gh login.
                show(
                    name,
                    fail(
                        e.lines().next().unwrap_or(&e),
                        "fix origin or the gh login first",
                    ),
                );
            }
        }
    }

    show("push webhook", push_check());
    show(
        "agent profiles",
        match agent_profiles_setup() {
            Ok(()) => Pass(String::new()),
            Err(e) => fix_from(&e),
        },
    );
    let fix = "fix agent_profiles in the profile";
    match agent_profile_dirs() {
        Ok(dirs) if dirs.is_empty() || plugin_dir() => show("s10x plugin", plugin_check(&main)),
        Ok(dirs) => each_config_dir(&dirs, |raw, found| {
            show(
                &format!("s10x plugin ({raw})"),
                match found {
                    // The fix has to run against the same config directory.
                    Ok(()) => match plugin_check(&main) {
                        Fail(what, fix) => Fail(what, format!("CLAUDE_CONFIG_DIR={raw} {fix}")),
                        r => r,
                    },
                    Err(e) => fail(e, fix),
                },
            )
        }),
        Err(e) => show("s10x plugin", fail(e, fix)),
    }
    show("s10x on PATH", path_check());
    show(
        "secret scanner",
        match run(&main, "gitleaks", &["version"]) {
            Ok(_) => Pass(String::new()),
            Err(_) => fail(
                "gitleaks cannot run; s10x posts nothing until it can",
                "install gitleaks: https://github.com/gitleaks/gitleaks#installing",
            ),
        },
    );
    if failed > 0 {
        return Err(format!("{failed} checks failed"));
    }
    Ok(())
}

/// Whether the profile's `key` is a string; the fix depends on the environment, as for a missing key.
fn key_check(key: &str) -> Res {
    let what = match profile() {
        Ok(Some(p)) if p.get(key).is_some_and(|v| v.is_str()) => return Pass(String::new()),
        Ok(Some(p)) if p.contains_key(key) => format!("{key} in the profile is not a string"),
        _ => format!("the profile does not set {key}"),
    };
    fail(
        what,
        if suggestion().is_some() {
            "s10x init"
        } else {
            PROFILE_DOCS
        },
    )
}

/// Whether the profile has a `send` and, inside Claude Code, the variables it expands exist.
fn send_check() -> Res {
    let Ok(Some(send)) = send_template() else {
        return key_check("send");
    };
    // Only a session the launcher started has these variables; other terminals would always fail.
    if env::var_os("CLAUDECODE").is_none() {
        return Pass(String::new());
    }
    match missing_send(&send) {
        Some(why) => fail(why, SEND_FIX),
        None => Pass(String::new()),
    }
}

/// Whether a Claude Code started by hand in this terminal can have the terminal attached to the new session when it hands off.
fn manual_check() -> Res {
    let attach = profile()
        .ok()
        .flatten()
        .and_then(|p| p.get("attach")?.as_str().map(String::from));
    let Err(why) = manual_attach(attach.as_deref()) else {
        return Pass(String::new());
    };
    Unsupported(format!(
        "{why}; run claude in a zmx session instead, or start it with s10x next"
    ))
}

/// Whether PATH has at most one s10x; with more, an older one can run instead of the one `s10x update` updated.
fn path_check() -> Res {
    let found = crate::update::on_path();
    match found.as_slice() {
        [] => Pass("no s10x on PATH".into()),
        [one] => Pass(one.display().to_string()),
        _ => {
            let paths: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
            let fixes: Vec<String> = found
                .iter()
                .map(|p| format!("{} with {}", p.display(), crate::update::removal(p)))
                .collect();
            fail(
                format!(
                    "PATH has more than one s10x: {}; PATH runs the first",
                    paths.join(", ")
                ),
                format!("remove each s10x you do not use: {}", fixes.join("; ")),
            )
        }
    }
}

/// An error whose text ends in a fix line, as a failed check.
fn fix_from(e: &str) -> Res {
    let (what, fix) = e.split_once("\n  fix: ").unwrap_or((e, ""));
    fail(what, fix)
}

fn approver(main: &Path, host: &str, config: &toml::Table, owner: &str) -> Res {
    let login = match gh_account(main, host) {
        Ok(l) => l,
        Err(e) => return fix_from(&e),
    };
    let listed = crate::repo::approvers(config);
    let approvers = listed.clone().unwrap_or(vec![owner]);
    if approvers.iter().any(|a| a.eq_ignore_ascii_case(&login)) {
        Pass(if listed.is_none() {
            "approvers is not set; the repo owner is the approver".into()
        } else {
            String::new()
        })
    } else {
        fail(
            format!("the logged-in account {login} is not an approver"),
            format!("add approvers = [\"{login}\"] to .s10x.toml"),
        )
    }
}

fn label_check(main: &Path, repo: &str) -> Res {
    let missing = match missing_labels(main, repo) {
        Ok(l) => l,
        Err(e) => return fail(format!("cannot read the labels: {e}"), ""),
    };
    if missing.is_empty() {
        return Pass(String::new());
    }
    let fix: Vec<String> = missing
        .iter()
        .map(|l| format!("gh label create {l} -R {repo}"))
        .collect();
    fail(format!("missing {}", missing.join(", ")), fix.join(" && "))
}

/// Checks the push webhook without sending a message to its channel.
fn push_check() -> Res {
    let Some(file) = profile()
        .ok()
        .flatten()
        .and_then(|p| inbox::webhook_file(&p))
    else {
        return Pass("push notifications are not set".into());
    };
    let shown = file.display();
    let Ok(meta) = fs::metadata(&file) else {
        return fail(
            format!("the webhook file {shown} does not exist"),
            "write the webhook URL to this file, or remove push_webhook_file from the profile",
        );
    };
    if meta.permissions().mode() & 0o077 != 0 {
        return fail(
            "other users than the owner can read or write the webhook file",
            format!("chmod 600 {shown}"),
        );
    }
    let renew = "create a new Discord or Slack webhook and write its URL to the webhook file";
    let (url, service) = match inbox::webhook(&file) {
        Ok(w) => w,
        Err(e) => return fail(e, renew),
    };
    // Discord describes a webhook on GET. Slack has no such call, but answers an empty payload
    // with 400 only after it found the webhook, and with 403 or 404 when there is none.
    let (body, valid) = if service == "Discord" {
        (None, 200)
    } else {
        (Some("{}"), 400)
    };
    match inbox::request(&url, body) {
        Ok(code) if code == valid => Pass(service.into()),
        Ok(code @ (401 | 403 | 404)) => fail(
            format!("{service} answered HTTP {code}; the webhook is invalid"),
            renew,
        ),
        Ok(code) => fail(
            format!("{service} answered HTTP {code}"),
            "run it again later",
        ),
        Err(e) => fail(
            format!("{service} {e}"),
            "check the network connection, then run it again",
        ),
    }
}

fn plugin_check(main: &Path) -> Res {
    let plugins = plugins(main);
    // The plugin may be installed in more than one scope; any enabled copy counts.
    let s10x = plugins
        .iter()
        .filter(|p| p.0.starts_with("s10x@"))
        .max_by_key(|p| p.1);
    match s10x {
        Some((_, true)) => Pass(String::new()),
        _ if plugin_dir() => Pass("loaded by the launcher's --plugin-dir".into()),
        Some((id, false)) => fail("the s10x plugin is not enabled", format!("claude plugin enable {id}")),
        None => fail(
            "the s10x plugin is not installed",
            "claude plugin install s10x@s10x (without the s10x marketplace, install as the Install section of the s10x README says)",
        ),
    }
}

/// Whether the profile's launcher loads the plugin itself.
fn plugin_dir() -> bool {
    launcher()
        .ok()
        .flatten()
        .is_some_and(|l| l.contains("--plugin-dir"))
}

/// Installed Claude Code plugins: id and whether enabled.
fn plugins(main: &Path) -> Vec<(String, bool)> {
    claude_list(main, &["plugin", "list", "--json"])
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?.to_string(), p["enabled"] == true)))
        .collect()
}

/// GitHub checks for the repo `slug`, reading its default branch without fetching.
struct Github<'a> {
    main: &'a Path,
    host: &'a str,
    slug: &'a str,
    default: &'a str,
}

impl Github<'_> {
    fn api(&self, args: &[&str]) -> R<String> {
        let mut a = vec!["api", "--hostname", self.host];
        a.extend(args);
        run(self.main, "gh", &a)
    }

    /// A file's text, or a directory's entry names, on the default branch; None when it is not there.
    fn read(&self, path: &str, dir: bool) -> R<Option<String>> {
        let url = format!("repos/{}/contents/{path}?ref={}", self.slug, self.default);
        let r = if dir {
            self.api(&[&url, "--jq", ".[].name"])
        } else {
            self.api(&["-H", "Accept: application/vnd.github.raw", &url])
        };
        match r {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.contains("HTTP 404") => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn files(&self) -> Res {
        let (agents, claude) = match (self.read("AGENTS.md", false), self.read("CLAUDE.md", false))
        {
            (Ok(a), Ok(c)) => (a, c),
            (Err(e), _) | (_, Err(e)) => {
                return fail(format!("cannot read {}: {e}", self.default), "")
            }
        };
        let claude_ok = match &claude {
            None => Err("CLAUDE.md"),
            Some(c) if !reaches_agents(c, agents.as_deref()) => Err("@AGENTS.md in CLAUDE.md"),
            Some(_) => Ok(()),
        };
        let checks = [
            (
                ".s10x.toml",
                self.read(".s10x.toml", false).map(|t| t.is_some()),
            ),
            (
                "the ## s10x section of AGENTS.md",
                Ok(agents
                    .as_deref()
                    .is_some_and(|t| t.lines().any(|l| l.trim_end() == "## s10x"))),
            ),
        ];
        let mut missing = Vec::new();
        for (name, r) in checks {
            match r {
                Ok(true) => {}
                Ok(false) => missing.push(name),
                Err(e) => return fail(format!("cannot read {}: {e}", self.default), ""),
            }
        }
        missing.extend(claude_ok.err());
        if missing.is_empty() {
            return Pass(String::new());
        }
        let local = fs::read_to_string(self.main.join("CLAUDE.md")).ok();
        let local_agents = fs::read_to_string(self.main.join("AGENTS.md")).ok();
        let fix = match init_prs(self.main, &format!("{}/{}", self.host, self.slug)) {
            Ok(prs) if !prs.is_empty() => format!("merge {}, then run git pull --ff-only", prs[0]),
            _ if local.is_some_and(|t| !reaches_agents(&t, local_agents.as_deref())) => {
                "add the line @AGENTS.md to CLAUDE.md".into()
            }
            _ => "s10x init".into(),
        };
        fail(
            format!("{} lacks {}", self.default, missing.join(", ")),
            fix,
        )
    }

    fn ci(&self, visibility: &str) -> Res {
        let workflows = match self.read(".github/workflows", true) {
            Ok(Some(w)) => w,
            Ok(None) => return Pass("no workflow; does not apply".into()),
            Err(e) => return fail(format!("cannot read the workflows: {e}"), ""),
        };
        let upgrade = |e: &str| e.contains("Upgrade to GitHub Pro");
        let unsupported =
            || Unsupported("a private repo on GitHub Free cannot set branch protection".into());
        let mut lines = Vec::new();
        for (url, jq) in [
            (
                format!("repos/{}/branches/{}", self.slug, self.default),
                r#"(.protection.required_status_checks // {}) | select((.enforcement_level // "off") != "off") | "rule", .contexts[]"#,
            ),
            (
                format!("repos/{}/rules/branches/{}", self.slug, self.default),
                r#".[] | select(.type == "required_status_checks") | "rule", .parameters.required_status_checks[].context"#,
            ),
        ] {
            match self.api(&[&url, "--jq", jq]) {
                Ok(t) => lines.extend(t.lines().map(String::from)),
                Err(e) if upgrade(&e) => return unsupported(),
                Err(e) => return fail(format!("cannot read the branch protection: {e}"), ""),
            }
        }
        let settings = format!(
            "set a ruleset for {2} at https://{0}/{1}/settings/rules: turn on Require status checks to pass and add the CI checks",
            self.host, self.slug, self.default
        );
        if !lines.iter().any(|l| l == "rule") {
            if visibility != "PUBLIC" {
                let url = format!("repos/{}/branches/{}/protection", self.slug, self.default);
                if self.api(&[&url]).is_err_and(|e| upgrade(&e)) {
                    return unsupported();
                }
            }
            return fail(
                format!(
                    "{} does not require CI to pass before merging",
                    self.default
                ),
                settings,
            );
        }
        let required: Vec<&String> = lines.iter().filter(|l| *l != "rule").collect();
        if required.is_empty() {
            return fail(
                "the list of required checks is empty, so no CI blocks a merge",
                settings,
            );
        }
        let mut filtered = Vec::new();
        for file in workflows
            .lines()
            .filter(|f| f.ends_with(".yml") || f.ends_with(".yaml"))
        {
            let Ok(Some(text)) = self.read(&format!(".github/workflows/{file}"), false) else {
                continue;
            };
            if path_filtered(&text) && jobs(&text).iter().any(|j| required.contains(&j)) {
                filtered.push(file.to_string());
            }
        }
        if filtered.is_empty() {
            Pass(String::new())
        } else {
            fail(
                format!(
                    "the required {} set path filters under pull_request, so they do not always run",
                    filtered.join(", ")
                ),
                "remove paths and paths-ignore under pull_request in these workflows",
            )
        }
    }

    fn queue(&self, config: &toml::Table) -> Res {
        let ship = config.get("ship").and_then(|s| s.as_table());
        let files: Vec<&str> = ["release", "deploy"]
            .iter()
            .filter_map(|k| ship?.get(*k)?.as_str())
            .collect();
        if files.is_empty() {
            return Pass("release and deploy are not set; does not apply".into());
        }
        let mut problems = Vec::new();
        let mut fixes = Vec::new();
        for f in files {
            match self.read(&format!(".github/workflows/{f}"), false) {
                Ok(Some(text)) => {
                    let keys: Vec<String> = yaml_lines(&text)
                        .iter()
                        .map(|(_, l)| l.replace(' ', ""))
                        .collect();
                    if !keys.iter().any(|l| l.starts_with("concurrency:")) {
                        problems.push(format!(
                            "{f} does not set concurrency, so two releases can run at once"
                        ));
                        fixes.push(format!("add concurrency: <name> at the top level of {f}"));
                    } else if keys.iter().any(|l| l.contains("cancel-in-progress:true")) {
                        problems.push(format!(
                            "{f} turns on cancel-in-progress, so a new run cancels the running one"
                        ));
                        fixes.push(format!("remove cancel-in-progress from {f}"));
                    }
                }
                Ok(None) => problems.push(format!("{} has no .github/workflows/{f}", self.default)),
                Err(e) => problems.push(format!("cannot read {f}: {e}")),
            }
        }
        if problems.is_empty() {
            Pass(String::new())
        } else {
            fail(problems.join("; "), fixes.join("; "))
        }
    }
}

/// Whether Claude Code reads AGENTS.md through this CLAUDE.md: it imports it, or is a symlink to it, which reads as the same text.
fn reaches_agents(claude: &str, agents: Option<&str>) -> bool {
    claude.lines().any(|l| l.trim_end() == "@AGENTS.md") || agents == Some(claude)
}

/// Indent, and the text without comments, of each non-blank line.
fn yaml_lines(text: &str) -> Vec<(usize, &str)> {
    text.lines()
        .map(|l| l.split(" #").next().unwrap_or_default().trim_end())
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|l| (l.len() - l.trim_start().len(), l.trim_start()))
        .collect()
}

/// The lines nested under the first line that is `key:`.
fn block<'a>(lines: &[(usize, &'a str)], key: &str) -> Vec<(usize, &'a str)> {
    let head = format!("{key}:");
    let Some(i) = lines.iter().position(|(_, l)| *l == head) else {
        return Vec::new();
    };
    let indent = lines[i].0;
    lines[i + 1..]
        .iter()
        .take_while(|(n, _)| *n > indent)
        .copied()
        .collect()
}

// shortcut: workflows are matched as text by indent, not parsed as YAML; switch to a YAML parser if anchors or flow style cause misses.
/// Whether the workflow's `pull_request` trigger has a path filter.
fn path_filtered(text: &str) -> bool {
    block(&yaml_lines(text), "pull_request")
        .iter()
        .any(|(_, l)| l.starts_with("paths:") || l.starts_with("paths-ignore:"))
}

/// Whether the workflow's top-level `on:` lists `workflow_dispatch`, as one word, a list or a map key.
pub fn dispatchable(text: &str) -> bool {
    let lines = yaml_lines(text);
    let word = |l: &str| {
        l.split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|w| w == "workflow_dispatch")
    };
    let Some(i) = lines
        .iter()
        .position(|(n, l)| *n == 0 && l.starts_with("on:"))
    else {
        return false;
    };
    if lines[i].1 != "on:" {
        return word(&lines[i].1[3..]);
    }
    let on: Vec<_> = lines[i + 1..].iter().take_while(|(n, _)| *n > 0).collect();
    let top = on.first().map(|j| j.0);
    // Only the direct children are triggers; a deeper `workflow_dispatch` would be a value.
    on.iter().filter(|(n, _)| Some(*n) == top).any(|(_, l)| {
        l.trim_start_matches("- ")
            .split(':')
            .next()
            .is_some_and(word)
    })
}

/// The ids and names of the workflow's jobs, which required checks are named after.
fn jobs(text: &str) -> Vec<String> {
    let jobs = block(&yaml_lines(text), "jobs");
    let Some(top) = jobs.first().map(|j| j.0) else {
        return Vec::new();
    };
    let inner = jobs.iter().map(|j| j.0).filter(|n| *n > top).min();
    jobs.iter()
        .filter_map(|(n, l)| {
            if *n == top {
                l.strip_suffix(':')
            } else if Some(*n) == inner {
                l.strip_prefix("name:")
            } else {
                None
            }
        })
        .map(|s| s.trim().trim_matches(['"', '\'']).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WF: &str = "name: ci\non:\n  push:\n    paths: [src]\n  pull_request:\n    types: [opened]\njobs:\n  test:\n    name: \"Unit tests\" # shown\n    steps:\n      - name: step\n  lint:\n    runs-on: x\n";

    #[test]
    fn reads_jobs_and_filters() {
        assert_eq!(jobs(WF), ["test", "Unit tests", "lint"]);
        assert!(!path_filtered(WF));
        assert!(path_filtered(
            "on:\n  pull_request:\n    paths-ignore:\n      - docs/**\n"
        ));
    }

    #[test]
    fn reads_workflow_dispatch() {
        for yes in [
            "on: workflow_dispatch\n",
            "on: [push, workflow_dispatch]\n",
            "on:\n  push:\n  workflow_dispatch:\n    inputs:\n      v:\n",
            "on:\n  - push\n  - workflow_dispatch\n",
        ] {
            assert!(dispatchable(yes), "{yes}");
        }
        for no in [
            "on: push\n",
            "on:\n  push:\n  # workflow_dispatch:\n",
            "on: push # workflow_dispatch\n",
            "on:\n  push:\n    branches: [workflow_dispatch]\n",
            "jobs:\n  workflow_dispatch:\n",
            "on: push\njobs:\n  a:\n    on:\n      workflow_dispatch:\n",
        ] {
            assert!(!dispatchable(no), "{no}");
        }
    }
}
