//! `s10x _guard`: the plugin's PreToolUse hook on Bash. In a repo `s10x init` ran in, it scans what a `git push` or a `gh`
//! command would send with gitleaks and blocks the command on a finding, so a skipped scan step posts nothing either.
//! `hooks/guard.sh` runs it, and blocks the command when it fails.
//! `s10x _pre-push`: the git pre-push hook that `s10x init` writes. It scans the commits of a push that a script runs too.
use crate::{git, init_record, main_dir, R};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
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
    let parsed = resolve(with_inner_commands(words(command)));
    let words: Vec<String> = parsed.iter().map(|w| w.text.clone()).collect();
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
        for w in unknown_files(&parsed) {
            problems.push(format!(
                "cannot tell which file {w} names, so write its path without a variable"
            ));
        }
        let mut text = command.as_bytes().to_vec();
        for f in dirs.iter().flat_map(|d| files(d, &parsed)) {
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

/// The `git log` options that keep the user's git config from hiding text: gitleaks cannot read a coloured diff, and a
/// text conversion changes what it reads.
const DIFF: &str = "--text --no-color --no-ext-diff --no-textconv";

/// Scans the commits that the `git log` arguments `revs` select: with gitleaks, which reads the diffs of files, then the
/// text it leaves out.
fn scan_commits(dir: &Path, revs: &str) -> R<()> {
    let args = [
        "git",
        "--no-banner",
        "--no-color",
        "--redact",
        "-v",
        &format!("--log-opts={DIFF} {revs}"),
    ];
    gitleaks(dir, &args, b"")?;
    let args = ["stdin", "--no-banner", "--no-color", "--redact", "-v"];
    gitleaks(dir, &args, &left_out(dir, revs)?)
}

/// The text of the commits that `gitleaks git` does not read: the messages, the lines that a merge commit adds to every
/// parent, and the added lines in UTF-16, without their zero bytes.
fn left_out(dir: &Path, revs: &str) -> R<Vec<u8>> {
    let mut child = Command::new("git")
        // Each line of a message starts with a blank, so none reads as the start of a diff.
        .args(["log", "-p", "--cc", "-U0", "--format=%x01%n%w(0,1,1)%B"])
        .args(DIFF.split(' ').chain(revs.split(' ')))
        .current_dir(dir)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let mut lines = BufReader::new(child.stdout.take().unwrap());
    let (mut out, mut line) = (Vec::new(), Vec::new());
    // What the current line is part of: a message, the diff of a merge commit, or another diff.
    let (mut message, mut merge) = (false, false);
    while lines
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?
        > 0
    {
        if line == b"\x01\n" {
            message = true;
        } else if line.starts_with(b"diff --") {
            message = false;
            merge = !line.starts_with(b"diff --git ");
        } else if message || merge && line.starts_with(b"++") {
            out.extend(&line);
        } else if line.starts_with(b"+") && has_utf16_ascii(&line) {
            out.extend(line.iter().filter(|b| **b != 0));
        }
        line.clear();
    }
    match child.wait() {
        Ok(status) if status.success() => Ok(out),
        _ => Err("git log failed".into()),
    }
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

/// Whether `line` holds at least 8 ASCII characters in a row in UTF-16, as every token does.
fn has_utf16_ascii(line: &[u8]) -> bool {
    line.windows(16).any(|w| {
        let zeros = |from: usize| w.iter().skip(from).step_by(2).all(|b| *b == 0);
        let none = |from: usize| w.iter().skip(from).step_by(2).all(|b| *b != 0);
        zeros(0) && none(1) || none(0) && zeros(1)
    })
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
    // gitleaks also ends with exit code 0 when it logs an error, such as when its `git log` failed and it scanned nothing.
    if o.status.success() && !String::from_utf8_lossy(&o.stderr).contains(" ERR ") {
        return Ok(());
    }
    Err(format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    ))
}

/// A word of a shell command, without quotes.
struct Word {
    text: String,
    /// It holds a glob character or a brace outside quotes, the only place where the shell expands one.
    glob: bool,
    /// The shell expands a `$` in it.
    var: bool,
    /// It is only a part of a quoted text, or it is text of a here-document.
    part: bool,
}

const OPERATORS: &str = "|;&()<>`";

/// The words of a shell command, and each operator outside quotes; a line break is a `;`. A quoted text with blanks or
/// operators is one word, followed by its parts, because the text can be a command, as in `sh -c '...'`. Inside double
/// quotes, `$(` and a backquote start unquoted text. A word with such a substitution ends in `$` where that starts.
// shortcut: no full shell parsing. A `$(...)` in an unquoted here-document is not followed, and a `<<` inside
// `$((...))` reads as a here-document; parse the shell when such commands matter.
fn words(command: &str) -> Vec<Word> {
    let cs: Vec<char> = command.chars().chain([' ']).collect();
    let mut out = Vec::new();
    let push = |out: &mut Vec<Word>, text: &str, glob: bool, var: bool, part: bool| {
        if !text.is_empty() {
            out.push(Word {
                text: text.into(),
                glob,
                var,
                part,
            });
        }
    };
    let (mut word, mut glob, mut var, mut quote) = (String::new(), false, false, None);
    // The quoted text so far, up to its last blank or operator, and the place of its first part in `out`.
    let (mut whole, mut start) = (String::new(), 0);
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
            // `$'` and `$"` start a quoted text too.
            if word.ends_with('$') {
                word.pop();
            }
            quote = Some(c);
            continue;
        }
        if quote == Some(c) {
            quote = None;
            continue;
        }
        if !c.is_whitespace() && !OPERATORS.contains(c) {
            glob |= quote.is_none() && "*?[{".contains(c);
            var |= c == '$' && quote != Some('\'');
            word.push(c);
            continue;
        }
        let substitution =
            quote == Some('"') && (c == '`' || (c == '(' && cs[..i - 1].ends_with(&['$'])));
        if substitution && c == '`' {
            word.push('$');
            var = true;
        }
        if whole.is_empty() {
            start = out.len();
        }
        let quoted = quote.is_some() && !substitution;
        push(&mut out, &word, glob, var, quoted || !whole.is_empty());
        whole += &word;
        word.clear();
        if quoted {
            whole.push(c);
            continue;
        }
        if out.get(start).is_some_and(|w| w.part) {
            let text = std::mem::take(&mut whole);
            let part = false;
            out.insert(
                start,
                Word {
                    text,
                    glob,
                    var,
                    part,
                },
            );
        }
        whole.clear();
        (glob, var) = (false, false);
        if c == '\n' || OPERATORS.contains(c) {
            let c = if c == '\n' { ';' } else { c };
            push(&mut out, &c.to_string(), false, false, false);
        }
        if substitution {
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
                .filter(|c| !c.is_whitespace() && !OPERATORS.contains(**c))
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
                    for w in line.split(|c: char| c.is_whitespace() || OPERATORS.contains(c)) {
                        push(&mut out, w, false, false, true);
                    }
                }
            }
        }
    }
    out
}

/// The words, and after each quoted text that a shell runs, as in `sh -c '...'` or `eval '...'`, the words of that command.
fn with_inner_commands(list: Vec<Word>) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut runs = false;
    for w in list {
        let inner = (runs && !w.part && w.text.contains(char::is_whitespace))
            .then(|| with_inner_commands(words(&format!(";{};", w.text))));
        if !w.part {
            runs = w.text == "eval" || w.text.starts_with('-') && w.text.ends_with('c');
        }
        out.push(w);
        out.extend(inner.into_iter().flatten());
    }
    out
}

/// The words with a leading `~`, and each variable that the command or the environment sets, replaced by its value.
/// `$PWD` becomes `.`, because each file is looked up from every directory the command changes to.
fn resolve(mut words: Vec<Word>) -> Vec<Word> {
    let mut set: HashMap<String, String> = HashMap::new();
    let name = |s: &str| {
        let end = s
            .find(|c: char| c != '_' && !c.is_ascii_alphanumeric())
            .unwrap_or(s.len());
        s[..end].to_string()
    };
    for w in &mut words {
        if w.text == "~" || w.text.starts_with("~/") {
            w.text.replace_range(..1, "$HOME");
        }
        let mut out = String::new();
        let mut rest = w.text.as_str();
        while let Some(at) = rest.find('$') {
            out += &rest[..at];
            let tail = &rest[at + 1..];
            let brace = tail.starts_with('{');
            let n = name(&tail[usize::from(brace)..]);
            let end = n.len() + usize::from(brace);
            let whole = !brace || tail[end..].starts_with('}');
            let value = match set.get(&n) {
                _ if n.is_empty() || !whole => None,
                Some(v) => Some(v.clone()),
                None if n == "PWD" => Some(".".into()),
                None => std::env::var(&n).ok(),
            };
            match value.filter(|v| !v.is_empty()) {
                Some(v) => {
                    out += &v;
                    rest = &tail[end + usize::from(brace)..];
                }
                None => {
                    out.push('$');
                    rest = tail;
                }
            }
        }
        w.text = out + rest;
        if let Some((n, v)) = w.text.split_once('=') {
            if !w.part && !n.is_empty() && name(n) == n {
                // A value the command computes is empty here, so the variable stays unresolved.
                let v = if v.contains('$') { "" } else { v };
                set.insert(n.into(), v.into());
            }
        }
    }
    words
}

/// The words in the place of a file whose name holds a variable or a `{1..3}` that the scan does not follow.
// shortcut: it knows the options and commands below; add the others that send a file when such commands matter.
fn unknown_files(words: &[Word]) -> Vec<&str> {
    let mut before = ";";
    // What the current command is: `cat` or alike, `grep`, whose `-F` takes no file, or one that uploads the files it
    // names, with how many names come before the first file.
    let (mut reads, mut greps, mut uploads) = (false, false, None);
    let mut out = Vec::new();
    for w in words.iter().filter(|w| !w.part) {
        let t = w.text.as_str();
        if ["|", ";", "&", "(", ")", "`"].contains(&t) {
            (reads, greps) = (false, false);
            if ["|", ";", "&"].contains(&t) {
                uploads = None;
            }
            before = t;
            continue;
        }
        if ["|", ";", "&", "(", "`"].contains(&before) {
            reads = ["cat", "head", "tail"].contains(&t);
            greps = t == "grep";
        }
        // The value of an option is no file, except for the options below.
        let named = !t.starts_with('-')
            && before != ">"
            && (!before.starts_with('-')
                || before.contains('=')
                || before[1..].bytes().all(|b| b.is_ascii_digit())
                || [
                    "--",
                    "--public",
                    "-p",
                    "--draft",
                    "--prerelease",
                    "--latest",
                    "--clobber",
                ]
                .contains(&before));
        let (flag, arg) = match t.strip_prefix("-F") {
            Some(arg) if !arg.is_empty() => ("-F", arg),
            _ => (before, t),
        };
        let (option, value) = arg.split_once('=').unwrap_or((flag, arg));
        let mut file = ["--body-file", "--notes-file", "--input", "--add", "<"].contains(&option)
            || option == "-F" && !greps
            || ["-F", "--field"].contains(&flag) && value.starts_with('@')
            || reads && named;
        match &mut uploads {
            Some(0) => file |= named,
            Some(skip) if named => *skip -= 1,
            _ => {}
        }
        match (before, t) {
            ("gist", "create") => uploads = Some(0),
            ("release", "create" | "upload") => uploads = Some(1),
            _ => {}
        }
        let range = w.glob && value.contains('{') && value.contains("..");
        if file && (w.var && value.contains('$') || range) {
            out.push(t);
        }
        before = t;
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
            None | Some("~" | "|" | ";" | "&" | "(" | ")" | "<" | ">" | "`") => home.clone(),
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
fn files(dir: &Path, words: &[Word]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = words
        .iter()
        .flat_map(|w| {
            let texts = if w.glob {
                braces(&w.text)
            } else {
                vec![w.text.clone()]
            };
            texts.into_iter().flat_map(|t| {
                let value = t.rsplit(['=', '@']).next().unwrap_or_default();
                [expand(dir, &t, w.glob), expand(dir, value, w.glob)].concat()
            })
        })
        .filter(|f| fs::metadata(f).is_ok_and(|m| m.is_file()))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The words that the braces in `word` stand for, as `{a,b}.md` stands for `a.md` and `b.md`.
// shortcut: no nested braces; add them when such commands matter.
fn braces(word: &str) -> Vec<String> {
    let parts = word.split_once('{').and_then(|(head, rest)| {
        let (list, tail) = rest.split_once('}')?;
        Some((head, list, tail))
    });
    let Some((head, list, tail)) = parts else {
        return vec![word.into()];
    };
    let tails = braces(tail);
    let list: Vec<String> = match list.contains(',') {
        true => list.split(',').map(String::from).collect(),
        false => vec![format!("{{{list}}}")],
    };
    list.iter()
        .flat_map(|item| tails.iter().map(move |t| format!("{head}{item}{t}")))
        .collect()
}

/// The paths a word names under `dir`: the word itself, or, when `glob` is set, the files its glob matches.
fn expand(dir: &Path, word: &str, glob: bool) -> Vec<PathBuf> {
    if !glob {
        return vec![dir.join(word)];
    }
    let root = if word.starts_with('/') {
        Path::new("/")
    } else {
        dir
    };
    let mut paths = vec![root.to_path_buf()];
    for part in word.split('/').filter(|p| !p.is_empty()) {
        if !part.contains(['*', '?', '[']) {
            paths.iter_mut().for_each(|p| p.push(part));
            continue;
        }
        let entries = paths.iter().filter_map(|p| fs::read_dir(p).ok()).flatten();
        paths = entries
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                (part.starts_with('.') || !n.starts_with('.'))
                    && matches(part.as_bytes(), n.as_bytes())
            })
            .map(|e| e.path())
            .collect();
    }
    paths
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
            .map(|w| w.text)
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
