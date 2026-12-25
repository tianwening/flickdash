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
    use core::ffi::c_void;

    const K_VK_ANSI_V: u16 = 0x09;
    const K_CG_EVENT_SOURCE_STATE_PRIVATE: i32 = -1;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;
    const K_CG_HID_EVENT_TAP: u32 = 0;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(
            source: *mut c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    unsafe {
        if !AXIsProcessTrusted() {
            return Err(PlatformError::LaunchFailed(WHAT.to_string()));
        }
        let source = CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_PRIVATE);
        let key_down = CGEventCreateKeyboardEvent(source, K_VK_ANSI_V, true);
        let key_up = CGEventCreateKeyboardEvent(source, K_VK_ANSI_V, false);
        if key_down.is_null() || key_up.is_null() {
            if !key_down.is_null() {
                CFRelease(key_down);
            }
            if !key_up.is_null() {
                CFRelease(key_up);
            }
            if !source.is_null() {
                CFRelease(source);
            }
            return Err(PlatformError::LaunchFailed(WHAT.to_string()));
        }
        CGEventSetFlags(key_down, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventSetFlags(key_up, K_CG_EVENT_FLAG_MASK_COMMAND);
        CGEventPost(K_CG_HID_EVENT_TAP, key_down);
        CGEventPost(K_CG_HID_EVENT_TAP, key_up);
        CFRelease(key_down);
        CFRelease(key_up);
        if !source.is_null() {
            CFRelease(source);
        }
    }
    Ok(())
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
