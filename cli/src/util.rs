//! Helpers that know nothing about s10x: running programs, reading and writing files, asking on the terminal and small text forms.
use serde_json::Value;
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) type R<T> = Result<T, String>;

pub(crate) fn here() -> R<PathBuf> {
    env::current_dir().map_err(|e| e.to_string())
}

pub(crate) fn issue_number(n: &str) -> R<&str> {
    if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
        Ok(n)
    } else {
        Err(format!("the issue number must be a number: {n}"))
    }
}

/// Runs `prog` in `dir`; returns its trimmed stdout, or its stderr as the error.
pub(crate) fn run(dir: &Path, prog: &str, args: &[&str]) -> R<String> {
    let o = Command::new(prog)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("cannot run {prog}: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if o.status.success() {
        Ok(text(&o.stdout))
    } else {
        Err(text(&o.stderr))
    }
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> R<String> {
    run(dir, "git", args)
}

/// Asks `question` on the terminal; true when the answer is yes or empty.
pub(crate) fn confirm(question: &str) -> R<bool> {
    print!("{question} [Y/n] ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    let read = io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    // 0 bytes is end of input (Ctrl-D), which must not count as Enter.
    Ok(read > 0 && ["", "y", "yes"].contains(&answer.trim().to_lowercase().as_str()))
}

pub(crate) fn has_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub(crate) fn write_file(path: &Path, text: &str) -> R<()> {
    fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| fs::write(path, text))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The JSON in `path`, or null when it cannot be read.
pub(crate) fn read_json(path: &Path) -> Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub(crate) fn path_str(p: &Path) -> R<&str> {
    p.to_str()
        .ok_or_else(|| format!("the path is not UTF-8: {}", p.display()))
}

pub(crate) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `n` in base 36, which keeps names short.
pub(crate) fn base36(mut n: u128) -> String {
    let mut s = String::new();
    while n > 0 {
        s.insert(0, char::from_digit((n % 36) as u32, 36).unwrap());
        n /= 36;
    }
    s
}

pub(crate) fn now() -> R<std::time::Duration> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())
}
