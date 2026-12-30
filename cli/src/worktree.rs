//! The worktree and branch of an issue: the local exclude list, the default branch, creating the worktree and cleaning up a closed issue.
use crate::{
    repo::NOT_INIT,
    run,
    session::{by_hand, forget_sessions, sessions, state_file},
    util::{git, path_str, run, write_file, R},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// What the local exclude list must hold: s10x's worktrees, and the verification evidence and standing rules, which stay out of git.
const EXCLUDED: [&str; 3] = [".worktrees/", ".s10x/evidence/", ".s10x/rules/"];

/// The local exclude list: its path, its text, and its text with every line of `EXCLUDED` in it.
pub(crate) fn exclude(main: &Path) -> R<(PathBuf, String, String)> {
    let path = PathBuf::from(git(
        main,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "info/exclude",
        ],
    )?);
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut new = text.clone();
    for line in EXCLUDED {
        if !text.lines().any(|l| l.trim() == line) {
            if !new.is_empty() && !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(line);
            new.push('\n');
        }
    }
    Ok((path, text, new))
}

/// Fast-forwards the default branch without switching branches, as the ship skill does.
pub(crate) fn update_default(main: &Path, d: &str) {
    let r = if git(main, &["symbolic-ref", "--short", "-q", "HEAD"]).as_deref() == Ok(d) {
        git(
            main,
            &[
                "merge",
                "--ff-only",
                "--no-autostash",
                "--quiet",
                &format!("origin/{d}"),
            ],
        )
    } else {
        git(main, &["fetch", "--quiet", "origin", &format!("{d}:{d}")])
    };
    if let Err(e) = r {
        println!("skipped updating {d}: {e}");
    }
}

/// Adds the lines of `EXCLUDED` that the local exclude list lacks.
pub(crate) fn ensure_excluded(main: &Path) -> R<()> {
    let (path, old, new) = exclude(main)?;
    if new != old {
        write_file(&path, &new)?;
    }
    Ok(())
}

pub(crate) fn add_worktree(main: &Path, n: &str, wt: &Path, default: &str) -> R<()> {
    ensure_excluded(main)?;
    if wt.exists() {
        return Ok(());
    }
    let (w, branch) = (path_str(wt)?, format!("s10x/{n}"));
    let has = |r: String| git(main, &["rev-parse", "--verify", "--quiet", &r]).is_ok();
    let r = if has(format!("refs/heads/{branch}")) {
        git(main, &["worktree", "add", "--quiet", w, &branch])
    } else if has(format!("refs/remotes/origin/{branch}")) {
        git(
            main,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                &branch,
                w,
                &format!("origin/{branch}"),
            ],
        )
    } else {
        git(
            main,
            &[
                "worktree",
                "add",
                "--quiet",
                "--no-track",
                "-b",
                &branch,
                w,
                &format!("origin/{default}"),
            ],
        )
    };
    r.map(|_| ())
        .map_err(|e| format!("cannot create the worktree: {e}"))
}

/// Ends a closed issue's session and deletes what is certainly safe to delete; true when the rest needs `/s10x:next`.
pub(crate) fn clean_up(
    main: &Path,
    n: &str,
    wt: &Path,
    default: &str,
    fetched: bool,
    inited: bool,
) -> R<bool> {
    let mut found = false;
    let mut kept = Vec::new();
    for (pid, session, _) in sessions(main, n)
        .into_iter()
        .filter(|s| s.2 && !by_hand(&s.0))
    {
        found = true;
        run(main, "kill", &[&pid]).ok();
        println!("ended session: {session}");
    }
    forget_sessions(main, n);
    fs::remove_file(state_file(main, n, "prompt")).ok();
    fs::remove_file(state_file(main, n, "handoff")).ok();
    fs::remove_file(state_file(main, n, "model")).ok();
    fs::remove_file(state_file(main, n, "start")).ok();
    fs::remove_file(state_file(main, n, "limited")).ok();
    fs::remove_file(state_file(main, n, run::IDLE)).ok();
    if wt.exists() {
        found = true;
        let w = path_str(wt)?;
        // Without --force, git refuses a worktree with uncommitted or untracked files, but only sees untracked ones when status shows them.
        if git(
            main,
            &[
                "-c",
                "status.showUntrackedFiles=normal",
                "worktree",
                "remove",
                w,
            ],
        )
        .is_ok()
        {
            println!("removed worktree: {w}");
        } else {
            kept.push(format!("worktree {w}"));
        }
    }
    let branch = format!("s10x/{n}");
    if let Ok(head) = git(
        main,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    ) {
        found = true;
        let merged = run(
            main,
            "gh",
            &[
                "pr",
                "list",
                "--head",
                &branch,
                "--state",
                "merged",
                "--json",
                "headRefOid",
                "--jq",
                ".[].headRefOid",
            ],
        )
        .unwrap_or_default();
        let in_origin = fetched
            && [&branch, default].iter().any(|b| {
                git(
                    main,
                    &[
                        "merge-base",
                        "--is-ancestor",
                        &head,
                        &format!("refs/remotes/origin/{b}"),
                    ],
                )
                .is_ok()
            });
        if (merged.lines().any(|l| l == head) || in_origin)
            && git(main, &["branch", "-D", &branch]).is_ok()
        {
            println!("deleted branch: {branch}");
        } else {
            kept.push(format!("branch {branch}"));
        }
    }
    if !found {
        println!("issue #{n} is closed; this machine has no worktree, branch or session for it");
    } else if kept.is_empty() {
        println!("issue #{n} is closed; this machine is cleaned up");
    } else if !inited {
        return Err(format!(
            "issue #{n} is closed; kept {}. {NOT_INIT}, then run s10x next {n} again",
            kept.join(", ")
        ));
    } else {
        println!(
            "issue #{n} is closed; kept {} for /s10x:next {n} to judge",
            kept.join(", ")
        );
        return Ok(true);
    }
    Ok(false)
}
