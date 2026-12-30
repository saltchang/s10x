// Shared harness for the `s10x init` and `s10x doctor` tests: a temporary origin and clone whose
// origin URL looks like GitHub, with fake `gh`, `claude`, `gitleaks` and `curl` on PATH.
#![allow(dead_code)]
use std::{
    env, fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

// State lives in files under $FAKE/gh; most files hold what the real `gh ... --jq` would print.
// Repo contents come from the bare origin, so they match what was really pushed.
const GH: &str = r#"#!/bin/sh
echo "gh $*" >> "$FAKE/log"
f="$FAKE/gh"
# The host a command names with --hostname, or gh's default.
h=github.com; prev=; for a; do [ "$prev" = --hostname ] && h=$a; prev=$a; done
case "$1 $2" in
"--version ") echo "gh version 2.99.0" ;;
"repo view") if [ "$3" = --json ]; then cat "$f/default_repo"; else cat "$f/repo"; fi ;;
"label list") cat "$f/labels" 2>/dev/null; true ;;
"label create") [ -f "$f/label_fail" ] && { echo "HTTP 500: Server Error" >&2; exit 1; }; echo "$3" >> "$f/labels" ;;
"pr list") cat "$f/prs" 2>/dev/null; true ;;
"pr create") echo "https://github.com/o/r/pull/9" ;;
"api user")
  # $f/hosts lists the hosts gh is logged in to; github.com when it is missing.
  hosts=$(cat "$f/hosts" 2>/dev/null || echo github.com)
  if [ -f "$f/logged_out" ] || ! echo "$hosts" | grep -qx "$h"; then
    echo "HTTP 401: Bad credentials" >&2; exit 1
  fi
  cat "$f/login" ;;
"api graphql") cat "$f/inbox_$(basename "$PWD")" 2>/dev/null; true ;;
"api "*)
  for a; do case "$a" in repos/*) p=$a ;; esac; done
  case "$p" in
  */contents/*)
    q=${p#*/contents/}; ref=${q#*ref=}; q=${q%%\?*}
    g="git --git-dir=$FAKE/../origin.git"
    # Like GitHub, a symlink to a file in the repo reads as that file.
    if $g ls-tree "$ref" -- "$q" 2>/dev/null | grep -q '^120000'; then q=$($g show "$ref:$q"); fi
    t=$($g cat-file -t "$ref:$q" 2>/dev/null) || { echo "Not Found (HTTP 404)" >&2; exit 1; }
    if [ "$t" = tree ]; then $g ls-tree --name-only "$ref:$q"; else $g show "$ref:$q"; fi ;;
  */protection)
    if [ -f "$f/upgrade" ] || [ -f "$f/upgrade_protection" ]; then echo "Upgrade to GitHub Pro or make this repository public to enable this feature. (HTTP 403)" >&2
    else echo "Branch not protected (HTTP 404)" >&2; fi
    exit 1 ;;
  */rules/branches/*) [ -f "$f/upgrade" ] && { echo "Upgrade to GitHub Pro or make this repository public to enable this feature. (HTTP 403)" >&2; exit 1; }; cat "$f/rules" 2>/dev/null; true ;;
  */branches/*) cat "$f/branch" 2>/dev/null; true ;;
  *) echo "unexpected: gh $*" >&2; exit 1 ;;
  esac ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
"#;
const CLAUDE: &str = r#"#!/bin/sh
case "$1 $2" in
"--version ") echo "2.1.0 (Claude Code)" ;;
"plugin list") cat "$CLAUDE_CONFIG_DIR/plugins.json" 2>/dev/null || cat "$FAKE/plugins.json" ;;
"-p --restricted")
  cat > "$FAKE/agent_prompt"
  for a; do printf '%s\n' "$a"; done > "$FAKE/agent_args"
  cat "$FAKE/agent.json" 2>/dev/null || exit 1 ;;
*) echo "unexpected: claude $*" >&2; exit 1 ;;
esac
"#;
// Records its arguments and stdin, then prints the HTTP status in $FAKE/curl.code; fails to connect when $FAKE/curl.fail exists.
const CURL: &str = r#"#!/bin/sh
echo "curl $*" >> "$FAKE/curl.args"
cat >> "$FAKE/curl.stdin"
[ -f "$FAKE/curl.fail" ] && exit 6
cat "$FAKE/curl.code" 2>/dev/null || printf 204
"#;
const GITLEAKS: &str = "#!/bin/sh\n[ \"$1\" != stdin ] || cat >/dev/null\necho 8.30.1\n";

/// Stands in for Linux's `script -q[ef]c <command> <file>` on macOS, whose own `script` has no `-c` and sends the end of input before the input.
/// It always exits with the command's status, as with `-e`.
const MACOS_SCRIPT: &str = r#"#!/usr/bin/env python3
import os, pty, sys
typed = b"" if sys.stdin.isatty() else sys.stdin.buffer.read()
pid, fd = pty.fork()
if pid == 0:
    os.execv("/bin/sh", ["sh", "-c", sys.argv[2]])
os.write(fd, typed + b"\x04")
out = b""
while True:
    try:
        data = os.read(fd, 4096)
    except OSError:
        break
    if not data:
        break
    out += data
# macOS echoes the end of input; Linux does not.
sys.stdout.buffer.write(out.replace(b"^D\b\b", b""))
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
"#;

/// Puts a `script` that takes Linux's options into the fake tools in `bin` on macOS.
pub fn script_tool(bin: &Path) {
    if cfg!(target_os = "macos") {
        write_tool(&bin.join("script"), MACOS_SCRIPT);
    }
}

/// A path for a test's files in the temporary directory, without symlinks: on macOS /var is one, and git prints real paths.
pub fn temp_root(name: &str) -> PathBuf {
    env::temp_dir().canonicalize().unwrap().join(name)
}

pub fn write_tool(p: &Path, body: &str) {
    fs::write(p, body).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A profile with a `launcher`, an `attach` and a `send`, which doctor needs to pass.
pub const PROFILE: &str =
    "launcher = '{command}'\nattach = 'zmx attach {session}'\nsend = 'cat >/dev/null'\n";

pub const LABELS: [&str; 5] = [
    "stage:designing",
    "stage:building",
    "stage:shipping",
    "stage:shipped",
    "needs:human",
];

pub struct T {
    pub root: PathBuf,
    pub repo: PathBuf,
    pub fake: PathBuf,
}

impl Drop for T {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

impl T {
    /// A clone of an empty GitHub repo o/r owned by the logged-in account `o`, which administers it; private, no labels.
    pub fn new(tag: &str) -> T {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let root = temp_root(&format!("s10x-{tag}-{}-{n}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let fake = root.join("fake");
        for d in ["fake/gh", "bin", "home"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(
            root.join("home/.gitconfig"),
            format!(
                "[user]\nname = t\nemail = t@example.com\n[init]\ndefaultBranch = main\n[url \"{}/origin.git\"]\ninsteadOf = https://github.com/o/r.git\n",
                root.display()
            ),
        )
        .unwrap();
        let t = T {
            repo: root.join("repo"),
            root,
            fake,
        };
        for (name, body) in [
            ("gh", GH),
            ("claude", CLAUDE),
            ("gitleaks", GITLEAKS),
            ("curl", CURL),
        ] {
            t.tool(name, body);
        }
        script_tool(&t.root.join("bin"));
        // zmx is not installed unless a test says so.
        t.missing("zmx");
        t.sh(&t.root, "git init -q --bare origin.git && git clone -q https://github.com/o/r.git repo 2>/dev/null && cd repo && echo '# r' > README.md && git add . && git commit -qm init && git push -q origin main");
        t.gh("default_repo", "o/r");
        t.gh("repo", "PRIVATE o ADMIN main");
        t.gh("login", "o");
        t.plugins(&[("s10x@s10x", true)]);
        t
    }

    /// Moves origin to the GitHub Enterprise host ghe.example.com, served by the same bare repo.
    pub fn on_ghe(&self) {
        self.sh(
            &self.repo,
            &format!(
                "git config --global --add url.{}/origin.git.insteadOf https://ghe.example.com/o/r.git && git remote set-url origin https://ghe.example.com/o/r.git",
                self.root.display()
            ),
        );
    }

    pub fn tool(&self, name: &str, body: &str) {
        write_tool(&self.root.join("bin").join(name), body);
    }

    /// Puts the s10x under test on PATH, where the hooks look for it.
    pub fn s10x_on_path(&self) {
        let s10x = env!("CARGO_BIN_EXE_s10x");
        self.tool("s10x", &format!("#!/bin/sh\nexec {s10x} \"$@\"\n"));
    }

    /// Makes `name` fail as if it were not installed.
    pub fn missing(&self, name: &str) {
        self.tool(name, "#!/bin/sh\nexit 127\n");
    }

    /// Writes the fake gh state file `name`; an empty `text` removes it.
    pub fn gh(&self, name: &str, text: &str) {
        let p = self.fake.join("gh").join(name);
        if text.is_empty() {
            fs::remove_file(p).ok();
        } else {
            fs::write(p, format!("{text}\n")).unwrap();
        }
    }

    pub fn labels(&self, names: &[&str]) {
        self.gh("labels", &names.join("\n"));
    }

    /// Each plugin: id and whether it is enabled.
    pub fn plugins(&self, list: &[(&str, bool)]) {
        // The plugin has the setup skill, which `s10x init` checks for before it starts the setup agent.
        let plugin = self.fake.join("plugin");
        fs::create_dir_all(plugin.join("skills/setup")).unwrap();
        fs::write(plugin.join("skills/setup/SKILL.md"), "").unwrap();
        let plugin = plugin.display();
        let items: Vec<String> = list
            .iter()
            .map(|(id, enabled)| {
                format!(
                    "  {{\n    \"id\": \"{id}\",\n    \"version\": \"1.0.0\",\n    \"scope\": \"user\",\n    \"enabled\": {enabled},\n    \"installPath\": \"{plugin}\"\n  }}"
                )
            })
            .collect();
        fs::write(
            self.fake.join("plugins.json"),
            format!("[\n{}\n]\n", items.join(",\n")),
        )
        .unwrap();
    }

    /// Creates the directory `name` in the home directory; with `plugin`, it is a Claude Code config directory with the s10x plugin installed and enabled.
    pub fn claude_home(&self, name: &str, plugin: bool) -> PathBuf {
        let d = self.root.join("home").join(name);
        fs::create_dir_all(d.join("plugins")).unwrap();
        if plugin {
            fs::write(
                d.join("plugins/installed_plugins.json"),
                "{\"version\": 2, \"plugins\": {\"s10x@s10x\": []}}\n",
            )
            .unwrap();
            fs::write(
                d.join("plugins.json"),
                "[\n  {\n    \"id\": \"s10x@s10x\",\n    \"enabled\": true\n  }\n]\n",
            )
            .unwrap();
        }
        d
    }

    pub fn profile(&self, text: &str) {
        let dir = self.root.join("home/.config/s10x");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("profile.toml"), text).unwrap();
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.fake.join("log")).unwrap_or_default()
    }

    pub fn cmd(&self, prog: &str, dir: &Path) -> Command {
        let mut c = Command::new(prog);
        // An s10x installed on this machine would be a second s10x on PATH in every test.
        let path = env::var_os("PATH").unwrap();
        let system = env::split_paths(&path).filter(|d| !d.join("s10x").exists());
        let path = env::join_paths(std::iter::once(self.root.join("bin")).chain(system)).unwrap();
        c.current_dir(dir)
            .env("PATH", path)
            .env("HOME", self.root.join("home"))
            .env("FAKE", &self.fake)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", &self.root)
            .env("S10X_READY_SECS", "2")
            .env_remove("CLAUDE_CODE_REMOTE")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("S10X_SESSION")
            .env_remove("XDG_STATE_HOME")
            // The zmx session, Kitty window and Claude Code session that run the tests.
            .env_remove("ZMX_SESSION")
            .env_remove("KITTY_WINDOW_ID")
            .env_remove("KITTY_LISTEN_ON")
            .env_remove("CLAUDE_PID")
            .env_remove("CLAUDECODE");
        c
    }

    pub fn sh(&self, dir: &Path, script: &str) -> String {
        let o = self.cmd("sh", dir).arg("-c").arg(script).output().unwrap();
        assert!(
            o.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    pub fn write(&self, file: &str, text: &str) {
        let p = self.repo.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    pub fn read(&self, file: &str) -> String {
        fs::read_to_string(self.repo.join(file)).unwrap_or_default()
    }

    /// Runs s10x with `first` before the rest of PATH.
    pub fn s10x_path_first(&self, first: &[&Path], dir: &Path, args: &[&str]) -> (bool, String) {
        let mut c = self.cmd(env!("CARGO_BIN_EXE_s10x"), dir);
        path_first(&mut c, first);
        c.args(args).stdin(Stdio::null());
        output(c)
    }

    /// Runs s10x without a terminal.
    pub fn s10x(&self, dir: &Path, args: &[&str]) -> (bool, String) {
        let mut c = self.cmd(env!("CARGO_BIN_EXE_s10x"), dir);
        c.args(args).stdin(Stdio::null());
        output(c)
    }

    /// Runs s10x in a pseudo-terminal, typing `input`.
    pub fn s10x_tty(&self, dir: &Path, args: &[&str], input: &str) -> (bool, String) {
        self.s10x_tty_env(&[], dir, args, input)
    }

    /// Runs s10x in a pseudo-terminal with the environment variables `vars` set, typing `input`.
    pub fn s10x_tty_env(
        &self,
        vars: &[(&str, &str)],
        dir: &Path,
        args: &[&str],
        input: &str,
    ) -> (bool, String) {
        let quote = |a: &&str| format!("'{}'", a.replace('\'', r"'\''"));
        let line = [env!("CARGO_BIN_EXE_s10x")]
            .iter()
            .chain(args)
            .map(quote)
            .collect::<Vec<_>>()
            .join(" ");
        let mut c = self.cmd("script", dir);
        c.args(["-qec", &line, "/dev/null"])
            .envs(vars.iter().copied())
            .env("SHELL", "/bin/sh")
            .stdin(Stdio::piped());
        let mut child = c
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let o = child.wait_with_output().unwrap();
        (o.status.success(), text(&o.stdout, &o.stderr))
    }

    /// A repo s10x is fully set up in: files on origin's main, labels, and this clone's init record.
    pub fn configure(&self) {
        self.write(".s10x.toml", "# [build]\n# lint = \"make lint\"\n");
        self.write("AGENTS.md", "# AGENTS.md\n\n## s10x\n\nOld text.\n");
        self.write("CLAUDE.md", "@AGENTS.md\n");
        self.sh(
            &self.repo,
            "git add . && git commit -qm s10x && git push -q origin main",
        );
        self.labels(&LABELS);
        self.profile(PROFILE);
        self.sh(
            &self.repo,
            "touch \"$(git rev-parse --git-common-dir)/s10x-init\"",
        );
        // It counts as the hook init writes, but scans nothing, so the tests' own pushes need no s10x on PATH.
        self.sh(
            &self.repo,
            "mkdir -p .git/hooks && printf '#!/bin/sh\\n# s10x _pre-push\\n' > .git/hooks/pre-push && chmod +x .git/hooks/pre-push",
        );
    }

    /// Snapshot of everything doctor must leave alone: files, status, refs, local exclude list and GitHub state.
    pub fn snapshot(&self) -> String {
        self.sh(&self.repo, "find . -path ./.git/objects -prune -o -type f -print0 | sort -z | xargs -0 cksum; git status --porcelain=v1; git for-each-ref; cat \"$FAKE\"/gh/* 2>/dev/null; true")
    }
}

fn text(out: &[u8], err: &[u8]) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(out),
        String::from_utf8_lossy(err)
    )
    .replace('\r', "")
}

/// Puts `dirs` before the rest of the PATH of `c`.
pub fn path_first(c: &mut Command, dirs: &[&Path]) {
    let rest = c
        .get_envs()
        .find(|(k, _)| *k == "PATH")
        .and_then(|(_, v)| v.map(|v| v.to_os_string()))
        .unwrap_or_default();
    let dirs = dirs
        .iter()
        .map(|d| d.to_path_buf())
        .chain(env::split_paths(&rest));
    c.env("PATH", env::join_paths(dirs).unwrap());
}

pub fn output(mut c: Command) -> (bool, String) {
    let o = c.output().unwrap();
    (o.status.success(), text(&o.stdout, &o.stderr))
}

/// The line of `out` that reports check `name`, from its marker on.
pub fn item<'a>(out: &'a str, name: &str) -> &'a str {
    let at = out
        .lines()
        .position(|l| {
            ["✓ ", "✗ ", "- "]
                .iter()
                .any(|m| l.starts_with(&format!("{m}{name}")))
        })
        .unwrap_or_else(|| panic!("no item {name}:\n{out}"));
    // The item's own line plus its indented fix line, if any.
    let start = out.lines().take(at).map(|l| l.len() + 1).sum::<usize>();
    let rest = &out[start..];
    let mut end = rest.find('\n').map_or(rest.len(), |i| i + 1);
    while rest[end..].starts_with("  ") {
        end += rest[end..].find('\n').map_or(rest.len() - end, |i| i + 1);
    }
    rest[..end].trim_end()
}

/// A profile with a launcher and an attach template.
pub const ATTACH: &str = "launcher = '{command}'\nattach = 'zmx attach {session}'\n";

/// Records that a run or `s10x triage` started the session `name` in `repo`.
pub fn auto(repo: &Path, name: &str) {
    fs::write(repo.join(format!(".worktrees/s10x/{name}.auto")), "").unwrap();
}

/// Records `name` as the latest session of issue <n> in `repo`; when `alive`, a process that looks like claude runs it.
pub fn session(repo: &Path, n: u64, name: &str, alive: bool) -> Child {
    session_of(repo, n, "next", name, alive)
}

/// As `session`, for a session that runs `/s10x:<skill> <n>`, such as the orchestrator of run <n> with `run`.
pub fn session_of(repo: &Path, n: u64, skill: &str, name: &str, alive: bool) -> Child {
    let prompt = format!("/s10x:{skill} {n}");
    // `; true` stops bash as /bin/sh from exec'ing sleep, which would drop `claude <prompt>` from the args.
    let script = if alive { "sleep 30; true" } else { "true" };
    let mut c = Command::new("sh")
        .args(["-c", script, "claude", &prompt])
        .spawn()
        .unwrap();
    if !alive {
        c.wait().unwrap();
    }
    let dir = repo.join(".worktrees/s10x");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{n}.session"));
    let old = fs::read_to_string(&file).unwrap_or_default();
    fs::write(file, format!("{old}{} {name}\n", c.id())).unwrap();
    c
}
