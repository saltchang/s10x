// Temporary directories and fake tools that log their calls, shared by the tests.
#![allow(dead_code)]
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

static COUNT: AtomicUsize = AtomicUsize::new(0);

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> Self {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let dir = env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Writes fakes of `tools` into `bin`; each appends `<name> <args>` to `log` and exits 1 when listed in `failing`.
pub fn fake_tools(bin: &Path, log: &Path, tools: &[&str], failing: &[&str]) {
    fs::create_dir_all(bin).unwrap();
    for tool in tools {
        let status = u8::from(failing.contains(tool));
        let path = bin.join(tool);
        fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"${{0##*/}} $*\" >> \"{}\"\nexit {status}\n",
                log.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

pub fn calls(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .map(|s| s.lines().map(String::from).collect())
        .unwrap_or_default()
}
