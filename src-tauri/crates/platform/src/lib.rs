pub mod apple_shortcuts;
pub mod autostart;
pub mod blur;
pub mod bookmarks;
pub mod browser_host;
pub mod clipboard;
pub mod drag_guides;
pub mod file_contents;
pub mod file_text;
mod focus;
pub mod fs_scan;
pub mod fs_watch;
mod icon;
pub mod keyring;
mod lnk;
pub mod locale;
pub mod metrics;
pub mod packages;
pub mod paste;
mod paths;
mod png;
pub mod powertoys;
pub mod processes;
pub mod sandbox;
pub mod screen_capture;
pub mod screen_overlay;
pub mod screenshot_ocr;
pub mod selection;
pub mod system;
pub mod thumbnails;
pub mod uninstall;
pub mod window_ops;
mod windows_clipboard_logic;
mod windows_keyring_logic;
mod windows_logic;
#[cfg(any(target_os = "windows", test))]
mod windows_spawn_logic;
pub mod windows_uninstall;
pub mod windows_usn;

#[cfg(target_os = "windows")]
pub(crate) mod windows_sandbox;

#[cfg(target_os = "macos")]
mod macos;
pub use drag_guides::{drag_guides_begin, drag_guides_end, drag_guides_update};
#[cfg(target_os = "macos")]
pub use macos::{
    center_on_pointer, configure_launcher_spaces, place_on_builtin, preview_builtin,
    restore_panel_positions, set_panel_size_keep_top, snapshot_panel_positions,
};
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
    #[error("application is still running: {0}")]
    ApplicationStillRunning(String),
    #[error("failed to open {0}")]
    OpenFailed(String),
    #[error("unsupported on this platform: {0}")]
    Unsupported(String),
    #[error("automation permission denied")]
    AutomationDenied,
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

/// Built-in Windows Settings pages launched via `ms-settings:` URIs when the
/// user enables "Include System Settings panes".
///
/// Kept in the crate root so unit tests cover it on every platform.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn windows_system_settings_entries() -> Vec<AppEntry> {
    const PANES: &[(&str, &str, &[&str])] = &[
        (
            "ms-settings:display",
            "Display Settings",
            &["显示", "屏幕", "分辨率", "display", "screen"],
        ),
        (
            "ms-settings:sound",
            "Sound Settings",
            &["声音", "音频", "音量", "sound", "audio"],
        ),
        (
            "ms-settings:bluetooth",
            "Bluetooth & Devices",
            &["蓝牙", "设备", "bluetooth", "devices"],
        ),
        (
            "ms-settings:network",
            "Network & Internet",
            &["网络", "wifi", "internet", "network"],
        ),
        (
            "ms-settings:personalization",
            "Personalization",
            &["个性化", "壁纸", "主题", "theme", "wallpaper"],
        ),
        (
            "ms-settings:appsfeatures",
            "Installed Apps",
            &["应用", "卸载", "apps", "installed"],
        ),
        (
            "ms-settings:privacy",
            "Privacy & Security",
            &["隐私", "安全", "privacy", "security"],
        ),
        (
            "ms-settings:windowsupdate",
            "Windows Update",
            &["更新", "update", "windows update"],
        ),
        (
            "ms-settings:dateandtime",
            "Date & Time",
            &["时间", "日期", "时区", "date", "time"],
        ),
        (
            "ms-settings:regionlanguage",
            "Language & Region",
            &["语言", "区域", "language", "region"],
        ),
        (
            "ms-settings:powersleep",
            "Power & Sleep",
            &["电源", "睡眠", "power", "sleep"],
        ),
        (
            "ms-settings:batterysaver",
            "Battery Saver",
            &["电池", "省电", "battery"],
        ),
        (
            "ms-settings:storagesense",
            "Storage",
            &["存储", "磁盘", "storage", "disk"],
        ),
        (
            "ms-settings:defaultapps",
            "Default Apps",
            &["默认应用", "default apps"],
        ),
        (
            "ms-settings:easeofaccess",
            "Accessibility",
            &["辅助功能", "无障碍", "accessibility"],
        ),
        (
            "ms-settings:accounts",
            "Accounts",
            &["账户", "账号", "accounts"],
        ),
    ];
    PANES
        .iter()
        .map(|(uri, title, keywords)| AppEntry {
            path: (*uri).to_string(),
            bundle_id: Some((*uri).to_string()),
            title: (*title).to_string(),
            version: None,
            keywords: keywords.iter().map(|kw| (*kw).to_string()).collect(),
        })
        .collect()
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

/// Process identifier of the current frontmost application, when available.
pub fn frontmost_application_pid() -> Option<u32> {
    imp::frontmost_application_pid()
}

pub fn is_application_running(id: &str) -> bool {
    imp::is_application_running(id)
}

pub fn hide_application(id: &str) -> Result<(), PlatformError> {
    imp::hide_application(id)
}

pub fn quit_application(id: &str, force: bool) -> Result<(), PlatformError> {
    imp::quit_application(id, force)
}

pub fn restart_application(id: &str, path: &str) -> Result<(), PlatformError> {
    imp::restart_application(id, path)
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
/// Transient screenshot overlays (system or third-party) keep the panel
/// visible; clicking another app, the desktop, menu bar utilities, or
/// Flickdash's own secondary windows dismisses it.
pub fn should_dismiss_on_blur(own_id: &str) -> bool {
    imp::should_dismiss_on_blur(own_id)
}

/// Starts a lightweight outside-click / app-switch monitor after a transient
/// blur (such as a screenshot capture) kept the panel visible without focus.
///
/// Calling this again replaces any active monitor. The monitor stops itself
/// before invoking `on_dismiss`.
pub fn start_outside_dismiss_monitor(
    panel_window: *mut core::ffi::c_void,
    own_id: String,
    previous_app_id: Option<String>,
    on_dismiss: impl Fn() + Send + Sync + 'static,
) {
    imp::start_outside_dismiss_monitor(panel_window, own_id, previous_app_id, on_dismiss);
}

/// Stops any active outside-dismiss monitor. Safe to call from any thread.
pub fn stop_outside_dismiss_monitor() {
    imp::stop_outside_dismiss_monitor();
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

#[cfg(test)]
mod windows_settings_tests {
    use super::windows_system_settings_entries;
    use std::collections::HashSet;

    #[test]
    fn windows_system_settings_entries_use_unique_ms_settings_uris() {
        let entries = windows_system_settings_entries();
        assert!(!entries.is_empty());
        let mut seen = HashSet::new();
        for entry in &entries {
            assert!(
                entry.path.starts_with("ms-settings:"),
                "unexpected path: {}",
                entry.path
            );
            assert!(!entry.title.is_empty());
            assert!(
                seen.insert(entry.path.clone()),
                "duplicate uri: {}",
                entry.path
            );
        }
    }
}
