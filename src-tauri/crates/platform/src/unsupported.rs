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

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(id.to_string()))
}

pub fn activate_self() -> Result<(), PlatformError> {
    Ok(())
}

pub fn should_dismiss_on_blur(_own_id: &str) -> bool {
    true
}

pub fn application_icon(_path: &str) -> Option<Vec<u8>> {
    None
}
