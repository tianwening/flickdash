//! Thin cross-platform adapter for the text and files the user has selected.
//!
//! The platform specific parts only read the current selection. Everything
//! that decides what the host may hand to an extension lives in the pure
//! helpers below, so the rules can be tested without a window server.

/// Maximum size of a selection string handed to an extension.
pub const MAX_SELECTED_TEXT_BYTES: usize = 1_000_000;

/// Maximum number of selected items handed to an extension.
pub const MAX_SELECTED_ITEMS: usize = 64;

/// Maximum length of a selected item path.
pub const MAX_SELECTED_PATH_BYTES: usize = 4_096;

/// Why a selection could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SelectionError {
    /// The platform has no adapter for this selection.
    #[error("selection is not supported on this platform")]
    Unsupported,
    /// The user has not granted the accessibility permission.
    #[error("selection requires the accessibility permission")]
    PermissionDenied,
    /// Nothing is selected right now.
    #[error("nothing is selected")]
    NotFound,
    /// The platform adapter failed.
    #[error("selection could not be read")]
    Backend,
}

/// One file the user has selected in a file manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedItem {
    pub path: String,
    pub name: String,
}

/// Normalizes a raw selection string.
///
/// Leading and trailing whitespace is removed, an empty result means the
/// selection holds no usable text, and a too long result is rejected instead
/// of being cut in the middle of a character.
pub fn normalize_selected_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() > MAX_SELECTED_TEXT_BYTES {
        return None;
    }
    Some(trimmed.to_string())
}

/// Builds a selected item from a filesystem path.
///
/// Only absolute paths without control characters are accepted. A relative
/// path would be resolved against an unknown working directory, so it is
/// refused instead of being passed on.
pub fn selected_item_from_path(path: &str) -> Option<SelectedItem> {
    let path = path.trim();
    if path.is_empty() || path.len() > MAX_SELECTED_PATH_BYTES {
        return None;
    }
    if path.chars().any(|value| value.is_control()) {
        return None;
    }
    if !path.starts_with('/') && !looks_like_windows_absolute(path) {
        return None;
    }
    let name = path
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path);
    Some(SelectedItem {
        path: path.to_string(),
        name: name.to_string(),
    })
}

/// Removes duplicate paths while keeping the order of the selection.
pub fn dedupe_items(items: Vec<SelectedItem>) -> Vec<SelectedItem> {
    let mut seen: Vec<String> = Vec::with_capacity(items.len());
    let mut output = Vec::with_capacity(items.len());
    for item in items {
        if seen.iter().any(|path| path == &item.path) {
            continue;
        }
        seen.push(item.path.clone());
        output.push(item);
        if output.len() >= MAX_SELECTED_ITEMS {
            break;
        }
    }
    output
}

/// Whether a path is absolute on a Windows drive or a UNC share.
fn looks_like_windows_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let has_unc = path.starts_with("\\\\");
    has_drive || has_unc
}

/// Reads the text the user has selected in the frontmost application.
pub fn selected_text() -> Result<Option<String>, SelectionError> {
    imp::selected_text()
}

/// Reads the files the user has selected in a file manager.
pub fn selected_finder_items() -> Result<Vec<SelectedItem>, SelectionError> {
    imp::selected_finder_items()
}

/// Decides whether a macOS Accessibility element accepts text input.
///
/// Kept pure so the rules can be unit-tested without a window server.
pub fn is_editable_macos_element(
    role: Option<&str>,
    subrole: Option<&str>,
    editable: Option<bool>,
    value_settable: Option<bool>,
    selected_text_settable: Option<bool>,
) -> bool {
    if subrole == Some("AXSecureTextField") {
        return false;
    }
    if editable == Some(true) {
        return true;
    }
    if editable == Some(false) {
        return false;
    }
    match role {
        Some("AXTextField" | "AXSearchField" | "AXComboBox") => value_settable != Some(false),
        Some("AXTextArea") => {
            value_settable == Some(true) || selected_text_settable == Some(true)
        }
        _ => false,
    }
}

/// Recognizes common Windows Win32 editable control class names.
pub fn is_windows_edit_class_name(class_name: &str) -> bool {
    let lower = class_name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "edit" | "richedit" | "richedit20a" | "richedit20w" | "richedit50w" | "scintilla"
    ) || lower.starts_with("richedit")
}

/// Returns whether an external application currently has keyboard focus inside
/// an editable text input, so activating a calculator result can paste directly
/// instead of only copying to the clipboard.
pub fn has_focused_text_input() -> bool {
    imp::has_focused_text_input()
}

/// Returns whether the given external application process currently has
/// keyboard focus inside an editable text input.
///
/// On macOS this queries the target process directly via
/// `AXUIElementCreateApplication(pid)` rather than `AXFocusedApplication`, so
/// calling it from a background thread while our own non-activating panel is
/// key never re-enters AppKit/WebKit accessibility on this process.
pub fn has_focused_text_input_for_pid(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    imp::has_focused_text_input_for_pid(pid)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{c_void, CString};

    use super::{
        dedupe_items, is_editable_macos_element, selected_item_from_path, SelectedItem,
        SelectionError, MAX_SELECTED_ITEMS,
    };

    type CfTypeRef = *mut c_void;
    type CfStringRef = *mut c_void;
    type CfIndex = isize;
    type AxError = i32;
    type AxUiElementRef = *mut c_void;

    const AX_ERROR_SUCCESS: AxError = 0;
    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const CF_URL_POSIX_PATH_STYLE: u32 = 0;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateSystemWide() -> AxUiElementRef;
        fn AXUIElementCreateApplication(pid: i32) -> AxUiElementRef;
        fn AXUIElementGetPid(element: AxUiElementRef, pid: *mut i32) -> AxError;
        fn AXUIElementCopyAttributeValue(
            element: AxUiElementRef,
            attribute: CfStringRef,
            value: *mut CfTypeRef,
        ) -> AxError;
        fn AXUIElementIsAttributeSettable(
            element: AxUiElementRef,
            attribute: CfStringRef,
            settable: *mut u8,
        ) -> AxError;
        fn AXUIElementSetMessagingTimeout(element: AxUiElementRef, timeout: f32) -> AxError;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: CfTypeRef,
            c_string: *const i8,
            encoding: u32,
        ) -> CfStringRef;
        fn CFStringGetTypeID() -> usize;
        fn CFStringGetLength(the_string: CfStringRef) -> CfIndex;
        fn CFStringGetCString(
            the_string: CfStringRef,
            buffer: *mut u8,
            buffer_size: CfIndex,
            encoding: u32,
        ) -> bool;
        fn CFArrayGetTypeID() -> usize;
        fn CFArrayGetCount(the_array: CfTypeRef) -> CfIndex;
        fn CFArrayGetValueAtIndex(the_array: CfTypeRef, index: CfIndex) -> *const c_void;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(boolean: CfTypeRef) -> u8;
        fn CFGetTypeID(cf: CfTypeRef) -> usize;
        fn CFURLCopyFileSystemPath(url: CfTypeRef, style: u32) -> CfStringRef;
        fn CFRelease(cf: *const c_void);
    }

    /// A CoreFoundation string attribute name.
    struct Attribute(CfStringRef);

    impl Attribute {
        fn new(name: &str) -> Option<Self> {
            let text = CString::new(name).ok()?;
            let cf = unsafe {
                CFStringCreateWithCString(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    CF_STRING_ENCODING_UTF8,
                )
            };
            if cf.is_null() {
                None
            } else {
                Some(Attribute(cf))
            }
        }
    }

    impl Drop for Attribute {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    /// Checks whether the process may talk to the accessibility API.
    fn ensure_trusted() -> Result<(), SelectionError> {
        if unsafe { AXIsProcessTrusted() } {
            Ok(())
        } else {
            Err(SelectionError::PermissionDenied)
        }
    }

    /// Copies one attribute of an element.
    fn attribute_value(
        element: AxUiElementRef,
        attribute: &Attribute,
    ) -> Result<Option<CfTypeRef>, SelectionError> {
        if element.is_null() {
            return Err(SelectionError::NotFound);
        }
        let mut value: CfTypeRef = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyAttributeValue(element, attribute.0, &mut value) };
        if status != AX_ERROR_SUCCESS {
            return Err(SelectionError::Backend);
        }
        if value.is_null() {
            return Ok(None);
        }
        Ok(Some(value))
    }

    /// Returns the focused application element.
    fn focused_application() -> Result<Option<AxUiElementRef>, SelectionError> {
        ensure_trusted()?;
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return Err(SelectionError::Backend);
        }
        unsafe { AXUIElementSetMessagingTimeout(system, 0.5) };
        let attribute = Attribute::new("AXFocusedApplication").ok_or(SelectionError::Backend)?;
        let value = attribute_value(system, &attribute)?;
        unsafe { CFRelease(system) };
        match value {
            Some(value) => {
                let is_element = unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() };
                if is_element {
                    Ok(Some(value))
                } else {
                    unsafe { CFRelease(value) };
                    Ok(None)
                }
            }
            None => Ok(None),
        }
    }

    /// Converts a CoreFoundation string into a Rust string.
    fn cf_string_to_rust(value: CfTypeRef) -> Option<String> {
        if value.is_null() || unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
            return None;
        }
        let length = unsafe { CFStringGetLength(value) };
        if length <= 0 {
            return None;
        }
        let capacity = (length as usize) * 4 + 1;
        let mut buffer = vec![0u8; capacity];
        let ok = unsafe {
            CFStringGetCString(
                value,
                buffer.as_mut_ptr(),
                capacity as CfIndex,
                CF_STRING_ENCODING_UTF8,
            )
        };
        if !ok {
            return None;
        }
        let end = buffer.iter().position(|byte| *byte == 0)?;
        Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
    }

    /// Returns the element that currently has the keyboard focus.
    fn focused_element() -> Result<Option<AxUiElementRef>, SelectionError> {
        let application = match focused_application()? {
            Some(application) => application,
            None => return Ok(None),
        };
        let attribute = Attribute::new("AXFocusedUIElement").ok_or(SelectionError::Backend)?;
        let value = attribute_value(application, &attribute)?;
        unsafe { CFRelease(application) };
        Ok(value)
    }

    /// Reads the selected text of the focused element.
    pub fn selected_text() -> Result<Option<String>, SelectionError> {
        let element = match focused_element()? {
            Some(element) => element,
            None => return Ok(None),
        };
        let attribute = Attribute::new("AXSelectedText").ok_or(SelectionError::Backend)?;
        let value = attribute_value(element, &attribute)?;
        unsafe { CFRelease(element) };
        let text = match value {
            Some(value) => {
                let text = cf_string_to_rust(value);
                unsafe { CFRelease(value) };
                text
            }
            None => None,
        };
        Ok(text.as_deref().and_then(super::normalize_selected_text))
    }

    /// Reads the files selected in the frontmost file manager.
    pub fn selected_finder_items() -> Result<Vec<SelectedItem>, SelectionError> {
        let application = match focused_application()? {
            Some(application) => application,
            None => return Err(SelectionError::NotFound),
        };
        let window_attribute = Attribute::new("AXFocusedWindow").ok_or(SelectionError::Backend)?;
        let window = attribute_value(application, &window_attribute)?;
        unsafe { CFRelease(application) };
        let window = match window {
            Some(window) => window,
            None => return Err(SelectionError::NotFound),
        };
        let children_attribute =
            Attribute::new("AXSelectedChildren").ok_or(SelectionError::Backend)?;
        let children = attribute_value(window, &children_attribute)?;
        unsafe { CFRelease(window) };
        let children = match children {
            Some(children) => children,
            None => return Ok(Vec::new()),
        };
        if unsafe { CFGetTypeID(children) } != unsafe { CFArrayGetTypeID() } {
            unsafe { CFRelease(children) };
            return Err(SelectionError::Backend);
        }
        let count = unsafe { CFArrayGetCount(children) };
        let mut items = Vec::new();
        for index in 0..count {
            let child = unsafe { CFArrayGetValueAtIndex(children, index) } as CfTypeRef;
            if child.is_null() {
                continue;
            }
            let url_attribute = Attribute::new("AXURL").ok_or(SelectionError::Backend)?;
            let url = match attribute_value(child, &url_attribute)? {
                Some(url) => url,
                None => continue,
            };
            let path = unsafe { CFURLCopyFileSystemPath(url, CF_URL_POSIX_PATH_STYLE) };
            unsafe { CFRelease(url) };
            if path.is_null() {
                continue;
            }
            let text = cf_string_to_rust(path);
            unsafe { CFRelease(path) };
            if let Some(item) = text.as_deref().and_then(selected_item_from_path) {
                items.push(item);
            }
            if items.len() >= MAX_SELECTED_ITEMS {
                break;
            }
        }
        unsafe { CFRelease(children) };
        Ok(dedupe_items(items))
    }

    fn string_attribute(element: AxUiElementRef, name: &str) -> Option<String> {
        let attribute = Attribute::new(name)?;
        let value = attribute_value(element, &attribute).ok()??;
        let text = cf_string_to_rust(value);
        unsafe { CFRelease(value) };
        text
    }

    fn bool_attribute(element: AxUiElementRef, name: &str) -> Option<bool> {
        let attribute = Attribute::new(name)?;
        let value = attribute_value(element, &attribute).ok()??;
        let result = if unsafe { CFGetTypeID(value) } == unsafe { CFBooleanGetTypeID() } {
            Some(unsafe { CFBooleanGetValue(value) } != 0)
        } else {
            None
        };
        unsafe { CFRelease(value) };
        result
    }

    fn attribute_settable(element: AxUiElementRef, name: &str) -> Option<bool> {
        let attribute = Attribute::new(name)?;
        let mut settable: u8 = 0;
        let status =
            unsafe { AXUIElementIsAttributeSettable(element, attribute.0, &mut settable) };
        if status == AX_ERROR_SUCCESS {
            Some(settable != 0)
        } else {
            None
        }
    }

    fn inspect_application_focused_input(application: AxUiElementRef) -> bool {
        if application.is_null() {
            return false;
        }
        unsafe { AXUIElementSetMessagingTimeout(application, 0.25) };
        let Some(focus_attr) = Attribute::new("AXFocusedUIElement") else {
            unsafe { CFRelease(application) };
            return false;
        };
        let element = attribute_value(application, &focus_attr).ok().flatten();
        unsafe { CFRelease(application) };
        let Some(element) = element else {
            return false;
        };
        let role = string_attribute(element, "AXRole");
        let subrole = string_attribute(element, "AXSubrole");
        let editable = bool_attribute(element, "AXEditable");
        let value_settable = attribute_settable(element, "AXValue");
        let selected_text_settable = attribute_settable(element, "AXSelectedText");
        unsafe { CFRelease(element) };
        is_editable_macos_element(
            role.as_deref(),
            subrole.as_deref(),
            editable,
            value_settable,
            selected_text_settable,
        )
    }

    pub fn has_focused_text_input_for_pid(pid: u32) -> bool {
        if ensure_trusted().is_err() {
            return false;
        }
        let Ok(pid_i32) = i32::try_from(pid) else {
            return false;
        };
        if pid_i32 <= 0 || pid_i32 == std::process::id() as i32 {
            return false;
        }
        let application = unsafe { AXUIElementCreateApplication(pid_i32) };
        inspect_application_focused_input(application)
    }

    pub fn has_focused_text_input() -> bool {
        let Ok(Some(application)) = focused_application() else {
            return false;
        };
        let mut pid: i32 = 0;
        let pid_status = unsafe { AXUIElementGetPid(application, &mut pid) };
        if pid_status == AX_ERROR_SUCCESS && pid == std::process::id() as i32 {
            unsafe { CFRelease(application) };
            return false;
        }
        inspect_application_focused_input(application)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{is_windows_edit_class_name, SelectedItem, SelectionError};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
        GUITHREADINFO,
    };

    pub fn selected_text() -> Result<Option<String>, SelectionError> {
        Err(SelectionError::Unsupported)
    }

    pub fn selected_finder_items() -> Result<Vec<SelectedItem>, SelectionError> {
        Err(SelectionError::Unsupported)
    }

    pub fn has_focused_text_input() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid: u32 = 0;
            let thread_id = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if thread_id == 0 || pid == 0 || pid == std::process::id() {
                return false;
            }
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(thread_id, &mut info).is_err() {
                return false;
            }
            if !info.hwndCaret.0.is_null() {
                return true;
            }
            if info.hwndFocus.0.is_null() {
                return false;
            }
            let mut buf = [0u16; 64];
            let len = GetClassNameW(info.hwndFocus, &mut buf);
            if len <= 0 {
                return false;
            }
            let class_name = String::from_utf16_lossy(&buf[..len as usize]);
            is_windows_edit_class_name(&class_name)
        }
    }

    pub fn has_focused_text_input_for_pid(_pid: u32) -> bool {
        has_focused_text_input()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::{SelectedItem, SelectionError};

    pub fn selected_text() -> Result<Option<String>, SelectionError> {
        Err(SelectionError::Unsupported)
    }

    pub fn selected_finder_items() -> Result<Vec<SelectedItem>, SelectionError> {
        Err(SelectionError::Unsupported)
    }

    pub fn has_focused_text_input() -> bool {
        false
    }

    pub fn has_focused_text_input_for_pid(_pid: u32) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_selected_text() {
        assert_eq!(
            normalize_selected_text("  hello  "),
            Some("hello".to_string())
        );
        assert_eq!(normalize_selected_text("   "), None);
        assert_eq!(normalize_selected_text(""), None);
        let long = "a".repeat(MAX_SELECTED_TEXT_BYTES + 1);
        assert_eq!(normalize_selected_text(&long), None);
    }

    #[test]
    fn enforces_selected_text_length_boundaries_including_utf8_and_whitespace() {
        let exact = "a".repeat(MAX_SELECTED_TEXT_BYTES);
        assert_eq!(
            normalize_selected_text(&exact).map(|text| text.len()),
            Some(MAX_SELECTED_TEXT_BYTES)
        );

        let padded = format!("   {}   ", exact);
        assert_eq!(
            normalize_selected_text(&padded).map(|text| text.len()),
            Some(MAX_SELECTED_TEXT_BYTES)
        );

        let utf8_ok = "汉".repeat(MAX_SELECTED_TEXT_BYTES / 3);
        assert_eq!(
            normalize_selected_text(&utf8_ok).map(|text| text.len()),
            Some(utf8_ok.len())
        );

        let utf8_over = "汉".repeat(MAX_SELECTED_TEXT_BYTES / 3 + 1);
        assert!(utf8_over.len() > MAX_SELECTED_TEXT_BYTES);
        assert_eq!(normalize_selected_text(&utf8_over), None);
    }

    #[test]
    fn enforces_selected_path_length_boundary() {
        let exact = format!("/{}", "a".repeat(MAX_SELECTED_PATH_BYTES - 1));
        assert_eq!(exact.len(), MAX_SELECTED_PATH_BYTES);
        let item = selected_item_from_path(&exact).expect("exact path should fit");
        assert_eq!(item.path.len(), MAX_SELECTED_PATH_BYTES);

        let over = format!("/{}", "a".repeat(MAX_SELECTED_PATH_BYTES));
        assert_eq!(over.len(), MAX_SELECTED_PATH_BYTES + 1);
        assert!(selected_item_from_path(&over).is_none());
    }

    #[test]
    fn builds_items_from_absolute_paths_only() {
        let item = selected_item_from_path("/Users/test/notes.md").expect("item");
        assert_eq!(item.name, "notes.md");
        assert_eq!(item.path, "/Users/test/notes.md");
        assert!(selected_item_from_path("relative/notes.md").is_none());
        assert!(selected_item_from_path("").is_none());
        assert!(selected_item_from_path("/Users/test/no\u{0}pe").is_none());
        let windows = selected_item_from_path("C:\\Users\\test\\notes.md").expect("windows item");
        assert_eq!(windows.name, "notes.md");
        assert!(selected_item_from_path("C:notes.md").is_none());
        let unc = selected_item_from_path("\\\\server\\share\\notes.md").expect("unc item");
        assert_eq!(unc.name, "notes.md");
    }

    #[test]
    fn dedupes_items_and_keeps_order() {
        let items = vec![
            SelectedItem {
                path: "/a".into(),
                name: "a".into(),
            },
            SelectedItem {
                path: "/b".into(),
                name: "b".into(),
            },
            SelectedItem {
                path: "/a".into(),
                name: "a".into(),
            },
        ];
        let deduped = dedupe_items(items);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].path, "/a");
        assert_eq!(deduped[1].path, "/b");
    }

    #[test]
    fn limits_the_number_of_items() {
        let items: Vec<SelectedItem> = (0..MAX_SELECTED_ITEMS + 10)
            .map(|index| SelectedItem {
                path: format!("/item-{index}"),
                name: format!("item-{index}"),
            })
            .collect();
        assert_eq!(dedupe_items(items).len(), MAX_SELECTED_ITEMS);
    }

    #[test]
    fn dedupes_repeated_paths_before_applying_item_limit() {
        let mut items = Vec::new();
        for _ in 0..10 {
            items.push(SelectedItem {
                path: "/repeated/file.txt".into(),
                name: "file.txt".into(),
            });
        }
        for index in 0..MAX_SELECTED_ITEMS + 5 {
            let path = format!("/unique/item-{index}.txt");
            items.push(SelectedItem {
                path: path.clone(),
                name: format!("item-{index}.txt"),
            });
            items.push(SelectedItem {
                path,
                name: format!("item-{index}.txt"),
            });
        }
        let deduped = dedupe_items(items);
        assert_eq!(deduped.len(), MAX_SELECTED_ITEMS);
        assert_eq!(deduped[0].path, "/repeated/file.txt");
        assert_eq!(deduped[1].path, "/unique/item-0.txt");
        assert_eq!(
            deduped[MAX_SELECTED_ITEMS - 1].path,
            format!("/unique/item-{}.txt", MAX_SELECTED_ITEMS - 2)
        );
    }

    #[test]
    fn detects_editable_macos_elements_conservatively() {
        assert!(is_editable_macos_element(
            Some("AXTextField"),
            None,
            None,
            Some(true),
            None,
        ));
        assert!(is_editable_macos_element(
            Some("AXTextArea"),
            None,
            None,
            Some(true),
            None,
        ));
        assert!(is_editable_macos_element(
            Some("AXWebArea"),
            None,
            Some(true),
            None,
            None,
        ));
        assert!(!is_editable_macos_element(
            Some("AXTextField"),
            Some("AXSecureTextField"),
            Some(true),
            Some(true),
            Some(true),
        ));
        assert!(!is_editable_macos_element(
            Some("AXTextField"),
            None,
            None,
            Some(false),
            None,
        ));
        assert!(!is_editable_macos_element(
            Some("AXTextArea"),
            None,
            Some(false),
            Some(true),
            None,
        ));
        assert!(!is_editable_macos_element(
            Some("AXTextArea"),
            None,
            None,
            Some(false),
            Some(false),
        ));
        assert!(!is_editable_macos_element(
            Some("AXOutline"),
            None,
            None,
            None,
            None,
        ));
    }

    #[test]
    fn detects_windows_edit_class_names() {
        assert!(is_windows_edit_class_name("Edit"));
        assert!(is_windows_edit_class_name("RICHEDIT50W"));
        assert!(is_windows_edit_class_name("RichEditD2DPT"));
        assert!(is_windows_edit_class_name("Scintilla"));
        assert!(!is_windows_edit_class_name("SysListView32"));
        assert!(!is_windows_edit_class_name("Button"));
    }
}
