use std::path::PathBuf;

use crate::{AppEntry, FrontmostApp, PlatformError};

pub fn default_search_scopes() -> Vec<PathBuf> {
    Vec::new()
}

pub fn scan_applications() -> Vec<AppEntry> {
    Vec::new()
}

pub fn scan_applications_with_options(_include_system_settings: bool) -> Vec<AppEntry> {
    Vec::new()
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(path.to_string()))
}

pub fn open_target(target: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(target.to_string()))
}

pub fn frontmost_application() -> Option<FrontmostApp> {
    None
}

pub fn frontmost_application_pid() -> Option<u32> {
    None
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn is_application_running(_id: &str) -> bool {
    false
}

pub fn hide_application(id: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn quit_application(id: &str, _force: bool) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn restart_application(id: &str, _path: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn activate_self() -> Result<(), PlatformError> {
    Ok(())
}

pub fn should_dismiss_on_blur(_own_id: &str) -> bool {
    true
}

pub fn start_outside_dismiss_monitor(
    _panel_window: *mut core::ffi::c_void,
    _own_id: String,
    _previous_app_id: Option<String>,
    _on_dismiss: impl Fn() + Send + Sync + 'static,
) {
}

pub fn stop_outside_dismiss_monitor() {}

pub fn application_icon(_path: &str) -> Option<Vec<u8>> {
    None
}
