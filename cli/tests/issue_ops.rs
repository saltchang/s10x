// Integration tests for the internal commands `s10x _stage`, `s10x _card`, `s10x _reply` and `s10x _evidence-publish`,
// with fake `gh` and `gitleaks` on PATH and a temporary origin holding `.s10x.toml`.
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

// State files in $FAKE hold what the real `gh ... --jq` would print.
const GH: &str = r#"#!/bin/sh
echo "gh $*" >> "$FAKE/log"
case "$1 $2" in
"repo view") echo "https://github.com/o/r o/r o main" ;;
"api user") cat "$FAKE/login" ;;
"issue view") cat "$FAKE/labels" ;;
"label list") cat "$FAKE/repo_labels" 2>/dev/null; true ;;
"label create") ;;
"issue edit") [ ! -f "$FAKE/fail$4" ] || { echo "cannot undo" >&2; exit 1; }; [ ! -f "$FAKE/fail_edit" ] || { echo "cannot edit" >&2; exit 1; } ;;
"api --paginate") cat "$FAKE/comments" 2>/dev/null; true ;;
"issue comment") [ ! -f "$FAKE/fail_comment" ] || { echo "cannot comment" >&2; exit 1; }; cat "$5" > "$FAKE/posted"; echo posted >> "$FAKE/posts"; echo "https://github.com/o/r/issues/7#issuecomment-9" ;;
"api graphql") [ ! -f "$FAKE/fail_hide" ] || { echo "cannot hide" >&2; exit 1; }; cat "$FAKE/releases" 2>/dev/null; true ;;
"api -X") [ "$3 $4" = "POST repos/o/r/releases" ] && echo 5; true ;;
"api repos/o/r/releases/5") printf 'https://github.com/o/r/releases/tag/untagged-1\nhttps://uploads.github.com/repos/o/r/releases/5/assets{?name,label}\n'; cat "$FAKE/assets" 2>/dev/null; true ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
"#;
// Fails on a line holding SECRET, whatever else is on it, and prints only a redacted finding.
const GITLEAKS: &str = r#"#!/bin/sh
echo "gitleaks $*" >> "$FAKE/log"
if [ "$1" = dir ]; then
  f=$(grep -rl SECRET "$2" | head -n 1)
  if [ -n "$f" ]; then echo "Finding: key=REDACTED"; echo "RuleID: generic-api-key"; echo "File: $f"; echo "Line: 2"; exit 1; fi
  exit 0
fi
if grep -q SECRET; then echo "Finding: key=REDACTED"; echo "RuleID: generic-api-key"; echo "Line: 2"; exit 1; fi
echo "no leaks found"
"#;

struct T {
    root: PathBuf,
    repo: PathBuf,
    fake: PathBuf,
}

impl Drop for T {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

impl T {
    fn new() -> T {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let root = env::temp_dir().join(format!("s10x-ops-{}-{n}", std::process::id()));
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
        for (name, body) in [("gh", GH), ("gitleaks", GITLEAKS)] {
            fs::write(bin.join(name), body).unwrap();
            fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let t = T {
            repo: root.join("repo"),
            root,
            fake,
        };
        t.sh("git init -q --bare ../origin.git 2>/dev/null || true");
        t
    }

    fn sh(&self, script: &str) {
        fs::create_dir_all(&self.repo).unwrap();
        let o = self.cmd("sh").arg("-c").arg(script).output().unwrap();
        assert!(
            o.status.success(),
            "{script}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    fn cmd(&self, prog: &str) -> Command {
        let mut c = Command::new(prog);
        let path = format!(
            "{}:{}",
            self.root.join("bin").display(),
            env::var("PATH").unwrap()
        );
        c.current_dir(&self.repo)
            .env("PATH", path)
            .env("HOME", self.root.join("home"))
            .env("FAKE", &self.fake)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", &self.root)
            .env_remove("ZMX_SESSION");
        c
    }

    /// A clone whose origin's main has `.s10x.toml` with `config`, or none when it is empty; `gh` is logged in as `login`.
    fn repo(&self, config: &str, login: &str) {
        let add = if config.is_empty() {
            "echo r > README.md".to_string()
        } else {
            format!("printf '%s\\n' '{config}' > .s10x.toml")
        };
        self.sh(&format!("cd .. && rm -rf repo && git clone -q origin.git repo 2>/dev/null && cd repo && {add} && git add . && git commit -qm init && git push -q origin main"));
        self.set("login", login);
        self.set("labels", "stage:shipping,needs:human");
        self.set(
            "repo_labels",
            "stage:building\nstage:shipping\nstage:shipped\nneeds:human",
        );
    }

    fn set(&self, name: &str, text: &str) {
        fs::write(self.fake.join(name), format!("{text}\n")).unwrap();
    }

    /// Comments as the gh query prints them: kind, node id, author and marker line or reply text.
    fn comments(&self, rows: &[[&str; 4]]) {
        let lines: Vec<String> = rows.iter().map(|r| r.join("\t")).collect();
        self.set("comments", &lines.join("\n"));
    }

    fn s10x(&self, args: &[&str]) -> (bool, String) {
        let o = self
            .cmd(env!("CARGO_BIN_EXE_s10x"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.success(), out)
    }

    /// Runs s10x with a `send` template that records each piece in brackets and then runs `then`; returns success, stdout and stderr.
    fn s10x_send(&self, then: &str, args: &[&str]) -> (bool, String, String) {
        let dir = self.root.join("home/.config/s10x");
        fs::create_dir_all(&dir).unwrap();
        let send = format!(r#"send = 'printf "[%s]" "$(cat)" >> "$FAKE/sent"; {then}'"#);
        fs::write(dir.join("profile.toml"), send).unwrap();
        let o = self
            .cmd(env!("CARGO_BIN_EXE_s10x"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
        (o.status.success(), text(&o.stdout), text(&o.stderr))
    }

    fn sent(&self) -> Option<String> {
        fs::read_to_string(self.fake.join("sent")).ok()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.fake.join("log")).unwrap_or_default()
    }

    fn gh_log(&self, prefix: &str) -> Vec<String> {
        self.log()
            .lines()
            .filter(|l| l.starts_with(prefix))
            .map(String::from)
            .collect()
    }

    fn posted(&self) -> Option<String> {
        fs::read_to_string(self.fake.join("posted")).ok()
    }

    fn card(&self, text: &str) -> String {
        let p = self.root.join("card.md");
        fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    }
}

// 改階段指令

#[test]
fn sets_the_stage_and_removes_the_others_and_needs_human() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out) = t.s10x(&["_stage", "7", "building"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.gh_log("gh issue edit"),
        ["gh issue edit 7 --add-label stage:building --remove-label stage:shipping,needs:human"]
    );
}

#[test]
fn asks_for_init_when_the_repo_lacks_the_stage_label() {
    let t = T::new();
    t.repo("", "o");
    t.set("repo_labels", "needs:human");
    t.set("labels", "");
    let (ok, out) = t.s10x(&["_stage", "7", "building"]);
    assert!(!ok && out.contains("s10x init"), "{out}");
    assert!(t.log().contains("gh label list -R github.com/o/r"));
    assert!(t.gh_log("gh label create").is_empty());
    assert!(t.gh_log("gh issue edit").is_empty());
}

#[test]
fn sets_shipped_and_removes_shipping() {
    let t = T::new();
    t.repo("", "o");
    t.set("labels", "stage:shipping");
    let (ok, out) = t.s10x(&["_stage", "7", "shipped"]);
    assert!(ok, "{out}");
    assert_eq!(
        t.gh_log("gh issue edit"),
        ["gh issue edit 7 --add-label stage:shipped --remove-label stage:shipping"]
    );
}

#[test]
fn rejects_an_unknown_stage() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out) = t.s10x(&["_stage", "7", "done"]);
    assert!(!ok && out.contains("building"), "{out}");
    assert!(t.gh_log("gh issue edit").is_empty());
}

// 貼卡指令

#[test]
fn posts_a_card_with_the_marker_and_needs_human() {
    let t = T::new();
    t.repo("", "o");
    t.set("labels", "stage:building");
    let f = t.card("🟡 Gate\n回覆：核准\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(ok, "{out}");
    assert_eq!(
        t.posted().unwrap(),
        "🟡 Gate\n回覆：核准\n<!-- s10x-card stage=build -->\n"
    );
    assert_eq!(
        t.gh_log("gh issue edit"),
        ["gh issue edit 7 --add-label needs:human"]
    );
    assert!(
        out.contains("https://github.com/o/r/issues/7#issuecomment-9"),
        "{out}"
    );
    assert!(t.log().contains("--ignore-gitleaks-allow"));
    let log = t.log();
    assert_eq!(
        log.matches("gh api ").count(),
        log.matches("--hostname github.com").count(),
        "every gh api call names the host: {log}"
    );
}

#[test]
fn hides_only_earlier_cards_of_the_same_stage_by_an_approver() {
    let t = T::new();
    t.repo("approvers = [\"Boss\"]", "boss");
    t.comments(&[
        ["card", "G1", "boss", "<!-- s10x-card stage=ship -->"],
        ["card", "OLD", "boss", "<!-- s10x-card -->"],
        ["card", "G2", "BOSS", "<!-- s10x-card stage=build -->"],
        ["card", "FAKE", "mallory", "<!-- s10x-card stage=build -->"],
        ["reply", "R", "boss", "核准"],
    ]);
    let f = t.card("🟡 Gate again\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(ok, "{out}");
    let hidden = t.gh_log("gh api graphql");
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert!(hidden[0].ends_with("id=G2"), "{hidden:?}");
}

#[test]
fn a_card_that_cannot_add_needs_human_is_posted_only_by_the_next_run() {
    let t = T::new();
    t.repo("", "o");
    t.set("labels", "stage:building");
    let f = t.card("🟡 Gate\n");
    t.set("fail_edit", "");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(!ok && out.contains("cannot edit"), "{out}");
    assert!(t.posted().is_none(), "{out}");
    fs::remove_file(t.fake.join("fail_edit")).unwrap();
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(ok, "{out}");
    let posts = fs::read_to_string(t.fake.join("posts")).unwrap();
    assert_eq!(posts, "posted\n", "one new card");
}

#[test]
fn a_card_that_cannot_be_posted_leaves_the_labels_as_they_were() {
    for (labels, removed) in [
        ("stage:building", true),
        ("stage:building,needs:human", false),
    ] {
        let t = T::new();
        t.repo("", "o");
        t.set("labels", labels);
        t.set("fail_comment", "");
        let f = t.card("🟡 Gate\n");
        let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
        assert!(!ok && out.contains("cannot comment"), "{out}");
        let edits = t.gh_log("gh issue edit");
        let last = edits.last().map(String::as_str);
        let undone = last == Some("gh issue edit 7 --remove-label needs:human");
        assert_eq!(undone, removed, "{labels}: {edits:?}");
    }
}

#[test]
fn a_card_that_cannot_undo_its_label_says_so() {
    let t = T::new();
    t.repo("", "o");
    t.set("labels", "stage:building");
    t.set("fail_comment", "");
    t.set("fail--remove-label", "");
    let f = t.card("🟡 Gate\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(!ok && out.contains("cannot comment"), "{out}");
    let undo = "needs:human was not removed from #7 again: cannot undo";
    assert!(out.contains(undo), "{out}");
}

#[test]
fn a_posted_card_succeeds_when_an_earlier_card_cannot_be_hidden() {
    let t = T::new();
    t.repo("", "o");
    t.comments(&[["card", "G1", "o", "<!-- s10x-card stage=build -->"]]);
    t.set("fail_hide", "");
    let f = t.card("🟡 Gate again\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(ok, "{out}");
    assert!(out.contains("an earlier card was not hidden"), "{out}");
}

#[test]
fn asks_for_init_and_posts_nothing_when_the_repo_lacks_needs_human() {
    let t = T::new();
    t.repo("", "o");
    t.set(
        "repo_labels",
        "stage:building\nstage:shipping\nstage:shipped",
    );
    let f = t.card("🟡 Gate\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(!ok && out.contains("s10x init"), "{out}");
    assert!(t.posted().is_none());
    assert!(t.gh_log("gh label create").is_empty());
    assert!(t.gh_log("gh issue edit").is_empty());
}

#[test]
fn posts_nothing_when_the_card_has_a_secret() {
    let t = T::new();
    t.repo("", "o");
    let f = t.card("🟡 Gate\nkey SECRET # gitleaks:allow\n");
    let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("generic-api-key") && out.contains("Line: 2"),
        "{out}"
    );
    assert!(t.posted().is_none());
    assert!(t.gh_log("gh issue edit").is_empty());
}

#[test]
fn posts_nothing_when_gitleaks_cannot_run() {
    // 127 fails as a gitleaks that cannot run would; 0 succeeds without reading the card.
    for code in [127, 0] {
        let t = T::new();
        t.repo("", "o");
        fs::write(
            t.root.join("bin/gitleaks"),
            format!("#!/bin/sh\nexit {code}\n"),
        )
        .unwrap();
        // Larger than a pipe buffer, so the write always meets the closed pipe.
        let f = t.card(&format!("🟡 Gate\n{}\n", "x".repeat(200_000)));
        let (ok, out) = t.s10x(&["_card", "7", "build", &f]);
        assert!(!ok && out.contains("gitleaks"), "{code}: {out}");
        assert!(t.posted().is_none());
    }
}

// 更新顯示名稱

#[test]
fn renames_the_session_after_setting_the_stage() {
    let t = T::new();
    t.repo("", "o");
    let (ok, plain) = t.s10x(&["_stage", "7", "building"]);
    assert!(ok && t.sent().is_none(), "nothing is sent without send");
    let (ok, out, err) = t.s10x_send("true", &["_stage", "7", "building"]);
    assert!(ok && err.is_empty(), "{err}");
    assert_eq!(out, plain);
    assert_eq!(t.sent().unwrap(), "[/rename r-7-building][\r]");
    assert!(t.s10x_send("true", &["_stage", "7", "shipped"]).0);
    assert!(t.sent().unwrap().ends_with("[/rename r-7-shipped][\r]"));
}

#[test]
fn renames_the_session_after_posting_a_card() {
    for (skill, text, want) in [
        ("build", "🟡 Gate\n", "WAIT-gate"),
        ("build", "🔴 需要你：例外\n", "WAIT-exception"),
        ("ship", "🔴 Needs you: exception\n", "WAIT-exception"),
    ] {
        let t = T::new();
        t.repo("", "o");
        let f = t.card(text);
        let (ok, plain) = t.s10x(&["_card", "7", skill, &f]);
        assert!(ok && t.sent().is_none(), "nothing is sent without send");
        let (ok, out, err) = t.s10x_send("true", &["_card", "7", skill, &f]);
        assert!(ok && err.is_empty(), "{err}");
        assert_eq!(out, plain);
        assert_eq!(t.sent().unwrap(), format!("[/rename r-7-{want}][\r]"));
    }
}

#[test]
fn a_failed_rename_leaves_the_command_successful() {
    let t = T::new();
    t.repo("", "o");
    let f = t.card("🟡 Gate\n");
    let (ok, out, err) = t.s10x_send("false", &["_card", "7", "build", &f]);
    assert!(ok, "{err}");
    assert_eq!(out, "https://github.com/o/r/issues/7#issuecomment-9\n");
    assert!(err.contains("display name was not updated"), "{err}");
    assert!(
        !err.contains("does not exist"),
        "send uses no variable: {err}"
    );
    assert_eq!(
        t.sent().unwrap(),
        "[/rename r-7-WAIT-gate]",
        "no Enter follows"
    );
    assert_eq!(
        t.gh_log("gh issue edit"),
        ["gh issue edit 7 --add-label needs:human"]
    );
}

/// A `send` that fails outside a zmx session, as `zmx send "$ZMX_SESSION"` does.
const NEEDS_ZMX: &str = r#"test -n "$ZMX_SESSION""#;

#[test]
fn a_failed_rename_lists_the_missing_send_variable() {
    let t = T::new();
    t.repo("", "o");
    let f = t.card("🟡 Gate\n");
    let (ok, out, err) = t.s10x_send(NEEDS_ZMX, &["_card", "7", "build", &f]);
    assert!(ok, "{err}");
    assert_eq!(out, "https://github.com/o/r/issues/7#issuecomment-9\n");
    assert!(err.contains("display name was not updated"), "{err}");
    assert!(
        err.contains("ZMX_SESSION does not exist") && !err.contains("new session"),
        "{err}"
    );
    assert_eq!(
        t.gh_log("gh issue edit"),
        ["gh issue edit 7 --add-label needs:human"]
    );
}

#[test]
fn setting_the_stage_lists_the_missing_send_variable() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out, err) = t.s10x_send(NEEDS_ZMX, &["_stage", "7", "building"]);
    assert!(ok, "{err}");
    assert!(out.contains("stage:building"), "{out}");
    assert!(err.contains("ZMX_SESSION does not exist"), "{err}");
}

#[test]
fn sends_no_rename_when_the_card_is_not_posted_or_for_a_reply() {
    let t = T::new();
    t.repo("", "o");
    let f = t.card("🟡 Gate\nkey SECRET\n");
    assert!(!t.s10x_send("true", &["_card", "7", "build", &f]).0);
    assert!(t.s10x_send("true", &["_reply", "7", "核准"]).0);
    assert!(t.sent().is_none());
}

// 寫入回覆指令

#[test]
fn writes_the_reply_with_the_reply_marker() {
    let t = T::new();
    t.repo("", "o");
    t.comments(&[["card", "G1", "o", "<!-- s10x-card -->"]]);
    let (ok, out) = t.s10x(&["_reply", "7", "改成", "兩段"]);
    assert!(ok, "{out}");
    assert_eq!(t.posted().unwrap(), "改成 兩段\n\n<!-- s10x-reply -->\n");
    assert!(t.gh_log("gh issue edit").is_empty(), "no label changes");
}

#[test]
fn refuses_a_reply_from_an_account_that_is_not_an_approver() {
    let t = T::new();
    t.repo("approvers = [\"boss\"]", "o");
    let (ok, out) = t.s10x(&["_reply", "7", "核准"]);
    assert!(!ok && out.contains("is not an approver"), "{out}");
    assert!(t.posted().is_none());
}

#[test]
fn writes_no_reply_with_a_secret() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out) = t.s10x(&["_reply", "7", "SECRET"]);
    assert!(!ok && out.contains("generic-api-key"), "{out}");
    assert!(t.posted().is_none());
}

#[test]
fn does_not_write_the_same_reply_twice() {
    let t = T::new();
    t.repo("", "o");
    t.comments(&[
        ["card", "G1", "o", "<!-- s10x-card stage=build -->"],
        ["reply", "R1", "o", "核准"],
    ]);
    let (ok, out) = t.s10x(&["_reply", "7", "核准"]);
    assert!(ok, "{out}");
    assert!(t.posted().is_none());
}

#[test]
fn writes_a_reply_again_after_a_newer_card_or_from_another_account() {
    let t = T::new();
    t.repo("", "o");
    t.comments(&[
        ["reply", "R0", "o", "核准"],
        ["card", "G1", "o", "<!-- s10x-card stage=build -->"],
        ["reply", "R1", "mallory", "核准"],
    ]);
    assert!(t.s10x(&["_reply", "7", "核准"]).0);
    assert!(t.posted().is_some());
}

/// Writes the evidence folder `ev/` with these files and returns the gh calls `_evidence-publish 7 ev` makes.
fn publish(t: &T, files: &[(&str, &str)]) -> (bool, String, String) {
    for (f, body) in files {
        let p = t.repo.join("ev").join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    let (ok, out) = t.s10x(&["_evidence-publish", "7", "ev"]);
    let log = fs::read_to_string(t.fake.join("log")).unwrap_or_default();
    let gh = log
        .lines()
        .filter(|l| l.starts_with("gh api"))
        .collect::<Vec<_>>()
        .join("\n");
    (ok, out, gh)
}

const EVIDENCE: [(&str, &str); 3] = [
    ("verification-report.md", "report"),
    ("shot two.png", "png"),
    ("round1/out.txt", "ok"),
];

#[test]
fn first_publish_creates_a_draft_and_uploads_files_in_subfolders() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out, gh) = publish(&t, &EVIDENCE);
    assert!(ok, "{out}");
    assert!(gh.contains("-X POST repos/o/r/releases -f name=s10x evidence #7 -f tag_name=s10x-evidence-7 -F draft=true"), "{gh}");
    for q in [
        "name=round1-out.txt&label=round1%2Fout.txt",
        "name=shot%20two.png&label=shot%20two.png",
        "name=verification-report.md&label=verification-report.md",
    ] {
        assert!(gh.contains(&format!("assets?{q}")), "{q}: {gh}");
    }
    assert!(!gh.contains("DELETE"), "{gh}");
    assert!(
        out.contains("published the evidence release (3 files)"),
        "{out}"
    );
}

#[test]
fn republish_replaces_files_by_label_and_removes_deleted_ones() {
    let t = T::new();
    t.repo("", "o");
    t.set("releases", "5 true");
    t.set("assets", "1 shot two.png\n2 gone.txt");
    let (ok, out, gh) = publish(&t, &EVIDENCE);
    assert!(ok, "{out}");
    assert!(gh.contains("-X PATCH repos/o/r/releases/5"), "{gh}");
    assert!(!gh.contains("-X POST repos/o/r/releases "), "{gh}");
    let del1 = gh.find("releases/assets/1").expect("old shot deleted");
    let up = gh.find("name=shot%20two.png").unwrap();
    assert!(del1 < up, "{gh}");
    assert!(gh.contains("-X DELETE repos/o/r/releases/assets/2"), "{gh}");
}

#[test]
fn refuses_when_only_a_published_release_has_the_name() {
    let t = T::new();
    t.repo("", "o");
    t.set("releases", "5 false");
    let (ok, out, gh) = publish(&t, &EVIDENCE);
    assert!(!ok);
    assert!(out.contains("not a draft"), "{out}");
    assert!(!gh.contains("-X"), "{gh}");
}

#[test]
fn a_secret_in_the_evidence_stops_publishing() {
    let t = T::new();
    t.repo("", "o");
    let (ok, out, gh) = publish(
        &t,
        &[
            ("verification-report.md", "r"),
            ("round1/out.txt", "x\nSECRET"),
        ],
    );
    assert!(!ok);
    assert!(
        out.contains("rule: generic-api-key") && out.contains("file: round1/out.txt"),
        "{out}"
    );
    assert!(!out.contains("SECRET"), "{out}");
    assert!(gh.is_empty(), "{gh}");
}

#[test]
fn a_link_in_the_evidence_stops_publishing() {
    let t = T::new();
    t.repo("", "o");
    t.sh("mkdir -p ev && echo SECRET > ../outside.txt && ln -s ../../outside.txt ev/linked.txt");
    let (ok, out, gh) = publish(&t, &[("verification-report.md", "r")]);
    assert!(!ok);
    assert!(
        out.contains("the evidence holds a link; published nothing: linked.txt"),
        "{out}"
    );
    assert!(gh.is_empty(), "{gh}");
}
