//! `s10x protozero`: preview, export and check the prototypes in the repo's `prototypes/`.
//! The engine is the Node.js program in `cli/protozero/`. The binary carries its files and installs them under `~/.cache/s10x/protozero/`, so the product repo gets no file.
use crate::util::{base36, git, here, path_str, run, write_file, R};
use std::{
    collections::hash_map::DefaultHasher,
    env, fs,
    hash::{Hash, Hasher},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{id, Command, Stdio},
};

macro_rules! engine_files {
    ($($name:literal),*) => {
        &[$(($name, include_str!(concat!("../protozero/", $name)))),*]
    };
}

const FILES: &[(&str, &str)] = engine_files!(
    "package.json",
    "package-lock.json",
    "engine.mjs",
    "cells.ts",
    "text.ts",
    "jsx-runtime.ts",
    "terminal.ts",
    "frame.ts",
    "picture.ts",
    "shell.tsx",
    "shell.css"
);
const FORMAT: &str = include_str!("../../docs/prototypes.md");
/// The oldest Node.js that the engine's packages support.
const NODE: (u32, u32) = (22, 18);

pub(crate) enum Op {
    Serve(u16),
    Build,
    /// Columns and rows.
    Text(u16, u16),
    Check,
}

pub(crate) fn protozero(op: Op) -> R<()> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    let cache = Path::new(&home).join(".cache/s10x/protozero");
    let here = here()?;
    tools(&here)?;
    let prototypes = prototypes(&here, &cache)?;
    let engine = install(&cache)?;
    let out = |folder: &str| path_str(&cache.join(folder).join(key(&prototypes))).map(String::from);
    let args = match op {
        Op::Serve(port) => vec!["serve".into(), port.to_string()],
        Op::Check => vec!["check".into()],
        Op::Build => vec!["build".into(), out("export")?],
        Op::Text(cols, rows) => vec![
            "text".into(),
            out("text")?,
            cols.to_string(),
            rows.to_string(),
        ],
    };
    // exec makes the engine this process, so a signal that ends s10x also ends the server.
    let e = Command::new("node")
        .arg(engine.join("engine.mjs"))
        .args([args[0].as_str(), path_str(&prototypes)?])
        .args(&args[1..])
        .exec();
    Err(format!("cannot run node: {e}"))
}

fn tools(dir: &Path) -> R<()> {
    let hint = format!(
        "install Node.js {}.{} or later, which includes npm: https://nodejs.org/",
        NODE.0, NODE.1
    );
    let node = run(dir, "node", &["--version"]).ok();
    let missing: Vec<&str> = [
        ("node", node.is_some()),
        ("npm", run(dir, "npm", &["--version"]).is_ok()),
    ]
    .into_iter()
    .filter_map(|(tool, found)| (!found).then_some(tool))
    .collect();
    if !missing.is_empty() {
        return Err(format!("missing tools: {}; {hint}", missing.join(", ")));
    }
    let version = node.unwrap_or_default();
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0));
    if (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) < NODE {
        return Err(format!("Node.js {version} is too old; {hint}"));
    }
    Ok(())
}

/// `prototypes/` in the current directory, or else at the top of its git working tree.
fn prototypes(here: &Path, cache: &Path) -> R<PathBuf> {
    let top = git(here, &["rev-parse", "--show-toplevel"]).map(PathBuf::from);
    let found = [Some(here.to_path_buf()), top.ok()]
        .into_iter()
        .flatten()
        .map(|d| d.join("prototypes"))
        .find(|d| d.is_dir());
    if let Some(dir) = found {
        return Ok(dir);
    }
    // The binary writes the document out, so that it matches the installed version and needs no network.
    let doc = cache.join("prototypes.md");
    write_file(&doc, FORMAT)?;
    Err(format!(
        "this repo has no prototypes/ folder; its format is described in {}",
        doc.display()
    ))
}

fn key(value: impl Hash) -> String {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    base36(hasher.finish().into())
}

/// The directory of this binary's engine, installed when it is not there yet.
/// shortcut: engines of earlier versions stay, about 20 MB each, because a running preview may still use one; remove old ones when the engine changes often.
fn install(cache: &Path) -> R<PathBuf> {
    let dir = cache.join(format!("engine-{}", key(FILES)));
    if dir.is_dir() {
        return Ok(dir);
    }
    eprintln!("s10x: installing the Protozero engine, once per version");
    // Installed aside and then moved, so that a cut-off install never looks complete.
    let stage = cache.join(format!("stage-{}", id()));
    let installed = FILES
        .iter()
        .try_for_each(|(name, text)| write_file(&stage.join(name), text))
        .and_then(|_| {
            let npm = Command::new("npm")
                .args([
                    "ci",
                    "--ignore-scripts",
                    "--no-audit",
                    "--no-fund",
                    "--no-update-notifier",
                ])
                .current_dir(&stage)
                .stdout(Stdio::null())
                .status()
                .map_err(|e| format!("cannot run npm: {e}"))?;
            // Another s10x may have installed the same engine in the meantime.
            if npm.success() && (fs::rename(&stage, &dir).is_ok() || dir.is_dir()) {
                Ok(())
            } else {
                Err("cannot install the Protozero engine: npm ci failed".into())
            }
        });
    fs::remove_dir_all(&stage).ok();
    installed.map(|_| dir)
}
