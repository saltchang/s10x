//! Internal commands for the delivery report:
//! `s10x _test-changes <base>` counts deleted tests, new skips and changed assertions in this branch's own diff.
//! `s10x _check-report <file>` checks that each item under `## Changes` shows its presentation.
use crate::util::{git, R};
use std::{fs, path::Path};

/// Marks a Changes item whose change has nothing a person can see; the line also says why.
const NO_PRESENTATION: &str = "<!-- s10x-no-presentation -->";

pub fn test_changes(dir: &Path, base: &str) -> R<()> {
    // Diffing from the merge base leaves out changes synced in from the default branch.
    let merge_base = git(dir, &["merge-base", base, "HEAD"])?;
    let diff = git(
        dir,
        &[
            "diff",
            "-U0",
            "--no-color",
            "--no-ext-diff",
            "-M",
            &merge_base,
            "HEAD",
        ],
    )?;
    let (d, s, a) = count(&diff);
    println!("deleted={d} skipped={s} assertions_changed={a}");
    Ok(())
}

pub fn check_report(file: &str) -> R<()> {
    let text = fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let bad = items_without_presentation(&text)?;
    if bad.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} items under Changes in the delivery report show nothing. Give each a screenshot or the real output before and after, indented under the item. When an item has nothing to show, write a one-line reason and end the line with {NO_PRESENTATION}:\n{}",
        bad.len(),
        bad.iter().map(|l| format!("  - {l}")).collect::<Vec<_>>().join("\n")
    ))
}

/// The first line of each item under `## Changes` that has no image, no quoted output and no reasoned marker.
fn items_without_presentation(report: &str) -> R<Vec<String>> {
    let mut lines = report.lines().skip_while(|l| l.trim_end() != "## Changes");
    if lines.next().is_none() {
        return Err("the delivery report has no ## Changes section".into());
    }
    let section: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    let mut items: Vec<Vec<&str>> = vec![];
    // An unindented line, such as a fenced file tree or a proof line, belongs to no item; later items still count.
    let (mut attach, mut fence) = (false, false);
    for l in section {
        if l.starts_with("```") {
            fence = !fence;
            attach = false;
        } else if fence {
        } else if let Some(rest) = l.strip_prefix("- ") {
            items.push(vec![rest]);
            attach = true;
        } else if attach && (l.is_empty() || l.starts_with([' ', '|'])) {
            items.last_mut().unwrap().push(l);
        } else {
            attach = false;
        }
    }
    Ok(items
        .into_iter()
        .filter(|item| !shows_presentation(item))
        .map(|item| item[0].chars().take(60).collect())
        .collect())
}

fn shows_presentation(item: &[&str]) -> bool {
    // Only an opening fence counts, so the bare closing fence of a mermaid block does not.
    let mut in_fence = false;
    item.iter().any(|l| {
        let t = l.trim();
        let fence = t.strip_prefix("```").map(str::trim);
        if fence.is_some() {
            in_fence = !in_fence;
        }
        let opening = fence.filter(|_| in_fence);
        let reasoned = t
            .strip_suffix(NO_PRESENTATION)
            .is_some_and(|why| !why.trim().is_empty());
        t.contains("![")
            || t.contains("<img")
            || opening.is_some_and(|info| info != "mermaid")
            || reasoned
    })
}

/// Counts deleted tests, new skips and changed assertions in a `git diff -U0`.
// shortcut: knows only common JS/TS, Python, Go and Rust test syntax (others count as 0), and Rust only in test files, not inline `#[cfg(test)]` modules; add a language when a repo needs it.
fn count(diff: &str) -> (usize, usize, usize) {
    let (mut deleted, mut skipped, mut asserts) = (0, 0, 0);
    for file in format!("\n{diff}").split("\ndiff --git ").skip(1) {
        let mut parts = file.split("\n@@");
        let header = parts.next().unwrap_or("");
        let is_test = header.lines().any(|l| {
            let p = l.strip_prefix("--- ").or_else(|| l.strip_prefix("+++ "));
            p.filter(|p| *p != "/dev/null")
                .map(|p| {
                    p.strip_prefix("a/")
                        .or_else(|| p.strip_prefix("b/"))
                        .unwrap_or(p)
                })
                .is_some_and(|p| is_code(p) && is_test_path(p))
        });
        if !is_test {
            continue;
        }
        let hunks: Vec<(Vec<&str>, Vec<&str>)> = parts
            .map(|h| {
                let body = h.lines().skip(1);
                let (mut rm, mut add) = (vec![], vec![]);
                for l in body {
                    if let Some(x) = l.strip_prefix('-') {
                        rm.push(x);
                    } else if let Some(x) = l.strip_prefix('+') {
                        add.push(x);
                    }
                }
                (rm, add)
            })
            .collect();
        let n = |ls: &[&str], f: fn(&str) -> bool| ls.iter().filter(|l| f(l)).count();
        if header.lines().any(|l| l.starts_with("deleted file mode")) {
            deleted += hunks
                .iter()
                .map(|(rm, _)| n(rm, is_start))
                .sum::<usize>()
                .max(1);
            continue;
        }
        // Each hunk counts toward one number only: deletion first, then skip, then assertions.
        for (rm, add) in &hunks {
            let d = n(rm, is_start) as isize - n(add, is_start) as isize;
            let s = n(add, is_skip) as isize - n(rm, is_skip) as isize;
            if d > 0 {
                deleted += d as usize;
            } else if s > 0 {
                skipped += s as usize;
            } else {
                asserts += n(rm, is_assert);
            }
        }
    }
    (deleted, skipped, asserts)
}

fn is_code(p: &str) -> bool {
    let ext = p.rsplit_once('.').map_or("", |(_, e)| e);
    let js = ext
        .strip_prefix(['c', 'm'])
        .unwrap_or(ext)
        .strip_prefix(['j', 't'])
        .is_some_and(|r| r == "s" || r == "sx");
    js || ["py", "go", "rs"].contains(&ext)
}

fn is_test_path(p: &str) -> bool {
    let parts: Vec<&str> = p.split('/').collect();
    let (name, dirs) = parts.split_last().unwrap_or((&"", &[]));
    dirs.iter()
        .any(|d| matches!(*d, "test" | "tests" | "__tests__" | "spec" | "specs"))
        || [".test.", "_test.", ".spec."]
            .iter()
            .any(|m| name.contains(m))
        || name.starts_with("test_")
}

/// Strips `word` and then optional spaces, then requires `(`.
fn call(s: &str, word: &str) -> bool {
    s.strip_prefix(word)
        .is_some_and(|r| r.trim_start().starts_with('('))
}

fn ident_call(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix).is_some_and(|r| {
        let r = r.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        r.trim_start().starts_with('(')
    })
}

/// A line that opens a test. It must start the line, so mentions inside strings do not count.
fn is_start(l: &str) -> bool {
    let t = l.trim_start();
    let js = {
        let t = t.strip_prefix('x').unwrap_or(t);
        ["it", "test"].iter().any(|w| {
            t.strip_prefix(w).is_some_and(|r| {
                let r = [".skip", ".only", ".todo"]
                    .iter()
                    .find_map(|m| r.strip_prefix(m))
                    .unwrap_or(r);
                r.trim_start().starts_with('(')
            })
        })
    };
    let py = {
        let t = t
            .strip_prefix("async")
            .filter(|r| r.starts_with(char::is_whitespace))
            .map_or(t, str::trim_start);
        t.strip_prefix("def")
            .filter(|r| r.starts_with(char::is_whitespace))
            .is_some_and(|r| ident_call(r.trim_start(), "test_"))
    };
    let go = t
        .strip_prefix("func")
        .filter(|r| r.starts_with(char::is_whitespace))
        .is_some_and(|r| ident_call(r.trim_start(), "Test"));
    // Matches #[test], #[tokio::test] and #[rstest], not #[cfg(test)].
    let rust = t.starts_with("#[") && (t.contains("test]") || t.contains("test("));
    js || py || go || rust
}

/// A line that skips a test, at the start of the line.
fn is_skip(l: &str) -> bool {
    let t = l.trim_start();
    let words = ["it", "test", "describe"];
    words.iter().any(|w| {
        call(t, &format!("{w}.skip")) || call(t, &format!("{w}.todo")) || call(t, &format!("x{w}"))
    }) || t.starts_with("@pytest.mark.skip")
        || t.starts_with("@unittest.skip")
        || t.starts_with("#[ignore")
        || call(t, "pytest.skip")
        || ["t.Skip", "t.SkipNow", "t.Skipf"]
            .iter()
            .any(|w| call(t, w))
}

/// A line with an assertion anywhere: `expect(`, a word starting with `assert`, or Go's `t.Error`/`t.Fatal`.
fn is_assert(l: &str) -> bool {
    let word_start = |i: usize| {
        i == 0
            || !l[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
    };
    l.match_indices("expect")
        .any(|(i, _)| word_start(i) && call(&l[i..], "expect"))
        || l.match_indices("assert").any(|(i, _)| word_start(i))
        || l.match_indices("t.").any(|(i, _)| {
            word_start(i)
                && ["t.Error", "t.Errorf", "t.Fatal", "t.Fatalf"]
                    .iter()
                    .any(|w| call(&l[i..], w))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matchers() {
        assert!(is_start("  it('works', () => {"));
        assert!(is_start("xtest.only ('a', f)"));
        assert!(is_start("async def test_login():"));
        assert!(is_start("func TestLogin(t *testing.T) {"));
        assert!(!is_start("  const s = \"it('x')\";"));
        assert!(is_skip("  it.skip('flaky', () => {"));
        assert!(is_skip("@pytest.mark.skip(reason='x')"));
        assert!(is_skip("\tt.Skip(\"later\")"));
        assert!(!is_skip("  const s = 'it.skip(';"));
        assert!(is_assert("    expect(login('')).toBe(false);"));
        assert!(is_assert("    assertEqual(a, b)"));
        assert!(is_assert("\t\tt.Fatalf(\"bad\")"));
        assert!(!is_assert("    reassert(x)"));
        assert!(is_test_path("src/login.test.js") && is_test_path("tests/test_a.py"));
        assert!(is_test_path("pkg/a_test.go") && !is_test_path("src/login.js"));
        assert!(
            is_start("    #[test]")
                && is_start("#[tokio::test(flavor = \"x\")]")
                && !is_start("#[cfg(test)]")
                && is_skip("#[ignore = \"slow\"]")
        );
        assert!(is_assert("    assert_eq!(a, b);"));
        assert!(is_test_path("cli/tests/report.rs") && !is_test_path("cli/src/report.rs"));
        assert!(is_code("a.mts") && is_code("a.tsx") && is_code("a.rs") && !is_code("a.md"));
    }

    #[test]
    fn changes_items_need_a_presentation() {
        let report = "## Why\n\n- not an item\n\n## Changes\n\n\
- Adds a screen.\n\n  | after |\n  | --- |\n  | ![](x.png) |\n\n\
- Adds a table at column 0.\n\n| after |\n| --- |\n| <img src=\"x.png\"> |\n\n\
- Changes a log line.\n\n  ```text\n  before\n  ```\n\n\
- Quotes output in a bare fence.\n\n  ```\n  before\n  ```\n\n\
- Changes a flow.\n\n  ```mermaid\n  flowchart TD\n  ```\n\n\
- Renames an internal function.\n\n  沒有呈現：只改內部名稱 <!-- s10x-no-presentation -->\n\n\
- Adds a marker only.\n\n  <!-- s10x-no-presentation -->\n\n\
```text\nskills/  # tree\n- not an item\n```\n\n\
- Adds a proof line, then an item after it.\n\n| after |\n| --- |\n| ![](y.png) |\n證明：test\n\n- Has nothing to show.\n\n## Verification\n\n- Adds nothing\n";
        assert_eq!(
            items_without_presentation(report).unwrap(),
            [
                "Changes a flow.",
                "Adds a marker only.",
                "Has nothing to show."
            ]
        );
        assert!(items_without_presentation("## Why\n").is_err());
    }
}
