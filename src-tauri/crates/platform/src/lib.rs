#[cfg(target_os = "macos")]
mod macos;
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
