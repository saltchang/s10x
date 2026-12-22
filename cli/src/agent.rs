//! The agents the CLI runs in the background: `claude -p` with only read tools, the s10x plugin, no MCP server and a JSON schema for its output.
use crate::util::{run, R};
use serde_json::Value;
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// The array that `claude <args>` prints as JSON, or an empty one when it prints none.
pub fn claude_list(dir: &Path, args: &[&str]) -> Vec<Value> {
    let text = run(dir, "claude", args).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The agent's structured output, or why there is none. `plugin` is from `plugin_dir`; `name` names the agent in each error; `tmp` plus `.in` and `.out` hold the prompt and the output while it runs.
pub fn ask(
    dir: &Path,
    plugin: &str,
    prompt: &str,
    schema: &str,
    limit: Duration,
    name: &str,
    tmp: &Path,
) -> Result<Value, String> {
    let (input, output) = (tmp.with_extension("in"), tmp.with_extension("out"));
    fs::write(&input, prompt).map_err(|e| e.to_string())?;
    let result = run_agent(dir, plugin, schema, limit, name, &input, &output);
    fs::remove_file(&input).ok();
    let text = fs::read_to_string(&output).unwrap_or_default();
    fs::remove_file(&output).ok();
    result?;
    let v: Value =
        serde_json::from_str(&text).map_err(|_| format!("the output of {name} is not JSON"))?;
    // With `verbose` in the user's settings, the output is every message, and the result is the last one.
    let v = match v {
        Value::Array(a) => a
            .into_iter()
            .rfind(|m| m["type"] == "result")
            .unwrap_or_default(),
        v => v,
    };
    if v["is_error"] == true {
        return Err(format!(
            "{name} failed: {}",
            v["result"].as_str().unwrap_or_default()
        ));
    }
    match v.get("structured_output") {
        Some(o) if !o.is_null() => Ok(o.clone()),
        _ => Err(format!("{name} gave no structured result")),
    }
}

/// The plugin directory of the installed s10x plugin.
pub fn plugin_dir(dir: &Path) -> R<String> {
    let out = run(dir, "claude", &["plugin", "list", "--json"])?;
    let list: Value =
        serde_json::from_str(&out).map_err(|e| format!("cannot parse claude plugin list: {e}"))?;
    list.as_array()
        .into_iter()
        .flatten()
        .find(|p| {
            p["id"].as_str().is_some_and(|id| id.starts_with("s10x@")) && p["enabled"] == true
        })
        .and_then(|p| p["installPath"].as_str().map(String::from))
        .ok_or("no enabled s10x plugin: run claude plugin install s10x@s10x".into())
}

/// Runs `claude -p` with the prompt in `input` and its output into `output`, stopping it after `limit`.
fn run_agent(
    dir: &Path,
    plugin: &str,
    schema: &str,
    limit: Duration,
    name: &str,
    input: &Path,
    output: &Path,
) -> R<()> {
    let mut c = Command::new("claude");
    for v in crate::session::SESSION_VARS {
        c.env_remove(v);
    }
    c.args([
        "-p",
        "--restricted",
        "--tools",
        "Read,Grep,Glob",
        "--strict-mcp-config",
    ])
    .args(["--plugin-dir", plugin, "--no-session-persistence"])
    .args(["--output-format", "json", "--json-schema", schema])
    .current_dir(dir)
    .stdin(File::open(input).map_err(|e| e.to_string())?)
    .stdout(File::create(output).map_err(|e| e.to_string())?)
    .stderr(Stdio::null());
    let mut child = c.spawn().map_err(|e| format!("cannot run claude: {e}"))?;
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("{name} failed ({status})"))
            };
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            return Err(format!(
                "{name} did not end within {} minutes",
                limit.as_secs() / 60
            ));
        }
        sleep(Duration::from_millis(200));
    }
}
