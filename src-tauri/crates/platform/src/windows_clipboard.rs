//! Windows clipboard adapter.
//!
//! The adapter is a thin wrapper over the Win32 clipboard: it opens the
//! clipboard, reads or writes one format and closes it again. Every call
//! goes through the `ClipboardBackend` gate in [`crate::clipboard`], so the
//! real clipboard is only touched when the caller opted in.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    OpenClipboard as OpenClipboardWindow, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_UNICODETEXT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::Win32::System::DataExchange::GetClipboardOwner;

use crate::clipboard::{
    text_to_utf16_units, utf16_units_to_text, ClipboardError, ClipboardOwner,
    MAX_CLIPBOARD_TEXT_BYTES,
};
use crate::windows_clipboard_logic::{
    dib_to_png, text_exceeds_limit, utf16_byte_len, IMAGE_FORMAT_PRIORITY,
};

/// Maps a Win32 error onto the clipboard error variants.
///
/// The adapter does not distinguish Win32 error codes today: every failure
/// of the clipboard API is reported as [`ClipboardError::Backend`]. The
/// helper keeps that rule in one place so it can be covered by tests.
fn map_win32_error(error: &windows::core::Error) -> ClipboardError {
    // The code is kept for future rules; today every code is a backend
    // failure.
    let _ = win32_error_code(error);
    ClipboardError::Backend
}

/// Returns the Win32 error code carried by a `windows` error, if any.
fn win32_error_code(error: &windows::core::Error) -> Option<u32> {
    windows::core::WIN32_ERROR::from_error(error).map(|code| code.0)
}

/// The Win32 format constants and the platform independent ones must agree,
/// otherwise the adapter would read and write the wrong formats.
const _: () = {
    assert!(CF_UNICODETEXT.0 as u32 == crate::windows_clipboard_logic::CF_UNICODETEXT);
    assert!(CF_DIB.0 as u32 == crate::windows_clipboard_logic::CF_DIB);
    assert!(CF_DIBV5.0 as u32 == crate::windows_clipboard_logic::CF_DIBV5);
};

/// Do not read the payload when the owner opted out of monitoring or history.
/// A missing or malformed history flag is treated conservatively when present.
pub(crate) fn is_private() -> bool {
    use windows::core::w;
    use windows::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if exclude == 0 || history == 0 || IsClipboardFormatAvailable(exclude).is_ok() {
            return true;
        }
        if IsClipboardFormatAvailable(history).is_err() {
            return false;
        }
        with_clipboard(|clipboard| {
            let handle = clipboard.data(history).ok_or(ClipboardError::Backend)?;
            let memory = HGLOBAL(handle.0);
            if GlobalSize(memory) < std::mem::size_of::<u32>() { return Ok(true); }
            let ptr = GlobalLock(memory);
            if ptr.is_null() { return Ok(true); }
            let allowed = ptr.cast::<u32>().read_unaligned() == 1;
            let _ = GlobalUnlock(memory);
            Ok(!allowed)
        }).unwrap_or(true)
    }
}

/// The monotonic clipboard sequence number of the running session.
pub(crate) fn change_count() -> Result<u64, ClipboardError> {
    Ok(u64::from(unsafe { GetClipboardSequenceNumber() }))
}

/// The application that owns the foreground window.
///
/// Only the executable name is reported, because the history panel shows the
/// application a clipboard entry came from and nothing else.
pub(crate) fn frontmost_app() -> Option<ClipboardOwner> {
    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(window, Some(&mut process_id));
        process_name_of(process_id)
    }
}

/// The application that owns the current clipboard content.
///
/// The clipboard owner is the window that put the current item there, which
/// is the exact answer to "where did this come from".
pub(crate) fn owner_app() -> Option<ClipboardOwner> {
    unsafe {
        let window = GetClipboardOwner().ok()?;
        if window.is_invalid() {
            return None;
        }
        let mut process_id = 0u32;
        GetWindowThreadProcessId(window, Some(&mut process_id));
        process_name_of(process_id)
    }
}

/// The name of the executable that belongs to a process id.
fn process_name_of(process_id: u32) -> Option<ClipboardOwner> {
    if process_id == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let mut buffer = [0u16; 260];
        let mut length = buffer.len() as u32;
        if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .is_err()
        {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            return None;
        }
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        let process_name = path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .trim_end_matches(".exe")
            .to_string();
        if process_name.is_empty() {
            return None;
        }
        Some(ClipboardOwner {
            process_name,
            bundle_id: None,
        })
    }
}

/// Reads the plain text of the clipboard, when the clipboard holds any.
pub(crate) fn read_text() -> Result<Option<String>, ClipboardError> {
    with_clipboard(|clipboard| {
        // A format that is not on the clipboard is not an error: the caller
        // asked for text and the clipboard simply holds something else.
        let handle = match clipboard.data(CF_UNICODETEXT.0 as u32) {
            Some(handle) => handle,
            None => return Ok(None),
        };
        let memory = HGLOBAL(handle.0);
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            return Err(ClipboardError::Backend);
        }
        let units = unsafe {
            let length = GlobalSize(memory) / 2;
            std::slice::from_raw_parts(pointer as *const u16, length)
        };
        let text = utf16_units_to_text(units);
        let _ = unsafe { GlobalUnlock(memory) };
        Ok(text)
    })
}

/// Replaces the clipboard content with plain text.
pub(crate) fn write_text(text: &str) -> Result<(), ClipboardError> {
    if text_exceeds_limit(text) {
        return Err(ClipboardError::TooLarge {
            size: text.len(),
            limit: MAX_CLIPBOARD_TEXT_BYTES,
        });
    }
    let units = text_to_utf16_units(text);
    let bytes = utf16_byte_len(text);
    with_clipboard(|clipboard| {
        clipboard.empty()?;
        let memory =
            unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }.map_err(|_| ClipboardError::Backend)?;
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            let _ = unsafe { GlobalFree(Some(memory)) };
            return Err(ClipboardError::Backend);
        }
        unsafe {
            std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, pointer as *mut u8, bytes);
        }
        let _ = unsafe { GlobalUnlock(memory) };
        if clipboard.set(CF_UNICODETEXT.0 as u32, memory).is_err() {
            let _ = unsafe { GlobalFree(Some(memory)) };
            return Err(ClipboardError::Backend);
        }
        Ok(())
    })
}

/// Reads an image from the clipboard and encodes it as a PNG.
///
/// The conversion runs through [`crate::windows_clipboard_logic::dib_to_png`],
/// which parses the bitmap and writes it with `crate::png::encode_rgba`.
pub(crate) fn read_image() -> Result<Option<Vec<u8>>, ClipboardError> {
    with_clipboard(|clipboard| {
        for format in IMAGE_FORMAT_PRIORITY {
            let Some(handle) = clipboard.data(format) else {
                continue;
            };
            let memory = HGLOBAL(handle.0);
            let pointer = unsafe { GlobalLock(memory) };
            if pointer.is_null() {
                continue;
            }
            let bytes = unsafe {
                let length = GlobalSize(memory);
                std::slice::from_raw_parts(pointer as *const u8, length).to_vec()
            };
            let _ = unsafe { GlobalUnlock(memory) };
            if let Some(png) = dib_to_png(&bytes) {
                return Ok(Some(png));
            }
        }
        Ok(None)
    })
}

/// A clipboard that is open for the duration of one operation.
struct ClipboardSession;

impl ClipboardSession {
    fn open() -> Result<Self, ClipboardError> {
        unsafe { OpenClipboardWindow(None) }.map_err(|error| map_win32_error(&error))?;
        Ok(Self)
    }

    /// Reads the bytes of one clipboard format.
    fn data(&self, format: u32) -> Option<HANDLE> {
        unsafe { GetClipboardData(format) }.ok()
    }

    fn empty(&self) -> Result<(), ClipboardError> {
        unsafe { EmptyClipboard() }.map_err(|error| map_win32_error(&error))
    }

    /// Hands a moveable memory block to the clipboard, which owns it after
    /// the call succeeded.
    fn set(&self, format: u32, memory: HGLOBAL) -> Result<(), ClipboardError> {
        unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }
            .map(|_| ())
            .map_err(|error| map_win32_error(&error))
    }
}

impl Drop for ClipboardSession {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Runs one operation with the clipboard open, closing it afterwards.
fn with_clipboard<T>(
    operation: impl FnOnce(&ClipboardSession) -> Result<T, ClipboardError>,
) -> Result<T, ClipboardError> {
    let clipboard = ClipboardSession::open()?;
    operation(&clipboard)
}

#[cfg(test)]
mod tests {
    //! Tests for the parts of the adapter that only exist on Windows.
    //!
    //! The tests never open, read or replace the clipboard of the user: the
    //! only Win32 call they make is the read only
    //! `GetClipboardSequenceNumber`. Everything that writes to the clipboard
    //! (`OpenClipboard`, `EmptyClipboard`, `SetClipboardData`) is left to the
    //! manual verification on a real Windows machine, because running it
    //! here would destroy the clipboard content of whoever runs the tests.

    use super::*;
    use crate::clipboard::{text_to_utf16_units, utf16_units_to_text};
    use windows::core::{Error as Win32Error, WIN32_ERROR};
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_CLIPBOARD_NOT_OPEN, ERROR_NOT_ENOUGH_MEMORY,
    };

    /// Builds the error the `windows` crate would return for a Win32 code.
    ///
    /// The crate of this version offers `WIN32_ERROR` instead of the older
    /// `Error::from_win32()`, which reads the thread local last error.
    fn win32_error(code: u32) -> Win32Error {
        Win32Error::from(WIN32_ERROR(code))
    }

    #[test]
    fn win32_format_constants_match_the_platform_independent_ones() {
        assert_eq!(
            CF_UNICODETEXT.0 as u32,
            crate::windows_clipboard_logic::CF_UNICODETEXT
        );
        assert_eq!(CF_DIB.0 as u32, crate::windows_clipboard_logic::CF_DIB);
        assert_eq!(CF_DIBV5.0 as u32, crate::windows_clipboard_logic::CF_DIBV5);
    }

    #[test]
    fn global_memory_holds_a_utf16_string_with_its_terminator() {
        let text = "abc";
        let units = text_to_utf16_units(text);
        let bytes = units.len() * std::mem::size_of::<u16>();
        // The size is a multiple of the allocation granularity, so the
        // reported size is exactly the requested one.
        assert_eq!(bytes % 8, 0);

        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }.expect("alloc");
        let pointer = unsafe { GlobalLock(memory) };
        assert!(!pointer.is_null());
        assert_eq!(unsafe { GlobalSize(memory) }, bytes);

        unsafe {
            std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, pointer as *mut u8, bytes);
        }
        let read_back =
            unsafe { std::slice::from_raw_parts(pointer as *const u16, units.len()) };
        assert_eq!(read_back.last(), Some(&0));
        assert_eq!(utf16_units_to_text(read_back).as_deref(), Some(text));

        let _ = unsafe { GlobalUnlock(memory) };
        unsafe { GlobalFree(Some(memory)) }.expect("free");
    }

    #[test]
    fn global_memory_round_trips_text_outside_the_basic_plane() {
        let text = "héllo \u{1F600}";
        let units = text_to_utf16_units(text);
        let bytes = units.len() * std::mem::size_of::<u16>();

        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }.expect("alloc");
        let pointer = unsafe { GlobalLock(memory) };
        assert!(!pointer.is_null());
        // The block is rounded up to the allocation granularity.
        let size = unsafe { GlobalSize(memory) };
        assert!(size >= bytes);
        assert_eq!(size % 8, 0);

        unsafe {
            std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, pointer as *mut u8, bytes);
        }
        let read_back =
            unsafe { std::slice::from_raw_parts(pointer as *const u16, units.len()) };
        assert_eq!(read_back.last(), Some(&0));
        assert_eq!(utf16_units_to_text(read_back).as_deref(), Some(text));

        let _ = unsafe { GlobalUnlock(memory) };
        unsafe { GlobalFree(Some(memory)) }.expect("free");
    }

    #[test]
    fn win32_failures_map_onto_the_backend_error() {
        for code in [
            ERROR_ACCESS_DENIED.0,
            ERROR_NOT_ENOUGH_MEMORY.0,
            ERROR_CLIPBOARD_NOT_OPEN.0,
        ] {
            let error = win32_error(code);
            assert_eq!(win32_error_code(&error), Some(code));
            assert_eq!(map_win32_error(&error), ClipboardError::Backend);
        }
    }

    #[test]
    fn the_clipboard_sequence_number_is_readable_and_monotonic() {
        let first = change_count().expect("sequence number");
        let second = change_count().expect("sequence number");
        assert!(second >= first);
    }

    #[test]
    fn oversized_text_is_rejected_before_the_clipboard_is_touched() {
        // The limit is checked first, so the clipboard is never opened and
        // the content of the user stays untouched.
        let oversized = "x".repeat(MAX_CLIPBOARD_TEXT_BYTES + 1);
        assert_eq!(
            write_text(&oversized),
            Err(ClipboardError::TooLarge {
                size: MAX_CLIPBOARD_TEXT_BYTES + 1,
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            })
        );
    }

    // The following paths need a real clipboard and are therefore not
    // covered here: `read_text`, `read_image`, `write_text` with a valid
    // size, and the failure paths of `ClipboardSession::open`. They are
    // verified manually on a Windows machine, because every one of them
    // reads or replaces the clipboard content of the user.
}
