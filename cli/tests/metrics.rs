// Integration tests for `s10x metrics`: a fake `gh` prints, for each endpoint, what the real one would after `--jq`.
mod common;
use common::T;

// `$FAKE/gh/<name>` holds the answer for each endpoint; the repo endpoint names the default branch.
const GH: &str = r#"#!/bin/sh
echo "gh $*" >> "$FAKE/log"
for a; do case "$a" in repos/*) p=$a ;; esac; done
case "$p" in
repos/o/r) echo main ;;
*/issues/events*) cat "$FAKE/gh/events" 2>/dev/null ;;
*/issues/comments*) cat "$FAKE/gh/comments" 2>/dev/null ;;
*/issues\?*) cat "$FAKE/gh/issues" 2>/dev/null ;;
*/pulls*) cat "$FAKE/gh/pulls" 2>/dev/null ;;
*/commits*) cat "$FAKE/gh/commits" 2>/dev/null ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
true
"#;

fn harness() -> T {
    let t = T::new("metrics");
    t.tool("gh", GH);
    t.gh(
        "issues",
        "I\t42\t0\t28800\to\tstage:shipped\t\tShip it\n\
         I\t43\t0\t\to\t\t\tNot yet",
    );
    t.gh(
        "events",
        "L\t42\tlabeled\tstage:building\t0\n\
         L\t42\tlabeled\tstage:shipping\t25200\n\
         L\t42\tlabeled\tstage:shipped\t28800",
    );
    t.gh(
        "comments",
        "C\t42\to\tfalse\t<!-- s10x-card stage=build -->\n\
         C\t42\tstranger\tfalse\t<!-- s10x-card stage=build -->",
    );
    t
}

#[test]
fn prints_a_line_per_issue_and_a_summary_reading_only() {
    let t = harness();
    let (ok, out) = t.s10x(&t.repo, &["metrics"]);
    assert!(ok, "{out}");
    let line = out.lines().find(|l| l.starts_with("#42 ")).unwrap();
    assert!(
        line.starts_with(
            "#42 done stopped at shipped | total 8.0 waiting 0.0 | designing 0.0 building 7.0 shipping 1.0 | Gate rounds back 0 |"
        ),
        "{line}"
    );
    assert!(line.ends_with("| Ship it"), "{line}");
    // The stranger's card does not count.
    assert!(line.contains("| cards 1 |"), "{line}");
    assert!(
        out.lines()
            .any(|l| l.starts_with("#43 not started stopped at none")),
        "{out}"
    );
    assert!(out.contains("Completion rate: 100%"), "{out}");

    let log = std::fs::read_to_string(t.fake.join("log")).unwrap();
    // The jq programs span lines, so only lines starting with `gh ` start a command.
    for l in log.lines().filter(|l| l.starts_with("gh ")) {
        assert!(l.starts_with("gh api --"), "{l}");
        assert!(
            !l.contains(" -X ") && !l.contains(" -f ") && !l.contains("--method"),
            "{l}"
        );
    }
}

#[test]
fn prints_only_json_with_json() {
    let t = harness();
    let (ok, out) = t.s10x(&t.repo, &["metrics", "--json"]);
    assert!(ok, "{out}");
    let out = out.trim();
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.starts_with("{\"issues\":[{\"number\":42,"), "{out}");
    assert!(
        out.contains("\"stage_hours\":{\"designing\":0.0,\"building\":7.0,\"shipping\":1.0}"),
        "{out}"
    );
    assert!(out.contains("\"outcome\":\"done\""), "{out}");
    assert!(out.contains("\"completion_rate\":100"), "{out}");
    assert!(out.ends_with('}'), "{out}");
}
