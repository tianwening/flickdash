//! Native Messaging Host manifest generator and installer for browsers.
//!
//! Supports Chromium-family browsers (Chrome, Edge, Brave, Arc, Vivaldi) and
//! Firefox across macOS and Windows path conventions.

use std::fs;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_NATIVE_HOST_NAME: &str = "dev.flickdash.tabs";
pub const DEFAULT_FIREFOX_EXTENSION_ID: &str = "flickdash-bridge@local";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Arc,
    Vivaldi,
    Firefox,
}

impl BrowserKind {
    pub const fn all() -> [BrowserKind; 6] {
        [
            BrowserKind::Chrome,
            BrowserKind::Edge,
            BrowserKind::Brave,
            BrowserKind::Arc,
            BrowserKind::Vivaldi,
            BrowserKind::Firefox,
        ]
    }

    pub const fn is_firefox(self) -> bool {
        matches!(self, BrowserKind::Firefox)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            BrowserKind::Chrome => "chrome",
            BrowserKind::Edge => "edge",
            BrowserKind::Brave => "brave",
            BrowserKind::Arc => "arc",
            BrowserKind::Vivaldi => "vivaldi",
            BrowserKind::Firefox => "firefox",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    MacOs,
    Windows,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BrowserHostError {
    #[error("invalid native host name")]
    InvalidHostName,
    #[error("native host binary path must be absolute")]
    RelativeBinaryPath,
    #[error("path traversal is not allowed")]
    PathTraversal,
    #[error("empty allowed origins or extension list")]
    EmptyAllowList,
    #[error("io error: {0}")]
    Io(String),
}

fn validate_host_name(name: &str) -> Result<(), BrowserHostError> {
    if name.is_empty()
        || name.len() > 128
        || name.starts_with('.')
        || name.ends_with('.')
        || name.contains("..")
        || !name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-')
    {
        return Err(BrowserHostError::InvalidHostName);
    }
    Ok(())
}

fn has_parent_traversal(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// Returns the browser's Native Messaging Hosts directory for a given OS.
pub fn manifest_dir_for(browser: BrowserKind, home: &Path, os: TargetOs) -> PathBuf {
    match os {
        TargetOs::MacOs => {
            let base = home.join("Library/Application Support");
            match browser {
                BrowserKind::Chrome => base.join("Google/Chrome/NativeMessagingHosts"),
                BrowserKind::Edge => base.join("Microsoft Edge/NativeMessagingHosts"),
                BrowserKind::Brave => {
                    base.join("BraveSoftware/Brave-Browser/NativeMessagingHosts")
                }
                BrowserKind::Arc => base.join("Arc/User Data/NativeMessagingHosts"),
                BrowserKind::Vivaldi => base.join("Vivaldi/NativeMessagingHosts"),
                BrowserKind::Firefox => base.join("Mozilla/NativeMessagingHosts"),
            }
        }
        TargetOs::Windows => {
            let base = home.join("AppData/Local");
            match browser {
                BrowserKind::Chrome => base.join("Google/Chrome/User Data/NativeMessagingHosts"),
                BrowserKind::Edge => base.join("Microsoft/Edge/User Data/NativeMessagingHosts"),
                BrowserKind::Brave => {
                    base.join("BraveSoftware/Brave-Browser/User Data/NativeMessagingHosts")
                }
                BrowserKind::Arc => base.join("Arc/User Data/NativeMessagingHosts"),
                BrowserKind::Vivaldi => base.join("Vivaldi/User Data/NativeMessagingHosts"),
                BrowserKind::Firefox => {
                    home.join("AppData/Roaming/Mozilla/NativeMessagingHosts")
                }
            }
        }
    }
}

/// Generates the JSON Native Messaging Host manifest for a browser.
pub fn generate_manifest_json(
    browser: BrowserKind,
    host_name: &str,
    binary_path: &Path,
    allow_list: &[String],
) -> Result<String, BrowserHostError> {
    validate_host_name(host_name)?;
    if !binary_path.is_absolute() {
        return Err(BrowserHostError::RelativeBinaryPath);
    }
    if has_parent_traversal(binary_path) {
        return Err(BrowserHostError::PathTraversal);
    }
    if allow_list.is_empty() || allow_list.iter().any(|item| item.trim().is_empty()) {
        return Err(BrowserHostError::EmptyAllowList);
    }

    let allow_key = if browser.is_firefox() {
        "allowed_extensions"
    } else {
        "allowed_origins"
    };
    let allow_items = allow_list
        .iter()
        .map(|item| format!("    \"{}\"", json_escape(item)))
        .collect::<Vec<_>>()
        .join(",\n");
    let path_str = json_escape(&binary_path.to_string_lossy());

    Ok(format!(
        "{{\n  \"name\": \"{}\",\n  \"description\": \"Flickdash local browser tab bridge\",\n  \"path\": \"{}\",\n  \"type\": \"stdio\",\n  \"{}\": [\n{}\n  ]\n}}\n",
        json_escape(host_name),
        path_str,
        allow_key,
        allow_items
    ))
}

/// Writes the manifest file into `target_dir/<host_name>.json`.
pub fn install_manifest(
    target_dir: &Path,
    browser: BrowserKind,
    host_name: &str,
    binary_path: &Path,
    allow_list: &[String],
) -> Result<PathBuf, BrowserHostError> {
    if has_parent_traversal(target_dir) {
        return Err(BrowserHostError::PathTraversal);
    }
    let json = generate_manifest_json(browser, host_name, binary_path, allow_list)?;
    fs::create_dir_all(target_dir).map_err(|error| BrowserHostError::Io(error.to_string()))?;
    let path = target_dir.join(format!("{host_name}.json"));
    fs::write(&path, json).map_err(|error| BrowserHostError::Io(error.to_string()))?;
    Ok(path)
}

/// Removes `target_dir/<host_name>.json` if present.
pub fn uninstall_manifest(target_dir: &Path, host_name: &str) -> Result<bool, BrowserHostError> {
    validate_host_name(host_name)?;
    if has_parent_traversal(target_dir) {
        return Err(BrowserHostError::PathTraversal);
    }
    let path = target_dir.join(format!("{host_name}.json"));
    if !path.exists() {
        return Ok(false);
    }
    fs::remove_file(&path).map_err(|error| BrowserHostError::Io(error.to_string()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn generates_chromium_and_firefox_manifests() {
        let bin = Path::new("/usr/local/bin/flickdash-host");
        let chrome = generate_manifest_json(
            BrowserKind::Chrome,
            DEFAULT_NATIVE_HOST_NAME,
            bin,
            &["chrome-extension://abcdef/".to_owned()],
        )
        .unwrap();
        assert!(chrome.contains("\"allowed_origins\""));
        assert!(!chrome.contains("\"allowed_extensions\""));

        let firefox = generate_manifest_json(
            BrowserKind::Firefox,
            DEFAULT_NATIVE_HOST_NAME,
            bin,
            &[DEFAULT_FIREFOX_EXTENSION_ID.to_owned()],
        )
        .unwrap();
        assert!(firefox.contains("\"allowed_extensions\""));
        assert!(!firefox.contains("\"allowed_origins\""));
    }

    #[test]
    fn installs_and_uninstalls_in_tempdir() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("NativeMessagingHosts");
        let bin = Path::new("/usr/local/bin/flickdash-host");
        let installed = install_manifest(
            &target,
            BrowserKind::Brave,
            DEFAULT_NATIVE_HOST_NAME,
            bin,
            &["chrome-extension://abcdef/".to_owned()],
        )
        .unwrap();
        assert!(installed.exists());
        let content = fs::read_to_string(&installed).unwrap();
        assert!(content.contains(DEFAULT_NATIVE_HOST_NAME));

        assert!(uninstall_manifest(&target, DEFAULT_NATIVE_HOST_NAME).unwrap());
        assert!(!installed.exists());
        assert!(!uninstall_manifest(&target, DEFAULT_NATIVE_HOST_NAME).unwrap());
    }

    #[test]
    fn rejects_invalid_paths_and_host_names() {
        let dir = tempdir().unwrap();
        assert_eq!(
            generate_manifest_json(
                BrowserKind::Chrome,
                "../evil",
                Path::new("/usr/bin/host"),
                &["chrome-extension://id/".to_owned()],
            ),
            Err(BrowserHostError::InvalidHostName)
        );
        assert_eq!(
            generate_manifest_json(
                BrowserKind::Chrome,
                DEFAULT_NATIVE_HOST_NAME,
                Path::new("relative/host"),
                &["chrome-extension://id/".to_owned()],
            ),
            Err(BrowserHostError::RelativeBinaryPath)
        );
        assert_eq!(
            install_manifest(
                &dir.path().join("../escape"),
                BrowserKind::Edge,
                DEFAULT_NATIVE_HOST_NAME,
                Path::new("/usr/bin/host"),
                &["chrome-extension://id/".to_owned()],
            ),
            Err(BrowserHostError::PathTraversal)
        );
    }

    #[test]
    fn path_tables_cover_all_browsers_for_macos_and_windows() {
        let home = Path::new("/home/test");
        for browser in BrowserKind::all() {
            let mac_path = manifest_dir_for(browser, home, TargetOs::MacOs);
            let win_path = manifest_dir_for(browser, home, TargetOs::Windows);
            assert!(mac_path.ends_with("NativeMessagingHosts"));
            assert!(win_path.ends_with("NativeMessagingHosts"));
        }
    }
}
