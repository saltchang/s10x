//! `s10x _test-changes` and `s10x _check-report`, run against real git repos and files.
use std::{fs, path::PathBuf, process::Command};

const BASE: &str = "describe('login', () => {
  it('accepts a valid token', () => {
    expect(login('ok')).toBe(true);
  });

  it('rejects an empty token', () => {
    expect(login('')).toBe(false);
  });
});
";

struct Repo(PathBuf);

impl Repo {
    /// A repo with `files` committed on main and a `feature` branch checked out.
    fn new(tag: &str, files: &[(&str, &str)]) -> Repo {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("report-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let r = Repo(dir);
        r.git(&["init", "-q", "-b", "main"]);
        for (k, v) in [
            ("user.email", "test@example.com"),
            ("user.name", "test"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            r.git(&["config", k, v]);
        }
        for (p, t) in files {
            r.write(p, t);
        }
        r.commit("base");
        r.git(&["switch", "-qc", "feature"]);
        r
    }
    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .args(args)
            .current_dir(&self.0)
            .status()
            .unwrap();
        assert!(ok.success(), "git {args:?}");
    }
    fn write(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn commit(&self, msg: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", msg, "--allow-empty"]);
    }
    fn count(&self) -> String {
        self.commit("change");
        let o = Command::new(env!("CARGO_BIN_EXE_s10x"))
            .args(["_test-changes", "main"])
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
}

fn js(tag: &str, new: &str) -> String {
    let r = Repo::new(tag, &[("src/login.test.js", BASE)]);
    r.write("src/login.test.js", new);
    r.count()
}

#[test]
fn a_new_skip_counts_as_one_skip() {
    let extra = "});\n\n  it.skip('flaky', () => {\n    expect(1).toBe(1);\n  });\n";
    assert_eq!(
        js("skip", &BASE.replacen("});\n", extra, 1)),
        "deleted=0 skipped=1 assertions_changed=0"
    );
}

#[test]
fn turning_a_test_into_a_skip_or_todo_counts_only_as_a_skip() {
    let skip = BASE.replace("it('rejects", "it.skip('rejects");
    assert_eq!(
        js("to-skip", &skip),
        "deleted=0 skipped=1 assertions_changed=0"
    );
    let todo = BASE.replace(
        "it('rejects an empty token', () => {\n    expect(login('')).toBe(false);\n  });",
        "it.todo('rejects an empty token');",
    );
    assert_eq!(
        js("to-todo", &todo),
        "deleted=0 skipped=1 assertions_changed=0"
    );
}

#[test]
fn a_diff_header_inside_an_added_line_does_not_split_the_file() {
    let new = BASE
        .replace(
            "describe('login', () => {\n",
            "describe('login', () => {\n  const header = 'diff --git a/x b/x';\n",
        )
        .replace(
            "\n  it('rejects an empty token', () => {\n    expect(login('')).toBe(false);\n  });\n",
            "",
        );
    assert_eq!(
        js("header-in-line", &new),
        "deleted=1 skipped=0 assertions_changed=0"
    );
}

#[test]
fn deleting_a_test_file_or_block_counts_as_deletion() {
    let r = Repo::new("rm-file", &[("src/login.test.js", BASE)]);
    r.git(&["rm", "-q", "src/login.test.js"]);
    assert_eq!(r.count(), "deleted=2 skipped=0 assertions_changed=0");
    let block =
        "\n  it('rejects an empty token', () => {\n    expect(login('')).toBe(false);\n  });\n";
    assert_eq!(
        js("rm-block", &BASE.replace(block, "")),
        "deleted=1 skipped=0 assertions_changed=0"
    );
}

#[test]
fn modifying_or_deleting_an_assertion_counts_as_one_change() {
    let changed = BASE.replace("toBe(false)", "toBeFalsy()");
    assert_eq!(
        js("edit-expect", &changed),
        "deleted=0 skipped=0 assertions_changed=1"
    );
    let gone = BASE.replace("    expect(login('')).toBe(false);\n", "");
    assert_eq!(
        js("rm-expect", &gone),
        "deleted=0 skipped=0 assertions_changed=1"
    );
}

#[test]
fn adding_tests_or_changing_no_test_counts_nothing() {
    let r = Repo::new(
        "add",
        &[
            ("src/login.test.js", BASE),
            (
                "docs/specs/login.md",
                "it('is not a test', () => {\n  expect(1);\n});\n",
            ),
        ],
    );
    let more =
        "});\n\n  it('trims the token', () => {\n    expect(login(' ok ')).toBe(true);\n  });\n";
    r.write("src/login.test.js", &BASE.replacen("});\n", more, 1));
    r.write(
        "test/new.test.js",
        "it('works', () => {\n  expect(1).toBe(1);\n});\n",
    );
    r.write(
        "src/login.js",
        "export const login = (t) => t === \"ok\";\n",
    );
    r.git(&["rm", "-q", "docs/specs/login.md"]);
    let names = "});\n\n  it('names skips', () => {\n    expect(label(\"it.skip('x')\")).toBe('skip');\n  });\n";
    r.write("src/other.test.js", &BASE.replacen("});\n", names, 1));
    assert_eq!(r.count(), "deleted=0 skipped=0 assertions_changed=0");
}

#[test]
fn test_changes_synced_from_the_default_branch_are_not_counted() {
    let r = Repo::new("synced", &[("src/login.test.js", BASE)]);
    r.write(
        "src/login.js",
        "export const login = (t) => t === \"ok\";\n",
    );
    r.commit("feature work");
    r.git(&["switch", "-q", "main"]);
    r.git(&["rm", "-q", "src/login.test.js"]);
    r.commit("main deletes a test");
    r.git(&["switch", "-q", "feature"]);
    r.git(&["merge", "-q", "--no-edit", "main"]);
    assert_eq!(r.count(), "deleted=0 skipped=0 assertions_changed=0");
}

#[test]
fn python_skips_and_deleted_tests_are_counted() {
    let py = "def test_ok():\n    assert login(\"ok\")\n\n\ndef test_empty():\n    assert not login(\"\")\n";
    let r = Repo::new("py", &[("tests/test_login.py", py)]);
    r.write(
        "tests/test_login.py",
        "@pytest.mark.skip\ndef test_ok():\n    assert login(\"ok\")\n",
    );
    assert_eq!(r.count(), "deleted=1 skipped=1 assertions_changed=0");
}

#[test]
fn check_report_names_items_without_a_presentation() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("report-check.md");
    let run = |text: &str| {
        fs::write(&file, text).unwrap();
        Command::new(env!("CARGO_BIN_EXE_s10x"))
            .args(["_check-report", file.to_str().unwrap()])
            .output()
            .unwrap()
    };
    let ok = run("## Changes\n\n- Adds a screen.\n\n  ![](a.png)\n\n## Verification\n");
    assert!(ok.status.success());
    let bad = run("## Changes\n\n- Adds a skill.\n\n  Proof: a test.\n");
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("- Adds a skill."));
}
