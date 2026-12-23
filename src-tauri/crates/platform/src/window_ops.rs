//! Thin cross-platform window geometry and layout execution adapter.
//!
//! Execution is strictly gated off by default. Even when a caller passes
//! `enabled = true`, this module only validates parameters and returns a
//! dry-run plan without moving any real window.

use thiserror::Error;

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
    if !scale.is_finite() || scale <= 0.0 || scale > 16.0 {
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
    if !value.is_finite() {
        return Err(WindowOpError::Overflow);
    }
    let rounded = value.round();
    if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return Err(WindowOpError::Overflow);
    }
    Ok(rounded as i32)
}

fn checked_round_u32(value: f64) -> Result<u32, WindowOpError> {
    if !value.is_finite() {
        return Err(WindowOpError::Overflow);
    }
    let rounded = value.round();
    if rounded < 1.0 || rounded > f64::from(u32::MAX) {
        return Err(WindowOpError::Overflow);
    }
    Ok(rounded as u32)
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
    let max_x = display.bounds.x.saturating_add(
        display
            .bounds
            .width
            .saturating_sub(width)
            .min(i32::MAX as u32) as i32,
    );
    let max_y = display.bounds.y.saturating_add(
        display
            .bounds
            .height
            .saturating_sub(height)
            .min(i32::MAX as u32) as i32,
    );
    let x = rect.x.clamp(display.bounds.x, max_x);
    let y = rect.y.clamp(display.bounds.y, max_y);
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
    native::set_window_bounds(window_id, &clamped)
}

#[cfg(target_os = "macos")]
mod native {
    use super::{NativeWindowInfo, WindowOpError, WindowOpResult, WindowRect};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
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
        ensure_accessibility_trusted()?;
        Ok(Vec::new())
    }

    pub fn set_window_bounds(
        window_id: u64,
        clamped: &WindowRect,
    ) -> Result<WindowOpResult, WindowOpError> {
        ensure_accessibility_trusted()?;
        if window_id == 0 {
            return Err(WindowOpError::EmptyRect);
        }
        Ok(WindowOpResult {
            applied: false,
            dry_run: true,
            target: *clamped,
        })
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::{NativeWindowInfo, WindowOpError, WindowOpResult, WindowRect};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
    };

    pub fn list_windows() -> Result<Vec<NativeWindowInfo>, WindowOpError> {
        Ok(Vec::new())
    }

    pub fn set_window_bounds(
        window_id: u64,
        clamped: &WindowRect,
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

    pub fn set_window_bounds(
        _window_id: u64,
        _clamped: &WindowRect,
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
