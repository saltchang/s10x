//! The local clone: its main working tree, the record and list of `s10x init`, `.s10x.toml`, the approvers and the standing rules.
use crate::util::{git, R};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn common_dir(dir: &Path) -> R<PathBuf> {
    git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map(PathBuf::from)
    .map_err(|_| "run this in a git repo".to_string())
}

pub(crate) fn main_dir(dir: &Path) -> R<PathBuf> {
    Ok(common_dir(dir)?
        .parent()
        .ok_or("cannot find the repo's main working tree")?
        .to_path_buf())
}

/// The file that records that `s10x init` ran in this clone; it lives in the git directory, so git never tracks it.
pub(crate) fn init_record(dir: &Path) -> R<PathBuf> {
    Ok(common_dir(dir)?.join("s10x-init"))
}

/// The user's list of repos `s10x init` ran in, one main directory per line.
pub(crate) fn repo_list() -> R<PathBuf> {
    let home = env::var_os("HOME").ok_or("HOME is not set")?;
    Ok(Path::new(&home).join(".config/s10x/repos"))
}

pub(crate) fn repo_list_text() -> String {
    repo_list()
        .and_then(|p| fs::read_to_string(p).map_err(|e| e.to_string()))
        .unwrap_or_default()
}

pub(crate) const NOT_INIT: &str =
    "s10x init has not run in this clone: run s10x init in the repo first";

/// Prints each standing rule: a file in `.s10x/rules/` of the main working tree that git does not track.
/// A file that a commit put there is left out, because an account that is not an approver can write it.
pub(crate) fn rules(dir: &Path) -> R<()> {
    let main = main_dir(dir)?;
    // -z keeps a name with non-ASCII characters as it is; without it git quotes the name.
    let files = git(&main, &["ls-files", "--others", "-z", "--", ".s10x/rules/"])?;
    for file in files.split('\0').filter(|f| !f.is_empty()) {
        // A file that is not text, such as an editor's swap file, must not hide the other rules.
        match fs::read_to_string(main.join(file)) {
            Ok(text) => println!("== {file}\n{}", text.trim_end()),
            Err(e) => eprintln!("s10x: skipped {file}: {e}"),
        }
    }
    Ok(())
}

/// The accounts `.s10x.toml` lists as approvers; None when it lists none, and the repo owner approves.
pub(crate) fn approvers(config: &toml::Table) -> Option<Vec<&str>> {
    let list = config.get("approvers")?.as_array()?;
    Some(list.iter().filter_map(|v| v.as_str()).collect()).filter(|l: &Vec<&str>| !l.is_empty())
}

/// The approvers as `skills/post/SKILL.md` defines them: from `.s10x.toml` on origin's `default` branch as last fetched, or `owner`.
pub(crate) fn origin_approvers(dir: &Path, default: &str, owner: &str) -> R<Vec<String>> {
    let config: toml::Table = git(dir, &["show", &format!("origin/{default}:.s10x.toml")])
        .unwrap_or_default()
        .parse()
        .map_err(|e| format!(".s10x.toml has a format error: {e}"))?;
    let list = approvers(&config).unwrap_or(vec![owner]);
    Ok(list.into_iter().map(String::from).collect())
}

/// The repo's `.s10x.toml` in `dir`, or None when it has none.
pub(crate) fn repo_config(dir: &Path) -> R<Option<toml::Table>> {
    let Ok(text) = fs::read_to_string(dir.join(".s10x.toml")) else {
        return Ok(None);
    };
    text.parse()
        .map(Some)
        .map_err(|e| format!(".s10x.toml has a format error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::approvers;

    #[test]
    fn an_empty_approver_list_leaves_the_repo_owner_as_approver() {
        let parse = |t: &str| t.parse::<toml::Table>().unwrap();
        assert_eq!(approvers(&parse("approvers = []")), None);
        assert_eq!(approvers(&parse("")), None);
        assert_eq!(approvers(&parse("approvers = [\"a\"]")), Some(vec!["a"]));
    }
}
