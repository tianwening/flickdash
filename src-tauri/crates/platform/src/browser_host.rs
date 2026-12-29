//! Native Messaging Host manifest generator and installer for browsers.
//!
//! Supports Chromium-family browsers (Chrome, Edge, Brave, Arc, Vivaldi) and
//! Firefox across macOS and Windows path conventions.

use std::fs;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_NATIVE_HOST_NAME: &str = "dev.flickdash.tabs";
pub const DEFAULT_FIREFOX_EXTENSION_ID: &str = "flickdash-bridge@local";

/// The id of the Chromium extension that may talk to the host.
///
/// The extension carries a fixed public key, so its id is the same on every
/// machine. That is what lets the app write the allow list of the native
/// host without asking the user for anything.
pub const CHROMIUM_EXTENSION_ID: &str = "pjabegefgdeklkjdmikjhlickmgajfeg";

/// The name of the host binary that sits next to the app.
pub const HOST_BINARY_NAME: &str = "flickdash-host";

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

    /// The name the user sees for this browser.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave",
            Self::Arc => "Arc",
            Self::Vivaldi => "Vivaldi",
            Self::Firefox => "Firefox",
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

/// The origin the Chromium extension connects from.
pub fn chromium_allowed_origin() -> String {
    format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")
}

/// The home directory of the user.
pub fn user_home() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// The operating system the app runs on.
pub const fn current_os() -> TargetOs {
    #[cfg(target_os = "macos")]
    {
        TargetOs::MacOs
    }
    #[cfg(target_os = "windows")]
    {
        TargetOs::Windows
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        TargetOs::MacOs
    }
}

/// The directory where a browser keeps its profiles.
///
/// The directory only exists when the browser is installed, so it also
/// tells the app which browsers are on the machine.
pub fn user_data_dir(browser: BrowserKind, home: &Path, os: TargetOs) -> PathBuf {
    match os {
        TargetOs::MacOs => {
            let base = home.join("Library/Application Support");
            match browser {
                BrowserKind::Chrome => base.join("Google/Chrome"),
                BrowserKind::Edge => base.join("Microsoft Edge"),
                BrowserKind::Brave => base.join("BraveSoftware/Brave-Browser"),
                BrowserKind::Arc => base.join("Arc/User Data"),
                BrowserKind::Vivaldi => base.join("Vivaldi"),
                BrowserKind::Firefox => base.join("Firefox"),
            }
        }
        TargetOs::Windows => {
            let local = home.join("AppData/Local");
            let roaming = home.join("AppData/Roaming");
            match browser {
                BrowserKind::Chrome => local.join("Google/Chrome/User Data"),
                BrowserKind::Edge => local.join("Microsoft/Edge/User Data"),
                BrowserKind::Brave => local.join("BraveSoftware/Brave-Browser/User Data"),
                BrowserKind::Arc => local.join("Arc/User Data"),
                BrowserKind::Vivaldi => local.join("Vivaldi/User Data"),
                BrowserKind::Firefox => roaming.join("Mozilla/Firefox"),
            }
        }
    }
}

/// The directory the manifests of a browser live in.
pub fn manifest_dir(browser: BrowserKind) -> Option<PathBuf> {
    let home = user_home()?;
    Some(manifest_dir_for(browser, &home, current_os()))
}

/// The host binary that sits next to the running app.
pub fn host_binary_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let folder = exe.parent()?;
    let mut path = folder.join(HOST_BINARY_NAME);
    if cfg!(target_os = "windows") {
        path.set_extension("exe");
    }
    Some(path)
}

/// The browsers of the machine and the state of their native host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserHostState {
    /// The browser.
    pub browser: BrowserKind,
    /// Whether the browser is installed on this machine.
    pub installed: bool,
    /// Whether the manifest of the native host is in place.
    pub host_installed: bool,
}

/// Looks at every browser the app knows about.
pub fn browser_host_states() -> Vec<BrowserHostState> {
    let Some(home) = user_home() else {
        return Vec::new();
    };
    let os = current_os();
    BrowserKind::all()
        .into_iter()
        .map(|browser| {
            let installed = user_data_dir(browser, &home, os).is_dir();
            let host_installed = manifest_dir(browser)
                .map(|dir| dir.join(format!("{DEFAULT_NATIVE_HOST_NAME}.json")).is_file())
                .unwrap_or(false);
            BrowserHostState {
                browser,
                installed,
                host_installed,
            }
        })
        .collect()
}

/// The allow list of a browser for the native host.
fn allow_list(browser: BrowserKind) -> Vec<String> {
    if browser.is_firefox() {
        vec![DEFAULT_FIREFOX_EXTENSION_ID.to_string()]
    } else {
        vec![chromium_allowed_origin()]
    }
}

/// Writes the manifest of the native host for one browser.
pub fn install_host_manifest(
    browser: BrowserKind,
    binary_path: &Path,
    host_name: &str,
) -> Result<PathBuf, BrowserHostError> {
    let dir = manifest_dir(browser)
        .ok_or_else(|| BrowserHostError::Io("the home directory is unknown".to_string()))?;
    install_manifest(
        &dir,
        browser,
        host_name,
        binary_path,
        &allow_list(browser),
    )
}

/// Removes the manifest of the native host for one browser.
pub fn remove_host_manifest(browser: BrowserKind, host_name: &str) -> Result<bool, BrowserHostError> {
    let Some(dir) = manifest_dir(browser) else {
        return Ok(false);
    };
    uninstall_manifest(&dir, host_name)
}

/// Parses a browser name string into a [`BrowserKind`].
pub fn parse_browser_kind(name: &str) -> Option<BrowserKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "chrome" => Some(BrowserKind::Chrome),
        "edge" => Some(BrowserKind::Edge),
        "brave" => Some(BrowserKind::Brave),
        "arc" => Some(BrowserKind::Arc),
        "vivaldi" => Some(BrowserKind::Vivaldi),
        "firefox" => Some(BrowserKind::Firefox),
        _ => None,
    }
}

/// The profiles of a browser that have the extension installed.
pub fn extension_profiles(browser: BrowserKind, extension_id: &str) -> Vec<String> {
    let Some(home) = user_home() else {
        return Vec::new();
    };
    let os = current_os();
    let root = user_data_dir(browser, &home, os);
    let mut profiles = Vec::new();
    if browser.is_firefox() {
        let needle = extension_id.as_bytes();
        if let Ok(entries) = std::fs::read_dir(root.join("Profiles")) {
            for entry in entries.flatten() {
                let path = entry.path().join("prefs.js");
                if let Ok(content) = std::fs::read(path) {
                    if content.windows(needle.len()).any(|part| part == needle) {
                        profiles.push(entry.file_name().to_string_lossy().to_string());
                    }
                }
            }
        }
        return profiles;
    }
    let Ok(entries) = std::fs::read_dir(&root) else {
        return profiles;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != "Default" && !name.starts_with("Profile ") {
            continue;
        }
        let preferences = entry.path().join("Preferences");
        let Ok(content) = std::fs::read_to_string(&preferences) else {
            continue;
        };
        let needle = format!("\"{extension_id}\"");
        if content.contains(&needle) {
            profiles.push(name);
        }
    }
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// An absolute path to the native host binary on this platform.
    fn host_binary() -> PathBuf {
        if cfg!(target_os = "windows") {
            PathBuf::from(r"C:\Program Files\Flickdash\flickdash-host.exe")
        } else {
            PathBuf::from("/usr/local/bin/flickdash-host")
        }
    }

    #[test]
    fn generates_chromium_and_firefox_manifests() {
        let bin = host_binary();
        let bin = bin.as_path();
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
        let bin = host_binary();
        let bin = bin.as_path();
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
