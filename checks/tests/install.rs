mod common;
use common::{calls, fake_tools, repo_root, TempDir};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

// A curl that logs its call and writes the file named by -o: SHA256SUMS lists the files downloaded before it,
// or a wrong sum when `sums` is "bad"; any other file gets fixed bytes. With `sums` "missing", every download fails.
fn fake_curl(bin: &Path, log: &Path, sums: &str) {
    let path = bin.join("curl");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\necho \"curl $*\" >> \"{}\"\n[ {sums} = missing ] && exit 22\nwhile [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\ncase $out in\n  */SHA256SUMS) (cd \"${{out%/*}}\" && sha256sum s10x-*) > \"$out\"; [ {sums} = bad ] && sed -i 's/^./0/' \"$out\"; true ;;\n  *) echo binary > \"$out\" ;;\nesac\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
    calls: Vec<String>,
    dir: TempDir,
}

// Runs install.sh in a temporary HOME. The fakes in `bin` come first on PATH, then the install directory and the
// system's tools, unless `system` is false.
fn run(dir: TempDir, system: bool) -> Run {
    run_with(dir, system, &[])
}

fn run_with(dir: TempDir, system: bool, envs: &[(&str, &str)]) -> Run {
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    let path = if system {
        format!(
            "{}:{}:/usr/bin:/bin",
            bin.display(),
            dir.0.join("home/.local/bin").display()
        )
    } else {
        bin.display().to_string()
    };
    let out = Command::new("/bin/sh")
        .arg(repo_root().join("install.sh"))
        .env_clear()
        .env("PATH", path)
        .env("HOME", dir.0.join("home"))
        .envs(envs.iter().copied())
        .output()
        .unwrap();
    Run {
        status: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        calls: calls(&log),
        dir,
    }
}

fn setup(sums: &str) -> TempDir {
    let dir = TempDir::new("install-sh");
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    fake_tools(&bin, &log, &["git", "claude"], &[]);
    fake_curl(&bin, &log, sums);
    dir
}

// The install record of ~/.local/bin/s10x in `home`.
fn record(home: &Path) -> String {
    let exe = fs::canonicalize(home.join(".local/bin/s10x")).unwrap();
    let name = exe.to_string_lossy().replace('/', "%");
    fs::read_to_string(home.join(format!(".config/s10x/installs/{name}.json")))
        .unwrap()
        .trim_end()
        .into()
}

fn repo() -> String {
    let script = fs::read_to_string(repo_root().join("install.sh")).unwrap();
    script
        .lines()
        .find_map(|l| l.strip_prefix("repo="))
        .unwrap()
        .into()
}

#[test]
fn installs_the_cli_and_the_plugin_at_user_scope() {
    let repo = repo();
    let r = run(setup("good"), true);
    assert_eq!(r.status, 0, "{}", r.stderr);
    let (curls, rest): (Vec<_>, Vec<_>) = r.calls.iter().partition(|c| c.starts_with("curl "));
    let base = format!("https://github.com/{repo}/releases/latest/download/");
    assert_eq!(curls.len(), 2, "{curls:?}");
    assert!(curls[0].contains(&format!("{base}s10x-")), "{curls:?}");
    assert!(
        curls[1].ends_with(&format!("{base}SHA256SUMS")),
        "{curls:?}"
    );
    assert_eq!(
        rest,
        [
            &format!("claude plugin marketplace add {repo}#stable"),
            "claude plugin marketplace update s10x",
            "claude plugin install s10x@s10x --scope user",
            "claude plugin update s10x@s10x --scope user",
        ]
    );
    let home = r.dir.0.join("home");
    assert_eq!(
        fs::read_to_string(home.join(".local/bin/s10x")).unwrap(),
        "binary\n"
    );
    assert_eq!(record(&home), r#"{"channel":"stable","source":false}"#);
}

#[test]
fn records_any_channel_name_as_valid_json() {
    let r = run_with(setup("good"), true, &[("S10X_CHANNEL", r#"a"b\c"#)]);
    assert_eq!(r.status, 0, "{}", r.stderr);
    assert_eq!(
        record(&r.dir.0.join("home")),
        r#"{"channel":"a\"b\\c","source":false}"#
    );
}

#[test]
fn goes_on_when_the_record_cannot_be_written() {
    let dir = setup("good");
    // A record name over 255 bytes, which no file system accepts.
    let long = dir.0.join("home").join("d".repeat(250));
    let r = run_with(dir, true, &[("S10X_INSTALL_DIR", long.to_str().unwrap())]);
    assert_eq!(r.status, 0, "{}", r.stderr);
    assert!(
        r.stderr.contains("cannot record the channel"),
        "{}",
        r.stderr
    );
    assert!(long.join("s10x").exists());
    assert!(r
        .calls
        .iter()
        .any(|c| c.starts_with("claude plugin install")));
}

#[test]
fn stops_when_the_checksum_does_not_match() {
    let r = run(setup("bad"), true);
    assert_eq!(r.status, 1);
    assert!(
        r.stderr.contains("does not match SHA256SUMS"),
        "{}",
        r.stderr
    );
    assert!(!r.dir.0.join("home/.local/bin/s10x").exists());
    assert!(
        !r.calls.iter().any(|c| c.starts_with("claude ")),
        "{:?}",
        r.calls
    );
}

#[test]
fn stops_when_the_channel_has_no_binaries() {
    let r = run(setup("missing"), true);
    assert_eq!(r.status, 1);
    assert!(
        r.stderr.contains("cannot download https://github.com/")
            && r.stderr.contains("nothing was installed"),
        "{}",
        r.stderr
    );
    assert!(!r.dir.0.join("home/.local/bin/s10x").exists());
}

#[test]
fn warns_when_another_s10x_comes_first_on_path() {
    let dir = setup("good");
    let bin = dir.0.join("bin");
    fake_tools(&bin, &dir.0.join("log"), &["s10x"], &[]);
    let r = run(dir, true);
    assert_eq!(r.status, 0, "{}", r.stderr);
    let line = format!("s10x install: {}/s10x comes before", bin.display());
    assert!(r.stdout.contains(&line), "{}", r.stdout);
}

#[test]
fn adds_the_marketplace_again_when_it_has_another_source() {
    let dir = setup("good");
    let (bin, log) = (dir.0.join("bin"), dir.0.join("log"));
    // A claude whose first `marketplace add` fails, as when the marketplace follows another branch.
    fs::write(
        bin.join("claude"),
        format!(
            "#!/bin/sh\necho \"claude $*\" >> \"{0}\"\ncase \"$*\" in \"plugin marketplace add\"*) [ -f \"{0}.added\" ] || {{ : > \"{0}.added\"; exit 1; }} ;; esac\n",
            log.display()
        ),
    )
    .unwrap();
    let r = run(dir, true);
    assert_eq!(r.status, 0, "{}", r.stderr);
    let adds = r.calls.iter().filter(|c| c.contains("marketplace add"));
    assert_eq!(adds.count(), 2, "{:?}", r.calls);
    assert!(
        r.calls
            .iter()
            .any(|c| c == "claude plugin marketplace remove s10x"),
        "{:?}",
        r.calls
    );
}

#[test]
fn stops_before_changing_anything_when_a_tool_is_missing() {
    for (missing, link) in [
        ("git", "https://git-scm.com/downloads"),
        ("curl", "https://curl.se/download.html"),
        ("claude", "https://code.claude.com/docs/en/setup"),
    ] {
        let dir = TempDir::new("install-sh");
        let tools: Vec<_> = ["git", "curl", "claude"]
            .into_iter()
            .filter(|t| *t != missing)
            .collect();
        fake_tools(&dir.0.join("bin"), &dir.0.join("log"), &tools, &[]);
        let r = run(dir, false);
        assert_ne!(r.status, 0, "{missing}");
        let line = r
            .stderr
            .lines()
            .find(|l| l.contains(missing) && l.contains(link));
        assert!(line.is_some(), "{missing}: {}", r.stderr);
        assert!(r.calls.is_empty(), "{missing}: {:?}", r.calls);
    }
}
