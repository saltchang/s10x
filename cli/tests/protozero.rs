// Integration tests for `s10x protozero`, on copies of `examples/prototypes`. They need Node.js, npm and the network.
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

struct T {
    root: PathBuf,
}

impl Drop for T {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

impl T {
    /// A git repo without `prototypes/`.
    fn empty() -> T {
        let root = env::temp_dir().join(format!(
            "s10x-protozero-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("bin")).unwrap();
        let t = T { root };
        assert!(Command::new("git")
            .args(["init", "-q", "repo"])
            .current_dir(&t.root)
            .status()
            .unwrap()
            .success());
        t
    }

    /// A git repo with only the example prototype, all of it staged.
    fn example() -> T {
        let t = T::empty();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/prototypes");
        copy(&example, &t.repo().join("prototypes"));
        t.git(&["add", "-A"]);
        t
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn git(&self, args: &[&str]) -> String {
        let o = Command::new("git")
            .args(args)
            .current_dir(self.repo())
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.repo().join("prototypes").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_s10x"));
        // The tests share one home, so that they install the engine once.
        c.arg("protozero")
            .args(args)
            .current_dir(self.repo())
            .env("HOME", env!("CARGO_TARGET_TMPDIR"));
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    /// Runs `check`, which must fail, and returns what it prints.
    fn problems(&self) -> Vec<String> {
        let o = self.run(&["check"]);
        assert_eq!(o.status.code(), Some(1), "{o:?}");
        text(&o.stderr)
            .lines()
            .filter(|l| l.starts_with("prototypes/"))
            .map(String::from)
            .collect()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn check_accepts_the_example() {
    let o = T::example().run(&["check"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(text(&o.stdout), "prototypes: no problems\n");
}

#[test]
fn check_lists_each_problem_with_its_file() {
    let t = T::example();
    t.write(
        "a/components/NoId.tsx",
        "// data-pz=\"NoId\"\nexport default () => <p>no ID</p>;\n",
    );
    t.write(
        "a/components/Other.tsx",
        "export default ({ on }) => <p data-pz={on ? \"Wrong\" : `Other.${on}`} />;\n",
    );
    t.write(
        "a/components/Hidden.tsx",
        "export default ({ id }) => <p data-pz={id} />;\n",
    );
    t.write(
        "b/components/Button.tsx",
        "export default () => <b data-pz=\"Button\" />;\n",
    );
    t.write("a/pages/extra.tsx", "export default () => null;\n");
    fs::remove_file(t.repo().join("prototypes/b/pages/done.tsx")).unwrap();
    assert_eq!(
        t.problems(),
        [
            "prototypes/a/components/Hidden.tsx: data-pz must spell out the component name \"Hidden\"",
            "prototypes/a/components/NoId.tsx: no element has data-pz",
            "prototypes/a/components/Other.tsx: data-pz has the component name \"Wrong\", but the file is named \"Other\"",
            "prototypes/a/pages/extra.tsx: site.json does not list this page",
            "prototypes/components/Button.tsx: prototypes/b/components/Button.tsx has the same component name \"Button\"",
            "prototypes/b/components/Button.tsx: prototypes/components/Button.tsx has the same component name \"Button\"",
            "prototypes/b/pages/done.tsx: site.json lists this page, but the file is missing",
        ]
    );
}

#[test]
fn plans_that_do_not_share_components_can_use_the_same_name() {
    let t = T::example();
    for plan in ["a", "b"] {
        t.write(
            &format!("{plan}/components/Banner.tsx"),
            "export default () => <b data-pz=\"Banner\" />;\n",
        );
    }
    let o = t.run(&["check"]);
    assert!(o.status.success(), "{o:?}");
}

#[test]
fn check_names_a_site_json_that_does_not_follow_the_format() {
    let t = T::example();
    t.write("a/site.json", r#"{ "pages": [{ "id": "../products" }] }"#);
    fs::remove_file(t.repo().join("prototypes/b/site.json")).unwrap();
    assert_eq!(
        t.problems(),
        [
            "prototypes/a/site.json: each item of pages needs an id of letters, digits, _ or -",
            "prototypes/b/site.json: the file is missing",
        ]
    );
}

#[test]
fn build_writes_static_files_and_leaves_the_repo_alone() {
    let t = T::example();
    let before = t.git(&["status", "--porcelain"]);
    let o = t.run(&["build"]);
    assert!(o.status.success(), "{o:?}");
    let printed = text(&o.stdout);
    let out = Path::new(printed.trim());
    for file in [
        "index.html",
        "a/products.html",
        "a/cart.html",
        "b/order.html",
        "b/done.html",
    ] {
        let html = fs::read_to_string(out.join(file)).unwrap();
        assert!(html.starts_with("<!doctype html>"), "{file}");
        assert!(
            !html.contains(" src=") && !html.contains("type=\"module\""),
            "{file}"
        );
    }
    assert_eq!(t.git(&["status", "--porcelain"]), before);

    t.write("a/pages/cart.tsx", "export default () => (");
    let o = t.run(&["build"]);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    assert!(text(&o.stderr).contains("cart.tsx"), "{o:?}");
    assert!(
        out.join("a/cart.html").is_file(),
        "a failed build keeps the previous export"
    );
    fs::remove_dir_all(out).unwrap();
}

/// Runs `text` and returns the path and content of each file it saves.
fn saved(t: &T, args: &[&str]) -> Vec<(String, String)> {
    let o = t.run(&[&["text"], args].concat());
    assert!(o.status.success(), "{o:?}");
    let out = PathBuf::from(text(&o.stdout).trim());
    let mut files = Vec::new();
    for plan in fs::read_dir(&out).unwrap() {
        for file in fs::read_dir(plan.unwrap().path()).unwrap() {
            let path = file.unwrap().path();
            let name = path.strip_prefix(&out).unwrap().to_str().unwrap();
            files.push((name.into(), fs::read_to_string(&path).unwrap()));
        }
    }
    files.sort();
    files
}

/// The width of a line of the example, where only Chinese, Japanese, Korean and full-width characters take two cells.
fn width(line: &str) -> usize {
    line.chars()
        .map(|c| {
            if ('\u{2e80}'..='\u{ffdc}').contains(&c) {
                2
            } else {
                1
            }
        })
        .sum()
}

#[test]
fn text_saves_each_state_of_each_terminal_page() {
    let t = T::example();
    let files = saved(&t, &[]);
    let names: Vec<_> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "c/list.pipe.txt",
            "c/list.terminal.txt",
            "c/list.txt",
            "c/orders.empty.txt",
            "c/orders.ship.txt",
            "c/orders.txt",
        ]
    );
    assert_eq!(saved(&t, &[]), files);
    assert_eq!(
        t.git(&["status", "--porcelain", "-uall"])
            .matches("??")
            .count(),
        0
    );

    for (cols, rows, files) in [
        (80, 24, files),
        (120, 40, saved(&t, &["--cols", "120", "--rows", "40"])),
        // The smallest size, which the preview passes through while the user types or drags.
        (10, 5, saved(&t, &["--cols", "10", "--rows", "5"])),
    ] {
        for (name, text) in files {
            assert!(!text.contains('\u{1b}'), "{name}");
            assert!(text.lines().all(|l| width(l) <= cols), "{name}: {text}");
            if name.starts_with("c/orders") {
                assert_eq!(text.lines().count(), rows, "{name}");
                assert_eq!(width(text.lines().next().unwrap()), cols, "{name}");
                // The detail is beside the list only on the wide screen.
                let first = text.lines().next().unwrap();
                assert_eq!(first.contains("Detail"), cols == 120, "{name}");
            }
        }
    }
}

#[test]
fn text_lays_out_cells_as_a_terminal_does() {
    let t = T::empty();
    t.write(
        "p/site.json",
        r#"{ "title": "P", "pages": [{ "id": "s", "title": "S", "terminal": "screen" }, { "id": "o", "title": "O", "terminal": "output" }] }"#,
    );
    // A pane that covers half of a wide character clears all of it.
    t.write(
        "p/pages/s.tsx",
        r#"export default () => <>中文abc<div className="pane" style={{ left: "1ch", top: "0lh", width: "2ch", height: "1lh" }}>x</div><div className="fg-red">{"<&>"}</div></>;"#,
    );
    // A wide character that does not fit goes to the next line.
    t.write(
        "p/pages/o.tsx",
        r#"export default () => <div>123456789中\n\nか｡…</div>;"#
            .replace(r"\n", "{\"\\n\"}")
            .as_str(),
    );
    let files = saved(&t, &["--cols", "10", "--rows", "5"]);
    assert_eq!(files[0].1, "123456789\n中\n\nか｡…\n");
    assert_eq!(files[1].1, " x  abc\n<&>\n\n\n\n");
}

#[test]
fn text_names_what_a_terminal_page_cannot_use() {
    let t = T::empty();
    let site = |terminal: &str| {
        t.write(
            "p/site.json",
            &format!(r#"{{ "title": "P", "pages": [{{ "id": "s", "title": "S", "terminal": "{terminal}" }}] }}"#),
        )
    };
    site("screen");
    for (page, problem) in [
        ("<table />", "a terminal page cannot use <table>"),
        (
            r#"<div className="big" />"#,
            r#"a terminal page cannot use the class "big""#,
        ),
        (
            r#"<div style={{ color: "red" }} />"#,
            "only an element with the class pane can have a style",
        ),
        (
            r#"<div>{"\u001b[31m"}</div>"#,
            "a text has the control character",
        ),
    ] {
        t.write("p/pages/s.tsx", &format!("export default () => {page};"));
        let o = t.run(&["text"]);
        assert_eq!(o.status.code(), Some(1), "{o:?}");
        let error = text(&o.stderr);
        assert!(
            error.contains("prototypes/p/pages/s.tsx") && error.contains(problem),
            "{error}"
        );
    }
    site("tui");
    assert_eq!(
        t.problems(),
        [r#"prototypes/p/site.json: terminal must be "screen" or "output""#]
    );
}

/// The status line and the body of a request with this Host header.
fn get(port: &str, path: &str, host: &str) -> (String, String) {
    let mut s = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    write!(
        s,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).unwrap();
    let status = answer.lines().next().unwrap_or_default().to_string();
    (status, answer)
}

#[test]
fn the_preview_answers_only_local_requests_and_ends_with_s10x() {
    let t = T::example();
    let mut child = t
        .command(&["--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let port = line
        .trim()
        .strip_prefix("Protozero: http://127.0.0.1:")
        .and_then(|l| l.strip_suffix('/'))
        .unwrap_or_else(|| panic!("{line}"));

    let local = format!("127.0.0.1:{port}");
    let (status, body) = get(port, "/", &local);
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert!(body.contains("Separate cart page"));
    assert_eq!(get(port, "/a/cart.html", &local).0, "HTTP/1.1 200 OK");
    assert_eq!(
        get(port, "/a/none.html", &local).0,
        "HTTP/1.1 404 Not Found"
    );
    assert_eq!(
        get(port, "/", &format!("example.com:{port}")).0,
        "HTTP/1.1 403 Forbidden"
    );

    let o = t.run(&["--port", port]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        text(&o.stderr).trim(),
        format!("port {port} is in use: pick another one with --port")
    );

    child.kill().unwrap();
    child.wait().unwrap();
    assert!(TcpStream::connect(&local).is_err());
}

#[test]
fn a_repo_without_prototypes_gets_the_format() {
    let o = T::empty().run(&[]);
    assert_eq!(o.status.code(), Some(1));
    let message = text(&o.stderr);
    let doc = message
        .trim()
        .strip_prefix("s10x: this repo has no prototypes/ folder; its format is described in ")
        .unwrap_or_else(|| panic!("{message}"));
    assert!(fs::read_to_string(doc).unwrap().contains("## site.json"));
}

#[test]
fn missing_or_old_node_is_named_and_other_commands_still_work() {
    let t = T::example();
    let bin = t.root.join("bin");
    let git = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    symlink(text(&git.stdout).trim(), bin.join("git")).unwrap();
    let run = |args: &[&str]| t.command(args).env("PATH", &bin).output().unwrap();

    let o = run(&[]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(text(&o.stderr), "s10x: missing tools: node, npm; install Node.js 22.18 or later, which includes npm: https://nodejs.org/\n");
    let o = Command::new(env!("CARGO_BIN_EXE_s10x"))
        .arg("_rules")
        .current_dir(t.repo())
        .env("PATH", &bin)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");

    for (tool, version) in [("node", "v22.17.1"), ("npm", "10.9.2")] {
        fs::write(bin.join(tool), format!("#!/bin/sh\necho {version}\n")).unwrap();
        fs::set_permissions(bin.join(tool), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let o = run(&[]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(text(&o.stderr), "s10x: Node.js v22.17.1 is too old; install Node.js 22.18 or later, which includes npm: https://nodejs.org/\n");
}
