// Integration tests for `s10x info`: a fake `gh` prints what the real one would after `--jq`.
mod common;
use common::{session, ATTACH, T};

// `$FAKE/gh/issue` holds the GraphQL answer; without it the issue does not exist.
const GH: &str = r#"#!/bin/sh
echo "gh $*" >> "$FAKE/log"
case "$1 $2" in
"api graphql")
  [ -f "$FAKE/gh/issue" ] || { echo "gh: Could not resolve to an Issue with the number of 9999." >&2; exit 1; }
  cat "$FAKE/gh/issue" ;;
"api --paginate") cat "$FAKE/gh/comments" 2>/dev/null; true ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
"#;

const STATUS: &str =
    "<!-- s10x-status needs_you=false -->\\n🔄 [build] 剛完成：測試通過\\n下一步：review";
const GATE: &str =
    "🟡 需要你：Gate（驗收）#42 Forty-two\\n回覆：approve\\n<!-- s10x-card stage=build -->";

/// A harness answering for issue <n> in `state` with `labels`, and for the PR lines `prs`.
fn with(n: u64, state: &str, labels: &str, prs: &[&str]) -> T {
    let t = T::new("info");
    t.tool("gh", GH);
    let mut lines = vec![
        "D\tmain".to_string(),
        format!("I\thttps://github.com/o/r/issues/{n}\t{state}\t{labels}\tTitle {n}"),
    ];
    lines.extend(prs.iter().map(|p| format!("P\t{p}")));
    t.gh("issue", &lines.join("\n"));
    t
}

fn open(n: u64, labels: &str) -> T {
    with(n, "OPEN", labels, &[])
}

/// A comment line: author, last update, id and body.
fn comment(author: &str, updated: &str, id: u64, body: &str) -> String {
    format!("{author}\t{updated}\thttps://github.com/o/r/issues/42#issuecomment-{id}\t{body}")
}

fn info(t: &T, n: &str) -> (bool, String) {
    t.s10x(&t.repo, &["info", n])
}

/// The line of `out` that starts with `name`.
fn item<'a>(out: &'a str, name: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(name))
        .unwrap_or_else(|| panic!("no {name}:\n{out}"))
}

// 印出 issue 的基本資料與階段

#[test]
fn prints_title_link_and_stage() {
    let t = open(42, "bug,stage:building");
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert!(out.starts_with("#42 Title 42\n"), "{out}");
    assert!(out.contains("https://github.com/o/r/issues/42\n"), "{out}");
    assert_eq!(item(&out, "stage"), "stage: building", "{out}");
}

#[test]
fn an_issue_without_a_stage_label_is_new() {
    let t = open(60, "");
    let (ok, out) = info(&t, "60");
    assert!(ok, "{out}");
    assert_eq!(item(&out, "stage"), "stage: new", "{out}");
}

#[test]
fn a_closed_issue_is_closed_whatever_its_labels() {
    let t = with(30, "CLOSED", "stage:shipping", &[]);
    let (ok, out) = info(&t, "30");
    assert!(ok, "{out}");
    assert_eq!(item(&out, "stage"), "stage: closed", "{out}");
}

// 印出狀態留言

#[test]
fn prints_the_latest_status_comment_without_its_marker() {
    let t = open(42, "stage:building");
    let old = STATUS.replace("測試通過", "舊的");
    t.gh(
        "comments",
        &[
            comment("o", "2026-01-02T00:00:00Z", 1, STATUS),
            comment("o", "2026-01-01T00:00:00Z", 2, &old),
        ]
        .join("\n"),
    );
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert!(
        out.contains("status comment:\n  🔄 [build] 剛完成：測試通過\n  下一步：review\n"),
        "{out}"
    );
    assert!(
        !out.contains("s10x-status") && !out.contains("舊的"),
        "{out}"
    );
}

#[test]
fn ignores_a_status_comment_from_someone_else() {
    let t = open(42, "stage:building");
    t.gh("comments", &comment("x", "2026-01-02T00:00:00Z", 1, STATUS));
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "status comment"),
        "status comment: none",
        "{out}"
    );
}

#[test]
fn approvers_come_from_the_default_branch_on_origin() {
    let t = open(42, "stage:building");
    t.write(".s10x.toml", "approvers = [\"X\"]\n");
    t.sh(
        &t.repo,
        "git add . && git commit -qm c && git push -q origin main",
    );
    t.gh("comments", &comment("x", "2026-01-02T00:00:00Z", 1, STATUS));
    let (ok, out) = info(&t, "42");
    assert!(ok && out.contains("剛完成：測試通過"), "{out}");
}

// 印出 worktree

#[test]
fn prints_the_worktree_from_any_directory() {
    let t = open(42, "stage:building");
    t.sh(
        &t.repo,
        "git worktree add -q .worktrees/s10x/42 -b s10x/42 && git worktree add -q .worktrees/other -b other",
    );
    let (ok, out) = t.s10x(&t.repo.join(".worktrees/other"), &["info", "42"]);
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "worktree"),
        "worktree: .worktrees/s10x/42",
        "{out}"
    );
}

#[test]
fn says_when_there_is_no_worktree() {
    let t = open(60, "");
    let (ok, out) = info(&t, "60");
    assert!(ok, "{out}");
    assert_eq!(item(&out, "worktree"), "worktree: none", "{out}");
}

// 印出 PR

#[test]
fn prints_the_pr_with_the_highest_number_and_its_state() {
    for (state, draft, want) in [
        ("OPEN", "true", "draft"),
        ("OPEN", "false", "open"),
        ("MERGED", "false", "merged"),
        ("CLOSED", "false", "closed"),
    ] {
        let new = format!("9\tfalse\t{state}\t{draft}\thttps://github.com/o/r/pull/9");
        let t = with(
            42,
            "OPEN",
            "stage:building",
            &[
                "7\tfalse\tCLOSED\tfalse\thttps://github.com/o/r/pull/7",
                &new,
            ],
        );
        let (ok, out) = info(&t, "42");
        assert!(ok, "{out}");
        assert_eq!(
            item(&out, "PR"),
            format!("PR: https://github.com/o/r/pull/9 ({want})"),
            "{out}"
        );
    }
}

#[test]
fn ignores_a_pr_from_a_fork() {
    let t = with(
        42,
        "OPEN",
        "stage:building",
        &["8\ttrue\tOPEN\tfalse\thttps://github.com/o/r/pull/8"],
    );
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert_eq!(item(&out, "PR"), "PR: none", "{out}");
}

#[test]
fn says_when_there_is_no_pr() {
    let t = open(60, "");
    let (ok, out) = info(&t, "60");
    assert!(ok, "{out}");
    assert_eq!(item(&out, "PR"), "PR: none", "{out}");
}

// 印出等回覆的卡片

/// An earlier Gate card, then the latest Gate card, then someone else's card.
fn cards() -> String {
    [
        comment(
            "o",
            "2026-01-01T00:00:00Z",
            1,
            &GATE.replace("Gate", "Gate 舊的"),
        ),
        comment("o", "2026-01-02T00:00:00Z", 2, GATE),
        comment(
            "x",
            "2026-01-03T00:00:00Z",
            3,
            &GATE.replace("Gate", "假的"),
        ),
    ]
    .join("\n")
}

#[test]
fn prints_the_first_line_and_link_of_the_card_waiting_for_a_reply() {
    let t = open(42, "stage:building,needs:human");
    t.gh("comments", &cards());
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert!(
        out.contains("card waiting for a reply: 🟡 需要你：Gate（驗收）#42 Forty-two\n  https://github.com/o/r/issues/42#issuecomment-2\n"),
        "{out}"
    );
    assert!(
        !out.contains("s10x-card") && !out.contains("回覆：approve"),
        "{out}"
    );
}

#[test]
fn an_answered_card_does_not_wait() {
    let t = open(42, "stage:building");
    t.gh("comments", &cards());
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "card waiting for a reply"),
        "card waiting for a reply: none",
        "{out}"
    );
}

#[test]
fn says_when_needs_human_has_no_card_from_an_approver() {
    let t = open(42, "stage:building,needs:human");
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "card waiting for a reply"),
        "card waiting for a reply: none",
        "{out}"
    );
}

// 印出接上 session 的指令

#[test]
fn prints_the_attach_command_of_a_running_session() {
    let t = open(42, "stage:building");
    t.profile(ATTACH);
    let mut kid = session(&t.repo, 42, "r-42-abc", true);
    let (ok, out) = info(&t, "42");
    // Without `attach` or a launcher there is nothing to attach with.
    t.profile("attach = 'zmx attach {session}'\n");
    let (_, bare) = info(&t, "42");
    kid.kill().ok();
    kid.wait().ok();
    assert!(ok, "{out}");
    assert_eq!(
        item(&out, "session"),
        "session: zmx attach r-42-abc",
        "{out}"
    );
    assert!(!bare.contains("zmx attach"), "{bare}");
}

#[test]
fn prints_no_attach_command_without_a_running_session() {
    let t = open(60, "");
    t.profile(ATTACH);
    let (ok, out) = info(&t, "60");
    assert!(ok && !out.contains("session"), "{out}");
    session(&t.repo, 60, "r-60-abc", false).wait().ok();
    let (ok, out) = info(&t, "60");
    assert!(ok && !out.contains("session"), "{out}");
}

// issue 不存在

#[test]
fn fails_when_the_issue_does_not_exist() {
    let t = open(42, "");
    t.gh("issue", "");
    let (ok, out) = info(&t, "9999");
    assert!(!ok && out.contains("cannot find issue #9999"), "{out}");
}

#[test]
fn fails_when_the_number_is_not_a_number() {
    let t = open(42, "");
    let (ok, out) = info(&t, "abc");
    assert!(
        !ok && out.contains("the issue number must be a number"),
        "{out}"
    );
    assert_eq!(t.log(), "", "gh ran");
    let (ok, out) = t.s10x(&t.repo, &["info"]);
    assert!(!ok && out.contains("s10x info <ISSUE>"), "{out}");
}

// 只讀取

#[test]
fn changes_nothing() {
    let t = open(42, "stage:building,needs:human");
    t.gh("comments", &cards());
    t.profile(ATTACH);
    let before = t.snapshot();
    let (ok, out) = info(&t, "42");
    assert!(ok, "{out}");
    assert_eq!(t.snapshot(), before);
    // Only the two reads reach GitHub, both on origin's host.
    let log = t.log();
    let calls: Vec<&str> = log.lines().filter(|l| l.starts_with("gh ")).collect();
    assert_eq!(calls.len(), 2, "{log}");
    assert!(calls.iter().all(|l| l.starts_with("gh api ")), "{log}");
    assert_eq!(log.matches("--hostname github.com").count(), 2, "{log}");
    assert!(
        !["-X", "--method", "mutation"]
            .iter()
            .any(|w| log.contains(w)),
        "{log}"
    );
}
