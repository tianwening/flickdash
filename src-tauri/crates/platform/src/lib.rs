pub mod autostart;
pub mod bookmarks;
pub mod browser_host;
pub mod clipboard;
mod focus;
mod icon;
pub mod keyring;
pub mod locale;
pub mod paste;
mod lnk;
mod paths;
mod png;
pub mod selection;
pub mod system;
mod windows_clipboard_logic;
mod windows_keyring_logic;
mod windows_logic;
pub mod window_ops;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{place_on_builtin, preview_builtin};
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_clipboard;
#[cfg(target_os = "windows")]
mod windows_keyring;

pub use paths::{
    clean_display_name, depth_allowed, is_shortcut_file_name, is_within_max_depth, is_within_scope,
    normalize_windows_path, normalized_key, paths_equal, scope_relative_depth,
    shortcut_display_name, start_menu_scopes, NormalizedPath, PathPrefix, MAX_SCOPE_DEPTH,
    START_MENU_ENV_KEYS, START_MENU_PROGRAMS,
};

pub use icon::{
    icon_bitmaps_to_release, icon_destination, icon_natural_size, DibLayout, TARGET_SIZE,
};

pub use focus::{
    choose_own_window, classify_window, focus_restore_window, friendly_process_name,
    needs_input_attach, process_display_name, show_action, window_handle_from_id, ShowAction,
    WindowChoice, WindowInfo, MAX_OWNER_HOPS,
};

pub use lnk::{
    describe_shortcut, display_title, expand_environment, file_name, is_absolute_path,
    join_windows_path, parent_directory, parse_shortcut, read_shortcut_bytes, scan_shortcuts,
    search_keywords, Environment, IconSource, LocalFileSystem, ScanEntry, ScannedShortcut,
    ShortcutFileSystem, ShortcutInfo, MAX_LNK_BYTES,
};

pub use png::{dib_to_rgba, encode_rgba, png_size};

/// Width and height, in pixels, of the icon PNGs this crate returns. Both
/// platforms render to this size so the front end can trust the shape.
pub const ICON_SIZE: u32 = 64;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use unsupported as imp;
#[cfg(target_os = "windows")]
use windows as imp;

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

pub fn scan_applications_with_options(include_system_settings: bool) -> Vec<AppEntry> {
    imp::scan_applications_with_options(include_system_settings)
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

/// Returns true when a focus-loss event should dismiss the launcher panel.
/// On macOS, transient focus losses (such as screenshot overlays) keep the
/// panel visible; only an outside mouse click or switching to another regular
/// application dismisses it.
pub fn should_dismiss_on_blur(own_id: &str) -> bool {
    imp::should_dismiss_on_blur(own_id)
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
