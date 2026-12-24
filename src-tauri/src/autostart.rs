//! Host commands for "start Flickdash when the user logs in".
//!
//! The platform adapter owns the system details; this layer only maps the
//! outcome onto stable error codes so the front end never has to read a
//! platform message.

use serde::{Deserialize, Serialize};

use flickdash_platform::autostart::{self, AutostartError};

/// Whether the system starts Flickdash on the next login.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AutostartStatus {
    pub enabled: bool,
}

fn map_error(error: AutostartError) -> String {
    match error {
        AutostartError::Unsupported => "error.autostart.not_supported".to_string(),
        AutostartError::ExecutablePath => "error.autostart.executable_not_found".to_string(),
        AutostartError::Io(_) => "error.autostart.io".to_string(),
        AutostartError::CommandFailed(_) => "error.autostart.command_failed".to_string(),
    }
}

/// `autostart_status`: the current state of the login item.
#[tauri::command]
pub fn autostart_status() -> Result<AutostartStatus, String> {
    let enabled = autostart::is_enabled().map_err(map_error)?;
    Ok(AutostartStatus { enabled })
}

/// `autostart_set`: turns the login item on or off.
#[tauri::command]
pub fn autostart_set(enabled: bool) -> Result<AutostartStatus, String> {
    autostart::set_enabled(enabled).map_err(map_error)?;
    Ok(AutostartStatus { enabled })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_error_maps_to_a_stable_code() {
        assert_eq!(
            map_error(AutostartError::Unsupported),
            "error.autostart.not_supported"
        );
        assert_eq!(
            map_error(AutostartError::ExecutablePath),
            "error.autostart.executable_not_found"
        );
        assert_eq!(
            map_error(AutostartError::CommandFailed("reg.exe".to_string())),
            "error.autostart.command_failed"
        );
        assert_eq!(
            map_error(AutostartError::Io(std::io::Error::other("disk"))),
            "error.autostart.io"
        );
    }
}
