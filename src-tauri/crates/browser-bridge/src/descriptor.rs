//! The file that tells a native host where the running app listens.
//!
//! The browser starts the native host without any arguments, so the host
//! has to find the app on its own. The app writes a small file into its
//! data directory; the host reads it, connects and proves itself with the
//! secret inside the file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The identifier of the app. It matches the identifier of the Tauri app,
/// because the data directory is named after it.
pub const APP_IDENTIFIER: &str = "dev.flickdash.app";

/// The name of the descriptor file inside the data directory.
pub const DESCRIPTOR_FILE: &str = "browser-bridge.json";

/// Where the running app listens for its browsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Descriptor {
    /// The port of the loopback listener.
    pub port: u16,
    /// The secret a host has to send before it may talk to the app.
    pub token: String,
}

/// The directory the app keeps its data in.
///
/// It is the same directory Tauri uses for `app_data_dir`, so the app and
/// the host agree without sharing any code.
pub fn default_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(APP_IDENTIFIER),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let roaming = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(roaming).join(APP_IDENTIFIER))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// The file the app writes and the host reads.
pub fn default_descriptor_path() -> Option<PathBuf> {
    Some(default_data_dir()?.join(DESCRIPTOR_FILE))
}

/// Reads a descriptor from a file.
pub fn read_descriptor(path: &Path) -> Result<Descriptor, String> {
    let raw = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&raw).map_err(|error| error.to_string())
}

/// Writes a descriptor to a file.
///
/// On unix the file is only readable by its owner, because the secret
/// inside it lets a process talk to the app.
pub fn write_descriptor(path: &Path, descriptor: &Descriptor) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let raw = serde_json::to_string(descriptor).map_err(|error| error.to_string())?;
    std::fs::write(path, raw).map_err(|error| error.to_string())?;
    restrict_to_owner(path)?;
    Ok(())
}

/// Removes the permissions of other users from the descriptor.
fn restrict_to_owner(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path)
            .map_err(|error| error.to_string())?
            .permissions();
        permissions.set_mode(0o600);
        std::fs::set_permissions(path, permissions).map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_descriptor_round_trips() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("browser-bridge.json");
        let descriptor = Descriptor {
            port: 4242,
            token: "secret".into(),
        };
        write_descriptor(&path, &descriptor).expect("write");
        assert_eq!(read_descriptor(&path).expect("read"), descriptor);
    }

    #[test]
    fn a_missing_descriptor_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(read_descriptor(&dir.path().join("missing.json")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_descriptor_is_only_readable_by_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("browser-bridge.json");
        write_descriptor(
            &path,
            &Descriptor {
                port: 1,
                token: "secret".into(),
            },
        )
        .expect("write");
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }
}
