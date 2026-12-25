//! Thin cross-platform window geometry and layout execution adapter.
//!
//! Execution is strictly gated off by default. Even when a caller passes
//! `enabled = true`, this module only validates parameters and returns a
//! dry-run plan without moving any real window.

use thiserror::Error;

use flickdash_geom as geom;

/// Environment variable that enables native window management operations.
pub const ENV_WINDOW_OPS_ENABLED: &str = "FLICKDASH_ENABLE_WINDOW_OPS";

/// Parses a boolean environment flag value (`1`, `true`, `yes`, case-insensitive).
pub fn parse_env_flag(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("1" | "true" | "yes")
    )
}

/// Resolves whether window operations are enabled from an explicit setting or
/// the `FLICKDASH_ENABLE_WINDOW_OPS` environment variable.
pub fn window_ops_enabled(explicit: Option<bool>) -> bool {
    explicit.unwrap_or_else(|| {
        let raw = std::env::var(ENV_WINDOW_OPS_ENABLED).ok();
        parse_env_flag(raw.as_deref())
    })
}

/// Axis-aligned rectangle in either logical or physical screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl WindowRect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Minimal display description for cross-screen DPI conversion and clamping.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayGeometry {
    pub id: String,
    pub bounds: WindowRect,
    pub scale_factor: f64,
}

impl DisplayGeometry {
    pub fn new(id: impl Into<String>, bounds: WindowRect, scale_factor: f64) -> Self {
        Self {
            id: id.into(),
            bounds,
            scale_factor,
        }
    }
}

/// Errors returned when validating geometry or attempting window operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum WindowOpError {
    #[error("window layout execution is disabled")]
    Disabled,
    #[error("invalid display scale factor")]
    InvalidScale,
    #[error("window or display rectangle must have positive width and height")]
    EmptyRect,
    #[error("coordinate conversion overflowed integer range")]
    Overflow,
    #[error("window management permission denied")]
    PermissionDenied,
    #[error("window layout execution is not supported on this platform")]
    Unsupported,
}

/// Result of a gated window layout request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowOpResult {
    pub applied: bool,
    pub dry_run: bool,
    pub target: WindowRect,
}

/// Minimal snapshot of a native top-level window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeWindowInfo {
    pub id: u64,
    pub pid: u32,
    pub title: String,
    pub bounds: WindowRect,
    pub minimized: bool,
}

/// Rejects non-finite, non-positive, or unreasonably large scale factors.
pub fn validate_scale(scale: f64) -> Result<f64, WindowOpError> {
    if !geom::is_valid_scale(scale) {
        return Err(WindowOpError::InvalidScale);
    }
    Ok(scale)
}

/// Rejects rectangles with zero width or height.
pub fn validate_rect(rect: &WindowRect) -> Result<(), WindowOpError> {
    if rect.width == 0 || rect.height == 0 {
        return Err(WindowOpError::EmptyRect);
    }
    Ok(())
}

fn checked_round_i32(value: f64) -> Result<i32, WindowOpError> {
    geom::round_i32(value).ok_or(WindowOpError::Overflow)
}

fn checked_round_u32(value: f64) -> Result<u32, WindowOpError> {
    geom::round_u32(value).ok_or(WindowOpError::Overflow)
}

/// Converts a rectangle from logical points to physical pixels.
pub fn logical_to_physical(rect: &WindowRect, scale: f64) -> Result<WindowRect, WindowOpError> {
    validate_rect(rect)?;
    let scale = validate_scale(scale)?;
    Ok(WindowRect {
        x: checked_round_i32(f64::from(rect.x) * scale)?,
        y: checked_round_i32(f64::from(rect.y) * scale)?,
        width: checked_round_u32(f64::from(rect.width) * scale)?,
        height: checked_round_u32(f64::from(rect.height) * scale)?,
    })
}

/// Converts a rectangle from physical pixels to logical points.
pub fn physical_to_logical(rect: &WindowRect, scale: f64) -> Result<WindowRect, WindowOpError> {
    validate_rect(rect)?;
    let scale = validate_scale(scale)?;
    Ok(WindowRect {
        x: checked_round_i32(f64::from(rect.x) / scale)?,
        y: checked_round_i32(f64::from(rect.y) / scale)?,
        width: checked_round_u32(f64::from(rect.width) / scale)?,
        height: checked_round_u32(f64::from(rect.height) / scale)?,
    })
}

/// Clamps a rectangle so it fits within the target display bounds.
pub fn clamp_to_display(
    rect: &WindowRect,
    display: &DisplayGeometry,
) -> Result<WindowRect, WindowOpError> {
    validate_rect(rect)?;
    validate_rect(&display.bounds)?;
    let _ = validate_scale(display.scale_factor)?;

    let width = rect.width.min(display.bounds.width);
    let height = rect.height.min(display.bounds.height);
    let x = geom::clamp_origin_i32(
        rect.x,
        i64::from(width),
        display.bounds.x,
        i64::from(display.bounds.width),
    );
    let y = geom::clamp_origin_i32(
        rect.y,
        i64::from(height),
        display.bounds.y,
        i64::from(display.bounds.height),
    );
    Ok(WindowRect::new(x, y, width, height))
}

/// Re-expresses a rectangle from `source` display DPI to `target` display DPI
/// while keeping relative position and size clamped inside `target.bounds`.
pub fn scale_between_displays(
    rect: &WindowRect,
    source: &DisplayGeometry,
    target: &DisplayGeometry,
) -> Result<WindowRect, WindowOpError> {
    validate_rect(rect)?;
    validate_rect(&source.bounds)?;
    validate_rect(&target.bounds)?;
    let source_scale = validate_scale(source.scale_factor)?;
    let target_scale = validate_scale(target.scale_factor)?;

    let rel_x = f64::from(rect.x.saturating_sub(source.bounds.x)) / source_scale;
    let rel_y = f64::from(rect.y.saturating_sub(source.bounds.y)) / source_scale;
    let logical_w = f64::from(rect.width) / source_scale;
    let logical_h = f64::from(rect.height) / source_scale;

    let mapped = WindowRect {
        x: target
            .bounds
            .x
            .saturating_add(checked_round_i32(rel_x * target_scale)?),
        y: target
            .bounds
            .y
            .saturating_add(checked_round_i32(rel_y * target_scale)?),
        width: checked_round_u32(logical_w * target_scale)?,
        height: checked_round_u32(logical_h * target_scale)?,
    };
    clamp_to_display(&mapped, target)
}

/// Strictly gated window bounds application stub.
///
/// Always returns [`WindowOpError::Disabled`] when `enabled` is `false`.
/// When `enabled` is `true`, validates and clamps the rectangle and returns a
/// dry-run plan without touching any real OS window.
pub fn apply_window_bounds(
    enabled: bool,
    target: &WindowRect,
    display: &DisplayGeometry,
) -> Result<WindowOpResult, WindowOpError> {
    if !enabled {
        return Err(WindowOpError::Disabled);
    }
    let clamped = clamp_to_display(target, display)?;
    Ok(WindowOpResult {
        applied: false,
        dry_run: true,
        target: clamped,
    })
}

/// Enumerates top-level windows when explicitly enabled.
///
/// Always returns [`WindowOpError::Disabled`] when `enabled` is `false`.
pub fn list_windows(enabled: bool) -> Result<Vec<NativeWindowInfo>, WindowOpError> {
    if !enabled {
        return Err(WindowOpError::Disabled);
    }
    native::list_windows()
}

/// Returns the window that currently has the keyboard focus.
///
/// Always returns [`WindowOpError::Disabled`] when `enabled` is `false`.
pub fn active_window(enabled: bool) -> Result<Option<NativeWindowInfo>, WindowOpError> {
    if !enabled {
        return Err(WindowOpError::Disabled);
    }
    native::active_window()
}

/// Clamps a rectangle that a caller supplied for a window.
///
/// The host validates the shape of the request, the platform layer keeps the
/// numbers inside a range a window manager can work with.
pub fn sanitize_window_bounds(
    target: &WindowRect,
    display: &DisplayGeometry,
) -> Result<WindowRect, WindowOpError> {
    validate_rect(target)?;
    validate_rect(&display.bounds)?;
    let scale = validate_scale(display.scale_factor)?;
    let max_extent = f64::from(u16::MAX);
    let max_x = f64::from(display.bounds.x) + max_extent * scale;
    let min_x = f64::from(display.bounds.x) - max_extent * scale;
    let max_y = f64::from(display.bounds.y) + max_extent * scale;
    let min_y = f64::from(display.bounds.y) - max_extent * scale;
    let x = f64::from(target.x).clamp(min_x, max_x);
    let y = f64::from(target.y).clamp(min_y, max_y);
    let width = f64::from(target.width).clamp(1.0, max_extent);
    let height = f64::from(target.height).clamp(1.0, max_extent);
    Ok(WindowRect::new(
        checked_round_i32(x)?,
        checked_round_i32(y)?,
        checked_round_u32(width)?,
        checked_round_u32(height)?,
    ))
}

/// Applies bounds to a specific native window when explicitly enabled.
///
/// Always validates and clamps `target` against `display` before delegating
/// to the thin platform adapter.
pub fn set_window_bounds(
    enabled: bool,
    window_id: u64,
    target: &WindowRect,
    display: &DisplayGeometry,
) -> Result<WindowOpResult, WindowOpError> {
    if !enabled {
        return Err(WindowOpError::Disabled);
    }
    let clamped = clamp_to_display(target, display)?;
    native::set_window_bounds(window_id, &clamped, &display.bounds)
}

#[cfg(target_os = "macos")]
mod native {
    use std::ffi::{c_void, CString};

    use super::{NativeWindowInfo, WindowOpError, WindowOpResult, WindowRect};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateApplication(pid: i32) -> CfTypeRef;
        fn AXUIElementCopyAttributeValue(
            element: CfTypeRef,
            attribute: CfStringRef,
            value: *mut CfTypeRef,
        ) -> i32;
        fn AXUIElementSetAttributeValue(
            element: CfTypeRef,
            attribute: CfStringRef,
            value: CfTypeRef,
        ) -> i32;
        fn AXUIElementSetMessagingTimeout(element: CfTypeRef, timeout: f32) -> i32;
        fn AXValueCreate(the_type: i32, value_ptr: *const c_void) -> CfTypeRef;
        fn AXValueGetValue(value: CfTypeRef, the_type: i32, value_ptr: *mut c_void) -> bool;
    }

    type CfTypeRef = *mut c_void;
    type CfStringRef = *mut c_void;
    type CfIndex = isize;

    const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const CF_NUMBER_SINT64_TYPE: i32 = 3;
    const CF_NUMBER_DOUBLE_TYPE: i32 = 13;
    const K_AX_VALUE_CG_POINT_TYPE: i32 = 1;
    const K_AX_VALUE_CG_SIZE_TYPE: i32 = 2;
    /// `kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements`
    const CG_WINDOW_LIST_OPTIONS: u32 = 1 | 16;

    #[repr(C)]
    struct CgPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    struct CgSize {
        width: f64,
        height: f64,
    }

    struct CfRef(CfTypeRef);

    impl Drop for CfRef {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CfTypeRef;
        static kCFBooleanFalse: CfTypeRef;
        fn CFBooleanGetValue(boolean: CfTypeRef) -> u8;
        fn CFGetTypeID(cf: CfTypeRef) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFStringCreateWithCString(
            alloc: CfTypeRef,
            c_string: *const i8,
            encoding: u32,
        ) -> CfStringRef;
        fn CFStringGetCString(
            the_string: CfStringRef,
            buffer: *mut u8,
            buffer_size: CfIndex,
            encoding: u32,
        ) -> bool;
        fn CFStringGetLength(the_string: CfStringRef) -> CfIndex;
        fn CFArrayGetCount(the_array: CfTypeRef) -> CfIndex;
        fn CFArrayGetValueAtIndex(the_array: CfTypeRef, index: CfIndex) -> *const c_void;
        fn CFDictionaryGetValue(the_dict: CfTypeRef, key: CfTypeRef) -> *const c_void;
        fn CFNumberGetValue(number: CfTypeRef, the_type: i32, value_ptr: *mut c_void) -> bool;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(options: u32, relative_to_window: u32) -> CfTypeRef;
    }

    /// A CoreFoundation key that is released when it goes out of scope.
    struct Key(CfStringRef);

    impl Key {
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
                Some(Key(cf))
            }
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    /// Reads a string value of a CoreFoundation dictionary.
    fn dictionary_string(dictionary: CfTypeRef, key: &Key) -> Option<String> {
        let value = unsafe { CFDictionaryGetValue(dictionary, key.0) } as CfTypeRef;
        if value.is_null() {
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

    /// Reads an integer value of a CoreFoundation dictionary.
    fn dictionary_i64(dictionary: CfTypeRef, key: &Key) -> Option<i64> {
        let value = unsafe { CFDictionaryGetValue(dictionary, key.0) } as CfTypeRef;
        if value.is_null() {
            return None;
        }
        let mut number: i64 = 0;
        let ok = unsafe {
            CFNumberGetValue(
                value,
                CF_NUMBER_SINT64_TYPE,
                &mut number as *mut i64 as *mut c_void,
            )
        };
        if ok {
            Some(number)
        } else {
            None
        }
    }

    /// Reads a floating point value of a CoreFoundation dictionary.
    fn dictionary_f64(dictionary: CfTypeRef, key: &Key) -> Option<f64> {
        let value = unsafe { CFDictionaryGetValue(dictionary, key.0) } as CfTypeRef;
        if value.is_null() {
            return None;
        }
        let mut number: f64 = 0.0;
        let ok = unsafe {
            CFNumberGetValue(
                value,
                CF_NUMBER_DOUBLE_TYPE,
                &mut number as *mut f64 as *mut c_void,
            )
        };
        if ok {
            Some(number)
        } else {
            None
        }
    }

    /// Collects the ordinary on-screen windows of the current session.
    ///
    /// The owning application is kept next to the window, because only the
    /// owner tells which of the windows is the one the user is working in.
    fn collect_windows() -> Vec<(String, NativeWindowInfo)> {
        let number_key = match Key::new("kCGWindowNumber") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let pid_key = match Key::new("kCGWindowOwnerPID") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let owner_key = match Key::new("kCGWindowOwnerName") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let title_key = match Key::new("kCGWindowName") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let layer_key = match Key::new("kCGWindowLayer") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let bounds_key = match Key::new("kCGWindowBounds") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let x_key = match Key::new("X") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let y_key = match Key::new("Y") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let width_key = match Key::new("Width") {
            Some(key) => key,
            None => return Vec::new(),
        };
        let height_key = match Key::new("Height") {
            Some(key) => key,
            None => return Vec::new(),
        };

        let list = unsafe { CGWindowListCopyWindowInfo(CG_WINDOW_LIST_OPTIONS, 0) };
        if list.is_null() {
            return Vec::new();
        }
        let count = unsafe { CFArrayGetCount(list) };
        let mut windows = Vec::new();
        for index in 0..count {
            let entry = unsafe { CFArrayGetValueAtIndex(list, index) } as CfTypeRef;
            if entry.is_null() {
                continue;
            }
            if dictionary_i64(entry, &layer_key) != Some(0) {
                continue;
            }
            let id = match dictionary_i64(entry, &number_key) {
                Some(id) if id > 0 => id as u64,
                _ => continue,
            };
            let bounds = unsafe { CFDictionaryGetValue(entry, bounds_key.0) } as CfTypeRef;
            if bounds.is_null() {
                continue;
            }
            let x = dictionary_f64(bounds, &x_key).unwrap_or(0.0);
            let y = dictionary_f64(bounds, &y_key).unwrap_or(0.0);
            let width = dictionary_f64(bounds, &width_key).unwrap_or(0.0);
            let height = dictionary_f64(bounds, &height_key).unwrap_or(0.0);
            if width <= 0.0 || height <= 0.0 {
                continue;
            }
            windows.push((
                dictionary_string(entry, &owner_key).unwrap_or_default(),
                NativeWindowInfo {
                    id,
                    pid: dictionary_i64(entry, &pid_key)
                        .filter(|pid| *pid > 0)
                        .map(|pid| pid as u32)
                        .unwrap_or(0),
                    title: dictionary_string(entry, &title_key).unwrap_or_default(),
                    bounds: WindowRect::new(
                        x.round() as i32,
                        y.round() as i32,
                        width.round().max(1.0) as u32,
                        height.round().max(1.0) as u32,
                    ),
                    minimized: false,
                },
            ));
        }
        unsafe { CFRelease(list) };
        windows
    }

    fn ensure_accessibility_trusted() -> Result<(), WindowOpError> {
        if unsafe { AXIsProcessTrusted() } {
            Ok(())
        } else {
            Err(WindowOpError::PermissionDenied)
        }
    }

    /// Thin adapter for macOS Accessibility API (`AXUIElement`).
    /// Returns `PermissionDenied` when Accessibility permission is not granted.
    pub fn list_windows() -> Result<Vec<NativeWindowInfo>, WindowOpError> {
        Ok(collect_windows()
            .into_iter()
            .map(|(_, window)| window)
            .collect())
    }

    /// Returns the frontmost ordinary window of the current session.
    pub fn active_window() -> Result<Option<NativeWindowInfo>, WindowOpError> {
        let windows = collect_windows();
        let owner = crate::frontmost_application().map(|app| app.name);
        let active = match owner {
            Some(owner) if !owner.is_empty() => windows
                .iter()
                .find(|(window_owner, _)| window_owner == &owner)
                .map(|(_, window)| window.clone()),
            _ => None,
        };
        Ok(active.or_else(|| windows.first().map(|(_, window)| window.clone())))
    }

    fn copy_ax_window_for_pid(pid: i32) -> Option<CfRef> {
        let app = CfRef(unsafe { AXUIElementCreateApplication(pid) });
        if app.0.is_null() {
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(app.0, 0.5) };
        if let Some(focused_key) = Key::new("AXFocusedWindow") {
            let mut focused: CfTypeRef = std::ptr::null_mut();
            let status = unsafe { AXUIElementCopyAttributeValue(app.0, focused_key.0, &mut focused) };
            if status == 0 && !focused.is_null() {
                return Some(CfRef(focused));
            }
        }
        let windows_key = Key::new("AXWindows")?;
        let mut windows: CfTypeRef = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyAttributeValue(app.0, windows_key.0, &mut windows) };
        if status != 0 || windows.is_null() {
            return None;
        }
        let windows_ref = CfRef(windows);
        if unsafe { CFArrayGetCount(windows_ref.0) } <= 0 {
            return None;
        }
        let first = unsafe { CFArrayGetValueAtIndex(windows_ref.0, 0) } as CfTypeRef;
        if first.is_null() {
            return None;
        }
        unsafe { CFRetain(first) };
        Some(CfRef(first))
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRetain(cf: *const c_void) -> *const c_void;
    }

    fn read_ax_size(window: CfTypeRef, size_key: &Key) -> Option<CgSize> {
        let mut raw: CfTypeRef = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyAttributeValue(window, size_key.0, &mut raw) };
        if status != 0 || raw.is_null() {
            return None;
        }
        let raw_ref = CfRef(raw);
        let mut actual = CgSize {
            width: 0.0,
            height: 0.0,
        };
        let ok = unsafe {
            AXValueGetValue(
                raw_ref.0,
                K_AX_VALUE_CG_SIZE_TYPE,
                &mut actual as *mut CgSize as *mut c_void,
            )
        };
        if ok && actual.width > 0.0 && actual.height > 0.0 {
            Some(actual)
        } else {
            None
        }
    }

    fn ax_set_bounds(
        window: CfTypeRef,
        target: &WindowRect,
        display_bounds: &WindowRect,
    ) -> Result<(), WindowOpError> {
        let pos_key = Key::new("AXPosition").ok_or(WindowOpError::Unsupported)?;
        let size_key = Key::new("AXSize").ok_or(WindowOpError::Unsupported)?;
        let point = CgPoint {
            x: f64::from(target.x),
            y: f64::from(target.y),
        };
        let size = CgSize {
            width: f64::from(target.width),
            height: f64::from(target.height),
        };
        let size_val = CfRef(unsafe {
            AXValueCreate(K_AX_VALUE_CG_SIZE_TYPE, &size as *const CgSize as *const c_void)
        });
        let pos_val = CfRef(unsafe {
            AXValueCreate(K_AX_VALUE_CG_POINT_TYPE, &point as *const CgPoint as *const c_void)
        });
        if size_val.0.is_null() || pos_val.0.is_null() {
            return Err(WindowOpError::Unsupported);
        }
        let _ = unsafe { AXUIElementSetAttributeValue(window, pos_key.0, pos_val.0) };
        let size_status = unsafe { AXUIElementSetAttributeValue(window, size_key.0, size_val.0) };
        let mut final_point = CgPoint {
            x: point.x,
            y: point.y,
        };
        let actual_size = read_ax_size(window, &size_key);
        if let Some(actual) = &actual_size {
            let disp_right = f64::from(display_bounds.x) + f64::from(display_bounds.width);
            let disp_bottom = f64::from(display_bounds.y) + f64::from(display_bounds.height);
            let target_right = point.x + size.width;
            let target_bottom = point.y + size.height;
            if actual.width > size.width && target_right >= disp_right - 2.0 {
                final_point.x = (target_right - actual.width).max(f64::from(display_bounds.x));
            }
            if actual.height > size.height && target_bottom >= disp_bottom - 2.0 {
                final_point.y = (target_bottom - actual.height).max(f64::from(display_bounds.y));
            }
        }
        let final_pos_val = CfRef(unsafe {
            AXValueCreate(
                K_AX_VALUE_CG_POINT_TYPE,
                &final_point as *const CgPoint as *const c_void,
            )
        });
        let pos_status = if final_pos_val.0.is_null() {
            unsafe { AXUIElementSetAttributeValue(window, pos_key.0, pos_val.0) }
        } else {
            unsafe { AXUIElementSetAttributeValue(window, pos_key.0, final_pos_val.0) }
        };
        eprintln!(
            "flickdash: ax_set_bounds target=({}, {}, {}x{}) actual={} final_pos=({}, {}) status=(size:{size_status}, pos:{pos_status})",
            target.x,
            target.y,
            target.width,
            target.height,
            actual_size
                .as_ref()
                .map(|sz| format!("{}x{}", sz.width.round(), sz.height.round()))
                .unwrap_or_else(|| "none".to_string()),
            final_point.x.round(),
            final_point.y.round()
        );
        if pos_status == 0 && size_status == 0 {
            Ok(())
        } else if pos_status == -25211 || size_status == -25211 {
            Err(WindowOpError::PermissionDenied)
        } else {
            Err(WindowOpError::Unsupported)
        }
    }

    /// Temporarily disables `AXEnhancedUserInterface` on Chromium/Electron apps
    /// so macOS does not hijack or stall `AXPosition` / `AXSize` updates.
    struct EnhancedUiGuard {
        app: CfTypeRef,
        key: Key,
        restore: bool,
    }

    impl EnhancedUiGuard {
        fn disable_if_enabled(app: CfTypeRef) -> Option<Self> {
            let key = Key::new("AXEnhancedUserInterface")?;
            let mut raw: CfTypeRef = std::ptr::null_mut();
            let status = unsafe { AXUIElementCopyAttributeValue(app, key.0, &mut raw) };
            if status != 0 || raw.is_null() {
                return None;
            }
            let raw_ref = CfRef(raw);
            let is_bool = unsafe { CFGetTypeID(raw_ref.0) == CFBooleanGetTypeID() };
            if !is_bool || unsafe { CFBooleanGetValue(raw_ref.0) } == 0 {
                return None;
            }
            let off = unsafe { kCFBooleanFalse };
            let set_status = unsafe { AXUIElementSetAttributeValue(app, key.0, off) };
            if set_status == 0 {
                Some(Self {
                    app,
                    key,
                    restore: true,
                })
            } else {
                None
            }
        }
    }

    impl Drop for EnhancedUiGuard {
        fn drop(&mut self) {
            if self.restore {
                let on = unsafe { kCFBooleanTrue };
                let _ = unsafe { AXUIElementSetAttributeValue(self.app, self.key.0, on) };
            }
        }
    }

    pub fn set_window_bounds(
        window_id: u64,
        clamped: &WindowRect,
        display_bounds: &WindowRect,
    ) -> Result<WindowOpResult, WindowOpError> {
        ensure_accessibility_trusted()?;
        if window_id == 0 {
            return Err(WindowOpError::EmptyRect);
        }
        let pid = collect_windows()
            .into_iter()
            .find(|(_, info)| info.id == window_id)
            .map(|(_, info)| info.pid)
            .filter(|pid| *pid > 0)
            .ok_or(WindowOpError::Unsupported)?;
        let app = CfRef(unsafe { AXUIElementCreateApplication(pid as i32) });
        let _enhanced_guard = if !app.0.is_null() {
            unsafe { AXUIElementSetMessagingTimeout(app.0, 0.5) };
            EnhancedUiGuard::disable_if_enabled(app.0)
        } else {
            None
        };
        let ax_window = copy_ax_window_for_pid(pid as i32).ok_or(WindowOpError::Unsupported)?;
        ax_set_bounds(ax_window.0, clamped, display_bounds)?;
        Ok(WindowOpResult {
            applied: true,
            dry_run: false,
            target: *clamped,
        })
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::{NativeWindowInfo, WindowOpError, WindowOpResult, WindowRect};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
    };

    /// A window the enumeration callback found.
    struct Found {
        id: u64,
        pid: u32,
        title: String,
        bounds: WindowRect,
    }

    /// The callback of `EnumWindows`.
    ///
    /// The callback cannot capture anything, so the found windows travel
    /// through the parameter the call carries.
    unsafe extern "system" fn enum_callback(handle: HWND, lparam: LPARAM) -> windows::core::BOOL {
        if !bool::from(IsWindowVisible(handle)) {
            return windows::core::BOOL(0);
        }
        let collected = &mut *(lparam.0 as *mut Vec<Found>);
        let mut title = [0u16; 512];
        let length = GetWindowTextW(handle, &mut title);
        let title = if length > 0 {
            String::from_utf16_lossy(&title[..length as usize])
        } else {
            String::new()
        };
        let mut pid = 0u32;
        GetWindowThreadProcessId(handle, Some(&mut pid));
        collected.push(Found {
            id: handle.0 as u64,
            pid,
            title,
            bounds: window_rect(handle),
        });
        windows::core::BOOL(1)
    }

    /// Collects the visible top-level windows of the current session.
    fn collect_windows() -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        let pointer = &mut found as *mut Vec<Found> as isize;
        unsafe {
            let _ = EnumWindows(Some(enum_callback), LPARAM(pointer));
        }
        found
    }

    /// Reads the bounds of a window.
    fn window_rect(handle: HWND) -> WindowRect {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(handle, &mut rect);
        }
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        WindowRect::new(rect.left, rect.top, width, height)
    }

    pub fn list_windows() -> Result<Vec<NativeWindowInfo>, WindowOpError> {
        Ok(collect_windows()
            .into_iter()
            .filter(|window| window.bounds.width > 0 && window.bounds.height > 0)
            .map(|window| NativeWindowInfo {
                id: window.id,
                pid: window.pid,
                title: window.title,
                bounds: window.bounds,
                minimized: false,
            })
            .collect())
    }

    pub fn active_window() -> Result<Option<NativeWindowInfo>, WindowOpError> {
        let handle = unsafe { GetForegroundWindow() };
        if handle.0.is_null() {
            return Ok(None);
        }
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(handle, Some(&mut pid));
        }
        let mut title = [0u16; 512];
        let length = unsafe { GetWindowTextW(handle, &mut title) };
        let title = if length > 0 {
            String::from_utf16_lossy(&title[..length as usize])
        } else {
            String::new()
        };
        Ok(Some(NativeWindowInfo {
            id: handle.0 as u64,
            pid,
            title,
            bounds: window_rect(handle),
            minimized: false,
        }))
    }

    pub fn set_window_bounds(
        window_id: u64,
        clamped: &WindowRect,
        _display_bounds: &WindowRect,
    ) -> Result<WindowOpResult, WindowOpError> {
        if window_id == 0 {
            return Err(WindowOpError::EmptyRect);
        }
        let hwnd = HWND(window_id as usize as *mut core::ffi::c_void);
        let width = clamped.width.min(i32::MAX as u32) as i32;
        let height = clamped.height.min(i32::MAX as u32) as i32;
        let ok = unsafe {
            SetWindowPos(
                hwnd,
                None,
                clamped.x,
                clamped.y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if ok.is_err() {
            return Err(WindowOpError::Unsupported);
        }
        Ok(WindowOpResult {
            applied: true,
            dry_run: false,
            target: *clamped,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod native {
    use super::{NativeWindowInfo, WindowOpError, WindowOpResult, WindowRect};

    pub fn list_windows() -> Result<Vec<NativeWindowInfo>, WindowOpError> {
        Err(WindowOpError::Unsupported)
    }

    pub fn active_window() -> Result<Option<NativeWindowInfo>, WindowOpError> {
        Err(WindowOpError::Unsupported)
    }

    pub fn set_window_bounds(
        _window_id: u64,
        _clamped: &WindowRect,
        _display_bounds: &WindowRect,
    ) -> Result<WindowOpResult, WindowOpError> {
        Err(WindowOpError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_gate_refuses_to_apply() {
        let display = DisplayGeometry::new("main", WindowRect::new(0, 0, 1440, 900), 2.0);
        let rect = WindowRect::new(100, 100, 800, 600);
        assert_eq!(
            apply_window_bounds(false, &rect, &display),
            Err(WindowOpError::Disabled)
        );
        let planned = apply_window_bounds(true, &rect, &display).unwrap();
        assert!(planned.dry_run);
        assert!(!planned.applied);
        assert_eq!(planned.target, rect);
    }

    #[test]
    fn sanitizes_window_bounds_to_a_usable_range() {
        let display = DisplayGeometry::new("main", WindowRect::new(0, 0, 1440, 900), 2.0);
        let target = WindowRect::new(100, 100, 800, 600);
        assert_eq!(sanitize_window_bounds(&target, &display).unwrap(), target);
        assert_eq!(
            sanitize_window_bounds(&WindowRect::new(0, 0, 0, 0), &display).unwrap_err(),
            WindowOpError::EmptyRect
        );
        let huge = WindowRect::new(i32::MAX, i32::MIN, u32::MAX, u32::MAX);
        let sanitized = sanitize_window_bounds(&huge, &display).expect("sanitized");
        assert!(sanitized.width > 0 && sanitized.height > 0);
        assert!(sanitized.x < i32::MAX && sanitized.y > i32::MIN);
    }

    #[test]
    fn logical_and_physical_round_trip() {
        let logical = WindowRect::new(120, 80, 640, 480);
        let physical = logical_to_physical(&logical, 2.0).unwrap();
        assert_eq!(physical, WindowRect::new(240, 160, 1280, 960));
        assert_eq!(physical_to_logical(&physical, 2.0).unwrap(), logical);
    }

    #[test]
    fn scales_across_mixed_dpi_displays_and_clamps() {
        let source = DisplayGeometry::new("laptop", WindowRect::new(0, 0, 1440, 900), 2.0);
        let target = DisplayGeometry::new("external", WindowRect::new(1440, 0, 1920, 1080), 1.0);
        let rect = WindowRect::new(200, 100, 1000, 800);
        let mapped = scale_between_displays(&rect, &source, &target).unwrap();
        assert_eq!(mapped, WindowRect::new(1540, 50, 500, 400));
    }

    #[test]
    fn rejects_invalid_scale_and_empty_rect() {
        let display = DisplayGeometry::new("bad", WindowRect::new(0, 0, 100, 100), 0.0);
        assert_eq!(validate_scale(f64::NAN), Err(WindowOpError::InvalidScale));
        assert_eq!(validate_scale(-1.0), Err(WindowOpError::InvalidScale));
        assert_eq!(
            logical_to_physical(&WindowRect::new(0, 0, 0, 10), 1.0),
            Err(WindowOpError::EmptyRect)
        );
        assert_eq!(
            clamp_to_display(&WindowRect::new(0, 0, 10, 10), &display),
            Err(WindowOpError::InvalidScale)
        );
    }

    #[test]
    fn native_window_ops_stay_gated_off_by_default() {
        let display = DisplayGeometry::new("main", WindowRect::new(0, 0, 1920, 1080), 1.0);
        let rect = WindowRect::new(0, 0, 960, 1080);
        assert_eq!(list_windows(false), Err(WindowOpError::Disabled));
        assert_eq!(
            set_window_bounds(false, 42, &rect, &display),
            Err(WindowOpError::Disabled)
        );
    }

    #[test]
    fn parses_window_ops_env_flag() {
        assert!(!parse_env_flag(None));
        assert!(!parse_env_flag(Some("")));
        assert!(!parse_env_flag(Some("0")));
        assert!(!parse_env_flag(Some("false")));
        assert!(parse_env_flag(Some("1")));
        assert!(parse_env_flag(Some("true")));
        assert!(parse_env_flag(Some(" YES ")));
        assert!(window_ops_enabled(Some(true)));
        assert!(!window_ops_enabled(Some(false)));
    }
}
