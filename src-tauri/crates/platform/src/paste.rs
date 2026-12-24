//! Pasting into the application in front.
//!
//! The panel of Flickdash does not take the focus when it opens, so the
//! application the user was in stays the one in front. A paste is therefore
//! two steps: put the text on the clipboard and press the paste key in the
//! application in front.
//!
//! The macOS side asks the system for the keystroke, which needs the
//! permission for the accessibility. The Windows side injects `Ctrl+V` with
//! `SendInput`. Other platforms refuse with a readable reason.

use crate::PlatformError;

/// The name of the failure, so the host can hand out a stable reason.
const WHAT: &str = "paste into the frontmost application";

#[cfg(any(target_os = "windows", test))]
const VK_CONTROL_CODE: u16 = 0x11;
#[cfg(any(target_os = "windows", test))]
const VK_V_CODE: u16 = 0x56;

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyEventSpec {
    vk: u16,
    key_up: bool,
}

#[cfg(any(target_os = "windows", test))]
const fn windows_paste_sequence() -> [KeyEventSpec; 4] {
    [
        KeyEventSpec {
            vk: VK_CONTROL_CODE,
            key_up: false,
        },
        KeyEventSpec {
            vk: VK_V_CODE,
            key_up: false,
        },
        KeyEventSpec {
            vk: VK_V_CODE,
            key_up: true,
        },
        KeyEventSpec {
            vk: VK_CONTROL_CODE,
            key_up: true,
        },
    ]
}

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

#[cfg(target_os = "windows")]
pub fn paste_into_frontmost_app() -> Result<(), PlatformError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY,
    };

    let seq = windows_paste_sequence();
    let inputs: [INPUT; 4] = seq.map(|spec| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(spec.vk),
                wScan: 0,
                dwFlags: if spec.key_up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });

    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(WHAT.to_string()))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn paste_into_frontmost_app() -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(WHAT.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paste_sequence_presses_and_releases_ctrl_v_in_order() {
        let seq = windows_paste_sequence();
        assert_eq!(seq.len(), 4);
        assert_eq!(
            seq,
            [
                KeyEventSpec {
                    vk: VK_CONTROL_CODE,
                    key_up: false,
                },
                KeyEventSpec {
                    vk: VK_V_CODE,
                    key_up: false,
                },
                KeyEventSpec {
                    vk: VK_V_CODE,
                    key_up: true,
                },
                KeyEventSpec {
                    vk: VK_CONTROL_CODE,
                    key_up: true,
                },
            ]
        );
    }

    #[test]
    fn the_failure_mentions_what_was_missing() {
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let error = paste_into_frontmost_app().unwrap_err();
            assert!(error.to_string().contains("paste"));
        }
    }
}
