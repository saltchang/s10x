// Checks the repo rules from AGENTS.md that a machine can judge.
// Usage: s10x-checks <base>; set PR_TITLE or PR_BODY to check them too.
use regex::Regex;
use std::{env, fs, path::Path, process::Command};

const MAX_WORDS: usize = 25;

fn git(args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .output()
        .expect("cannot run git");
    if !out.status.success() {
        eprintln!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        std::process::exit(2);
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn listed(dir: &str) -> Vec<String> {
    git(&[
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        dir,
    ])
    .lines()
    .map(String::from)
    .collect()
}

fn read(file: &str) -> Option<String> {
    fs::read(file)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

struct Rules {
    closing: Regex,
    han: Regex,
    local_path: Regex,
    skill_ref: Regex,
    list_marker: Regex,
    inline_code: Regex,
    fence: Regex,
    heading: Regex,
    sentence_end: Regex,
    title: Regex,
    problems: Vec<String>,
}

impl Rules {
    fn report(&mut self, at: &str, message: &str) {
        self.problems.push(format!("{at}: {message}"));
    }

    fn closing_keywords(&mut self, at: &str, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if self.closing.is_match(line) {
                self.report(
                    &format!("{at}:{}", i + 1),
                    "keyword that closes an issue; use Refs #<n>",
                );
            }
        }
    }

    fn skill_file(&mut self, file: &str, text: &str) {
        if let Some(dir) = file
            .strip_prefix("skills/")
            .and_then(|f| f.strip_suffix("/SKILL.md"))
        {
            if !dir.contains('/') {
                let frontmatter = text
                    .strip_prefix("---\n")
                    .and_then(|rest| rest.find("\n---").map(|end| &rest[..end]))
                    .unwrap_or("");
                // shortcut: reads one-line YAML values only, enough for every SKILL.md today; use a YAML parser if one needs a block value.
                let field = |key: &str| {
                    frontmatter.lines().find_map(|l| {
                        let value = l.strip_prefix(key)?.strip_prefix(':')?.trim();
                        Some(unquote(value).to_string())
                    })
                };
                let name = field("name");
                if name.as_deref() != Some(dir) {
                    let name = name.unwrap_or_default();
                    self.report(
                        file,
                        &format!("frontmatter name is \"{name}\", expected \"{dir}\""),
                    );
                }
                if field("description").unwrap_or_default().is_empty() {
                    self.report(file, "frontmatter has no description");
                }
            }
        }
        for (i, line) in text.split('\n').enumerate() {
            let at = format!("{file}:{}", i + 1);
            if self.han.is_match(line) {
                self.report(&at, "Chinese characters; skill files are in English");
            }
            if self.local_path.is_match(line) {
                self.report(&at, "local absolute path");
            }
            let refs: Vec<String> = self
                .skill_ref
                .captures_iter(line)
                .map(|c| c[1].to_string())
                .collect();
            for r in refs {
                if !Path::new(&format!("skills/{r}/SKILL.md")).exists() {
                    self.report(&at, &format!("s10x:{r} has no skills/{r}/SKILL.md"));
                }
            }
        }
    }

    // Each line on its own, split at . ? ! ; before a space or line end; inline code is one word.
    fn sentences(&mut self, file: &str, text: &str) {
        let (open, close) = ("---\n", "\n---\n");
        let frontmatter_lines = text
            .strip_prefix(open)
            .and_then(|rest| rest.find(close))
            .map_or(0, |end| {
                text[..open.len() + end + close.len()].matches('\n').count()
            });
        let mut fenced = false;
        for (i, line) in text.split('\n').enumerate().skip(frontmatter_lines) {
            let fence = self.fence.is_match(line);
            fenced ^= fence;
            if fenced || fence || self.heading.is_match(line) {
                continue;
            }
            let prose = self.inline_code.replace_all(line, "code");
            let prose = self.list_marker.replace(&prose, "");
            let counts: Vec<usize> = self
                .sentence_end
                .split(&prose)
                .map(|s| s.split_whitespace().count())
                .collect();
            for count in counts.into_iter().filter(|&c| c > MAX_WORDS) {
                let message = format!(
                    "sentence has {count} words, more than {MAX_WORDS}; split it or make a list"
                );
                self.report(&format!("{file}:{}", i + 1), &message);
            }
        }
    }
}

fn unquote(value: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(q).and_then(|v| v.strip_suffix(q)) {
            return inner;
        }
    }
    value
}

fn main() {
    let Some(base) = env::args().nth(1) else {
        eprintln!("usage: s10x-checks <base>");
        std::process::exit(2);
    };
    let re = |p: &str| Regex::new(p).unwrap();
    let mut rules = Rules {
        closing: re(
            r"(?i-u)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\b:?[ \t]+(?:[\w.-]+/[\w.-]+#\d+|#\d+|https://github\.com/[\w.-]+/[\w.-]+/issues/\d+)",
        ),
        han: re(r"\p{Han}"),
        local_path: re(r"(?:^|[^0-9A-Za-z_.~])/(?:root|home|Users)/"),
        skill_ref: re(r"s10x:([a-z0-9-]+)"),
        list_marker: re(r"^\s*(?:>\s*)?(?:[-*+]|[0-9]+\.)?\s+"),
        inline_code: re(r"`[^`]*`"),
        fence: re(r"^\s*(?:```|~~~)"),
        heading: re(r"^\s*#{1,6}(?:\s|$)"),
        sentence_end: re(r"[.?!;](?:\s|$)"),
        title: re(r"^[a-z]+(?:\([0-9A-Za-z_./-]+\))?!?: \S"),
        problems: Vec::new(),
    };

    let files = listed("skills");
    for file in &files {
        if let Some(text) = read(file) {
            rules.skill_file(file, &text);
        }
    }

    let prose = files
        .iter()
        .map(String::as_str)
        .filter(|f| f.ends_with(".md"));
    for file in prose.chain(["AGENTS.md"]) {
        if let Some(text) = read(file) {
            rules.sentences(file, &text);
        }
    }

    let log = git(&["log", "--format=%h%x00%B%x1e", &format!("{base}..HEAD")]);
    for commit in log.split('\x1e').map(str::trim).filter(|c| !c.is_empty()) {
        let (sha, message) = commit.split_once('\0').unwrap_or((commit, ""));
        rules.closing_keywords(&format!("commit {sha}"), message);
    }

    // On a push, CI sets PR_TITLE to an empty string, and there is no PR title to check.
    if let Some(title) = env::var("PR_TITLE").ok().filter(|t| !t.is_empty()) {
        if !rules.title.is_match(&title) {
            let message = format!(
                "\"{title}\" is not a Conventional Commit: <type>[(<scope>)][!]: <description>"
            );
            rules.report("PR title", &message);
        }
    }
    if let Ok(body) = env::var("PR_BODY") {
        rules.closing_keywords("PR body", &body);
    }

    for problem in &rules.problems {
        eprintln!("{problem}");
    }
    std::process::exit(i32::from(!rules.problems.is_empty()));
}
