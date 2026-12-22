//! `s10x _guard`: the plugin's PreToolUse hook on Bash. In a repo `s10x init` ran in, it scans what a `git push` or a `gh`
//! command would send with gitleaks and blocks the command on a finding, so a skipped scan step posts nothing either.
//! `hooks/guard.sh` runs it, and blocks the command when it fails.
//! `s10x _pre-push`: the git pre-push hook that `s10x init` writes. It scans the commits of a push that a script runs too.
use crate::{git, init_record, main_dir, R};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

/// The most megabytes of a file the scan reads into memory; a command that names a larger file is blocked.
const MAX_MB: u64 = 10;
/// The commits that no remote has yet, of any branch or a detached HEAD.
const UNPUSHED: &str = "HEAD --branches --tags --not --remotes";

pub fn guard() -> R<()> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    let v: Value =
        serde_json::from_str(&input).map_err(|e| format!("cannot parse the hook's input: {e}"))?;
    let command = v["tool_input"]["command"]
        .as_str()
        .ok_or("cannot parse the hook's input: it has no command")?;
    let globs = words(command);
    let words: Vec<String> = globs.iter().map(|(w, _)| w.clone()).collect();
    let dirs = dirs(Path::new(v["cwd"].as_str().unwrap_or(".")), &words);
    let named = |name: &str| {
        let suffix = format!("/{name}");
        words.iter().any(|w| w == name || w.ends_with(&suffix))
    };
    // Any command with git and push may push, whatever options or path spell it.
    let pushes = named("git") && words.iter().any(|w| w == "push");
    let posts = named("gh");
    if !pushes && !posts {
        return Ok(());
    }
    // One directory for each s10x repo the command can reach, keyed by its main working tree.
    let mut repos: Vec<(PathBuf, &PathBuf)> = Vec::new();
    for d in &dirs {
        match main_dir(d) {
            Ok(m)
                if init_record(&m).is_ok_and(|r| r.exists())
                    && !repos.iter().any(|(r, _)| *r == m) =>
            {
                repos.push((m, d))
            }
            _ => {}
        }
    }
    let Some((_, dir)) = repos.first() else {
        return Ok(());
    };
    let mut problems = Vec::new();
    // A push can send any branch or a detached HEAD, so every such commit no remote has yet is scanned.
    if pushes {
        for (_, d) in &repos {
            if let Err(e) = scan_commits(d, UNPUSHED) {
                problems.push(format!("{LEAK} the commits no remote has: {e}"));
            }
        }
    }
    if posts {
        let mut text = command.as_bytes().to_vec();
        for f in dirs.iter().flat_map(|d| files(d, &globs)) {
            match content(&f) {
                Ok(bytes) => {
                    text.push(b'\n');
                    text.extend(bytes);
                }
                Err(e) => problems.push(format!("cannot scan {}: {e}", f.display())),
            }
        }
        let args = [
            "stdin",
            "--no-banner",
            "--no-color",
            "--redact",
            "--ignore-gitleaks-allow",
            "-v",
        ];
        if let Err(e) = gitleaks(dir, &args, &text) {
            problems.push(format!("{LEAK} the command and the files it names: {e}"));
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    let why = format!(
        "s10x blocked this command: {}. Remove the secret, or fix what stops the scan, then run the command again.",
        problems.join("; ")
    );
    // Claude Code blocks the command on this decision and shows the reason to the agent.
    let decision = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why}});
    println!("{decision}");
    Ok(())
}

const LEAK: &str = "gitleaks found a leak or cannot run in";

/// The bytes of `f` to scan. gitleaks reads no UTF-16, so a file with zero bytes is followed by its text without them.
fn content(f: &Path) -> R<Vec<u8>> {
    let len = fs::metadata(f).map_err(|e| e.to_string())?.len();
    if len > MAX_MB << 20 {
        return Err(format!("it is larger than {MAX_MB} MB"));
    }
    let mut bytes = fs::read(f).map_err(|e| e.to_string())?;
    if bytes.contains(&0) {
        let text: Vec<u8> = bytes.iter().copied().filter(|b| *b != 0).collect();
        bytes.push(b'\n');
        bytes.extend(text);
    }
    Ok(bytes)
}

/// Scans the commits that the `git log` arguments `revs` select.
fn scan_commits(dir: &Path, revs: &str) -> R<()> {
    let args = [
        "git",
        "--no-banner",
        "--no-color",
        "--redact",
        "-v",
        &format!("--log-opts={revs}"),
    ];
    gitleaks(dir, &args, b"")
}

/// Runs as git's pre-push hook: standard input has one line for each ref, `<local ref> <local id> <remote ref> <remote id>`.
/// A shared hook that keeps those lines for other tools passes none, and every commit no remote has is scanned.
pub fn pre_push() -> R<()> {
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;
    if !init_record(&dir)?.exists() {
        return Ok(());
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    let mut ids = Vec::new();
    for line in input.lines() {
        // Counted from the end, because only the local ref can hold a blank, as in `HEAD^{/some text}`.
        let id = line
            .rsplit(' ')
            .nth(2)
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(format!("cannot read what git pushes: {line}"))?;
        // An id of zeros deletes the remote ref.
        if id.bytes().any(|b| b != b'0') {
            ids.push(id);
        }
    }
    let revs = match (input.is_empty(), ids.is_empty()) {
        (true, _) => UNPUSHED.to_string(),
        (_, true) => return Ok(()),
        _ => format!("{} --not --remotes", ids.join(" ")),
    };
    scan_commits(&dir, &revs).map_err(|e| format!("{LEAK} the commits to push: {e}"))
}

/// The git pre-push hook that `s10x init` writes.
pub const PRE_PUSH: &str = include_str!("pre-push.sh");
/// What the name of a pre-push hook that was there before gets at its end; `pre-push.sh` runs that hook after the scan.
pub const PREVIOUS: &str = ".s10x-previous";

/// The state of the git pre-push hook in a clone.
pub enum PrePush {
    /// It runs `s10x _pre-push`.
    Installed,
    /// `s10x init` writes it to this path, and keeps the hook that is there.
    Missing(PathBuf),
    /// Only the user can add the scan; holds why and the fix.
    Manual(String, String),
}

/// Reads which pre-push hook git runs in the clone of `main`.
// shortcut: it looks for the command in the hook file and, for a tool such as husky that generates the hook file, in the
// file of the same name one directory up; a hook that runs s10x through another file still shows as missing.
pub fn pre_push_hook(main: &Path) -> R<PrePush> {
    let path = PathBuf::from(git(
        main,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "hooks/pre-push",
        ],
    )?);
    let scans = |p: &Path| {
        fs::read(p).is_ok_and(|t| String::from_utf8_lossy(&t).contains("s10x _pre-push"))
    };
    // git skips a hook that is not executable.
    let runs = fs::metadata(&path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    let shared = git(main, &["config", "--get", "core.hooksPath"]).is_ok();
    let source = path
        .parent()
        .and_then(Path::parent)
        .map(|d| d.join("pre-push"));
    if runs && (scans(&path) || shared && source.is_some_and(|s| scans(&s))) {
        return Ok(PrePush::Installed);
    }
    let why = if shared {
        "core.hooksPath is set, so s10x init writes no hook"
    } else if fs::symlink_metadata(previous(&path)).is_ok() {
        "another tool replaced the hook that s10x init wrote"
    } else {
        return Ok(PrePush::Missing(path));
    };
    // The line lets a push through on a machine without s10x, because others can share the hook.
    Ok(PrePush::Manual(
        why.into(),
        "add this line at the top of your own pre-push: if command -v s10x >/dev/null; then s10x _pre-push </dev/null || exit 1; fi".into(),
    ))
}

/// Where `s10x init` keeps the hook that was at `path`.
pub fn previous(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(PREVIOUS);
    p.into()
}

/// Writes the pre-push hook to `path`; a hook that is there gets the name that `PRE_PUSH` runs.
pub fn write_pre_push(path: &Path) -> R<()> {
    let err = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    if fs::symlink_metadata(path).is_ok() {
        fs::rename(path, previous(path)).map_err(err)?;
    }
    crate::write_file(path, PRE_PUSH)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(err)
}

/// Runs gitleaks with `input` on stdin; the error holds its redacted report.
fn gitleaks(dir: &Path, args: &[&str], input: &[u8]) -> R<()> {
    let o = crate::issue_ops::piped(dir, "gitleaks", args, input)?;
    if o.status.success() {
        return Ok(());
    }
    Err(format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    ))
}

/// The words of a shell command, split at blanks and shell operators, without quotes, each with whether it holds a
/// glob character outside quotes. The shell expands a glob only there. Inside double quotes, `$(` and a backquote
/// start unquoted text, and the text of a here-document counts as quoted.
// shortcut: no full shell parsing. A quoted operator splits a word, which only adds words to check. A `$(...)` in an
// unquoted here-document is not followed, and a `<<` inside `$((...))` reads as a here-document; parse the shell when
// such commands matter.
fn words(command: &str) -> Vec<(String, bool)> {
    let cs: Vec<char> = command.chars().chain([' ']).collect();
    let mut out = Vec::new();
    let push = |out: &mut Vec<(String, bool)>, word: &str, glob: bool| {
        let w = word.trim_matches('$');
        if !w.is_empty() {
            out.push((w.to_string(), glob));
        }
    };
    let (mut word, mut glob, mut quote) = (String::new(), false, None);
    // The quote that a `$(` or a backquote inside double quotes left, with the character that restores it.
    let mut outer: Vec<(Option<char>, char)> = Vec::new();
    // The delimiters of the here-documents whose text starts at the next line.
    let mut docs: Vec<String> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        i += 1;
        if c == '\\' && quote != Some('\'') {
            word.extend(cs.get(i));
            i += 1;
            continue;
        }
        if quote.is_none() && (c == '\'' || c == '"') {
            quote = Some(c);
            continue;
        }
        if quote == Some(c) {
            quote = None;
            continue;
        }
        if !c.is_whitespace() && !"|;&()<>`".contains(c) {
            glob |= quote.is_none() && "*?[".contains(c);
            word.push(c);
            continue;
        }
        push(&mut out, &word, glob);
        word.clear();
        glob = false;
        if quote == Some('"') && (c == '`' || (c == '(' && cs[..i - 1].ends_with(&['$']))) {
            outer.push((quote.take(), if c == '(' { ')' } else { '`' }));
        } else if quote.is_none() && outer.last().is_some_and(|o| o.1 == c) {
            quote = outer.pop().and_then(|o| o.0);
        } else if quote.is_none()
            && c == '<'
            && cs.get(i) == Some(&'<')
            && cs.get(i + 1) != Some(&'<')
        {
            i += 1;
            while cs
                .get(i)
                .is_some_and(|c| *c == '-' || *c == ' ' || *c == '\t')
            {
                i += 1;
            }
            let mut d = String::new();
            while let Some(&c) = cs
                .get(i)
                .filter(|c| !c.is_whitespace() && !"|;&()<>`".contains(**c))
            {
                if !"'\"\\".contains(c) {
                    d.push(c);
                }
                i += 1;
            }
            docs.push(d);
        } else if quote.is_none() && c == '\n' {
            for d in docs.drain(..) {
                while i < cs.len() {
                    let end = cs[i..]
                        .iter()
                        .position(|c| *c == '\n')
                        .map_or(cs.len(), |p| i + p);
                    let line: String = cs[i..end].iter().collect();
                    i = end + 1;
                    if line.trim_start_matches('\t') == d {
                        break;
                    }
                    for w in line.split(|c: char| c.is_whitespace() || "|;&()<>`".contains(c)) {
                        push(&mut out, w, false);
                    }
                }
            }
        }
    }
    out
}

/// The working directory `cwd`, then each directory that a `cd`, `pushd` or `git -C` in the words changes to, in order.
/// A `git -C` directory holds for that one command, so the next `cd` resolves from the directory before it.
// shortcut: each `cd` resolves from the one before it, whatever the operators between them; a wrong guess only adds a directory to check.
fn dirs(cwd: &Path, words: &[String]) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut out = vec![cwd.to_path_buf()];
    let mut here = cwd.to_path_buf();
    for (i, w) in words.iter().enumerate() {
        if !["cd", "pushd", "-C"].contains(&w.as_str()) {
            continue;
        }
        let target = words[i + 1..].iter().find(|a| !a.starts_with('-'));
        let next = match target.map(String::as_str) {
            None | Some("~") => home.clone(),
            Some(t) => match t.strip_prefix("~/") {
                Some(rest) => home.join(rest),
                None => here.join(t),
            },
        };
        if w != "-C" {
            here = next.clone();
        }
        out.push(next);
    }
    out
}

/// The regular files under `dir` that the words name, also as the value of `--flag=file`, `field=@file` or `@file`,
/// and the files that a glob outside quotes matches.
fn files(dir: &Path, words: &[(String, bool)]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = words
        .iter()
        .flat_map(|(w, glob)| {
            [w.as_str(), w.rsplit(['=', '@']).next().unwrap_or_default()]
                .into_iter()
                .flat_map(move |f| expand(dir, f, *glob))
        })
        .filter(|f| fs::metadata(f).is_ok_and(|m| m.is_file()))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The paths a word names under `dir`: the word itself, or, when `glob` is set, the files its glob matches.
// shortcut: only the last path component may hold a glob, which covers the files the skills post.
fn expand(dir: &Path, word: &str, glob: bool) -> Vec<PathBuf> {
    let path = dir.join(word);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if !glob || !name.contains(['*', '?', '[']) {
        return vec![path];
    }
    let parent = path.parent().unwrap_or(dir);
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (name.starts_with('.') || !n.starts_with('.')) && matches(name.as_bytes(), n.as_bytes())
        })
        .map(|e| e.path())
        .collect()
}

/// Whether `name` matches the shell pattern `pat`, with `*`, `?` and `[...]` (`!` or `^` negates a class).
/// On a mismatch it retries from the last `*` only, so it takes at most the product of the two lengths.
fn matches(pat: &[u8], name: &[u8]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut star = None;
    while n < name.len() {
        if pat.get(p) == Some(&b'*') {
            p += 1;
            star = Some((p, n));
        } else if let Some(len) = one(&pat[p..], name[n]) {
            p += len;
            n += 1;
        } else if let Some((sp, sn)) = star {
            p = sp;
            n = sn + 1;
            star = Some((sp, n));
        } else {
            return false;
        }
    }
    pat[p..].iter().all(|&c| c == b'*')
}

/// The length of the pattern item at the start of `pat` when it matches the character `c`.
fn one(pat: &[u8], c: u8) -> Option<usize> {
    let (&first, rest) = pat.split_first()?;
    let end = rest.iter().skip(1).position(|&x| x == b']').map(|e| e + 1);
    let hit = match (first, end) {
        (b'?', _) => true,
        (b'[', Some(end)) => {
            let (negate, class) = match rest[0] {
                b'!' | b'^' => (true, &rest[1..end]),
                _ => (false, &rest[..end]),
            };
            let mut hit = false;
            let mut i = 0;
            while i < class.len() {
                if i + 2 < class.len() && class[i + 1] == b'-' {
                    hit |= class[i] <= c && c <= class[i + 2];
                    i += 3;
                } else {
                    hit |= class[i] == c;
                    i += 1;
                }
            }
            return (hit != negate).then_some(end + 2);
        }
        _ => first == c,
    };
    hit.then_some(1)
}

#[cfg(test)]
mod tests {
    use super::{dirs, files, matches, words};
    use std::path::Path;

    #[test]
    fn finds_the_files_a_command_names() {
        let dir = std::env::temp_dir().join(format!("s10x-guard-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("d")).unwrap();
        for f in ["d/title.txt", "d/body.md", "d/status.md"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let c = r#"gh pr create --title "$(cat d/title.txt)" --body-file=d/body.md && gh api -F body=@d/status.md missing.md"#;
        assert_eq!(
            files(&dir, &words(c)),
            ["d/body.md", "d/status.md", "d/title.txt"].map(|f| dir.join(f))
        );
        assert_eq!(
            files(
                &dir,
                &words("gh api -F body=@d/s*.md --body-file d/[a-c]o?y.md --body 'd/t*'")
            ),
            ["d/body.md", "d/status.md"].map(|f| dir.join(f))
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn follows_each_cd_in_the_command() {
        let w: Vec<String> = words("cd a && gh x; pushd -q /b && cd ../c; git -C d push; cd e")
            .into_iter()
            .map(|(w, _)| w)
            .collect();
        assert_eq!(
            dirs(Path::new("/w"), &w),
            ["/w", "/w/a", "/b", "/b/../c", "/b/../c/d", "/b/../c/e"].map(std::path::PathBuf::from)
        );
    }

    #[test]
    fn matches_shell_patterns() {
        for (p, n, ok) in [
            ("to?.md", "to1.md", true),
            ("t*.md", "to1.md", true),
            ("to[0-9].md", "to1.md", true),
            ("to[!0-9].md", "to1.md", false),
            ("*.txt", "to1.md", false),
            ("[", "[", true),
            ("a*b*c", "aXbYc", true),
            ("*.md", "", false),
        ] {
            assert_eq!(matches(p.as_bytes(), n.as_bytes()), ok, "{p} {n}");
        }
        // Many stars against a long name that does not match take linear time, not exponential.
        let start = std::time::Instant::now();
        assert!(!matches(b"a***********************b", &[b'a'; 60]));
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
    }
}
