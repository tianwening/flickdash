//! Pasting into the application in front.
//!
//! The panel of Flickdash does not take the focus when it opens, so the
//! application the user was in stays the one in front. A paste is therefore
//! two steps: put the text on the clipboard and press the paste key in the
//! application in front.
//!
//! The macOS side asks the system for the keystroke, which needs the
//! permission for the accessibility. The Windows side has no implementation
//! yet and refuses with a readable reason.

use crate::PlatformError;

/// The name of the failure, so the host can hand out a stable reason.
const WHAT: &str = "paste into the frontmost application";

#[cfg(target_os = "macos")]
pub fn paste_into_frontmost_app() -> Result<(), PlatformError> {
    use std::process::Command;

    let status = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "tell application \"System Events\" to keystroke \"v\" using command down",
        ])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(WHAT.to_string()))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn paste_into_frontmost_app() -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(WHAT.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_failure_mentions_what_was_missing() {
        #[cfg(not(target_os = "macos"))]
        {
            use super::*;
            let error = paste_into_frontmost_app().unwrap_err();
            assert!(error.to_string().contains("paste"));
        }
    }
}
