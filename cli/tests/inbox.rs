// Integration tests for `s10x inbox` and `s10x inbox --push`.
mod common;
use common::{session, session_of, ATTACH, T};
use std::{
    fs,
    process::Child,
    time::{SystemTime, UNIX_EPOCH},
};

const DISCORD: &str = "https://discord.com/api/webhooks/123/TOKENTOKEN";
const SLACK: &str = "https://hooks.slack.com/services/T0/B0/TOKENTOKEN";

/// Epoch seconds `minutes` ago.
fn ago(minutes: u64) -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs() - minutes * 60
}

/// A status comment line: issue, author, minutes since its last update, whether it needs you.
fn status(n: u64, author: &str, minutes: u64, needs_you: bool) -> String {
    format!(
        "C\t{n}\t{author}\t{}\t<!-- s10x-status needs_you={needs_you} -->\\n🔄 [building] 剛完成：測試通過\\n下一步：review",
        ago(minutes)
    )
}

fn issue(n: u64, labels: &str, title: &str) -> String {
    format!("I\t{n}\thttps://github.com/o/r/issues/{n}\t{labels}\t{title}")
}

fn labeled(n: u64, label: &str, minutes: u64) -> String {
    format!("L\t{n}\t{label}\t{}", ago(minutes))
}

/// A harness whose repo list holds its repo, which GitHub answers for with `lines`.
fn with(lines: &[String]) -> T {
    let t = T::new("inbox");
    set(&t, lines);
    repos(&t, &[t.repo.to_str().unwrap()]);
    t
}

fn set(t: &T, lines: &[String]) {
    t.gh("inbox_repo", &lines.join("\n"));
}

fn repos(t: &T, paths: &[&str]) {
    let dir = t.root.join("home/.config/s10x");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("repos"), paths.join("\n") + "\n").unwrap();
}

fn inbox(t: &T) -> (bool, String) {
    t.s10x(&t.root, &["inbox"])
}

fn push(t: &T) -> (bool, String) {
    t.s10x(&t.root, &["inbox", "--push"])
}

/// Points the profile at a file holding `url`.
fn webhook(t: &T, url: &str) {
    webhook_and(t, url, "");
}

/// As `webhook`, with `extra` as the rest of the profile.
fn webhook_and(t: &T, url: &str, extra: &str) {
    let file = t.root.join("home/webhook");
    fs::write(&file, format!("{url}\n")).unwrap();
    t.profile(&format!(
        "push_webhook_file = \"{}\"\n{extra}",
        file.display()
    ));
}

/// What curl was sent on stdin since the last call; empty when curl did not run.
fn sent(t: &T) -> String {
    let p = t.fake.join("curl.stdin");
    let text = fs::read_to_string(&p).unwrap_or_default();
    fs::remove_file(p).ok();
    text
}

/// The lines of `out` under the list titled `title`.
fn section<'a>(out: &'a str, title: &str) -> String {
    out.lines()
        .skip_while(|l| !l.starts_with(title))
        .skip(1)
        .take_while(|l| l.starts_with(' '))
        .collect::<Vec<&'a str>>()
        .join("\n")
}

fn waiting_card() -> Vec<String> {
    vec![
        issue(42, "stage:building,needs:human", "Forty-two"),
        labeled(42, "needs:human", 180),
    ]
}

// 列出已開始的 issue

#[test]
fn lists_work_in_progress_with_its_status_comment() {
    let t = with(&[
        issue(47, "stage:building", "Forty-seven"),
        status(47, "o", 60, false),
    ]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(out.contains("Waiting for you (0)"), "{out}");
    assert!(out.contains("In progress (1)"), "{out}");
    let doing = section(&out, "In progress");
    assert!(doing.contains("o/r #47 Forty-seven"), "{out}");
    assert!(doing.contains("剛完成：測試通過"), "{out}");
    assert!(!out.contains("s10x-status"), "{out}");
}

#[test]
fn ignores_a_status_comment_from_someone_else() {
    let t = with(&[
        issue(47, "stage:building", "Forty-seven"),
        labeled(47, "stage:building", 10),
        status(47, "stranger", 5, true),
    ]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(out.contains("Waiting for you (0)"), "{out}");
    let doing = section(&out, "In progress");
    assert!(
        doing.contains("#47") && doing.contains("[building]"),
        "{out}"
    );
    assert!(!out.contains("剛完成"), "{out}");
}

#[test]
fn listed_approvers_write_status_comments() {
    let t = with(&[issue(39, "", "Thirty-nine"), status(39, "a", 5, true)]);
    t.write(".s10x.toml", "approvers = [\"a\"]\n");
    let (_, out) = inbox(&t);
    assert!(section(&out, "Waiting for you").contains("#39"), "{out}");
}

#[test]
fn leaves_out_issues_that_have_not_started() {
    let t = with(&[issue(60, "bug", "Sixty")]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(!out.contains("#60"), "{out}");
}

/// A triage comment line: issue, author, minutes since its last update, verdict and conclusion.
fn triaged(n: u64, author: &str, minutes: u64, verdict: &str, conclusion: &str) -> String {
    format!(
        "T\t{n}\t{author}\t{}\t<!-- s10x-triage digest=0123456789abcdef verdict={verdict} -->\\n{conclusion}\\n\\n- agent-ready：是。",
        ago(minutes)
    )
}

#[test]
fn lists_an_issue_judged_a_duplicate_with_a_link_to_the_original() {
    let t = with(&[
        issue(30, "", "Thirty"),
        triaged(
            30,
            "o",
            90,
            "duplicate",
            "重複：跟 #8 重複 https://github.com/o/r/issues/8",
        ),
    ]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    let waiting = section(&out, "Waiting for you");
    assert!(waiting.contains("o/r #30 Thirty | not started | 重複：跟 #8 重複 https://github.com/o/r/issues/8 | waited 1 h"), "{out}");
    assert!(out.contains("In progress (0)"), "{out}");
}

#[test]
fn lists_only_judgements_that_cannot_start() {
    let t = with(&[
        issue(30, "", "Thirty"),
        triaged(30, "o", 5, "failed", "判斷失敗：判斷結果缺少 duplicate_of"),
        issue(31, "agent-ready", "Thirty-one"),
        triaged(31, "o", 5, "ready", "可以開始：走正常流程"),
        issue(32, "s10x-hold", "Thirty-two"),
        triaged(32, "o", 5, "notready", "還沒 ready：缺少目標"),
        issue(33, "", "Thirty-three"),
        triaged(33, "stranger", 5, "blocked", "被擋住：#1"),
    ]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(out.contains("Waiting for you (1)"), "{out}");
    assert!(
        section(&out, "Waiting for you")
            .contains("#30 Thirty | not started | 判斷失敗：判斷結果缺少 duplicate_of"),
        "{out}"
    );
}

#[test]
fn reports_an_unreadable_repo_and_lists_the_rest() {
    let t = with(&[
        issue(47, "stage:building", "Forty-seven"),
        status(47, "o", 60, false),
    ]);
    let gone = t.root.join("gone");
    repos(&t, &[gone.to_str().unwrap(), t.repo.to_str().unwrap()]);
    let (ok, out) = inbox(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("cannot read") && out.contains("gone"), "{out}");
    assert!(section(&out, "In progress").contains("#47"), "{out}");
}

// 等你

#[test]
fn lists_cards_waiting_longest_first_across_repos() {
    let t = with(&waiting_card());
    t.sh(
        &t.root,
        "git init -q b && git -C b config remote.origin.url https://github.com/o/b.git",
    );
    t.gh(
        "inbox_b",
        &[
            "I\t51\thttps://github.com/o/b/issues/51\tstage:building,needs:human\tFifty-one".into(),
            labeled(51, "needs:human", 40),
        ]
        .join("\n"),
    );
    let b = t.root.join("b");
    repos(&t, &[b.to_str().unwrap(), t.repo.to_str().unwrap()]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(out.contains("Waiting for you (2)"), "{out}");
    let waiting = section(&out, "Waiting for you");
    let (a, b) = (waiting.find("o/r #42"), waiting.find("o/b #51"));
    assert!(a.is_some() && a < b, "{out}");
    for part in [
        "building",
        "card waits for your reply",
        "waited 3 h",
        "waited 40 min",
        "https://github.com/o/r/issues/42",
        "https://github.com/o/b/issues/51",
    ] {
        assert!(waiting.contains(part), "{part}: {out}");
    }
    assert!(out.contains("In progress (0)"), "{out}");
}

#[test]
fn reads_each_repo_from_its_origin_host() {
    let t = with(&[issue(47, "stage:building", "Forty-seven")]);
    t.sh(
        &t.root,
        "git init -q b && git -C b config remote.origin.url git@ghe.example.com:o/b.git",
    );
    t.gh(
        "inbox_b",
        &issue(51, "stage:building", "Fifty-one").replace("o/r", "o/b"),
    );
    let b = t.root.join("b");
    repos(&t, &[b.to_str().unwrap(), t.repo.to_str().unwrap()]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(out.contains("o/r #47") && out.contains("o/b #51"), "{out}");
    let log = t.log();
    assert!(log.contains("--hostname ghe.example.com"), "{log}");
    assert!(log.contains("--hostname github.com"), "{log}");
}

#[test]
fn a_status_comment_that_needs_you_is_waiting() {
    let t = with(&[issue(39, "", "Thirty-nine"), status(39, "o", 20, true)]);
    let (_, out) = inbox(&t);
    let waiting = section(&out, "Waiting for you");
    assert!(
        waiting.contains("#39") && waiting.contains("status comment"),
        "{out}"
    );
    assert!(waiting.contains("waited 20 min"), "{out}");
    assert!(out.contains("In progress (0)"), "{out}");
}

#[test]
fn a_stale_issue_is_stuck_since_its_last_activity() {
    let t = with(&[
        issue(47, "stage:building", "Forty-seven"),
        format!("B\t47\t{}", ago(180)),
        status(47, "o", 300, false),
    ]);
    t.profile("stale_hours = 2\n");
    let (_, out) = inbox(&t);
    let waiting = section(&out, "Waiting for you");
    assert!(
        waiting.contains("#47") && waiting.contains("stuck"),
        "{out}"
    );
    assert!(waiting.contains("waited 3 h"), "{out}");
}

#[test]
fn stale_hours_defaults_to_two_and_can_be_raised() {
    let lines = [
        issue(47, "stage:building", "Forty-seven"),
        labeled(47, "stage:building", 150),
    ];
    let t = with(&lines);
    assert!(section(&inbox(&t).1, "Waiting for you").contains("stuck"));
    t.profile("stale_hours = 4\n");
    let (_, out) = inbox(&t);
    assert!(section(&out, "In progress").contains("#47"), "{out}");
}

// 只讀取

#[test]
fn changes_nothing() {
    let t = with(&waiting_card());
    webhook(&t, DISCORD);
    let before = t.snapshot();
    assert!(inbox(&t).0);
    assert!(push(&t).0);
    assert_eq!(before, t.snapshot());
    let log = t.log();
    // The logged query spans lines; only the lines that start a call name gh.
    let mut calls = log.lines().filter(|l| l.starts_with("gh "));
    assert!(calls.all(|l| l.starts_with("gh api graphql")), "{log}");
}

// 推播新出現的等你項目

#[test]
fn pushes_only_new_items() {
    let mut lines = waiting_card();
    let t = with(&lines);
    webhook(&t, DISCORD);
    let (ok, out) = push(&t);
    assert!(ok, "{out}");
    assert!(out.contains("Waiting for you (1)"), "{out}");
    assert!(sent(&t).contains("#42 Forty-two"));

    lines.push(issue(51, "stage:building,needs:human", "Fifty-one"));
    lines.push(labeled(51, "needs:human", 40));
    set(&t, &lines);
    assert!(push(&t).0);
    let body = sent(&t);
    assert!(body.contains("#51") && !body.contains("#42"), "{body}");
    assert_eq!(
        fs::read_to_string(t.fake.join("curl.args"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[test]
fn sends_nothing_without_new_items() {
    let t = with(&waiting_card());
    webhook(&t, DISCORD);
    assert!(push(&t).0);
    sent(&t);
    let (ok, out) = push(&t);
    assert!(ok, "{out}");
    assert_eq!(sent(&t), "");

    let empty = with(&[issue(47, "stage:building", "x"), status(47, "o", 1, false)]);
    webhook(&empty, DISCORD);
    assert!(push(&empty).0);
    assert_eq!(sent(&empty), "");
}

#[test]
fn items_left_out_of_a_long_message_go_in_the_next_push() {
    let lines: Vec<String> = (1..=40)
        .flat_map(|n| {
            let title = format!("{n:02} {}", "長".repeat(60));
            [
                issue(n, "stage:building,needs:human", &title),
                labeled(n, "needs:human", 100 - n),
            ]
        })
        .collect();
    let t = with(&lines);
    webhook(&t, DISCORD);
    assert!(push(&t).0);
    let first = sent(&t);
    assert!(first.contains("#1 01") && first.contains("more"), "{first}");
    assert!(!first.contains("#40 40"), "{first}");
    assert!(push(&t).0);
    let second = sent(&t);
    assert!(!second.contains("#1 01"), "{second}");
    let mut all = first + &second;
    while !all.contains("#40 40") {
        assert!(push(&t).0);
        let more = sent(&t);
        assert!(!more.is_empty(), "#40 was never sent");
        all += &more;
    }
}

#[test]
fn a_reposted_card_is_new() {
    let t = with(&waiting_card());
    webhook(&t, DISCORD);
    assert!(push(&t).0);
    sent(&t);
    set(
        &t,
        &[
            issue(42, "stage:building,needs:human", "Forty-two"),
            labeled(42, "needs:human", 180),
            labeled(42, "needs:human", 5),
        ],
    );
    assert!(push(&t).0);
    assert!(sent(&t).contains("#42"));
}

#[test]
fn a_title_cannot_notify_the_whole_channel() {
    let lines = [
        issue(42, "needs:human,stage:building", "@everyone <!everyone>"),
        labeled(42, "needs:human", 5),
    ];
    let t = with(&lines);
    webhook(&t, DISCORD);
    assert!(push(&t).0);
    let body = sent(&t);
    assert!(
        body.contains(r#"\"allowed_mentions\":{\"parse\":[]}"#),
        "{body}"
    );

    let t = with(&lines);
    webhook(&t, SLACK);
    assert!(push(&t).0);
    let body = sent(&t);
    assert!(body.contains("&lt;!everyone&gt;"), "{body}");
    assert!(!body.contains("<!everyone>"), "{body}");
}

#[test]
fn a_failed_send_is_sent_again() {
    let t = with(&waiting_card());
    webhook(&t, DISCORD);
    fs::write(t.fake.join("curl.code"), "404").unwrap();
    let (ok, out) = push(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("Discord") && out.contains("404"), "{out}");
    sent(&t);
    fs::remove_file(t.fake.join("curl.code")).unwrap();
    assert!(push(&t).0);
    assert!(sent(&t).contains("#42"));
}

#[test]
fn needs_a_webhook_to_push() {
    let t = with(&waiting_card());
    let (ok, out) = push(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("Waiting for you (1)"), "{out}");
    assert!(out.contains("push_webhook_file"), "{out}");
    assert_eq!(sent(&t), "");
}

// 不洩漏 webhook URL

#[test]
fn never_shows_the_webhook_url() {
    let t = with(&waiting_card());
    webhook(&t, DISCORD);
    for file in ["curl.code", "curl.fail"] {
        fs::write(t.fake.join(file), "500").unwrap();
        let (ok, out) = push(&t);
        assert!(!ok, "{out}");
        assert!(
            !out.contains("TOKEN") && !out.contains("webhooks/"),
            "{out}"
        );
    }
    let args = fs::read_to_string(t.fake.join("curl.args")).unwrap();
    assert!(
        !args.contains("TOKEN") && !args.contains("discord"),
        "{args}"
    );
    assert!(sent(&t).contains(DISCORD));

    webhook(&t, "https://example.com/hook/TOKENTOKEN");
    let (ok, out) = push(&t);
    assert!(!ok, "{out}");
    assert!(out.contains("Discord or Slack"), "{out}");
    assert!(
        !out.contains("TOKEN") && !out.contains("example.com"),
        "{out}"
    );
    assert_eq!(sent(&t), "");
}

// 印出接上 session 的指令

/// The line after the line `l`.
fn after<'a>(lines: &[&'a str], l: &str) -> &'a str {
    lines[lines.iter().position(|x| *x == l).unwrap() + 1]
}

fn end(children: Vec<Child>) {
    for mut c in children {
        c.kill().ok();
        c.wait().ok();
    }
}

/// #42 waits with a card, #47 is in progress with a status comment and #39 with only its stage.
fn attach_lines() -> Vec<String> {
    let mut lines = waiting_card();
    lines.push(issue(47, "stage:building", "Forty-seven"));
    lines.push(status(47, "o", 60, false));
    lines.push(issue(39, "stage:building", "Thirty-nine"));
    lines.push(labeled(39, "stage:building", 10));
    lines.push(issue(51, "stage:building", "Fifty-one"));
    lines.push(labeled(51, "stage:building", 10));
    lines
}

#[test]
fn prints_the_attach_command_of_a_running_session() {
    let t = with(&attach_lines());
    t.profile(ATTACH);
    let kids = vec![
        session(&t.repo, 42, "r-42-a", true),
        session(&t.repo, 47, "r-47-a", true),
        session(&t.repo, 39, "r-39-a", true),
        session(&t.repo, 51, "r-51-a", false),
    ];
    let (ok, out) = inbox(&t);
    end(kids);
    assert!(ok, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    let after = |l: &str| after(&lines, l);
    assert_eq!(
        after("    https://github.com/o/r/issues/42"),
        "    zmx attach r-42-a",
        "{out}"
    );
    assert_eq!(
        after("    下一步：review"),
        "    zmx attach r-47-a",
        "{out}"
    );
    let i = lines.iter().position(|l| l.contains("#39")).unwrap();
    assert_eq!(lines[i + 1], "    [building]", "{out}");
    assert_eq!(lines[i + 2], "    zmx attach r-39-a", "{out}");
    // #51's session has ended, and it never had another.
    assert_eq!(out.matches("zmx attach").count(), 3, "{out}");
}

#[test]
fn prints_no_attach_command_without_attach_or_a_launcher() {
    let t = with(&attach_lines());
    webhook(&t, DISCORD);
    let (_, plain) = push(&t);
    let body = sent(&t);
    fs::remove_dir_all(t.root.join("home/.local")).unwrap();
    let kid = session(&t.repo, 42, "r-42-a", true);
    for extra in [
        "",
        "launcher = '{command}'\n",
        "attach = 'zmx attach {session}'\n",
    ] {
        webhook_and(&t, DISCORD, extra);
        let (ok, out) = push(&t);
        assert!(ok, "{out}");
        assert_eq!(out, plain, "{extra}");
        assert_eq!(sent(&t), body, "{extra}");
        fs::remove_dir_all(t.root.join("home/.local")).unwrap();
    }
    end(vec![kid]);
}

#[test]
fn only_the_latest_session_record_counts() {
    let t = with(&waiting_card());
    t.profile(ATTACH);
    let kids = vec![
        session(&t.repo, 42, "r-42-a", true),
        session(&t.repo, 42, "r-42-b", false),
    ];
    let (ok, out) = inbox(&t);
    end(kids);
    assert!(ok && !out.contains("zmx attach"), "{out}");
}

#[test]
fn each_repo_gets_its_own_session() {
    let t = with(&waiting_card());
    t.profile(ATTACH);
    t.sh(
        &t.root,
        "git init -q b && git -C b config remote.origin.url https://github.com/o/b.git",
    );
    t.gh(
        "inbox_b",
        &[
            "I\t42\thttps://github.com/o/b/issues/42\tstage:building,needs:human\tB".into(),
            labeled(42, "needs:human", 40),
        ]
        .join("\n"),
    );
    let b = t.root.join("b");
    repos(&t, &[b.to_str().unwrap(), t.repo.to_str().unwrap()]);
    let kids = vec![
        session(&t.repo, 42, "r-42-a", true),
        session(&b, 42, "b-42-a", true),
    ];
    let (ok, out) = inbox(&t);
    end(kids);
    assert!(ok, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    let after = |l: &str| after(&lines, l);
    assert_eq!(
        after("    https://github.com/o/r/issues/42"),
        "    zmx attach r-42-a"
    );
    assert_eq!(
        after("    https://github.com/o/b/issues/42"),
        "    zmx attach b-42-a"
    );
}

#[test]
fn pushes_the_attach_command() {
    let t = with(&waiting_card());
    webhook_and(&t, DISCORD, ATTACH);
    let kid = session(&t.repo, 42, "r-42-a", true);
    let (ok, out) = push(&t);
    end(vec![kid]);
    assert!(ok, "{out}");
    let body = sent(&t);
    assert!(
        body.contains("https://github.com/o/r/issues/42\\\\n  zmx attach r-42-a"),
        "{body}"
    );
}

// run 開啟而 orchestrator 的 session 已結束

const ENDED: &str = "the orchestrator session ended while the run is open";

fn board() -> Vec<String> {
    vec![issue(40, "s10x-run", "Run: ship the export")]
}

#[test]
fn lists_an_open_run_whose_orchestrator_session_ended() {
    let t = with(&board());
    end(vec![session_of(&t.repo, 40, "run", "r-40-a", false)]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    let waiting = section(&out, "Waiting for you");
    assert!(
        waiting.contains(&format!(
            "o/r #40 Run: ship the export | run | {ENDED} | waited"
        )),
        "{out}"
    );
    assert!(
        waiting.contains("https://github.com/o/r/issues/40"),
        "{out}"
    );
}

#[test]
fn pushes_an_ended_orchestrator_session_once() {
    let t = with(&board());
    webhook(&t, DISCORD);
    end(vec![session_of(&t.repo, 40, "run", "r-40-a", false)]);
    let (ok, out) = push(&t);
    assert!(ok, "{out}");
    let body = sent(&t);
    assert!(body.contains(ENDED), "{body}");
    assert!(body.contains("https://github.com/o/r/issues/40"), "{body}");
    let (ok, out) = push(&t);
    assert!(ok, "{out}");
    assert_eq!(sent(&t), "", "{out}");
}

#[test]
fn leaves_out_a_run_whose_orchestrator_session_runs() {
    let t = with(&board());
    let kid = session_of(&t.repo, 40, "run", "r-40-a", true);
    let (ok, out) = inbox(&t);
    end(vec![kid]);
    assert!(ok, "{out}");
    assert!(!out.contains("#40"), "{out}");
}

#[test]
fn leaves_out_a_run_that_ended() {
    // The board is closed, so GitHub lists no open issue #40.
    let t = with(&[issue(47, "stage:building", "Forty-seven")]);
    end(vec![session_of(&t.repo, 40, "run", "r-40-a", false)]);
    let (ok, out) = inbox(&t);
    assert!(ok, "{out}");
    assert!(!out.contains("#40"), "{out}");
}
