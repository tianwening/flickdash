#[cfg(target_os = "macos")]
use std::io::Read;
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use crate::PlatformError;

#[cfg(target_os = "macos")]
const SHORTCUTS_BIN: &str = "/usr/bin/shortcuts";
const MAX_NAME_LEN: usize = 256;
#[cfg(target_os = "macos")]
const MAX_OUTPUT_BYTES: u64 = 1024 * 1024;
#[cfg(target_os = "macos")]
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppleShortcutItem {
    pub name: String,
    pub folder: Option<String>,
}

pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name == name.trim()
        && !name.starts_with('-')
        && !name.chars().any(|ch| ch.is_control())
}

pub fn parse_lines(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub fn merge_shortcuts_with_folders(
    all_names: Vec<String>,
    folder_entries: Vec<(String, Vec<String>)>,
) -> Vec<AppleShortcutItem> {
    use std::collections::HashMap;

    let mut folder_by_name: HashMap<String, String> = HashMap::new();
    for (folder, names) in folder_entries {
        for name in names {
            folder_by_name.entry(name).or_insert_with(|| folder.clone());
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::with_capacity(all_names.len());
    for name in all_names {
        if seen.insert(name.clone()) {
            let folder = folder_by_name.remove(&name);
            items.push(AppleShortcutItem { name, folder });
        }
    }
    items
}

#[cfg(target_os = "macos")]
fn run_shortcuts_cli(args: &[&str], timeout: Duration) -> Result<String, PlatformError> {
    let mut child = Command::new(SHORTCUTS_BIN)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let start = Instant::now();
    loop {
        match child.try_wait()? {
            Some(status) => {
                let mut stdout_buf = String::new();
                if let Some(stdout) = child.stdout.take() {
                    stdout
                        .take(MAX_OUTPUT_BYTES)
                        .read_to_string(&mut stdout_buf)?;
                }
                if status.success() {
                    return Ok(stdout_buf);
                }
                let mut stderr_buf = String::new();
                if let Some(stderr) = child.stderr.take() {
                    let _ = stderr.take(4096).read_to_string(&mut stderr_buf);
                }
                let detail = stderr_buf.trim();
                return Err(PlatformError::LaunchFailed(if detail.is_empty() {
                    format!("shortcuts exit {:?}", status.code())
                } else {
                    detail.to_string()
                }));
            }
            None => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PlatformError::LaunchFailed("shortcuts timeout".to_string()));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

pub fn is_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        std::path::Path::new(SHORTCUTS_BIN).is_file()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn list_shortcuts() -> Result<Vec<AppleShortcutItem>, PlatformError> {
    #[cfg(target_os = "macos")]
    {
        if !is_available() {
            return Err(PlatformError::Unsupported("apple_shortcuts".to_string()));
        }
        let all_raw = run_shortcuts_cli(&["list"], COMMAND_TIMEOUT)?;
        let all_names = parse_lines(&all_raw);
        let folders_raw =
            run_shortcuts_cli(&["list", "--folders"], COMMAND_TIMEOUT).unwrap_or_default();
        let folder_names = parse_lines(&folders_raw);
        let mut folder_entries = Vec::new();
        for folder in folder_names {
            if !is_valid_name(&folder) {
                continue;
            }
            if let Ok(raw) = run_shortcuts_cli(&["list", "--folder-name", &folder], COMMAND_TIMEOUT)
            {
                folder_entries.push((folder, parse_lines(&raw)));
            }
        }
        Ok(merge_shortcuts_with_folders(all_names, folder_entries))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(PlatformError::Unsupported("apple_shortcuts".to_string()))
    }
}

pub fn run_shortcut(name: &str) -> Result<(), PlatformError> {
    if !is_valid_name(name) {
        return Err(PlatformError::LaunchFailed(
            "invalid shortcut name".to_string(),
        ));
    }
    #[cfg(target_os = "macos")]
    {
        if !is_available() {
            return Err(PlatformError::Unsupported("apple_shortcuts".to_string()));
        }
        Command::new(SHORTCUTS_BIN)
            .args(["run", name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        Err(PlatformError::Unsupported("apple_shortcuts".to_string()))
    }
}

pub fn view_shortcut(name: &str) -> Result<(), PlatformError> {
    if !is_valid_name(name) {
        return Err(PlatformError::OpenFailed(
            "invalid shortcut name".to_string(),
        ));
    }
    #[cfg(target_os = "macos")]
    {
        if !is_available() {
            return Err(PlatformError::Unsupported("apple_shortcuts".to_string()));
        }
        Command::new(SHORTCUTS_BIN)
            .args(["view", name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        Err(PlatformError::Unsupported("apple_shortcuts".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_shortcut_names() {
        assert!(is_valid_name("Bob.Translate.v2"));
        assert!(is_valid_name("闪念胶囊"));
        assert!(is_valid_name("Quick Note"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name(" leading"));
        assert!(!is_valid_name("trailing "));
        assert!(!is_valid_name("--flag"));
        assert!(!is_valid_name("bad\nname"));
        assert!(!is_valid_name(&"a".repeat(257)));
    }

    #[test]
    fn parses_and_merges_shortcuts_with_folders() {
        let lines = parse_lines("\n Alpha \r\n\nBeta\nGamma\n");
        assert_eq!(lines, vec!["Alpha", "Beta", "Gamma"]);
        let merged = merge_shortcuts_with_folders(
            vec![
                "Alpha".into(),
                "Beta".into(),
                "Alpha".into(),
                "Gamma".into(),
            ],
            vec![
                ("Work".into(), vec!["Alpha".into()]),
                ("Other".into(), vec!["Alpha".into(), "Gamma".into()]),
            ],
        );
        assert_eq!(
            merged,
            vec![
                AppleShortcutItem {
                    name: "Alpha".into(),
                    folder: Some("Work".into()),
                },
                AppleShortcutItem {
                    name: "Beta".into(),
                    folder: None,
                },
                AppleShortcutItem {
                    name: "Gamma".into(),
                    folder: Some("Other".into()),
                },
            ]
        );
    }
}
