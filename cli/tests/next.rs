// Integration tests for `s10x next` and `s10x handoff`: each test gets a temporary origin and clone, with fake `gh`, `claude`, `zmx` and `gitleaks` on PATH.
mod common;
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    thread::sleep,
    time::Duration,
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

const GH: &str = r#"#!/bin/sh
case "$1 $2" in
"issue view") [ -f "$FAKE/issue" ] || { echo "no issue" >&2; exit 1; }; cat "$FAKE/issue" ;;
"repo view") case "$4" in *nameWithOwner*) echo "https://github.com/o/r o/r o main" ;; *) echo "repo main o" ;; esac ;;
"pr list") cat "$FAKE/merged" 2>/dev/null; true ;;
"api user") cat "$FAKE/login" 2>/dev/null || echo o ;;
"api --paginate") cat "$FAKE/comments" 2>/dev/null; true ;;
"issue comment") cat "$5" > "$FAKE/posted"; echo "https://github.com/o/r/issues/7#issuecomment-9" ;;
"api graphql") cat "$FAKE/releases" 2>/dev/null; true ;;
"api -X") echo "$*" >> "$FAKE/deleted" ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
"#;
/// A fake claude that records how it started, then hangs when `$FAKE/hang` exists, or runs the plugin's UserPromptSubmit hook as its first prompt arrives.
const CLAUDE: &str = r#"#!/bin/sh
pwd > "$FAKE/claude.pwd"
printf '%s' "$S10X_SESSION" > "$FAKE/claude.session"
for a; do printf '%s\n' "$a"; done > "$FAKE/claude.args"
env > "$FAKE/claude.env"
if [ -f "$FAKE/hang" ]; then sleep 30; exit; fi
"#;

/// The command of the plugin hook on `event` in `hooks/hooks.json`.
fn hook(event: &str) -> String {
    let json = include_str!("../../hooks/hooks.json");
    let after = json.split(&format!("\"{event}\"")).nth(1).expect(event);
    let command = after.split("\"command\": \"").nth(1).expect(event);
    command
        .split("\"\n")
        .next()
        .unwrap()
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

const ZMX: &str = r#"#!/bin/sh
for a; do printf '%s\n' "$a"; done > "$FAKE/zmx.args"
shift 2; exec "$@"
"#;

struct T {
    root: PathBuf,
    repo: PathBuf,
    fake: PathBuf,
    children: Vec<Child>,
}

impl Drop for T {
    fn drop(&mut self) {
        for c in &mut self.children {
            c.kill().ok();
        }
        fs::remove_dir_all(&self.root).ok();
    }
}

impl T {
    fn new() -> T {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let root = env::temp_dir().join(format!("s10x-test-{}-{n}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (fake, bin, home) = (root.join("fake"), root.join("bin"), root.join("home"));
        for d in [&fake, &bin, &home] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(
            home.join(".gitconfig"),
            "[user]\nname = t\nemail = t@example.com\n[init]\ndefaultBranch = main\n",
        )
        .unwrap();
        for (name, body) in [
            ("gh", GH),
            ("claude", &format!("{CLAUDE}{}\n", hook("UserPromptSubmit"))),
            ("zmx", ZMX),
            ("gitleaks", "#!/bin/sh\ncat > /dev/null\n"),
        ] {
            fs::write(bin.join(name), body).unwrap();
            fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        common::script_tool(&bin);
        // The plugin's hooks run `s10x` from PATH.
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_s10x"), bin.join("s10x")).unwrap();
        let t = T {
            repo: root.join("repo"),
            root,
            fake,
            children: vec![],
        };
        t.sh(&t.root, "git init -q --bare origin.git && git clone -q origin.git repo 2>/dev/null && cd repo && echo build/ > .gitignore && git add . && git commit -qm init && git push -q origin main && touch .git/s10x-init");
        t.issue("OPEN stage:building");
        t
    }

    fn cmd(&self, prog: &str, dir: &Path) -> Command {
        let mut c = Command::new(prog);
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            env::var("PATH").unwrap()
        );
        c.current_dir(dir)
            .env("PATH", path)
            .env("HOME", self.root.join("home"))
            .env("FAKE", &self.fake)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", &self.root)
            .env("S10X_READY_SECS", "5");
        // The environment of the Claude Code session that runs the tests.
        for v in [
            "S10X_SESSION",
            "CLAUDE_PID",
            "CLAUDECODE",
            "CLAUDE_CONFIG_DIR",
            "ZMX_SESSION",
            "KITTY_WINDOW_ID",
            "KITTY_LISTEN_ON",
        ] {
            c.env_remove(v);
        }
        c
    }

    fn sh(&self, dir: &Path, script: &str) -> String {
        let o = self.cmd("sh", dir).arg("-c").arg(script).output().unwrap();
        assert!(
            o.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    /// Runs s10x in a pseudo-terminal, as from a terminal.
    fn s10x(&self, dir: &Path, args: &[&str]) -> (bool, String) {
        self.s10x_in(dir, args, &[])
    }

    /// Runs s10x in a pseudo-terminal, with the environment variables `vars` added.
    fn s10x_in(&self, dir: &Path, args: &[&str], vars: &[(&str, &str)]) -> (bool, String) {
        let quote = |a: &&str| format!("'{}'", a.replace('\'', r"'\''"));
        let line = [env!("CARGO_BIN_EXE_s10x")]
            .iter()
            .chain(args)
            .map(quote)
            .collect::<Vec<_>>()
            .join(" ");
        let mut c = self.cmd("script", dir);
        c.args(["-qec", &line, "/dev/null"]).env("SHELL", "/bin/sh");
        c.envs(vars.iter().copied());
        output(&mut c)
    }

    /// Writes issue 7 as `issue_line` reads it, from `<state> <labels>`; the repo owner `o` opened it.
    fn issue(&self, line: &str) {
        self.issue_by("o", line);
    }

    fn issue_by(&self, author: &str, line: &str) {
        let (state, labels) = line.split_once(' ').unwrap_or((line, ""));
        fs::write(
            self.fake.join("issue"),
            format!("{state} {author} {labels}"),
        )
        .unwrap();
    }

    fn launcher(&self, template: &str) {
        self.profile(&format!("launcher = '{template}'\n"));
    }

    fn profile(&self, text: &str) {
        let dir = self.root.join("home/.config/s10x");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("profile.toml"), text).unwrap();
    }

    /// The arguments claude got after `--name <display name>`.
    fn claude_args(&self) -> Option<Vec<String>> {
        fs::read_to_string(self.fake.join("claude.args"))
            .ok()
            .map(|s| s.lines().skip(2).map(String::from).collect())
    }

    /// The display name claude got with `--name`.
    fn claude_name(&self) -> String {
        let args = fs::read_to_string(self.fake.join("claude.args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(args[0], "--name", "{args:?}");
        args[1].to_string()
    }

    fn wt(&self, n: &str) -> PathBuf {
        self.repo.join(".worktrees/s10x").join(n)
    }

    /// Starts a process that looks like claude running `prompt` and records it as one of issue <n>'s sessions.
    fn fake_session(&mut self, n: &str, prompt: &str) -> u32 {
        let c = Command::new("sh")
            // `; true` stops bash as /bin/sh from exec'ing sleep, which would drop `claude <prompt>` from the args.
            .args(["-c", "sleep 30; true", "claude", prompt])
            .spawn()
            .unwrap();
        let pid = c.id();
        self.children.push(c);
        let dir = self.repo.join(".worktrees/s10x");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{n}.session"));
        let old = fs::read_to_string(&file).unwrap_or_default();
        fs::write(file, format!("{old}{pid} repo-{n}-{pid}\n")).unwrap();
        pid
    }

    /// Commits a change to `file` from a second clone and pushes it to `branch` on origin.
    fn push_from_elsewhere(&self, branch: &str, file: &str) {
        self.sh(&self.root, &format!("rm -rf other && git clone -q origin.git other && cd other && git checkout -q -B {branch} && echo x >> {file} && git add . && git commit -qm c && git push -q origin {branch}"));
    }
}

fn output(c: &mut Command) -> (bool, String) {
    let o: Output = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.success(), text)
}

// 啟動 issue 的 session

/// Requirement: launcher
#[test]
fn starts_a_new_issue_from_the_latest_default_branch() {
    let t = T::new();
    t.issue("OPEN ");
    t.push_from_elsewhere("main", "new.txt");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    let wt = t.wt("7");
    assert_eq!(t.sh(&wt, "git branch --show-current"), "s10x/7");
    assert_eq!(
        t.sh(&wt, "git rev-parse HEAD"),
        t.sh(&t.repo, "git rev-parse origin/main")
    );
    let exclude = t.sh(&t.repo, "cat .git/info/exclude");
    for line in [".worktrees/", ".s10x/evidence/", ".s10x/rules/"] {
        assert!(exclude.lines().any(|l| l == line), "{exclude}");
    }
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
    assert_eq!(t.claude_name(), "repo-7-building");
    assert!(!out.contains("repo-7-building"), "{out}");
    assert_eq!(
        fs::read_to_string(t.fake.join("claude.pwd"))
            .unwrap()
            .trim(),
        wt.to_str().unwrap()
    );
}

#[test]
fn continues_from_origin_on_another_machine() {
    let t = T::new();
    t.push_from_elsewhere("s10x/7", "work.txt");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.sh(&t.wt("7"), "git rev-parse HEAD"),
        t.sh(&t.repo, "git rev-parse origin/s10x/7")
    );
}

#[test]
fn lists_the_reply_in_the_help() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["next", "--help"]);
    assert!(ok && out.contains("[OPTIONS] <ISSUE> [REPLY]..."), "{out}");
}

#[test]
fn lists_only_the_users_commands_in_the_help() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["--help"]);
    assert!(ok, "{out}");
    for c in [
        "init", "doctor", "update", "next", "handoff", "inbox", "list", "info", "metrics",
    ] {
        assert!(out.contains(c), "{c}: {out}");
    }
    for c in [
        "_update", "_stage", "_card", "_reply", "_claude", "_ready", "_stop", "_end",
    ] {
        assert!(!out.contains(c), "{c}: {out}");
    }
}

#[test]
fn passes_a_reply_starting_with_a_number_as_is() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "12", "行要改"]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7 12 行要改"]);
}

#[test]
fn passes_a_reply_that_looks_like_a_flag_as_is() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "-f", "--force", "不要用"]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7 -f --force 不要用"]);
}

#[test]
fn passes_the_reply_and_reuses_the_worktree() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(&t.wt("7"), "echo wip > wip.txt");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准"]);
    assert!(ok, "{out}");
    assert!(t.wt("7").join("wip.txt").exists());
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7 核准"]);
}

#[test]
fn writes_the_reply_into_the_issue_before_starting() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准"]);
    assert!(ok, "{out}");
    assert_eq!(
        fs::read_to_string(t.fake.join("posted")).unwrap(),
        "核准\n\n<!-- s10x-reply -->\n"
    );
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7 核准"]);
}

#[test]
fn starts_nothing_when_the_account_is_not_an_approver() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    fs::write(t.fake.join("login"), "mallory\n").unwrap();
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准"]);
    assert!(!ok && out.contains("is not an approver"), "{out}");
    assert!(!t.fake.join("posted").exists());
    assert!(!t.wt("7").exists());
    assert!(t.claude_args().is_none());
}

#[test]
fn refuses_an_issue_that_no_approver_opened() {
    let t = T::new();
    t.issue_by("mallory", "OPEN stage:building");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(
        !ok && out.contains("#7 was opened by mallory, who is not an approver"),
        "{out}"
    );
    assert!(!t.wt("7").exists());
    assert!(t.claude_args().is_none());
}

#[test]
fn runs_an_issue_that_an_approver_listed_in_the_config_opened() {
    let t = T::new();
    t.sh(
        &t.repo,
        "printf 'approvers = [\"Alice\"]\\n' > .s10x.toml && git add . && git commit -qm c && git push -q origin main",
    );
    t.issue_by("alice", "OPEN stage:building");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    t.issue_by("o", "OPEN stage:building");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(!ok && out.contains("not an approver"), "{out}");
}

#[test]
fn writes_no_reply_when_the_issue_waits_for_no_one() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "改一下"]);
    assert!(ok, "{out}");
    assert!(!t.fake.join("posted").exists());
}

#[test]
fn uses_the_main_working_tree_from_a_subdirectory_or_another_worktree() {
    let t = T::new();
    t.sh(
        &t.repo,
        "mkdir sub && git worktree add -q ../elsewhere -b other",
    );
    assert!(t.s10x(&t.repo.join("sub"), &["next", "7"]).0);
    assert!(t.s10x(&t.root.join("elsewhere"), &["next", "8"]).0);
    assert!(t.wt("7").exists() && t.wt("8").exists());
}

// launcher

#[test]
fn starts_through_the_launcher_template() {
    let t = T::new();
    t.launcher("zmx attach {session} {command} --remote-control {session}");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    let session = t.claude_args().unwrap()[2].clone();
    assert!(
        session.starts_with("repo-7-") && session.len() == "repo-7-".len() + 6,
        "{session}"
    );
    assert!(out.contains(&session), "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["/s10x:next 7", "--remote-control", &session],
        "the prompt comes before the launcher's options"
    );
    assert_eq!(t.claude_name(), "repo-7-building");
    let zmx = fs::read_to_string(t.fake.join("zmx.args")).unwrap();
    let wt = t.wt("7");
    let expected = format!(
        "attach\n{session}\n{}\n_claude\n{}\n7\n{session}\nrepo-7-building\n--remote-control\n{session}\n",
        env!("CARGO_BIN_EXE_s10x"),
        wt.display()
    );
    assert_eq!(
        zmx, expected,
        "the launcher only gets values s10x generated"
    );
    assert_eq!(
        fs::read_to_string(t.fake.join("claude.session")).unwrap(),
        session
    );
}

/// An `attach` that records each session it attaches to, and with `then`, runs it as the attached session ends.
fn attach_recording(then: &str) -> String {
    format!("attach = 'echo {{session}} >> \"$FAKE/attached\"; {then}'\n")
}

impl T {
    fn attached(&self) -> String {
        fs::read_to_string(self.fake.join("attached")).unwrap_or_default()
    }

    /// The session name `s10x next` printed.
    fn session(out: &str) -> String {
        out.lines()
            .find_map(|l| l.trim().strip_prefix("started session: "))
            .unwrap_or_else(|| panic!("{out}"))
            .to_string()
    }
}

#[test]
fn attaches_to_the_session_in_a_terminal() {
    let t = T::new();
    t.profile(&format!(
        "launcher = '{{command}}'\n{}",
        attach_recording("true")
    ));
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    let session = T::session(&out);
    assert_eq!(t.attached(), format!("{session}\n"));
    assert!(!out.contains("attached"), "{out}");
}

#[test]
fn attaches_to_the_new_session_after_a_handoff() {
    let t = T::new();
    // The attached session hands off to `new` and ends.
    let hand_off = r#"[ {session} = new ] || echo "{session} new" >> .worktrees/s10x/7.handoff"#;
    t.profile(&format!(
        "launcher = '{{command}}'\n{}",
        attach_recording(hand_off)
    ));
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(t.attached(), format!("{}\nnew\n", T::session(&out)));
}

#[test]
fn stops_when_the_user_detaches_from_a_running_session() {
    let t = T::new();
    fs::write(t.fake.join("hang"), "").unwrap();
    let hand_off = r#"echo "{session} new" >> .worktrees/s10x/7.handoff"#;
    // nohup keeps it running after the terminal of `s10x next` closes; macOS has no setsid.
    t.profile(&format!(
        "launcher = 'nohup script -qfc \"{{command}}\" /dev/null >/dev/null 2>&1 &'\n{}",
        attach_recording(hand_off)
    ));
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    let session = T::session(&out);
    let pid = t.sh(&t.repo, "cut -d' ' -f1 .worktrees/s10x/7.session");
    t.sh(&t.repo, &format!("kill {pid}"));
    assert!(ok, "{out}");
    assert_eq!(t.attached(), format!("{session}\n"));
}

#[test]
fn follows_only_its_own_session() {
    let t = T::new();
    let other = r#"[ {session} = new ] || echo "repo-7-other new" >> .worktrees/s10x/7.handoff"#;
    t.profile(&format!(
        "launcher = '{{command}}'\n{}",
        attach_recording(other)
    ));
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(t.attached(), format!("{}\n", T::session(&out)));
}

#[test]
fn prints_the_attach_command_under_the_session_name_without_a_terminal() {
    let t = T::new();
    t.profile(&format!("{DETACHED}\n{ATTACH}\n"));
    let (ok, out) = output(
        t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
            .args(["next", "7"]),
    );
    assert!(ok, "{out}");
    let session = T::session(&out);
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let i = lines.iter().position(|l| l.ends_with(&session)).unwrap();
    assert_eq!(lines[i + 1], format!("zmx attach {session}"), "{out}");
}

/// Requirement: 印出接上 session 的指令
#[test]
fn prints_no_attach_command_without_it_or_a_launcher() {
    let t = T::new();
    t.launcher("{command}");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok && !out.contains("attach"), "{out}");
    let t = T::new();
    t.profile("attach = 'zmx attach {session}'\n");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok && t.claude_args().is_some(), "{out}");
    assert!(!out.contains("attach"), "{out}");
}

#[test]
fn does_not_pass_the_starting_sessions_variables_to_claude() {
    let session_vars = [
        "CLAUDECODE",
        "CLAUDE_PID",
        "AI_AGENT",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_EXECPATH",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_CODE_SESSION_ATTENDED",
        "CLAUDE_CODE_CHILD_SESSION",
        "CLAUDE_CODE_CHILD_NOTES_DIR",
        "CLAUDE_CODE_BRIDGE_SESSION_ID",
        "CLAUDE_CODE_MESSAGING_SOCKET",
        "CLAUDE_CODE_MESSAGING_TOKEN",
    ];
    let mut vars: Vec<(&str, &str)> = session_vars.iter().map(|v| (*v, "1")).collect();
    vars.push(("CLAUDE_CODE_USE_BEDROCK", "1"));
    for launcher in [None, Some("{command}")] {
        let t = T::new();
        if let Some(l) = launcher {
            t.launcher(l);
        }
        let (ok, out) = t.s10x_in(&t.repo, &["next", "7"], &vars);
        assert!(ok, "{out}");
        let got = fs::read_to_string(t.fake.join("claude.env")).unwrap();
        let names: Vec<&str> = got.lines().filter_map(|l| l.split('=').next()).collect();
        for v in session_vars {
            assert!(!names.contains(&v), "{launcher:?}: claude got {v}");
        }
        assert!(
            got.lines().any(|l| l == "CLAUDE_CODE_USE_BEDROCK=1"),
            "{launcher:?}"
        );
    }
}

#[test]
fn does_not_start_without_a_terminal() {
    let t = T::new();
    // Without a terminal, as when the AI's Bash tool runs it.
    let run = || {
        output(
            t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
                .args(["next", "7"]),
        )
    };
    let (ok, out) = run();
    assert!(!ok && out.contains("terminal"), "{out}");
    let (ok, out) = output(
        t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
            .args(["next", "7", "--model", "sonnet"]),
    );
    assert!(!ok && out.contains("terminal"), "{out}");
    assert!(!t.repo.join(".worktrees/s10x/7.model").exists(), "{out}");
    t.launcher("{command}");
    let (ok, out) = run();
    assert!(!ok && out.contains("terminal"), "{out}");
    assert!(t.claude_args().is_none());
}

#[test]
fn records_no_reply_when_the_session_cannot_start() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    // Neither a launcher nor a terminal.
    let (ok, out) = output(
        t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
            .args(["next", "7", "核准"]),
    );
    assert!(!ok && out.contains("terminal"), "{out}");
    assert!(!t.fake.join("posted").exists(), "{out}");
    assert!(!t.wt("7").exists(), "{out}");
}

#[test]
fn starts_through_a_launcher_without_a_terminal() {
    let t = T::new();
    // Like zmx, the launcher gives the session a terminal of its own.
    t.launcher(r#"zmx attach {session} script -qec "{command}" /dev/null"#);
    let (ok, out) = output(
        t.cmd(env!("CARGO_BIN_EXE_s10x"), &t.repo)
            .args(["next", "7"]),
    );
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
    let session = fs::read_to_string(t.fake.join("claude.session")).unwrap();
    assert!(out.contains(&session), "{out}");
}

#[test]
fn keeps_shell_characters_in_the_reply_out_of_the_shell() {
    let t = T::new();
    t.launcher("{command}");
    let pwned = t.root.join("pwned");
    let reply = format!(
        "核准 $(touch {}) `touch {}`",
        pwned.display(),
        pwned.display()
    );
    let (ok, out) = t.s10x(&t.repo, &["next", "7", &reply]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), [format!("/s10x:next 7 {reply}")]);
    assert!(!pwned.exists());
}

#[test]
fn fails_when_the_launcher_starts_no_session() {
    let t = T::new();
    t.launcher("true");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(!ok && out.contains("session did not start"), "{out}");
    assert!(!out.contains("started session"), "{out}");
    assert!(!t.repo.join(".worktrees/s10x/7.prompt").exists());
    // A session the launcher starts too late finds no prompt and does not start claude.
    let wt = t.wt("7");
    let (ok, out) = t.s10x(
        &t.repo,
        &[
            "_claude",
            wt.to_str().unwrap(),
            "7",
            "late",
            "repo-7-building",
        ],
    );
    assert!(!ok, "{out}");
    assert!(t.claude_args().is_none());
}

// 同一張 issue 只有一個 session 在執行

#[test]
fn does_not_start_a_second_session() {
    let mut t = T::new();
    let pid = t.fake_session("7", "/s10x:next 7 核准");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!("repo-7-{pid}")) && out.contains(t.wt("7").to_str().unwrap()),
        "{out}"
    );
    assert!(out.contains("reply was not sent"), "{out}");
    assert!(t.claude_args().is_none());
}

#[test]
fn hands_off_from_the_latest_session() {
    let mut t = T::new();
    let pid = t.fake_session("7", "/s10x:next 7");
    let (ok, out) = t.s10x_in(
        &t.repo,
        &["next", "7"],
        &[("S10X_SESSION", &format!("repo-7-{pid}"))],
    );
    assert!(ok, "{out}");
    assert!(t.claude_args().is_some());
}

#[test]
fn refuses_a_handoff_from_an_older_session() {
    let mut t = T::new();
    let older = t.fake_session("7", "/s10x:next 7");
    t.fake_session("7", "/s10x:next 7 核准");
    let (ok, out) = t.s10x_in(
        &t.repo,
        &["next", "7"],
        &[("S10X_SESSION", &format!("repo-7-{older}"))],
    );
    assert!(!ok, "{out}");
    assert!(t.claude_args().is_none());
}

#[test]
fn starts_when_only_an_older_session_still_runs() {
    let mut t = T::new();
    t.fake_session("7", "/s10x:next 7");
    let mut c = Command::new("true").spawn().unwrap();
    c.wait().unwrap();
    let file = t.repo.join(".worktrees/s10x/7.session");
    let old = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{old}{} repo-7-1\n", c.id())).unwrap();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert!(t.claude_args().is_some());
}

#[test]
fn ignores_a_reused_pid_that_runs_another_issue() {
    let mut t = T::new();
    t.fake_session("7", "/s10x:next 70");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert!(t.claude_args().is_some());
}

#[test]
fn starts_again_when_the_session_ended() {
    let t = T::new();
    let dir = t.repo.join(".worktrees/s10x");
    fs::create_dir_all(&dir).unwrap();
    let mut c = Command::new("true").spawn().unwrap();
    c.wait().unwrap();
    fs::write(dir.join("7.session"), format!("{} repo-7-1\n", c.id())).unwrap();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert!(t.claude_args().is_some());
}

#[test]
fn starts_a_new_session_when_the_old_one_waits_for_a_reply() {
    let mut t = T::new();
    t.issue("OPEN stage:building,needs:human");
    t.launcher("zmx attach {session} {command}");
    let pid = t.fake_session("7", "/s10x:next 7");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准"]);
    assert!(ok, "{out}");
    let session = fs::read_to_string(t.fake.join("zmx.args"))
        .unwrap()
        .lines()
        .nth(1)
        .unwrap()
        .to_string();
    assert_ne!(session, format!("repo-7-{pid}"));
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7 核准"]);
}

// 顯示名稱

const GATE: &str = "card\tC1\to\t<!-- s10x-card stage=build -->\tfalse\n";

#[test]
fn names_a_waiting_issues_session_after_its_latest_card() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    fs::write(t.fake.join("comments"), GATE).unwrap();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_eq!(t.claude_name(), "repo-7-WAIT-gate");

    fs::write(t.fake.join("comments"), GATE.replace("false", "true")).unwrap();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_eq!(t.claude_name(), "repo-7-WAIT-exception");
}

#[test]
fn names_a_session_started_with_a_reply_after_the_stage() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    fs::write(t.fake.join("comments"), GATE).unwrap();
    assert!(t.s10x(&t.repo, &["next", "7", "核准"]).0);
    assert_eq!(t.claude_name(), "repo-7-building");
}

// 更新主目錄的預設 branch

#[test]
fn fast_forwards_the_default_branch() {
    let t = T::new();
    t.push_from_elsewhere("main", "a.txt");
    t.push_from_elsewhere("main", "b.txt");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_eq!(
        t.sh(&t.repo, "git rev-parse HEAD"),
        t.sh(&t.repo, "git rev-parse origin/main")
    );
}

#[test]
fn skips_the_update_when_it_would_overwrite_changes() {
    let t = T::new();
    t.push_from_elsewhere("main", ".gitignore");
    t.sh(&t.repo, "echo mine >> .gitignore");
    let before = t.sh(&t.repo, "git rev-parse HEAD");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(out.contains("skipped"), "{out}");
    assert_eq!(t.sh(&t.repo, "git rev-parse HEAD"), before);
    assert!(t.sh(&t.repo, "cat .gitignore").contains("mine"));
    assert!(t.claude_args().is_some());
}

#[test]
fn updates_the_default_branch_from_another_branch() {
    let t = T::new();
    t.sh(&t.repo, "git checkout -q -b topic");
    t.push_from_elsewhere("main", "a.txt");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_eq!(t.sh(&t.repo, "git branch --show-current"), "topic");
    assert_eq!(
        t.sh(&t.repo, "git rev-parse main"),
        t.sh(&t.repo, "git rev-parse origin/main")
    );
}

// 清理已關閉的 issue

#[test]
fn cleans_up_after_a_squash_merge() {
    let mut t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(
        &t.wt("7"),
        "echo w > w.txt && git add . && git commit -qm w && mkdir build && echo o > build/out",
    );
    fs::write(
        t.fake.join("merged"),
        t.sh(&t.wt("7"), "git rev-parse HEAD"),
    )
    .unwrap();
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    let older = t.fake_session("7", "/s10x:next 7");
    let pid = t.fake_session("7", "/s10x:next 7 核准");
    t.issue("CLOSED stage:shipping");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(!t.wt("7").exists(), "{out}");
    assert_eq!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert!(t.claude_args().is_none());
    let ended = (0..20).any(|_| {
        sleep(Duration::from_millis(100));
        t.children
            .iter_mut()
            .all(|c| c.try_wait().unwrap().is_some())
    });
    assert!(ended, "sessions {older} and {pid} were not both ended");
}

#[test]
fn cleans_up_a_pushed_branch_without_a_pr() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(
        &t.wt("7"),
        "echo w > w.txt && git add . && git commit -qm w && git push -q origin s10x/7",
    );
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(!t.wt("7").exists());
    assert_eq!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert_ne!(t.sh(&t.repo, "git ls-remote origin s10x/7"), "");
}

#[test]
fn cleans_up_a_branch_without_its_own_commits() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(out.contains("this machine is cleaned up"), "{out}");
    assert!(!t.wt("7").exists());
    assert_eq!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert!(t.claude_args().is_none());
}

#[test]
fn keeps_a_branch_whose_remote_copy_was_deleted() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(
        &t.wt("7"),
        "echo w > w.txt && git add . && git commit -qm w && git push -q origin s10x/7",
    );
    t.sh(&t.root, "git -C origin.git branch -D s10x/7");
    t.issue("CLOSED ");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_ne!(t.sh(&t.repo, "git branch --list s10x/7"), "");
}

#[test]
fn hands_unclear_items_to_the_skill() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(&t.repo, "git config status.showUntrackedFiles no");
    t.sh(&t.wt("7"), "echo note > note.txt");
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(t.wt("7").join("note.txt").exists());
    assert_ne!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
    assert_eq!(t.claude_name(), "repo-7-closed");
    assert_eq!(
        fs::read_to_string(t.fake.join("claude.pwd"))
            .unwrap()
            .trim(),
        t.repo.to_str().unwrap()
    );
}

#[test]
fn keeps_an_unpushed_branch() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.sh(
        &t.wt("7"),
        "echo w > w.txt && git add . && git commit -qm w",
    );
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(!t.wt("7").exists());
    assert_ne!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
}

/// Requirement: issue 關閉後保留證據 release
#[test]
fn keeps_the_evidence_release_of_a_closed_issue() {
    let t = T::new();
    t.issue("CLOSED ");
    fs::write(t.fake.join("releases"), "11 true\n").unwrap();
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(out.contains("is closed"), "{out}");
    assert!(!t.fake.join("deleted").exists());
    assert!(t.claude_args().is_none());
}

#[test]
fn reports_a_closed_issue_with_nothing_left() {
    let t = T::new();
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(out.contains("is closed"), "{out}");
    assert!(t.claude_args().is_none());
}

#[test]
fn cleans_up_a_closed_issue_without_an_agent_profile() {
    let t = T::new();
    agent_profiles(&t, &["a", "b"]);
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(out.contains("is closed"), "{out}");
}

// 沒有執行過 init 時不啟動 session

fn forget_init(t: &T) {
    fs::remove_file(t.repo.join(".git/s10x-init")).unwrap();
}

#[test]
fn needs_init_before_starting() {
    let t = T::new();
    forget_init(&t);
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "approve"]);
    assert!(!ok);
    assert!(out.contains("s10x init"), "{out}");
    assert!(!t.wt("7").exists());
    assert!(t.claude_args().is_none());
}

#[test]
fn starts_after_init_even_when_doctor_would_fail() {
    // This repo has no .s10x.toml, or labels, so doctor would fail.
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
}

#[test]
fn cleans_up_a_closed_issue_without_init() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    forget_init(&t);
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(!t.wt("7").exists());
    assert_eq!(t.sh(&t.repo, "git branch --list s10x/7"), "");
    assert!(t.claude_args().is_none());
}

#[test]
fn keeps_unclear_items_of_a_closed_issue_without_init() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    forget_init(&t);
    t.sh(&t.wt("7"), "echo note > note.txt");
    t.issue("CLOSED ");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(!ok);
    assert!(out.contains("s10x init"), "{out}");
    assert!(t.wt("7").join("note.txt").exists());
    assert!(t.claude_args().is_none());
}

// 執行前的檢查

#[test]
fn needs_a_repo() {
    let t = T::new();
    let dir = t.root.join("nogit");
    fs::create_dir_all(&dir).unwrap();
    let (ok, out) = t.s10x(&dir, &["next", "7"]);
    assert!(!ok);
    assert!(out.contains("repo"), "{out}");
}

#[test]
fn stops_when_the_issue_does_not_exist() {
    let t = T::new();
    fs::remove_file(t.fake.join("issue")).unwrap();
    let (ok, out) = t.s10x(&t.repo, &["next", "99999"]);
    assert!(!ok);
    assert!(out.contains("cannot find"), "{out}");
    assert!(!t.repo.join(".worktrees").exists());
}

#[test]
fn rejects_an_issue_number_that_is_not_a_number() {
    let t = T::new();
    let (ok, _) = t.s10x(&t.repo, &["next", "../7"]);
    assert!(!ok);
}

// s10x handoff：交接到新的 session

/// A `send` template that records each piece of standard input in brackets.
const SEND: &str = r#"send = 'printf "[%s]" "$(cat)" >> "$FAKE/sent"'"#;
/// The same, finding its target only inside a zmx session, as the send `s10x init` suggests.
const ZMX_SEND: &str =
    r#"send = '[ -n "${ZMX_SESSION:-}" ] && printf "[%s]" "$(cat)" >> "$FAKE/sent"'"#;
/// A launcher that starts the session in a pseudo-terminal of its own and returns at once, as a detached zmx session does.
const DETACHED: &str =
    r#"launcher = 'script -qfc "{command}" /dev/null </dev/null >/dev/null 2>&1 &'"#;
const ATTACH: &str = "attach = 'zmx attach {session}'";

impl T {
    fn sent(&self) -> Option<String> {
        fs::read_to_string(self.fake.join("sent")).ok()
    }

    /// Runs `s10x handoff` as the AI's Bash tool does, without a terminal, with the variables `vars`.
    fn handoff(&self, args: &[&str], vars: &[(&str, &str)]) -> (bool, String) {
        output(
            self.cmd(env!("CARGO_BIN_EXE_s10x"), &self.repo)
                .arg("handoff")
                .args(args)
                .envs(vars.iter().copied()),
        )
    }

    /// The record that tells the Stop hook to end the Claude Code with pid `pid`.
    fn end_record(&self, pid: u32) -> Option<String> {
        fs::read_to_string(self.root.join(format!("home/.config/s10x/handoff/{pid}"))).ok()
    }

    /// The session name `s10x handoff` printed.
    fn new_session(out: &str) -> String {
        out.lines()
            .find_map(|l| l.strip_prefix("started session: "))
            .unwrap_or_else(|| panic!("{out}"))
            .to_string()
    }

    /// A process standing in for a Claude Code started by hand: its parent is a shell.
    fn claude_from_a_shell(&mut self) -> u32 {
        let mut c = self
            .cmd("sh", &self.root)
            .args(["-c", "sleep 30 & echo $!; wait"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(c.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        self.children.push(c);
        line.trim().parse().unwrap()
    }
}

fn running(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .unwrap()
        .success()
}

fn lstart(pid: u32) -> String {
    let o = Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[test]
fn hands_off_to_a_new_session() {
    let mut t = T::new();
    t.profile(&format!("{DETACHED}\n{SEND}\n{ATTACH}\n"));
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(
        &["7"],
        &[
            ("CLAUDE_PID", &old.to_string()),
            ("S10X_SESSION", "repo-7-old"),
        ],
    );
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
    assert!(t.sent().is_none(), "the old session gets no /clear: {out}");
    let new = T::new_session(&out);
    assert!(out.contains(&format!("zmx attach {new}")), "{out}");
    assert_eq!(t.end_record(old).unwrap(), format!("{}\n", lstart(old)));
    assert_eq!(
        fs::read_to_string(t.repo.join(".worktrees/s10x/7.handoff")).unwrap(),
        format!("repo-7-old {new}\n")
    );
    assert!(!t.repo.join(format!(".worktrees/s10x/{new}.wait")).exists());
}

#[test]
fn hands_off_a_reply_on_one_line_and_keeps_it_out_of_the_shell() {
    let mut t = T::new();
    t.profile(&format!("{DETACHED}\n"));
    let old = t.claude_from_a_shell();
    let reply = "don't use $(date),\r\nuse date +%F\n";
    let (ok, out) = t.handoff(
        &["7", reply],
        &[
            ("CLAUDE_PID", &old.to_string()),
            ("S10X_SESSION", "repo-7-old"),
        ],
    );
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["/s10x:next 7 don't use $(date), use date +%F"]
    );
}

#[test]
fn hands_off_nothing_without_a_launcher() {
    let mut t = T::new();
    t.profile(&format!("{SEND}\n{ATTACH}\n"));
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(&["7"], &[("CLAUDE_PID", &old.to_string())]);
    assert!(!ok && out.contains("launcher"), "{out}");
    assert!(t.claude_args().is_none() && t.sent().is_none());
    assert!(t.end_record(old).is_none());
}

#[test]
fn ends_the_new_session_when_it_does_not_take_over() {
    let mut t = T::new();
    t.profile(&format!("{DETACHED}\n"));
    fs::write(t.fake.join("hang"), "").unwrap();
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(
        &["7"],
        &[
            ("CLAUDE_PID", &old.to_string()),
            ("S10X_SESSION", "repo-7-old"),
            ("S10X_READY_SECS", "2"),
        ],
    );
    assert!(!ok && out.contains("did not take over"), "{out}");
    assert!(t.end_record(old).is_none(), "the old session keeps running");
    let session = fs::read_to_string(t.repo.join(".worktrees/s10x/7.session")).unwrap();
    let pid: u32 = session.split(' ').next().unwrap().parse().unwrap();
    sleep(Duration::from_millis(500));
    assert!(!running(pid), "the new claude was ended");
}

#[test]
fn hands_off_a_claude_started_by_hand_in_zmx() {
    let mut t = T::new();
    t.profile(&format!("{DETACHED}\n{ZMX_SEND}\n{ATTACH}\n"));
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(
        &["7"],
        &[("CLAUDE_PID", &old.to_string()), ("ZMX_SESSION", "mine")],
    );
    assert!(ok, "{out}");
    let new = T::new_session(&out);
    let lines: Vec<&str> = out.lines().collect();
    let i = lines.iter().position(|l| l.ends_with(&new)).unwrap();
    assert_eq!(lines[i + 1], format!("zmx attach {new}"), "{out}");
    assert!(!out.contains("cannot attach on its own"), "{out}");
    assert_eq!(
        t.end_record(old).unwrap(),
        format!("{}\nzmx attach {new}", lstart(old))
    );
    assert!(!t.repo.join(".worktrees/s10x/7.handoff").exists());
}

#[test]
fn keeps_a_claude_started_by_hand_that_cannot_be_attached() {
    let cases = [
        // No attach.
        (format!("{DETACHED}\n{ZMX_SEND}\n"), true, true, "attach"),
        // SSH without zmx: send finds no target.
        (
            format!("{DETACHED}\n{ZMX_SEND}\n{ATTACH}\n"),
            false,
            true,
            "send",
        ),
        // `exec claude`: no shell to come back to.
        (
            format!("{DETACHED}\n{ZMX_SEND}\n{ATTACH}\n"),
            true,
            false,
            "shell",
        ),
    ];
    for (profile, in_zmx, from_shell, why) in cases {
        let mut t = T::new();
        t.profile(&profile);
        let old = if from_shell {
            t.claude_from_a_shell()
        } else {
            let c = Command::new("sleep").arg("30").spawn().unwrap();
            let pid = c.id();
            t.children.push(c);
            pid
        };
        let pid = old.to_string();
        let mut vars = vec![("CLAUDE_PID", pid.as_str())];
        if in_zmx {
            vars.push(("ZMX_SESSION", "mine"));
        }
        let (ok, out) = t.handoff(&["7"], &vars);
        assert!(ok, "{why}: {out}");
        let new = T::new_session(&out);
        assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"], "{why}");
        let reason = out
            .lines()
            .find(|l| l.contains("cannot attach on its own"))
            .unwrap_or_else(|| panic!("{why}: {out}"));
        assert!(reason.contains(why), "{why}: {out}");
        assert_eq!(
            out.contains(&format!("zmx attach {new}")),
            profile.contains("attach"),
            "{why}: {out}"
        );
        assert!(t.end_record(old).is_none(), "{why}");
    }
}

/// A Stop hook input whose reply has the handoff note.
const CARD: &str = r#"{"stop_hook_active":false,"last_assistant_message":"🔁 Handoff: #7 x"}"#;

/// A Claude Code that ends its turn after 1 second, giving the Stop hook `input`, and prints what the hook printed.
fn claude_ending_its_turn(t: &mut T, input: &str) -> u32 {
    let c = t
        .cmd("sh", &t.root)
        .args([
            "-c",
            &format!(
                "sleep 1; printf '%s' '{input}' | {{ {}; }} > hook.out; sleep 30",
                hook("Stop")
            ),
        ])
        .spawn()
        .unwrap();
    let pid = c.id();
    t.children.push(c);
    pid
}

fn wait_for_exit(t: &mut T, pid: u32) -> bool {
    for _ in 0..50 {
        if let Some(c) = t.children.iter_mut().find(|c| c.id() == pid) {
            if c.try_wait().unwrap().is_some() {
                return true;
            }
        }
        sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn the_stop_hook_ends_the_old_claude_and_attaches_its_shell() {
    let mut t = T::new();
    t.profile(&format!("{SEND}\n"));
    let pid = claude_ending_its_turn(&mut t, CARD);
    let dir = t.root.join("home/.config/s10x/handoff");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(pid.to_string()),
        format!("{}\nzmx attach new", lstart(pid)),
    )
    .unwrap();
    assert!(wait_for_exit(&mut t, pid), "the old claude ended");
    for _ in 0..30 {
        if t.sent().is_some_and(|s| s.ends_with("[\r]")) {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    assert_eq!(t.sent().unwrap(), "[zmx attach new][\r]");
    assert!(!dir.exists(), "the record is gone");
}

#[test]
fn the_stop_hook_asks_once_for_a_missing_handoff_card() {
    let mut t = T::new();
    t.profile(&format!("{SEND}\n"));
    let dir = t.root.join("home/.config/s10x/handoff");
    fs::create_dir_all(&dir).unwrap();
    let pid = claude_ending_its_turn(
        &mut t,
        r#"{"stop_hook_active": false, "last_assistant_message": "done"}"#,
    );
    fs::write(
        dir.join(pid.to_string()),
        format!("{}\nzmx attach new", lstart(pid)),
    )
    .unwrap();
    assert!(!wait_for_exit(&mut t, pid), "the claude keeps running");
    let out = fs::read_to_string(t.root.join("hook.out")).unwrap();
    assert!(out.contains(r#""decision":"block""#), "{out}");
    assert!(dir.join(pid.to_string()).exists(), "the record stays");
    assert!(t.sent().is_none());

    let again = claude_ending_its_turn(
        &mut t,
        r#"{"stop_hook_active":true,"last_assistant_message":"done"}"#,
    );
    fs::write(
        dir.join(again.to_string()),
        format!("{}\nzmx attach new", lstart(again)),
    )
    .unwrap();
    assert!(wait_for_exit(&mut t, again), "the second stop ends it");
}

#[test]
fn the_stop_hook_ends_a_claude_that_does_not_send_its_reply() {
    let mut t = T::new();
    t.profile(&format!("{SEND}\n"));
    let pid = claude_ending_its_turn(&mut t, r#"{"stop_hook_active":false}"#);
    let dir = t.root.join("home/.config/s10x/handoff");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(pid.to_string()),
        format!("{}\nzmx attach new", lstart(pid)),
    )
    .unwrap();
    assert!(wait_for_exit(&mut t, pid), "the old claude ended");
}

#[test]
fn the_stop_hook_leaves_a_reused_pid_alone() {
    let mut t = T::new();
    t.profile(&format!("{SEND}\n"));
    let pid = claude_ending_its_turn(&mut t, CARD);
    let dir = t.root.join("home/.config/s10x/handoff");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(pid.to_string()),
        "Thu Jan  1 00:00:00 1970\nzmx attach new",
    )
    .unwrap();
    assert!(!wait_for_exit(&mut t, pid), "the claude keeps running");
    assert!(t.sent().is_none());
    assert!(!dir.join(pid.to_string()).exists());
}

#[test]
fn handoff_sends_nothing_for_an_issue_number_that_is_not_a_number() {
    let t = T::new();
    t.profile(&format!("{DETACHED}\n{SEND}\n"));
    let (ok, out) = t.handoff(&["x7"], &[]);
    assert!(
        !ok && out.contains("the issue number must be a number"),
        "{out}"
    );
    assert!(t.sent().is_none() && t.claude_args().is_none());
}

#[test]
fn lists_handoff_in_the_help() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["handoff", "--help"]);
    assert!(ok && out.contains("<ISSUE> [REPLY]..."), "{out}");
}

// 指定 issue 的模型與 effort

#[test]
fn starts_with_the_given_model_and_effort() {
    let t = T::new();
    let (ok, out) = t.s10x(
        &t.repo,
        &["next", "7", "--model", "sonnet", "--effort", "low"],
    );
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["--model", "sonnet", "--effort", "low", "/s10x:next 7"]
    );
    assert!(
        out.contains("model: sonnet") && out.contains("effort: low"),
        "{out}"
    );
    // The CLI writes no Claude Code settings: neither the user's nor the repo's.
    assert!(!t.root.join("home/.claude").exists());
    assert!(!t.wt("7").join(".claude").exists());
}

#[test]
fn keeps_the_other_setting_when_only_one_is_given() {
    let t = T::new();
    assert!(
        t.s10x(
            &t.repo,
            &["next", "7", "--model", "sonnet", "--effort", "low"]
        )
        .0
    );
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "--model", "opus"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["--model", "opus", "--effort", "low", "/s10x:next 7"]
    );
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["--model", "opus", "--effort", "low", "/s10x:next 7"]
    );
}

#[test]
fn takes_options_after_the_reply_as_part_of_the_reply() {
    let t = T::new();
    t.issue("OPEN stage:building,needs:human");
    assert!(t.s10x(&t.repo, &["next", "7", "--model", "sonnet"]).0);
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "核准", "--model", "opus"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["--model", "sonnet", "/s10x:next 7 核准 --model opus"]
    );
}

#[test]
fn refuses_an_unknown_effort() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7", "--effort", "low"]).0);
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "--effort", "huge"]);
    assert!(!ok, "{out}");
    for level in ["low", "medium", "high", "xhigh", "max"] {
        assert!(out.contains(level), "{level}: {out}");
    }
    assert!(t.claude_args().is_none());
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    assert_eq!(
        t.claude_args().unwrap(),
        ["--effort", "low", "/s10x:next 7"]
    );
}

#[test]
fn lists_model_and_effort_in_the_help() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["next", "--help"]);
    assert!(
        ok && out.contains("--model") && out.contains("--effort"),
        "{out}"
    );
}

#[test]
fn hands_off_with_the_remembered_model_and_effort() {
    let mut t = T::new();
    assert!(
        t.s10x(
            &t.repo,
            &["next", "7", "--model", "sonnet", "--effort", "low"]
        )
        .0
    );
    fs::remove_file(t.fake.join("claude.args")).unwrap();
    t.profile(&format!("{DETACHED}\n"));
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(
        &["7"],
        &[
            ("CLAUDE_PID", &old.to_string()),
            ("S10X_SESSION", "repo-7-old"),
        ],
    );
    assert!(ok, "{out}");
    assert_eq!(
        t.claude_args().unwrap(),
        ["--model", "sonnet", "--effort", "low", "/s10x:next 7"]
    );
    assert!(
        out.contains("model: sonnet") && out.contains("effort: low"),
        "{out}"
    );
}

#[test]
fn starts_without_model_or_effort_when_none_was_given() {
    let t = T::new();
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
    assert!(!out.contains("model") && !out.contains("effort"), "{out}");
}

// The agent profile of an issue's sessions

/// Writes a profile with an agent profile for each name, and returns their config directories.
fn agent_profiles(t: &T, names: &[&str]) -> Vec<PathBuf> {
    let mut text = "[agent_profiles]\n".to_string();
    let dirs: Vec<PathBuf> = names
        .iter()
        .map(|n| t.root.join(format!("claude-{n}")))
        .collect();
    for (n, d) in names.iter().zip(&dirs) {
        fs::create_dir_all(d).unwrap();
        text += &format!("{n} = \"{}\"\n", d.display());
    }
    t.profile(&text);
    dirs
}

fn config_dir(t: &T) -> String {
    let env = fs::read_to_string(t.fake.join("claude.env")).unwrap();
    env.lines()
        .find_map(|l| l.strip_prefix("CLAUDE_CONFIG_DIR="))
        .unwrap_or_default()
        .to_string()
}

#[test]
fn starts_with_the_named_agent_profile_and_remembers_it() {
    let t = T::new();
    let dirs = agent_profiles(&t, &["a", "b"]);
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(
        !ok && out.contains("name one with --agent-profile: a, b"),
        "{out}"
    );
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "--agent-profile", "b"]);
    assert!(ok, "{out}");
    assert_eq!(config_dir(&t), dirs[1].display().to_string());
    // A later session without the flag uses the remembered agent profile.
    fs::remove_file(t.fake.join("claude.env")).unwrap();
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(config_dir(&t), dirs[1].display().to_string());
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "--agent-profile", "c"]);
    assert!(!ok && out.contains("no agent profile c"), "{out}");
}

#[test]
fn uses_the_only_agent_profile_without_the_flag() {
    let t = T::new();
    let dirs = agent_profiles(&t, &["a"]);
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(config_dir(&t), dirs[0].display().to_string());
}

#[test]
fn forgets_the_model_once_a_closed_issue_is_cleaned_up() {
    let t = T::new();
    assert!(t.s10x(&t.repo, &["next", "7", "--model", "sonnet"]).0);
    t.issue("CLOSED ");
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.issue("OPEN stage:building");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert_eq!(t.claude_args().unwrap(), ["/s10x:next 7"]);
}

/// A session that refuses to start records nothing.
#[test]
fn records_nothing_when_a_session_already_runs() {
    let mut t = T::new();
    t.fake_session("7", "/s10x:next 7");
    let (ok, out) = t.s10x(&t.repo, &["next", "7", "--model", "sonnet"]);
    assert!(!ok, "{out}");
    assert!(!t.repo.join(".worktrees/s10x/7.model").exists());
}

// 缺少 agent profile 表，以及預設的 config 目錄

/// Makes `~/<name>` a Claude Code config directory; with `plugin`, the s10x plugin is installed in it.
fn claude_home(t: &T, name: &str, plugin: bool) -> PathBuf {
    let d = t.root.join("home").join(name);
    fs::create_dir_all(d.join("plugins")).unwrap();
    if plugin {
        fs::write(
            d.join("plugins/installed_plugins.json"),
            "{\"plugins\": {\"s10x@s10x\": []}}\n",
        )
        .unwrap();
    }
    d
}

fn has_config_var(t: &T) -> bool {
    fs::read_to_string(t.fake.join("claude.env"))
        .unwrap()
        .lines()
        .any(|l| l.starts_with("CLAUDE_CONFIG_DIR="))
}

#[test]
fn refuses_to_start_without_an_agent_profile_table_and_two_config_dirs() {
    let mut t = T::new();
    t.profile(&format!("{DETACHED}\n"));
    claude_home(&t, ".claude", true);
    claude_home(&t, ".claude-work", true);
    claude_home(&t, ".claude-shell", false);
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("~/.claude, ~/.claude-work") && out.contains("s10x init"),
        "{out}"
    );
    assert!(!out.contains("claude-shell"), "{out}");
    let old = t.claude_from_a_shell();
    let (ok, out) = t.handoff(&["7"], &[("CLAUDE_PID", &old.to_string())]);
    assert!(!ok && out.contains("~/.claude, ~/.claude-work"), "{out}");
    assert!(t.claude_args().is_none());
}

#[test]
fn starts_without_an_agent_profile_table_and_one_config_dir() {
    let t = T::new();
    claude_home(&t, ".claude", true);
    claude_home(&t, ".claude-shell", false);
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(ok, "{out}");
    assert!(!has_config_var(&t));
}

#[test]
fn the_agent_profiles_init_writes_need_a_name() {
    let t = T::new();
    claude_home(&t, ".claude", true);
    claude_home(&t, ".claude-work", true);
    t.profile("[agent_profiles]\ndefault = \"~/.claude\"\nwork = \"~/.claude-work\"\n");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(
        !ok && out.contains("name one with --agent-profile: default, work"),
        "{out}"
    );
}

#[test]
fn starts_the_default_config_dir_without_the_variable() {
    let other = ("CLAUDE_CONFIG_DIR", "/elsewhere");
    for dir in ["~/.claude", "HOME/.claude/"] {
        let mut t = T::new();
        let home = claude_home(&t, ".claude", true);
        let work = claude_home(&t, ".claude-work", true);
        let dir = dir.replace("HOME", &t.root.join("home").display().to_string());
        let table = format!(
            "[agent_profiles]\npersonal = \"{dir}\"\nwork = \"{}\"\n",
            work.display()
        );
        t.profile(&table);
        let (ok, out) = t.s10x_in(
            &t.repo,
            &["next", "7", "--agent-profile", "personal"],
            &[other],
        );
        assert!(ok, "{dir}: {out}");
        assert!(!has_config_var(&t), "{dir}");
        assert!(home.is_dir());
        fs::remove_file(t.fake.join("claude.env")).unwrap();
        t.profile(&format!("{DETACHED}\n{table}"));
        let old = t.claude_from_a_shell();
        let pid = old.to_string();
        let (ok, out) = t.handoff(&["7"], &[("CLAUDE_PID", &pid), other]);
        assert!(ok, "{dir}: {out}");
        assert!(!has_config_var(&t), "{dir}");
        // Another directory still gets the variable.
        fs::remove_file(t.fake.join("claude.env")).unwrap();
        t.profile(&table);
        let (ok, out) = t.s10x_in(&t.repo, &["next", "7", "--agent-profile", "work"], &[other]);
        assert!(ok, "{out}");
        assert_eq!(config_dir(&t), work.display().to_string());
    }
}

#[test]
fn an_issue_that_remembers_an_agent_profile_still_needs_the_table() {
    let t = T::new();
    let work = claude_home(&t, ".claude-work", true);
    claude_home(&t, ".claude", true);
    t.profile(&format!(
        "[agent_profiles]\nwork = \"{}\"\n",
        work.display()
    ));
    assert!(t.s10x(&t.repo, &["next", "7"]).0);
    t.profile("");
    let (ok, out) = t.s10x(&t.repo, &["next", "7"]);
    assert!(
        !ok && out.contains("~/.claude, ~/.claude-work") && out.contains("s10x init"),
        "{out}"
    );
}
