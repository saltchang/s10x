//! `s10x _guard`: the plugin's PreToolUse hook on Bash. In a repo `s10x init` ran in, it scans what a `git push` or a `gh`
//! command would send with gitleaks and blocks the command on a finding, so a skipped scan step posts nothing either.
//! `hooks/guard.sh` runs it, and blocks the command when it fails.
//! `s10x _pre-push`: the git pre-push hook that `s10x init` writes. It scans the commits of a push that a script runs too.
use crate::{
    repo::{init_record, main_dir},
    util::{git, R},
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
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
    let (parsed, whole) = parse(command);
    let words: Vec<String> = parsed.iter().map(|w| w.text.clone()).collect();
    let cwd = Path::new(v["cwd"].as_str().unwrap_or("."));
    let reached = reached(cwd, &parsed);
    // A quoted text can also be a command for a program that the scan does not know, so its `cd` counts too.
    let mut dirs = dirs(cwd, &words);
    dirs.extend(reached.iter().cloned());
    let mut seen = HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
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
        if !whole {
            problems.push(
                "cannot read the command, because a quote, a bracket or a here-document in it has no end".into(),
            );
        }
        let (mut found, unknown, reach) = sent_files(&reached, &parsed);
        for w in unknown {
            problems.push(format!(
                "cannot tell which file {w} is, so write the file in an earlier command and give its full path without a variable"
            ));
        }
        let mut text = command.as_bytes().to_vec();
        found.extend(dirs.iter().flat_map(|d| files(d, reach.iter().copied())));
        let sent: HashSet<PathBuf> = found.iter().cloned().collect();
        found.extend(dirs.iter().flat_map(|d| files(d, &parsed)));
        found.sort();
        found.dedup();
        for f in found {
            match content(&f) {
                Ok(bytes) => {
                    text.push(b'\n');
                    text.extend(bytes);
                }
                // As in `./app --version; gh pr list`, where `gh` does not get the file.
                Err(_) if !sent.contains(&f) => {}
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
/// text conversion changes what it reads. `--root` shows the first commit of a repo.
const DIFF: &str = "--root --text --no-color --no-ext-diff --no-textconv";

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
    crate::util::write_file(path, PRE_PUSH)?;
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
    /// It continues the word before a `$(...)`, as `/a.md` does in `$(pwd)/a.md`.
    joined: bool,
}

const OPERATORS: &str = "|;&()<>`";

/// The words of a command and of the commands inside it, with their variables, and whether it could read the command.
fn parse(command: &str) -> (Vec<Word>, bool) {
    let mut whole = true;
    let list = words(command, &mut whole);
    let list = with_inner_commands(list, &mut whole);
    (resolve(list), whole)
}

/// The words of a shell command, and each operator outside quotes; a line break is a `;`, and backquotes are a `(` and a
/// `)`. A quoted text with blanks or operators is one word, followed by its parts, because the text can be a command, as
/// in `sh -c '...'`. Inside double quotes, `$(` and a backquote start unquoted text. A word with such a substitution ends
/// in `$` where that starts. Sets `whole` to false when a quote, a bracket or a here-document has no end, because the
/// words are then a wrong reading.
// shortcut: no full shell parsing; add the syntax that a real command needs.
fn words(command: &str, whole: &mut bool) -> Vec<Word> {
    let cs: Vec<char> = command.chars().chain([' ']).collect();
    let mut out: Vec<Word> = Vec::new();
    let word_of = |text: &str, glob, var, part, joined| Word {
        text: text.into(),
        glob,
        var,
        part,
        joined,
    };
    let (mut word, mut glob, mut var, mut joined) = (String::new(), false, false, false);
    // The open quote, and whether it is a `$'`, in which a backslash escapes.
    let (mut quote, mut ansi) = (None, false);
    // The quoted text so far, up to its last blank or operator, and the place of its first part in `out`.
    let (mut text, mut start) = (String::new(), 0);
    // For each open bracket or backquote, the quote around it, the character that ends it, and whether it is in `((...))`,
    // where a `<` compares or shifts.
    let mut outer: Vec<(Option<char>, char, bool)> = Vec::new();
    // The delimiters of the here-documents whose text starts at the next line, whether the shell expands the text,
    // and the place of the `<<` in `out`.
    let mut docs: Vec<(String, bool, usize)> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        i += 1;
        if c == '\\' && (quote != Some('\'') || ansi) {
            word.extend(cs.get(i).filter(|c| **c != '\n'));
            i += 1;
            continue;
        }
        if quote.is_none() && (c == '\'' || c == '"') {
            // `$'` and `$"` start a quoted text too.
            let dollar = word.ends_with('$');
            if dollar {
                word.pop();
            }
            ansi = dollar && c == '\'';
            quote = Some(c);
            continue;
        }
        if quote == Some(c) {
            quote = None;
            continue;
        }
        let blank = |c: char| c.is_whitespace() || OPERATORS.contains(c);
        if c == '#' && quote.is_none() && (i == 1 || blank(cs[i - 2])) {
            while cs.get(i).is_some_and(|c| *c != '\n') {
                i += 1;
            }
            continue;
        }
        if !blank(c) {
            glob |= quote.is_none() && "*?[{".contains(c);
            var |= c == '$' && quote != Some('\'');
            word.push(c);
            continue;
        }
        let closes = quote.is_none() && outer.last().is_some_and(|o| o.1 == c);
        let opens = match c {
            '`' => quote != Some('\'') && !closes,
            '(' => quote.is_none() || quote == Some('"') && word.ends_with('$'),
            _ => false,
        };
        if opens && c == '`' {
            word.push('$');
            var = true;
        }
        let quoted = quote.is_some() && !opens;
        if text.is_empty() {
            start = out.len();
        }
        if !word.is_empty() {
            out.push(word_of(
                &word,
                glob,
                var,
                quoted || !text.is_empty(),
                joined,
            ));
        }
        text += &word;
        word.clear();
        if quoted {
            text.push(c);
            continue;
        }
        if out.get(start).is_none_or(|w| w.part) && !text.is_empty() {
            out.insert(start, word_of(&text, glob, var, false, joined));
        }
        text.clear();
        (glob, var, joined) = (false, false, closes);
        let math = outer.last().is_some_and(|o| o.2);
        if c.is_whitespace() && c != '\n' || math && "<>".contains(c) {
            continue;
        }
        let next = |n: usize| cs.get(i + n) == Some(&'<');
        let operator = match c {
            '\n' => ";".into(),
            '`' if opens => "(".into(),
            '`' => ")".into(),
            '<' if next(0) && next(1) => "<<<".into(),
            '<' if next(0) => "<<".into(),
            _ => c.to_string(),
        };
        i += operator.len() - 1;
        // `>|` is a `>` that also replaces a file.
        i += usize::from(c == '>' && cs.get(i) == Some(&'|'));
        out.push(word_of(&operator, false, false, false, false));
        if opens {
            let before = i.checked_sub(2).map(|at| cs[at]);
            let math = c == '(' && (before == Some('(') || math && before != Some('$'));
            outer.push((quote.take(), if c == '(' { ')' } else { '`' }, math));
        } else if closes {
            quote = outer.pop().and_then(|o| o.0);
        } else if operator == "<<" {
            while cs.get(i).is_some_and(|c| "- \t".contains(*c)) {
                i += 1;
            }
            let raw: String = cs[i..].iter().take_while(|c| !blank(**c)).collect();
            i += raw.chars().count();
            let name = raw.replace(['\'', '"', '\\'], "");
            docs.push((name.clone(), name == raw, out.len() - 1));
        } else if c == '\n' {
            for (name, expands, at) in docs.drain(..) {
                let runs = shell_gets(&out, at);
                let mut body = String::new();
                let mut ended = false;
                while i < cs.len() && !ended {
                    let line: String = cs[i..].iter().take_while(|c| **c != '\n').collect();
                    i += line.chars().count() + 1;
                    ended = line.trim_start_matches('\t').trim_end() == name;
                    if !ended {
                        body += &line;
                        body.push('\n');
                    }
                }
                *whole &= ended;
                if runs {
                    out.extend(words(&format!("\n{body}"), whole));
                } else if expands && (body.contains("$(") || body.contains('`')) {
                    // The shell expands the text as it does one in double quotes.
                    out.extend(words(&format!("\"{}\";", body.replace('"', "")), whole));
                } else {
                    let parts = body.split(blank).filter(|w| !w.is_empty());
                    out.extend(parts.map(|w| word_of(w, false, false, true, false)));
                }
            }
        }
    }
    *whole &= quote.is_none() && outer.is_empty() && docs.is_empty();
    out
}

/// The words, and after the words of an `eval` or of a shell with `-c`, the words of the command that it runs.
fn with_inner_commands(list: Vec<Word>, whole: &mut bool) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    // Whether the current command is a shell, and the text it runs, once an `eval` or a `-c` came.
    let (mut shell, mut posts, mut runs): (bool, bool, Option<String>) = (false, false, None);
    let mut after_shell = false;
    for w in list {
        let t = w.text.as_str();
        if separates(t) {
            (shell, posts) = (false, false);
            if let Some(text) = runs.take().filter(|t| !t.trim().is_empty()) {
                let inner = words(&format!("\n{text}\n"), whole);
                out.extend(with_inner_commands(inner, whole));
            }
        } else if !w.part {
            if let Some(text) = &mut runs {
                *text += &format!(" {t}");
            } else if t == "eval" || shell && (t == "<<<" || is_short(t) && t.contains('c')) {
                runs = Some(String::new());
            }
            // In `gh issue create --label bash`, it is no shell.
            if after_shell && is_script(t) {
                shell = false;
            }
            posts |= t == "gh";
            after_shell = is_shell(t) && !posts;
            shell |= after_shell;
        }
        out.push(w);
    }
    if let Some(text) = runs {
        let inner = words(&format!("\n{text}\n"), whole);
        out.extend(with_inner_commands(inner, whole));
    }
    out
}

/// Whether a shell runs the here-document whose `<<` is at `at`, as in `bash <<EOF` and `cat <<EOF | bash`.
fn shell_gets(words: &[Word], at: usize) -> bool {
    // The `&` of `2>&1` ends no command.
    let ends = |i: &usize| {
        separates(&words[*i].text)
            && !(words[*i].text == "&" && *i > 0 && words[*i - 1].text == ">")
    };
    let mut start = (0..at).rev().find(ends).map_or(0, |i| i + 1);
    loop {
        let end = (start..words.len()).find(ends).unwrap_or(words.len());
        let command: Vec<&str> = words[start..end]
            .iter()
            .filter(|w| !w.part)
            .map(|w| w.text.as_str())
            .collect();
        // In `gh issue create --label bash`, it is no shell. A shell with a script file or a `-c` runs that instead.
        let shell = command.iter().position(|t| is_shell(t));
        if let Some(i) = shell.filter(|i| !command[..*i].contains(&"gh")) {
            let runs_other = command.get(i + 1).is_some_and(|t| is_script(t))
                || command[i..].iter().any(|t| is_short(t) && t.contains('c'))
                    && !command[i + 1..]
                        .iter()
                        .any(|t| t.split([' ', '\n', ';', '|', '&', '(', ')']).any(is_shell));
            if !runs_other {
                return true;
            }
        }
        if words.get(end).is_none_or(|w| w.text != "|") {
            return false;
        }
        // `|&` is a pipe too.
        start = end + 1 + usize::from(words.get(end + 1).is_some_and(|w| w.text == "&"));
    }
}

/// Whether `t` after the name of a shell is a script file. Any other word can be part of a command that runs the shell, as
/// in `su -s /bin/bash deploy -c '...'`.
fn is_script(t: &str) -> bool {
    [".sh", ".bash", ".zsh"].iter().any(|end| t.ends_with(end))
}

/// Whether the operator `t` ends a command.
fn separates(t: &str) -> bool {
    [";", "|", "&", "(", ")"].contains(&t)
}

/// Whether `t` is the name or the path of a shell.
fn is_shell(t: &str) -> bool {
    let base = t.rsplit('/').next().unwrap_or_default();
    ["sh", "bash", "zsh", "dash", "ksh"].contains(&base)
}

/// Whether `t` is one or more short options, as `-c` and `-lc` are.
fn is_short(t: &str) -> bool {
    t.starts_with('-') && !t.starts_with("--") && t.len() > 1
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
    let mut before = String::new();
    // Whether the current command is a `read`, which sets the variables it names, as `for` and `printf -v` do.
    let mut reads = false;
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
        if separates(&w.text) {
            reads = false;
        } else if reads || ["for", "select", "printf -v"].contains(&before.as_str()) {
            set.insert(w.text.clone(), String::new());
        }
        reads |= !w.part && ["read", "mapfile", "readarray"].contains(&w.text.as_str());
        before = match (before.as_str(), w.text.as_str()) {
            ("printf", "-v") => "printf -v".into(),
            (_, text) => text.into(),
        };
        if let Some((n, v)) = w.text.split_once('=') {
            // `N+=b` adds to the value.
            let (n, v) = match n.strip_suffix('+') {
                Some(n) => match set.get(n) {
                    Some(old) if !old.is_empty() && !v.contains('$') => (n, old.clone() + v),
                    _ => (n, "$".into()),
                },
                None => (n, v.to_string()),
            };
            let adds = w.text[n.len()..].starts_with('+');
            if !w.part && !n.is_empty() && name(n) == n {
                // A value the command computes is empty here, so the variable stays unresolved.
                // So does one with two values, because the scan does not know which one holds.
                let other = !adds && set.get(n).is_some_and(|old| *old != v);
                let unknown = v.contains('$') || other;
                set.insert(n.into(), if unknown { String::new() } else { v });
            }
        }
    }
    words
}

/// A command while `unknown_files` reads its words.
#[derive(Default)]
struct Reading<'a> {
    /// Its name and the words that are neither an option nor the value of one.
    args: Vec<&'a str>,
    /// The option whose value is the next word.
    option: Option<String>,
    /// The `<`, `>` or `<<<` before the next word.
    redirect: Option<&'a str>,
}

impl Reading<'_> {
    /// The words after `gh`.
    fn gh(&self) -> Option<&[&str]> {
        let at = self
            .args
            .iter()
            .position(|a| *a == "gh" || a.ends_with("/gh"))?;
        Some(&self.args[at + 1..])
    }

    /// The name of the command.
    fn name(&self) -> &str {
        let before = ["then", "do", "else", "if", "while", "!", "{", "sudo"];
        let name = self.args.iter().find(|a| !before.contains(a));
        name.copied().unwrap_or_default()
    }

    /// Whether the command is one of those that only print the files they name.
    fn reads(&self) -> bool {
        ["cat", "head", "tail"].contains(&self.name())
    }

    /// Whether `t`, which has a variable that the scan does not know, can be a file whose text another command prints.
    fn may_read(&self, t: &str) -> bool {
        match self.name() {
            "" | "cd" | "pushd" | "echo" | "printf" | "basename" | "dirname" | "git" => false,
            // Their first word is no file.
            "sed" | "awk" | "grep" if !t.contains('/') => self.args.len() > 1,
            _ => t.starts_with('$') && t.contains('/'),
        }
    }

    /// Whether the next word that is no option names a file.
    fn next_is_file(&self) -> bool {
        match self.gh() {
            Some(["gist", "create" | "new", ..]) => true,
            Some(["gist", "edit", _, ..] | ["release", "create" | "new" | "upload", _, ..]) => true,
            Some(_) => false,
            None => self.reads(),
        }
    }

    /// Whether the option `flag` takes a value, as far as that tells a file from a value.
    fn takes_value(&self, flag: &str) -> bool {
        let long = [
            "--repo",
            "--hostname",
            "--desc",
            "--filename",
            "--remove",
            "--discussion-category",
            "--notes",
            "--notes-start-tag",
            "--target",
            "--title",
        ];
        let short = match self.gh() {
            Some(["gist", ..]) => "Rdfr",
            Some(["release", ..]) => "Rnt",
            Some(["api", ..]) => "fHpqtX",
            Some(["pr", "merge" | "review", ..]) => "RAbt",
            Some(_) => "RBHLTabflmpqrt",
            None => return self.reads() && ["-n", "-c"].contains(&flag),
        };
        // `-f` is `--fill` here.
        let fill = flag == "-f" && matches!(self.gh(), Some(["pr", ..]));
        long.contains(&flag)
            || flag.len() == 2 && short.contains(&flag[1..]) && !fill
            || self.file_in(flag, "@$").is_some()
    }

    /// The option at the start of `t` that takes a value, or else the last one, and the value when `t` has it, as
    /// `-dFbody.md` has.
    fn option_in<'t>(&self, t: &'t str) -> (String, Option<&'t str>) {
        if !is_short(t) {
            return match t.split_once('=') {
                Some((flag, value)) => (flag.into(), Some(value)),
                None => (t.into(), None),
            };
        }
        let mut flag = String::new();
        for (at, c) in t.char_indices().skip(1) {
            flag = format!("-{c}");
            let rest = &t[at + c.len_utf8()..];
            if self.takes_value(&flag) && !rest.is_empty() {
                return (flag, Some(rest.trim_start_matches('=')));
            }
        }
        (flag, None)
    }

    /// The file that `value` names as the value of the option `flag`.
    fn file_in<'v>(&self, flag: &str, value: &'v str) -> Option<&'v str> {
        let args = self.gh()?;
        let fields = matches!(args, ["api" | "workflow", ..]);
        match flag {
            "-F" | "--field" if fields => {
                let value = value.split_once('=').map_or(value, |(_, v)| v);
                value.strip_prefix('@')
            }
            "-F" | "--body-file" | "--notes-file" | "--input" | "--add" => Some(value),
            "-a" if matches!(args, ["gist", "edit", ..]) => Some(value),
            "-T" | "--template" if matches!(args, ["pr", "create" | "new", ..]) => {
                // It can also be the name of a template in the repo.
                Some(value).filter(|v| v.contains('$'))
            }
            _ => None,
        }
    }
}

/// Where the output of the commands in a bracket goes.
enum Output {
    /// `gh` cannot get it, unless a pipe takes it there.
    Unsent,
    /// `gh` can get it.
    Sent,
    /// Into this variable.
    Variable(String),
}

impl Output {
    /// For the bracket that comes after the word `before` in the command `cmd`.
    fn of(cmd: &Reading, before: &str) -> Output {
        if !before.ends_with(['$', '=', '<', '>']) {
            // As in `(cat a.md)`.
            return Output::Unsent;
        }
        let sets = [
            "export", "local", "declare", "readonly", "typeset", "then", "do", "else", "{",
        ];
        let only_sets = cmd.args.iter().all(|a| sets.contains(a) || a.contains('='));
        match before.split_once('=') {
            Some((name, _)) if only_sets && before.ends_with('$') => {
                let end = name.find(['+', '[']).unwrap_or(name.len());
                Output::Variable(name[..end].into())
            }
            _ if ["echo", "kill", "cd", "test", "[", "[[", "git", "diff"].contains(&cmd.name()) => {
                Output::Unsent
            }
            _ => Output::Sent,
        }
    }
}

/// Whether a `gh` comes after a pipe in the same pipeline, also inside a bracket or a loop, as in `| (cd a; gh ...)`.
fn pipes_to_gh(words: &[&str]) -> bool {
    // How many brackets and loops are open, and how many were at the first pipe of the pipeline.
    let (mut depth, mut pipe): (i32, Option<i32>) = (0, None);
    let mut before = ";";
    for (i, t) in words.iter().enumerate() {
        let starts = separates(before) || ["do", "then", "else", "{", "!"].contains(&before);
        let double = |t| words.get(i + 1) == Some(&t) || before == t;
        let ends = match *t {
            // A line break after a pipe does not end the pipeline.
            ";" => before != "|",
            "|" | "&" => double(t),
            _ => false,
        };
        match *t {
            "(" => depth += 1,
            "{" | "while" | "until" | "for" | "select" | "if" | "case" if starts => depth += 1,
            ")" => depth -= 1,
            "}" | "done" | "fi" | "esac" if starts => depth -= 1,
            "|" if !ends => pipe = pipe.or(Some(depth)),
            _ if pipe.is_some() && (*t == "gh" || t.ends_with("/gh")) => return true,
            _ => {}
        }
        if pipe.is_some_and(|at| depth < at || ends && depth == at) {
            pipe = None;
        }
        before = t;
    }
    false
}

/// Whether `text` has the value of the variable `name`.
fn has_variable(text: &str, name: &str) -> bool {
    text.split('$').skip(1).any(|t| {
        let rest = t.trim_start_matches(['{', '#', '!']).strip_prefix(name);
        rest.is_some_and(|r| !r.starts_with(|c: char| c == '_' || c.is_ascii_alphanumeric()))
    })
}

/// The files that `gh` sends, the words in the place of a file that the scan cannot find, such as one with a variable it
/// does not know, and the words whose text or file `gh` can get. A file that the command writes with `>` or `tee` can be
/// missing.
// shortcut: it knows the options and commands in `Reading`; add the others that send a file when such commands matter.
fn sent_files<'a>(
    dirs: &[PathBuf],
    words: &'a [Word],
) -> (Vec<PathBuf>, Vec<&'a str>, Vec<&'a Word>) {
    // The words whose variables `gh` can get, first those in the text of a here-document.
    let mut used: Vec<&str> = words
        .iter()
        .filter(|w| w.part && !w.var)
        .map(|w| w.text.as_str())
        .collect();
    // A part of a quoted text can be a command for a program that the scan does not know.
    let parts = words.iter().filter(|w| w.part);
    let mut reach: Vec<(&Word, Vec<String>)> = parts.map(|w| (w, Vec::new())).collect();
    let words: Vec<&Word> = words.iter().filter(|w| !w.part).collect();
    let plain = |t: &'a str| t.strip_prefix("./").unwrap_or(t);
    let written: Vec<&str> = words
        .iter()
        .filter(|w| w.text != "-a")
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|w| [">", "tee"].contains(&w[0].text.as_str()) && !w[1].text.ends_with('$'))
        .map(|w| plain(&w[1].text))
        .collect();
    // After a `cd` to a directory that the scan cannot tell, a relative path can be any file.
    let lost = dirs.iter().any(|d| d.to_string_lossy().contains('$'));
    let mut found = Vec::new();
    let mut find = |w: &Word, file: &str| {
        let texts = if w.glob {
            braces(file)
        } else {
            vec![file.into()]
        };
        let mut known = true;
        for t in texts {
            let paths = dirs.iter().flat_map(|d| expand(d, &t, w.glob));
            let paths: Vec<PathBuf> = paths.filter(|p| p.exists()).collect();
            known &=
                !paths.is_empty() && !(w.var && t.contains('$')) && !(lost && !t.starts_with('/'));
            found.extend(paths.into_iter().filter(|p| p.is_file()));
        }
        known
    };
    // Whether `gh` can get what any command prints: by a pipe, or by a function, whose use the scan does not follow.
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    let anywhere = pipes_to_gh(&texts)
        || texts.first() == Some(&"function")
        || texts
            .windows(2)
            .any(|w| separates(w[0]) && w[1] == "function")
        || texts.windows(2).any(|w| w == ["(", ")"]);
    // Each word that the scan cannot find, and, when `gh` gets its text only by a variable, the variables.
    let mut unknown: Vec<(&str, Vec<String>)> = Vec::new();
    // Whether a `gh` comes later in the same command, as in `xargs -a list.txt gh`.
    let mut before_gh = vec![false; words.len()];
    for i in (1..words.len()).rev() {
        let gh = texts[i] == "gh" || texts[i].ends_with("/gh");
        before_gh[i - 1] = gh || before_gh[i] && !separates(texts[i]);
    }
    // The current command, and the commands around the brackets it is in.
    let mut cmd = Reading::default();
    let mut outer: Vec<(Reading, Output)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let t = w.text.as_str();
        let direct = anywhere
            || cmd.gh().is_some()
            || outer
                .iter()
                .any(|(o, output)| o.gh().is_some() || matches!(output, Output::Sent));
        let variables: Vec<String> = outer
            .iter()
            .filter_map(|(_, output)| match output {
                Output::Variable(name) => Some(name.clone()),
                _ => None,
            })
            .collect();
        let passes = [
            "for",
            "select",
            "read",
            "mapfile",
            "readarray",
            "set",
            "eval",
        ];
        if direct
            || !variables.is_empty()
            || cmd.args.is_empty()
            || t.contains('=')
            || cmd.args.iter().any(|a| passes.contains(a))
        {
            used.push(t);
        }
        if direct || before_gh[i] || cmd.redirect == Some("<") {
            reach.push((w, Vec::new()));
        } else if !variables.is_empty() {
            reach.push((w, variables.clone()));
        }
        let file = match t {
            // As in `2>&1`.
            "&" if cmd.redirect.is_some() => continue,
            ";" | "|" | "&" => {
                cmd = Reading::default();
                continue;
            }
            "(" => {
                let before = i.checked_sub(1).map_or("", |at| &words[at].text);
                let output = Output::of(&cmd, before);
                // A `<(...)` is itself the value of an option.
                if cmd.redirect.take().is_some() {
                    cmd.option = None;
                }
                outer.push((std::mem::take(&mut cmd), output));
                continue;
            }
            ")" => {
                cmd = outer.pop().map(|(cmd, _)| cmd).unwrap_or_default();
                continue;
            }
            "<" | ">" | "<<<" => {
                cmd.redirect = Some(t);
                continue;
            }
            "<<" => continue,
            _ if w.joined => continue,
            _ => {
                let digits = t.bytes().all(|b| b.is_ascii_digit());
                let redirects = words
                    .get(i + 1)
                    .is_some_and(|n| ["<", ">"].contains(&n.text.as_str()));
                // Whether `gh` can get what the command reads.
                let sent = direct || !variables.is_empty();
                if let Some(redirect) = cmd.redirect.take() {
                    let sent = sent || cmd.args.is_empty();
                    (sent && redirect == "<").then_some(t)
                } else if let Some(flag) = cmd.option.take() {
                    cmd.file_in(&flag, t)
                } else if digits && redirects {
                    // As in `2>/dev/null`.
                    None
                } else if t.starts_with('-') && t != "-" {
                    let (flag, value) = cmd.option_in(t);
                    let file = value.and_then(|v| cmd.file_in(&flag, v));
                    if value.is_none() && cmd.takes_value(&flag) {
                        cmd.option = Some(flag);
                    }
                    file
                } else {
                    let unread = w.var && t.contains('$') && cmd.gh().is_none();
                    let file = sent && (cmd.next_is_file() || unread && cmd.may_read(t));
                    // An assignment before the command is not its name.
                    if !cmd.args.is_empty() || !t.contains('=') {
                        cmd.args.push(t);
                    }
                    // `xargs` gives `gh` names that the scan does not see.
                    if !file
                        && cmd.args.contains(&"xargs")
                        && cmd.gh().is_some()
                        && cmd.next_is_file()
                    {
                        unknown.push(("xargs", Vec::new()));
                    }
                    // `gh release` takes a label after the name of a file.
                    let label = matches!(cmd.gh(), Some(["release", ..]));
                    let name = t.split_once('#').filter(|_| label).map_or(t, |(n, _)| n);
                    file.then_some(name)
                }
            }
        };
        if let Some(file) = file.filter(|f| *f != "-") {
            if !find(w, file) && !written.contains(&plain(file)) {
                unknown.push((t, if direct { Vec::new() } else { variables }));
            }
        }
    }
    let sent = |names: &[String]| {
        names.is_empty()
            || names
                .iter()
                .any(|n| used.iter().any(|t| has_variable(t, n)))
    };
    let unknown = unknown.into_iter().filter(|(_, names)| sent(names));
    let reach = reach.into_iter().filter(|(_, names)| sent(names));
    (
        found,
        unknown.map(|(t, _)| t).collect(),
        reach.map(|(w, _)| w).collect(),
    )
}

/// The directories that the commands the scan can read change to, without the parts of a quoted text, because a part keeps
/// its own quotes.
fn reached(cwd: &Path, words: &[Word]) -> Vec<PathBuf> {
    let whole = words.iter().filter(|w| !w.part);
    dirs(cwd, &whole.map(|w| w.text.clone()).collect::<Vec<_>>())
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
            None | Some("~" | "|" | ";" | "&" | "(" | ")" | "<" | ">") => home.clone(),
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
fn files<'a>(dir: &Path, words: impl IntoIterator<Item = &'a Word>) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = words
        .into_iter()
        .flat_map(|w| {
            let texts = if w.glob {
                braces(&w.text)
            } else {
                vec![w.text.clone()]
            };
            texts.into_iter().flat_map(|t| {
                let value = t.rsplit(['=', '@']).next().unwrap_or_default();
                // As `-Fbody.md` and, in `gh release`, `body.md#label`, also in a quoted text.
                let attached = value.split_once(['F', 'T']).filter(|_| is_short(value));
                let attached = attached.map_or(value, |(_, f)| f);
                let name = t.split('#').next().unwrap_or_default();
                [t.as_str(), value, attached, name]
                    .iter()
                    .flat_map(|t| expand(dir, t.trim_matches(['\'', '"']), w.glob))
                    .collect::<Vec<_>>()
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
    use super::{dirs, files, matches, parse, reached, sent_files, words};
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
            files(&dir, &words(c, &mut true)),
            ["d/body.md", "d/status.md", "d/title.txt"].map(|f| dir.join(f))
        );
        assert_eq!(
            files(
                &dir,
                &words(
                    "gh api -F body=@d/s*.md --body-file d/[a-c]o?y.md --body 'd/t*'",
                    &mut true
                )
            ),
            ["d/body.md", "d/status.md"].map(|f| dir.join(f))
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn finds_a_file_as_the_shell_does() {
        let dir = std::env::temp_dir().join(format!("s10x-guard-names-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("my dir")).unwrap();
        for f in ["body.md", "my body.md", "my dir/sub.md", "hi.md"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let read = |command: &str| {
            let (parsed, whole) = parse(command);
            assert!(whole, "{command}");
            let dirs = reached(&dir, &parsed);
            let (mut found, unknown, _) = sent_files(&dirs, &parsed);
            let unknown = unknown.join(" ");
            found.extend(dirs.iter().flat_map(|d| files(d, &parsed)));
            (found, unknown)
        };
        for command in [
            "D=.; gh gist create \"$D/body.md\"",
            "gh gist create \"$PWD/body.md\"",
            "gh gist create {other,body}.md",
            "gh gist create \"my body.md\"",
            "F='my body.md'; gh pr create --title x --body-file=\"$F\"",
            "sh -c 'gh gist create body.md'",
            "bash -lc 'cd . && gh gist create b?dy.md'",
            "sh -c 'gh gist create \"my body.md\"'",
            "eval 'gh gist create {other,body}.md'",
            "eval gh gist create 'b?dy.md'",
            "bash -ce 'gh gist create b?dy.md'",
            "bash -c -- 'gh gist create b?dy.md'",
            "# Don't post twice\ngh gist create \"my body.md\"",
            "wc -c <<< hi\ngh gist create \"my body.md\"",
            "gh gist create -d $'it\\'s' \\\n  b?dy.md",
            "gh pr create --title x -Fbody.md",
            "gh pr review 5 -cFbody.md",
            "gh pr merge 5 -sFbody.md",
            "gh release create v1 -dFbody.md",
            "bash <<'EOF'\ncd \"my dir\" && gh gist create s?b.md\nEOF",
            "gh pr review 5 -cF body.md",
            "script -q out.log -c 'gh issue comment 5 -Fbody.md'",
            "watch -n 60 'gh pr review 5 -cFbody.md'",
            "su x --command 'gh release upload v1 body.md#Notes'",
            "cat <<'EOF' | bash\ngh gist create b?dy.md\nEOF",
            "bash <<< 'gh gist create b?dy.md'",
            "bash <<'EOF' > log.txt 2>&1\ngh gist create b?dy.md\nEOF",
            "su -s /bin/bash deploy -c 'gh gist create b?dy.md'",
            "bash $OPTS -c 'gh gist create b?dy.md'",
            "su -s /bin/bash deploy <<'EOF'\ngh gist create b?dy.md\nEOF",
            "bash +e <<'EOF'\ngh gist create b?dy.md\nEOF",
            "bash /dev/stdin <<< 'gh gist create b?dy.md'",
            "docker exec -i sh bash <<'EOF'\ngh gist create b?dy.md\nEOF",
            "cat <<'EOF' |& bash\ngh gist create b?dy.md\nEOF",
            "cat <<'EOF' | bash -c 'cat | bash'\ngh gist create b?dy.md\nEOF",
            "bash -c 'bash; echo done' <<'EOF'\ngh gist create b?dy.md\nEOF",
            "bash -s <<'EOF' && echo done\ngh gist create b?dy.md\nEOF",
            "cat <<'EOF' | bash 2>&1 | tail -5\ngh gist create b?dy.md\nEOF",
            "gh pr create -t x -dTbody.md",
            "gh release create v1 'my body.md#Notes'",
            "gh pr create --title x --body-file - <<EOF\nIt's $(cat b?dy.md)\nEOF",
            "cd 'my dir' && gh gist create ../body.md",
            "gh gist create m*/s?b.md",
        ] {
            let found = read(command).0;
            let named = |f: &std::path::PathBuf| {
                ["body.md", "my body.md", "sub.md"]
                    .iter()
                    .any(|n| f.ends_with(n))
            };
            assert!(found.iter().any(named), "{command}: {found:?}");
        }
        for command in [
            "D=$(mktemp -d); gh pr create --body-file \"$D/body.md\"",
            "gh pr create --body-file=$S10X_NOT_SET",
            "gh pr create --body \"$(cat $S10X_NOT_SET/body.md)\"",
            "gh api x -F body=@$S10X_NOT_SET",
            "gh issue comment 7 --body-file - < $S10X_NOT_SET",
            "for f in a b; do gh gist create $f; done",
            "gh pr create --body-file \"$(git rev-parse --show-toplevel)/body.md\"",
            "gh pr create --body-file \"my $S10X_NOT_SET.md\"",
            "gh pr create -F$S10X_NOT_SET/body.md",
            "gh release create v1 --title \"$T\" $S10X_NOT_SET/a.md",
            "gh issue comment 7 --body \"$(head -5 $S10X_NOT_SET)\"",
            "gh gist create body{1..2}.md",
            "gh gist create --web $S10X_NOT_SET/body.md",
            "cat $S10X_NOT_SET | gh gist create -",
            "gh release create v1 --generate-notes $S10X_NOT_SET/body.md",
            "D=sub; D=$D/x; gh gist create $D/../hi.md",
            "cd \"$(git rev-parse --show-toplevel)\" && gh gist create hi.md",
            "cd `git rev-parse --show-toplevel` && gh gist create hi.md",
            "cd $S10X_NOT_SET && gh pr create --body-file=hi.md",
            "gh gist create `pwd`/hi.md",
            "gh pr review 5 -cF $S10X_NOT_SET/body.md",
            "gh pr create -t x --template $S10X_NOT_SET/body.md",
            "gh issue comment 5 --body \"$(sed -n 1,5p $S10X_NOT_SET)\"",
            "gh issue comment 5 --body \"$(jq -r .a $S10X_NOT_SET/a.json)\"",
            "F=hi; for F in body hi; do gh gist create $F.md; done",
            "F=hi.md; while read -r F; do gh gist create $F; done < list",
            "F=hi.md; read -rp 'which one' F; gh gist create $F",
            "F=hi.md; select F in a b; do gh gist create $F; done",
            "F=hi.md; mapfile -t F < list; gh gist create $F",
            "F=hi.md; printf -v F %s body.md; gh gist create $F",
            "if a; then F=body.md; else F=hi.md; fi; gh gist create $F",
            "find . -name '*.md' | xargs gh gist create",
            "< $S10X_NOT_SET gh gist create -",
            "bash <<'EOF'\ngh gist create $S10X_NOT_SET/a.md\nEOF",
            "gh api x --field=body=@$S10X_NOT_SET",
            "make 2>&1; gh gist create 2>&1 none.md",
            "gh pr create --body-file - <<EOF\n$(cat $S10X_NOT_SET)\nEOF",
            "sh -c 'gh pr create --body-file $S10X_NOT_SET/body.md'",
            "B=$(cat $S10X_NOT_SET); gh issue comment 5 --body \"$B\"",
            "export B=\"$(cat $S10X_NOT_SET)\"; gh issue comment 5 --body \"a ${B}\"",
            "B=$(cat $S10X_NOT_SET); C=\"x $B\"; gh issue comment 5 --body \"$C\"",
            "B=$(cat $S10X_NOT_SET); C=$(echo \"$B\" | tr a b); gh issue comment 5 --body \"$C\"",
            "B=$(cat $S10X_NOT_SET); gh issue comment 5 -F - <<EOF\nIt is $B\nEOF",
            "B=$(cat $S10X_NOT_SET); gh issue comment 5 -F - <<< \"$B\"",
            "B=$(cat $S10X_NOT_SET); A=(--body \"$B\"); gh issue comment 5 \"${A[@]}\"",
            "A=(--body \"$(cat $S10X_NOT_SET)\"); gh issue comment 5 \"${A[@]}\"",
            "for b in $(cat $S10X_NOT_SET); do gh issue comment 5 --body $b; done",
            "while read -r b; do gh issue comment 5 --body $b; done < <(cat $S10X_NOT_SET)",
            "post() { gh issue comment 5 --body \"$1\"; }; B=$(cat $S10X_NOT_SET); post \"$B\"",
            "(cat $S10X_NOT_SET; echo) | gh gist create -",
            "echo \"$(cat $S10X_NOT_SET)\" | GH_REPO=a/b gh gist create -",
            "(cat $S10X_NOT_SET) | tr a b | timeout 60 gh gist create -",
            "(cat $S10X_NOT_SET) | (cd a; gh gist create -)",
            "(cat $S10X_NOT_SET) | { echo a; gh gist create -; }",
            "(cat $S10X_NOT_SET) | while read -r b; do echo; gh issue comment 5 --body \"$b\"; done",
            "(cat $S10X_NOT_SET) | tee >(gh gist create -)",
            "(cat $S10X_NOT_SET) |\n  gh gist create -",
            "B=hi; B+=$(cat $S10X_NOT_SET); gh issue comment 5 --body \"$B\"",
            "L[0]=$(cat $S10X_NOT_SET); gh issue comment 5 --body \"${L[0]}\"",
            "printf -v B %s \"$(cat $S10X_NOT_SET)\"; gh issue comment 5 --body \"$B\"",
            "function post { gh issue comment 5 --body \"$1\"; }; B=$(cat $S10X_NOT_SET); post \"$B\"",
            "cat $S10X_NOT_SET |& gh gist create -",
            "((1 < 2)) && gh issue comment 5 -F - < $S10X_NOT_SET",
        ] {
            assert_ne!(read(command).1, "", "{command}");
        }
        for command in [
            "gh api repos/$O/$R/issues -F number=$N",
            "cat none.txt || gh pr list",
            "F=hi; F+=.md; gh gist create $F",
            "cat $S10X_NOT_SET | wc -l && gh pr list",
            "if (cat $S10X_NOT_SET | grep -q x); then gh pr list; fi",
            "for f in a; do (cat $S10X_NOT_SET | wc); done; gh pr list",
            "D=$(mktemp -d); cat $D/*.md | wc; gh label list | grep x || gh label create x",
            "D=$(mktemp -d); OUT=$(cat $D/*.md | wc); echo \"$OUT\"; gh issue create -t x -F hi.md",
            "D=$(mktemp -d); (cat $D/*.md | wc) && gh issue create -t x -F hi.md",
            "R=$(cat hi.md); kill $(cat $R/bg.pid); gh issue close 5",
            "R=$(cat hi.md); ID=$(jq -r .id $R/out.json); echo $ID; gh issue view 5",
            "git commit -m \"$(cat $S10X_NOT_SET)\"; gh pr list",
            "for ((i=0;i<5;i++)); do gh issue view $i; done",
            "if (( $(gh pr list | wc -l) < 5 )); then echo few; fi",
            "echo $((1 << 3)); gh pr list",
            "gh pr create --title x --body \"$(cat <<'EOF'\nRun cat $FILE\nEOF\n)\"",
            "gh issue comment 7 --body 'Run cat $FILE'",
            "TAG=$(git describe); gh release upload \"$TAG\" hi.md",
            "gh release create \"$TAG\" --title \"$TAG\" --notes \"cat $x\"",
            "gh gist list --limit $N",
            "F=hi.md; ls | grep -v F; gh gist create $F",
            "bash run.sh <<< \"it's\"; gh pr list",
            "cat > new.md <<'EOF' && bash -n run.sh\nIt's\nEOF\ngh gist create new.md",
            "bash post.sh 5 <<'EOF'\nIt's\nEOF\ngh pr list",
            "bash -c 'gh issue comment 5 -F -' <<'EOF'\nIt's\nEOF",
            "gh issue create -t x --label bash --body-file - <<'EOF'\nIt's done\nEOF",
            "gh pr create -t x --template pull_request_template.md",
            "(cd $S10X_NOT_SET/sub && gh pr list)",
            "for p in 1 2; do tr a b </proc/$p/environ; done; gh pr list",
            "gh gist create -pd 'a b' hi.md",
            "gh pr create -t Fix -bFoo -dfa $ME",
            "jq -n --arg b \"$BODY\" '{body:$b}' | gh api x --input -",
            "gh pr list | awk '{print $1}' | xargs gh pr view",
            "gh api repos/$(echo $O/$R)/issues",
            "gh issue list --search \"$(git -C $D/x log -1 --format=%s)\"",
            "for n in 1 2; do gh issue view $n; done",
            "bash -c 'cd \"my dir\" && gh issue comment 5 -F sub.md'",
            "gh issue comment 5 --body 'run cd $X' -F hi.md",
            "echo hi | tee -a new.md; echo hi >| new2.md; gh gist create new.md new2.md",
            "cat $(git rev-parse --git-dir)/config | tail -5; gh pr list",
            "gh pr diff 5 | grep -F $UNK",
            "gh pr list --json title | grep -c 'cat $FILE'",
            "# Don't stop\ngh pr list # it's fine",
            "gh gist create --public --desc \"$(date) at noon\" hi.md 2>/dev/null",
            "gh release create v1 -d -t \"It's $(date)\" 'hi.md#Say hi' > out.txt 2>&1",
            "D=$(mktemp -d); echo hi > $D/a.md; gh pr create --body-file $D/a.md",
            "cd \"$(git rev-parse --show-toplevel)\" && gh pr list",
            "gh pr create --body-file <(echo hi) --title 'a b'",
            "gh gist create -d $'it\\'s' \\\n  hi.md",
            "cat hi.md 2>/dev/null | head -n 5 | gh issue comment 7 --body-file -",
            "gh gist create hi.md --desc \"@bob costs $x\"",
            "cat > $S10X_NOT_SET/body.md <<'EOF'\nx\nEOF\ngh gist list >> $S10X_NOT_SET/list",
            "gh issue comment 7 --body \"$S10X_NOT_SET: cat $FILE\"",
        ] {
            assert_eq!(read(command).1, "", "{command}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn knows_which_words_reach_gh() {
        let reaches = |command: &str| {
            let (parsed, _) = parse(command);
            let (_, _, reach) = sent_files(&[Path::new("/none").into()], &parsed);
            reach.iter().any(|w| w.text.contains("app"))
        };
        for command in [
            "gh gist create app",
            "sed p app | gh gist create -",
            "sed p < app | tr a b | gh gist create -",
            "xargs -a app gh issue comment 5 --body",
            "B=$(sed p app); gh issue comment 5 --body \"$B\"",
            "while read -r l; do gh issue comment 5 --body \"$l\"; done < app",
            "watch 'gh gist create app'",
            "post() { gh gist create \"$1\"; }; post app",
            "function post { gh gist create \"$1\"; }; post app",
        ] {
            assert!(reaches(command), "{command}");
        }
        for command in [
            "cp app x; gh pr list",
            "./app --version && gh pr list",
            "ls -la app | wc -l; gh pr list",
            "V=$(./app --version); echo \"$V\"; gh pr list",
            "grep -c function app; gh pr list",
        ] {
            assert!(!reaches(command), "{command}");
        }
    }

    #[test]
    fn follows_each_cd_in_the_command() {
        let w: Vec<String> = words(
            "cd a && gh x; pushd -q /b && cd ../c; git -C d push; cd e",
            &mut true,
        )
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
