//! Local Script Commands discovery and safe ID-based execution.
//!
//! Users place scripts inside `~/.flickdash/scripts` (or `%USERPROFILE%\.flickdash\scripts`).
//! Raycast-compatible metadata headers (`@raycast.title`, `@raycast.description`,
//! `@raycast.packageName`, `@raycast.mode`) are parsed without executing anything.
//! Execution resolves strictly by scanned script ID so the front end never sends
//! shell strings or arbitrary paths.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use flickdash_core::model::Command as IndexCommand;

const SCRIPT_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_SCRIPTS: usize = 200;
const MAX_HEADER_LINES: usize = 60;
const ALLOWED_EXTENSIONS: &[&str] = &["sh", "zsh", "bash", "py", "js", "mjs", "ps1", "bat", "cmd"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptMeta {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub package_name: Option<String>,
    pub path: PathBuf,
}

/// Default user script commands folder.
pub fn default_scripts_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".flickdash").join("scripts"))
}

/// Parses `@raycast.*` metadata comments from the top of a script file.
pub fn parse_script_header(path: &Path, content: &str) -> ScriptMeta {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("script")
        .to_string();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("script")
        .to_string();

    let mut title = None;
    let mut description = None;
    let mut package_name = None;

    for line in content.lines().take(MAX_HEADER_LINES) {
        let trimmed = line.trim();
        let comment = trimmed
            .strip_prefix('#')
            .or_else(|| trimmed.strip_prefix("//"))
            .or_else(|| trimmed.strip_prefix("::"))
            .or_else(|| trimmed.strip_prefix("REM "))
            .or_else(|| trimmed.strip_prefix("rem "));
        let Some(rest) = comment else {
            continue;
        };
        let rest = rest.trim();
        if let Some(value) = rest.strip_prefix("@raycast.title") {
            let value = value.trim();
            if !value.is_empty() {
                title = Some(value.to_string());
            }
        } else if let Some(value) = rest.strip_prefix("@raycast.description") {
            let value = value.trim();
            if !value.is_empty() {
                description = Some(value.to_string());
            }
        } else if let Some(value) = rest.strip_prefix("@raycast.packageName") {
            let value = value.trim();
            if !value.is_empty() {
                package_name = Some(value.to_string());
            }
        }
    }

    ScriptMeta {
        id: file_name,
        title: title.unwrap_or(stem),
        description,
        package_name,
        path: path.to_path_buf(),
    }
}

fn is_allowed_script_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let ext_lower = ext.to_ascii_lowercase();
    ALLOWED_EXTENSIONS.contains(&ext_lower.as_str())
}

/// Scans `dir` for direct child script files without executing any of them.
pub fn scan_scripts_dir(dir: &Path) -> Vec<ScriptMeta> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut scripts = Vec::new();
    for entry in entries.flatten() {
        if scripts.len() >= MAX_SCRIPTS {
            break;
        }
        let path = entry.path();
        if !is_allowed_script_file(&path) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        scripts.push(parse_script_header(&path, &content));
    }
    scripts.sort_by(|a, b| a.title.cmp(&b.title));
    scripts
}

/// Converts scanned scripts into indexable builtin commands (`script:<filename>`).
pub fn script_commands() -> Vec<IndexCommand> {
    let Some(dir) = default_scripts_dir() else {
        return Vec::new();
    };
    scan_scripts_dir(&dir)
        .into_iter()
        .map(|meta| {
            let mut keywords = vec!["script".to_string(), "脚本".to_string()];
            if let Some(pkg) = &meta.package_name {
                keywords.push(pkg.clone());
            }
            let subtitle = meta
                .description
                .or(meta.package_name)
                .or_else(|| Some("builtin.scripts.description".to_string()));
            IndexCommand::builtin(
                format!("script:{}", meta.id),
                meta.title,
                subtitle,
                keywords,
            )
        })
        .collect()
}

/// Resolves a script file safely inside `dir` by exact file name only.
fn resolve_script_in_dir(dir: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return None;
    }
    let candidate = dir.join(id);
    if !is_allowed_script_file(&candidate) {
        return None;
    }
    let canonical_dir = fs::canonicalize(dir).ok()?;
    let canonical_file = fs::canonicalize(&candidate).ok()?;
    if !canonical_file.starts_with(&canonical_dir) {
        return None;
    }
    Some(canonical_file)
}

fn command_for_script(path: &Path) -> Command {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "py" => {
            let mut cmd = Command::new(if cfg!(target_os = "windows") {
                "python"
            } else {
                "/usr/bin/python3"
            });
            cmd.arg(path);
            cmd
        }
        "js" | "mjs" => {
            let mut cmd = Command::new("node");
            cmd.arg(path);
            cmd
        }
        "ps1" => {
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            cmd.arg(path);
            cmd
        }
        "bat" | "cmd" => {
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/C");
            cmd.arg(path);
            cmd
        }
        "zsh" => {
            let mut cmd = Command::new("/bin/zsh");
            cmd.arg(path);
            cmd
        }
        "bash" => {
            let mut cmd = Command::new("/bin/bash");
            cmd.arg(path);
            cmd
        }
        _ => {
            let mut cmd = Command::new("/bin/sh");
            cmd.arg(path);
            cmd
        }
    }
}

fn spawn_script(dir: &Path, id: &str) -> Result<std::process::Child, String> {
    let path =
        resolve_script_in_dir(dir, id).ok_or_else(|| format!("error.script.not_found: {id}"))?;
    command_for_script(&path)
        .spawn()
        .map_err(|error| format!("error.script.failed: {error}"))
}

fn wait_for_script(mut child: std::process::Child, id: &str) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                return Err(format!("error.script.failed: {status}"));
            }
            Ok(None) => {
                if start.elapsed() >= SCRIPT_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("error.script.timeout: {id}"));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => return Err(format!("error.script.failed: {error}")),
        }
    }
}

/// Starts a local script command strictly by its scanned ID.
///
/// Resolution and process start happen before returning, so a missing script
/// or an interpreter that cannot start is still reported to the caller right
/// away. Waiting for the script and enforcing its timeout run on a worker
/// thread; `on_finish` receives the same error `run_script` used to return so
/// a late failure can be reported once the panel is already gone.
pub fn start_script<F>(id: &str, on_finish: F) -> Result<(), String>
where
    F: FnOnce(Result<(), String>) + Send + 'static,
{
    let dir = default_scripts_dir().ok_or_else(|| "error.script.not_found".to_string())?;
    let child = spawn_script(&dir, id)?;
    let script_id = id.to_string();
    std::thread::spawn(move || {
        on_finish(wait_for_script(child, &script_id));
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_raycast_script_headers_and_falls_back_to_filename() {
        let path = Path::new("/tmp/toggle-wifi.sh");
        let content = "\
#!/bin/bash
# @raycast.title Toggle Wi-Fi
# @raycast.description Turn Wi-Fi on or off
# @raycast.packageName System
echo hello
";
        let meta = parse_script_header(path, content);
        assert_eq!(meta.id, "toggle-wifi.sh");
        assert_eq!(meta.title, "Toggle Wi-Fi");
        assert_eq!(meta.description.as_deref(), Some("Turn Wi-Fi on or off"));
        assert_eq!(meta.package_name.as_deref(), Some("System"));

        let plain = parse_script_header(Path::new("/tmp/clean-cache.py"), "print('ok')\n");
        assert_eq!(plain.title, "clean-cache");
        assert!(plain.description.is_none());
    }

    #[test]
    fn rejects_traversal_script_ids() {
        let dir = Path::new("/tmp");
        assert!(resolve_script_in_dir(dir, "../evil.sh").is_none());
        assert!(resolve_script_in_dir(dir, "sub/evil.sh").is_none());
        assert!(resolve_script_in_dir(dir, "").is_none());
    }

    #[test]
    fn spawning_an_unknown_script_reports_not_found_without_running_anything() {
        let dir = tempfile::tempdir().unwrap();
        let error = spawn_script(dir.path(), "missing.sh").unwrap_err();
        assert!(error.starts_with("error.script.not_found"));

        let error = spawn_script(dir.path(), "../evil.sh").unwrap_err();
        assert!(error.starts_with("error.script.not_found"));
    }
}
