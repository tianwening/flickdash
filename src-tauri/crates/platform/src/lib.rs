#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{place_on_builtin, preview_builtin};
#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(target_os = "windows")]
use windows as imp;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use unsupported as imp;

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("failed to launch {0}")]
    LaunchFailed(String),
    #[error("application is not running: {0}")]
    ApplicationNotRunning(String),
    #[error("failed to open {0}")]
    OpenFailed(String),
    #[error("unsupported on this platform: {0}")]
    Unsupported(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub path: String,
    pub bundle_id: Option<String>,
    pub title: String,
    pub version: Option<String>,
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmostApp {
    pub id: String,
    pub name: String,
}

pub fn default_search_scopes() -> Vec<PathBuf> {
    imp::default_search_scopes()
}

pub fn scan_applications() -> Vec<AppEntry> {
    imp::scan_applications()
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    imp::launch_application(path)
}

pub fn open_target(target: &str) -> Result<(), PlatformError> {
    imp::open_target(target)
}

pub fn frontmost_application() -> Option<FrontmostApp> {
    imp::frontmost_application()
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    imp::activate_application(id)
}

/// Brings the current application to the foreground. Background activations on
/// macOS show the window but do not reliably make the process frontmost, which
/// lets the window lose focus immediately after it appears.
pub fn activate_self() -> Result<(), PlatformError> {
    imp::activate_self()
}

/// PNG bytes for an application icon, when the platform can render one.
pub fn application_icon(path: &str) -> Option<Vec<u8>> {
    imp::application_icon(path)
}

/// Keeps the process alive while it idles with no visible window so the
/// global shortcut keeps working. No-op on platforms without sudden
/// termination.
pub fn keep_alive_when_idle() {
    #[cfg(target_os = "macos")]
    macos::disable_sudden_termination();
}
