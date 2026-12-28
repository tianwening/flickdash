use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{c_char, c_void, CString};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSEvent, NSEventMask, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{
    NSBundle, NSNotification, NSObjectProtocol, NSOperationQueue, NSPoint, NSProcessInfo, NSString,
    NSSize, NSURL,
};

use crate::blur::{
    should_dismiss_on_macos_blur, FrontmostAppInfo, OverlayWindowCandidate, ScreenRect,
};
use crate::{AppEntry, FrontmostApp, PlatformError};

const MAX_SCOPE_DEPTH: usize = 1;
const CG_WINDOW_LIST_ON_SCREEN_NO_DESKTOP: u32 = (1 << 0) | (1 << 4);
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const CF_NUMBER_SINT64_TYPE: i32 = 4;
const CF_NUMBER_DOUBLE_TYPE: i32 = 6;

#[repr(C)]
#[derive(Clone, Copy)]
struct CgPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CgSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayIsInMirrorSet(display: u32) -> u32;
    fn CGDisplayIsMain(display: u32) -> u32;
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: u32) -> CgRect;
    fn CGWindowListCopyWindowInfo(options: u32, relative_to_window: u32) -> *mut c_void;
}

/// Lets the non-activating launcher appear in the current Space, including
/// over another app's native fullscreen window.
pub fn configure_launcher_spaces(window: &NSWindow) {
    let mut behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary;
    if NSProcessInfo::processInfo().operatingSystemVersion().majorVersion >= 13 {
        // Ventura introduced an explicit opt-in for cross-app overlays.
        behavior |= NSWindowCollectionBehavior::CanJoinAllApplications;
    }
    window.setCollectionBehavior(behavior);
}

pub fn preview_builtin(pointer: *mut core::ffi::c_void) -> Result<(), String> {
    let dry_run = std::env::var_os("FLICKDASH_PREVIEW_SHOW").is_none();
    let thread = MainThreadMarker::new().ok_or("preview requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let (screen, name) = builtin_screen(thread, "flickdash preview:")?;
    let (x, y, width, height) = center_on_screen(&window, &screen)?;
    eprintln!(
        "flickdash preview: {width:.0}x{height:.0} at ({x:.0}, {y:.0}) on \"{name}\" (show={})",
        !dry_run
    );
    if dry_run {
        return Ok(());
    }
    window.orderFrontRegardless();
    Ok(())
}

/// Places the window on the built-in display without showing it. Used before a
/// regular show so a test panel can never land on the main display.
pub fn place_on_builtin(pointer: *mut core::ffi::c_void) -> Result<(f64, f64, f64, f64), String> {
    let thread = MainThreadMarker::new().ok_or("placement requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let (screen, name) = builtin_screen(thread, "flickdash:")?;
    let (x, y, width, height) = center_on_screen(&window, &screen)?;
    eprintln!("flickdash: target screen \"{name}\" bounds ({x:.0}, {y:.0}) {width:.0}x{height:.0}");
    Ok((x, y, width, height))
}

thread_local! {
    static PANEL_POSITIONS: RefCell<Vec<(objc2_foundation::NSRect, NSPoint)>> = const { RefCell::new(Vec::new()) };
}

fn finite_rect(values: [f64; 4]) -> bool {
    values.iter().all(|value| value.is_finite()) && values[2] > 0.0 && values[3] > 0.0
}

fn finite_point(values: [f64; 2]) -> bool {
    values.iter().all(|value| value.is_finite())
}

/// Loads persisted screen anchors before the first panel placement.
pub fn restore_panel_positions(entries: &[([f64; 4], [f64; 2])]) {
    PANEL_POSITIONS.with(|positions| {
        let mut positions = positions.borrow_mut();
        positions.clear();
        for (screen, top_left) in entries {
            if !finite_rect(*screen) || !finite_point(*top_left) {
                continue;
            }
            positions.push((
                objc2_foundation::NSRect::new(
                    NSPoint::new(screen[0], screen[1]),
                    NSSize::new(screen[2], screen[3]),
                ),
                NSPoint::new(top_left[0], top_left[1]),
            ));
        }
    });
}

/// Returns the anchors the user has set during this session for persistence.
pub fn snapshot_panel_positions() -> Vec<([f64; 4], [f64; 2])> {
    PANEL_POSITIONS.with(|positions| {
        positions
            .borrow()
            .iter()
            .map(|(screen, top_left)| {
                (
                    [
                        screen.origin.x,
                        screen.origin.y,
                        screen.size.width,
                        screen.size.height,
                    ],
                    [top_left.x, top_left.y],
                )
            })
            .collect()
    })
}

pub(crate) fn remember_panel_position(pointer: *mut core::ffi::c_void) {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let Ok(window) = window_for_pointer(thread, pointer) else {
        return;
    };
    let frame = window.frame();
    let middle = NSPoint::new(
        frame.origin.x + frame.size.width / 2.0,
        frame.origin.y + frame.size.height / 2.0,
    );
    let Some(screen) = screen_at(thread, middle) else {
        return;
    };
    let screen_frame = screen.frame();
    let top_left = NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height);
    PANEL_POSITIONS.with(|positions| {
        let mut positions = positions.borrow_mut();
        if let Some(saved) = positions.iter_mut().find(|saved| saved.0 == screen_frame) {
            saved.1 = top_left;
        } else {
            positions.push((screen_frame, top_left));
        }
    });
}

/// Restores the user-dragged position on the pointer's screen, or centres it.
///
/// The result is the frame the panel ends up with.
pub fn center_on_pointer(pointer: *mut core::ffi::c_void) -> Result<(f64, f64, f64, f64), String> {
    let thread = MainThreadMarker::new().ok_or("placement requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let pointer_location = NSEvent::mouseLocation();
    let Some(screen) = screen_at(thread, pointer_location) else {
        return Err("no screen under the pointer".into());
    };
    let saved_top_left = PANEL_POSITIONS.with(|positions| {
        positions
            .borrow()
            .iter()
            .find(|saved| saved.0 == screen.frame())
            .map(|saved| saved.1)
    });
    let target = panel_frame_for_show(screen.visibleFrame(), window.frame(), saved_top_left)?;
    window.setFrameOrigin(target.origin);
    let actual = window.frame();
    Ok((
        actual.origin.x,
        actual.origin.y,
        actual.size.width,
        actual.size.height,
    ))
}

/// Resizes the panel while keeping its top edge fixed in screen coordinates.
///
/// AppKit's `setContentSize:` anchors the bottom-left corner, so shrinking or
/// growing a launcher panel moves the search bar vertically. Pinning the top
/// edge keeps the search bar stationary and clamps the frame to the screen's
/// visible area.
pub fn set_panel_size_keep_top(
    pointer: *mut core::ffi::c_void,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let thread = MainThreadMarker::new().ok_or("resize requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let frame = window.frame();
    let top = frame.origin.y + frame.size.height;
    let mut origin_y = top - height;
    let screen = window.screen().or_else(|| {
        let middle = NSPoint::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        );
        screen_at(thread, middle)
    });
    if let Some(screen) = screen {
        let area = screen.visibleFrame();
        if origin_y < area.origin.y {
            origin_y = area.origin.y;
        }
        let max_origin_y = area.origin.y + area.size.height - height;
        if origin_y > max_origin_y {
            origin_y = max_origin_y;
        }
    }
    let next = objc2_foundation::NSRect::new(
        NSPoint::new(frame.origin.x, origin_y),
        objc2_foundation::NSSize::new(width, height),
    );
    window.setFrame_display(next, true);
    Ok(())
}

/// The screen whose frame contains the given screen coordinate.
fn screen_at(
    thread: MainThreadMarker,
    point: objc2_foundation::NSPoint,
) -> Option<Retained<NSScreen>> {
    NSScreen::screens(thread)
        .iter()
        .find(|screen| rect_contains(screen.frame(), point))
}

/// Whether a screen coordinate lies inside a rectangle.
fn rect_contains(rect: objc2_foundation::NSRect, point: NSPoint) -> bool {
    point.x >= rect.origin.x
        && point.x < rect.origin.x + rect.size.width
        && point.y >= rect.origin.y
        && point.y < rect.origin.y + rect.size.height
}

fn window_for_pointer(
    thread: MainThreadMarker,
    pointer: *mut core::ffi::c_void,
) -> Result<Retained<NSWindow>, String> {
    NSApplication::sharedApplication(thread)
        .windows()
        .iter()
        .find(|candidate| Retained::as_ptr(candidate).cast::<core::ffi::c_void>() == pointer)
        .ok_or_else(|| "missing native window".to_string())
}

fn builtin_screen(
    thread: MainThreadMarker,
    log_prefix: &str,
) -> Result<(Retained<NSScreen>, String), String> {
    use objc2_foundation::NSNumber;

    let key = NSString::from_str("NSScreenNumber");
    for screen in NSScreen::screens(thread).iter() {
        let name = screen.localizedName().to_string();
        let Some(number) = screen.deviceDescription().objectForKey(&key) else {
            continue;
        };
        let Some(display) = number
            .downcast_ref::<NSNumber>()
            .map(|value| value.unsignedIntValue())
        else {
            continue;
        };
        eprintln!(
            "{log_prefix} screen \"{name}\" id={display} builtin={} main={} mirror={} frame={:?} visible={:?}",
            unsafe { CGDisplayIsBuiltin(display) },
            unsafe { CGDisplayIsMain(display) },
            unsafe { CGDisplayIsInMirrorSet(display) },
            screen.frame(),
            screen.visibleFrame(),
        );
        if unsafe {
            CGDisplayIsBuiltin(display) == 0
                || CGDisplayIsInMirrorSet(display) != 0
                || CGDisplayIsMain(display) != 0
        } {
            continue;
        }
        // `CGDisplayIsBuiltin` alone is not enough: an external panel can be
        // reported as built-in on virtualised setups, which put the preview on
        // the main display. Require the screen name to confirm it as well.
        if !looks_builtin(&name) {
            return Err(format!(
                "refusing placement: \"{name}\" is not recognisable as the built-in display"
            ));
        }
        return Ok((screen.clone(), name));
    }
    Err("no separate non-primary built-in display".into())
}

fn center_on_screen(window: &NSWindow, screen: &NSScreen) -> Result<(f64, f64, f64, f64), String> {
    let area = screen.visibleFrame();
    let target = centered_panel_frame(area, window.frame())?;
    window.setFrameOrigin(target.origin);
    let actual = window.frame();
    if actual.origin.x < area.origin.x
        || actual.origin.y < area.origin.y
        || actual.origin.x + actual.size.width > area.origin.x + area.size.width
        || actual.origin.y + actual.size.height > area.origin.y + area.size.height
    {
        return Err("panel placement failed".into());
    }
    Ok((
        actual.origin.x,
        actual.origin.y,
        actual.size.width,
        actual.size.height,
    ))
}

fn centered_panel_frame(
    area: objc2_foundation::NSRect,
    frame: objc2_foundation::NSRect,
) -> Result<objc2_foundation::NSRect, String> {
    let size = frame.size;
    if size.width > area.size.width || size.height > area.size.height {
        return Err("screen too small for the panel".into());
    }
    let target = NSPoint::new(
        area.origin.x + (area.size.width - size.width) / 2.0,
        area.origin.y + (area.size.height - size.height) / 2.0,
    );
    Ok(objc2_foundation::NSRect::new(target, size))
}

fn panel_frame_for_show(
    area: objc2_foundation::NSRect,
    frame: objc2_foundation::NSRect,
    saved_top_left: Option<NSPoint>,
) -> Result<objc2_foundation::NSRect, String> {
    let mut target = centered_panel_frame(area, frame)?;
    if let Some(top_left) = saved_top_left {
        target.origin.x = top_left.x.clamp(
            area.origin.x,
            area.origin.x + area.size.width - frame.size.width,
        );
        target.origin.y = (top_left.y - frame.size.height).clamp(
            area.origin.y,
            area.origin.y + area.size.height - frame.size.height,
        );
    }
    Ok(target)
}

/// Recognises the built-in panel by the name macOS reports for it, in both the
/// English and the localised system languages.
fn looks_builtin(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("built-in")
        || lower.contains("built in")
        || name.contains("内建")
        || name.contains("内置")
        || lower.contains("color lcd")
        || lower.contains("liquid retina")
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
    fn CFArrayGetCount(the_array: *mut c_void) -> isize;
    fn CFArrayGetValueAtIndex(the_array: *mut c_void, index: isize) -> *const c_void;
    fn CFDictionaryGetValue(the_dict: *mut c_void, key: *mut c_void) -> *const c_void;
    fn CFGetTypeID(cf: *mut c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFStringCreateWithCString(
        alloc: *mut c_void,
        c_string: *const c_char,
        encoding: u32,
    ) -> *mut c_void;
    fn CFStringGetLength(the_string: *mut c_void) -> isize;
    fn CFStringGetCString(
        the_string: *mut c_void,
        buffer: *mut u8,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFNumberGetValue(
        number: *mut c_void,
        the_type: i32,
        value_ptr: *mut c_void,
    ) -> bool;
    fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(
        handle: *mut c_void,
        symbol: *const c_char,
    ) -> *mut c_void;
}

type LocalizedNameFn = unsafe extern "C" fn(
    url: *const core::ffi::c_void,
    in_display_name: u8,
    out_name: *mut *const core::ffi::c_void,
) -> i32;

fn localized_name_fn() -> Option<LocalizedNameFn> {
    use std::sync::OnceLock;
    static FUNCTION: OnceLock<Option<LocalizedNameFn>> = OnceLock::new();
    *FUNCTION.get_or_init(|| unsafe {
        let library = std::ffi::CString::new(
            "/System/Library/Frameworks/CoreServices.framework/CoreServices",
        )
        .ok()?;
        let handle = dlopen(library.as_ptr(), 1);
        if handle.is_null() {
            return None;
        }
        let symbol = std::ffi::CString::new("LSCopyLocalizedNameForURL").ok()?;
        let address = dlsym(handle, symbol.as_ptr());
        if address.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut core::ffi::c_void, LocalizedNameFn>(address))
    })
}

struct CfKey(*mut c_void);

impl CfKey {
    fn new(name: &str) -> Option<Self> {
        let text = CString::new(name).ok()?;
        let ptr = unsafe {
            CFStringCreateWithCString(
                std::ptr::null_mut(),
                text.as_ptr(),
                CF_STRING_ENCODING_UTF8,
            )
        };
        if ptr.is_null() {
            None
        } else {
            Some(Self(ptr))
        }
    }
}

impl Drop for CfKey {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0.cast_const()) };
        }
    }
}

fn cf_dict_string(dict: *mut c_void, key: &CfKey) -> Option<String> {
    let value = unsafe { CFDictionaryGetValue(dict, key.0) } as *mut c_void;
    if value.is_null() || unsafe { CFGetTypeID(value) != CFStringGetTypeID() } {
        return None;
    }
    let length = unsafe { CFStringGetLength(value) };
    let capacity = ((length.max(0) as usize) * 4) + 1;
    let mut buffer = vec![0u8; capacity];
    let ok = unsafe {
        CFStringGetCString(
            value,
            buffer.as_mut_ptr(),
            capacity as isize,
            CF_STRING_ENCODING_UTF8,
        )
    };
    if !ok {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
    String::from_utf8(buffer[..end].to_vec()).ok()
}

fn cf_dict_i64(dict: *mut c_void, key: &CfKey) -> Option<i64> {
    let value = unsafe { CFDictionaryGetValue(dict, key.0) } as *mut c_void;
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut number = 0i64;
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

fn cf_dict_f64(dict: *mut c_void, key: &CfKey) -> Option<f64> {
    let value = unsafe { CFDictionaryGetValue(dict, key.0) } as *mut c_void;
    if value.is_null() || unsafe { CFGetTypeID(value) != CFNumberGetTypeID() } {
        return None;
    }
    let mut number = 0.0f64;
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

/// Active display frames in CoreGraphics global coordinates (same coordinate
/// space as `CGWindowListCopyWindowInfo`).
fn active_display_rects() -> Vec<ScreenRect> {
    let mut ids = [0u32; 16];
    let mut count = 0u32;
    let status = unsafe {
        CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count)
    };
    if status != 0 || count == 0 {
        return Vec::new();
    }
    ids[..(count as usize).min(ids.len())]
        .iter()
        .map(|&display| {
            let rect = unsafe { CGDisplayBounds(display) };
            ScreenRect::new(
                rect.origin.x,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
            )
        })
        .collect()
}

fn collect_on_screen_overlay_candidates() -> Vec<OverlayWindowCandidate> {
    let (
        Some(pid_key),
        Some(owner_key),
        Some(layer_key),
        Some(alpha_key),
        Some(bounds_key),
        Some(x_key),
        Some(y_key),
        Some(width_key),
        Some(height_key),
    ) = (
        CfKey::new("kCGWindowOwnerPID"),
        CfKey::new("kCGWindowOwnerName"),
        CfKey::new("kCGWindowLayer"),
        CfKey::new("kCGWindowAlpha"),
        CfKey::new("kCGWindowBounds"),
        CfKey::new("X"),
        CfKey::new("Y"),
        CfKey::new("Width"),
        CfKey::new("Height"),
    )
    else {
        return Vec::new();
    };

    let list = unsafe { CGWindowListCopyWindowInfo(CG_WINDOW_LIST_ON_SCREEN_NO_DESKTOP, 0) };
    if list.is_null() {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(list) };
    let mut candidates = Vec::new();
    for index in 0..count {
        let entry = unsafe { CFArrayGetValueAtIndex(list, index) } as *mut c_void;
        if entry.is_null() {
            continue;
        }
        let bounds = unsafe { CFDictionaryGetValue(entry, bounds_key.0) } as *mut c_void;
        if bounds.is_null() {
            continue;
        }
        let width = cf_dict_f64(bounds, &width_key).unwrap_or(0.0);
        let height = cf_dict_f64(bounds, &height_key).unwrap_or(0.0);
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let x = cf_dict_f64(bounds, &x_key).unwrap_or(0.0);
        let y = cf_dict_f64(bounds, &y_key).unwrap_or(0.0);
        let layer = cf_dict_i64(entry, &layer_key).unwrap_or(0) as i32;
        let alpha = cf_dict_f64(entry, &alpha_key).unwrap_or(1.0);
        let pid = cf_dict_i64(entry, &pid_key)
            .filter(|value| *value > 0)
            .map(|value| value as u32)
            .unwrap_or(0);
        let owner_name = cf_dict_string(entry, &owner_key).unwrap_or_default();
        candidates.push(OverlayWindowCandidate {
            pid,
            owner_name,
            layer,
            alpha,
            bounds: ScreenRect::new(x, y, width, height),
        });
    }
    unsafe { CFRelease(list.cast_const()) };
    candidates
}

fn frontmost_app_info() -> Option<FrontmostAppInfo> {
    let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let pid = application.processIdentifier();
    Some(FrontmostAppInfo {
        pid: if pid > 0 { pid as u32 } else { 0 },
        bundle_id: application.bundleIdentifier().map(|value| value.to_string()),
        name: application.localizedName().map(|value| value.to_string()),
    })
}

pub fn should_dismiss_on_blur(own_id: &str) -> bool {
    autoreleasepool(|_| {
        let own_pid = std::process::id();
        let frontmost = frontmost_app_info();
        let screens = active_display_rects();
        let windows = collect_on_screen_overlay_candidates();
        should_dismiss_on_macos_blur(own_pid, own_id, frontmost.as_ref(), &screens, &windows)
    })
}

static OUTSIDE_MONITOR_GEN: AtomicU64 = AtomicU64::new(0);

struct ActiveOutsideMonitor {
    mouse_token: Option<Retained<AnyObject>>,
    workspace_token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

thread_local! {
    static OUTSIDE_MONITOR: RefCell<Option<ActiveOutsideMonitor>> = const { RefCell::new(None) };
}

fn teardown_outside_monitor_on_main() {
    OUTSIDE_MONITOR.with(|slot| {
        if let Some(active) = slot.borrow_mut().take() {
            if let Some(token) = active.mouse_token {
                unsafe {
                    NSEvent::removeMonitor(&token);
                }
            }
            if let Some(observer) = active.workspace_token {
                let center = NSWorkspace::sharedWorkspace().notificationCenter();
                let raw_observer: &AnyObject =
                    unsafe { &*(Retained::as_ptr(&observer).cast::<AnyObject>()) };
                unsafe {
                    center.removeObserver(raw_observer);
                }
            }
        }
    });
}

pub fn stop_outside_dismiss_monitor() {
    OUTSIDE_MONITOR_GEN.fetch_add(1, Ordering::SeqCst);
    if MainThreadMarker::new().is_some() {
        teardown_outside_monitor_on_main();
    }
}

pub fn start_outside_dismiss_monitor(
    panel_window: *mut c_void,
    own_id: String,
    previous_app_id: Option<String>,
    on_dismiss: impl Fn() + Send + Sync + 'static,
) {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let generation = OUTSIDE_MONITOR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    teardown_outside_monitor_on_main();

    let window_addr = panel_window as usize;
    let own_pid = std::process::id();
    let initial_frontmost_pid = frontmost_application_pid();
    let own_id = Arc::new(own_id);
    let previous_app_id = Arc::new(previous_app_id);
    let on_dismiss: Arc<dyn Fn() + Send + Sync> = Arc::new(on_dismiss);
    let fired = Arc::new(AtomicBool::new(false));

    let mouse_own_id = Arc::clone(&own_id);
    let mouse_dismiss = Arc::clone(&on_dismiss);
    let mouse_fired = Arc::clone(&fired);
    let mouse_block = RcBlock::new(move |_event: NonNull<NSEvent>| {
        if OUTSIDE_MONITOR_GEN.load(Ordering::SeqCst) != generation {
            return;
        }
        if !should_dismiss_on_blur(&mouse_own_id) {
            return;
        }
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        if let Ok(window) = window_for_pointer(main_thread, window_addr as *mut c_void) {
            if !window.isVisible() {
                stop_outside_dismiss_monitor();
                return;
            }
            let pointer = NSEvent::mouseLocation();
            if rect_contains(window.frame(), pointer) {
                return;
            }
        }
        if !mouse_fired.swap(true, Ordering::SeqCst) {
            stop_outside_dismiss_monitor();
            mouse_dismiss();
        }
    });

    let mask =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let mouse_token = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &mouse_block);

    let ws_own_id = Arc::clone(&own_id);
    let ws_prev_id = Arc::clone(&previous_app_id);
    let ws_dismiss = Arc::clone(&on_dismiss);
    let ws_fired = Arc::clone(&fired);
    let workspace_block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
        if OUTSIDE_MONITOR_GEN.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(frontmost) = frontmost_app_info() else {
            return;
        };
        if frontmost.pid == own_pid
            || frontmost.bundle_id.as_deref() == Some(ws_own_id.as_str())
        {
            return;
        }
        // When a screenshot tool closes, macOS often auto-reactivates the app
        // that was active before capture. Ignore that automatic reactivation
        // here so the panel does not abruptly vanish right after capture; any
        // real click on that app is caught immediately by the mouse monitor.
        if initial_frontmost_pid == Some(frontmost.pid) {
            return;
        }
        if ws_prev_id
            .as_deref()
            .is_some_and(|prev| frontmost.bundle_id.as_deref() == Some(prev))
        {
            return;
        }
        if !should_dismiss_on_blur(&ws_own_id) {
            return;
        }
        if !ws_fired.swap(true, Ordering::SeqCst) {
            stop_outside_dismiss_monitor();
            ws_dismiss();
        }
    });

    let _ = thread;
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let main_queue = NSOperationQueue::mainQueue();
    let workspace_token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
            Some(&main_queue),
            &workspace_block,
        )
    };

    OUTSIDE_MONITOR.with(|slot| {
        *slot.borrow_mut() = Some(ActiveOutsideMonitor {
            mouse_token,
            workspace_token: Some(workspace_token),
        });
    });
}

pub fn default_search_scopes() -> Vec<PathBuf> {
    let mut scopes = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from("/System/Library/CoreServices/Applications"),
        PathBuf::from("/System/Library/CoreServices/Finder.app"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        scopes.push(PathBuf::from(home).join("Applications"));
    }
    scopes
}

/// Stops macOS from terminating the process while it looks idle.
///
/// A launcher hides its only window and then sits in the background waiting
/// for the global shortcut. With sudden termination enabled the system may
/// kill such a process silently — no crash report, no `ExitRequested`, just a
/// launcher that stops responding to its hotkey until it is started again.
pub fn disable_sudden_termination() {
    use objc2_foundation::NSProcessInfo;
    NSProcessInfo::processInfo().disableSuddenTermination();
}

fn is_app_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("app"))
        .unwrap_or(false)
        && path.is_dir()
}

fn is_preference_pane(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("prefPane"))
        .unwrap_or(false)
        && path.is_dir()
}

fn preference_pane_scopes() -> Vec<PathBuf> {
    let mut scopes = vec![
        PathBuf::from("/System/Library/PreferencePanes"),
        PathBuf::from("/Library/PreferencePanes"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        scopes.push(PathBuf::from(home).join("Library/PreferencePanes"));
    }
    scopes
}

fn info_dictionary(path: &Path) -> Option<plist::Dictionary> {
    let value = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    value.into_dictionary()
}

fn string_field(dictionary: &plist::Dictionary, key: &str) -> Option<String> {
    dictionary
        .get(key)
        .and_then(|value| value.as_string())
        .map(|value| value.to_string())
}

fn choose_lproj(directories: &[String], languages: &[String]) -> Option<String> {
    let mut available = std::collections::BTreeMap::new();
    for directory in directories {
        let Some(tag) = directory.strip_suffix(".lproj") else {
            continue;
        };
        available.insert(tag.replace('_', "-").to_ascii_lowercase(), directory);
    }
    for language in languages {
        let tag = language.replace('_', "-").to_ascii_lowercase();
        if let Some(directory) = available.get(&tag) {
            return Some((*directory).clone());
        }
        let parts: Vec<_> = tag.split('-').collect();
        let aliases: &[&str] = match parts.as_slice() {
            ["zh", "hans" | "cn" | "sg", ..] => &["zh-hans", "zh-cn"],
            ["zh", "hant", "hk", ..] | ["zh", "hk" | "mo", ..] => &["zh-hant", "zh-hk", "zh-tw"],
            ["zh", "hant" | "tw", ..] => &["zh-hant", "zh-tw", "zh-hk"],
            _ => &[],
        };
        for alias in aliases {
            if let Some(directory) = available.get(*alias) {
                return Some((*directory).clone());
            }
        }
        let mut parent = tag.as_str();
        while let Some((shorter, _)) = parent.rsplit_once('-') {
            if let Some(directory) = available.get(shorter) {
                return Some((*directory).clone());
            }
            parent = shorter;
        }
    }
    available
        .get("base")
        .or_else(|| available.get("en"))
        .cloned()
        .cloned()
}

const NAME_KEYS: [&str; 2] = ["CFBundleDisplayName", "CFBundleName"];

fn strings_names(path: &Path) -> Vec<String> {
    use objc2_foundation::{
        NSData, NSDictionary, NSPropertyListMutabilityOptions, NSPropertyListSerialization,
    };

    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    autoreleasepool(|_| {
        let data = NSData::with_bytes(&bytes);
        let Ok(value) = (unsafe {
            NSPropertyListSerialization::propertyListWithData_options_format_error(
                &data,
                NSPropertyListMutabilityOptions::empty(),
                std::ptr::null_mut(),
            )
        }) else {
            return Vec::new();
        };
        let Some(dictionary) = value.downcast_ref::<NSDictionary>() else {
            return Vec::new();
        };
        NAME_KEYS
            .into_iter()
            .filter_map(|key| {
                let value = dictionary.objectForKey(&NSString::from_str(key))?;
                Some(value.downcast_ref::<NSString>()?.to_string())
            })
            .collect()
    })
}

fn localized_names(path: &Path, languages: &[String]) -> Vec<String> {
    let resources = path.join("Contents/Resources");
    let mut directories: Vec<_> = std::fs::read_dir(&resources)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".lproj"))
        .collect();
    let table = plist::Value::from_file(resources.join("InfoPlist.loctable"))
        .ok()
        .and_then(plist::Value::into_dictionary);
    if let Some(table) = &table {
        directories.extend(
            table
                .keys()
                .filter(|tag| !tag.contains('/'))
                .map(|tag| format!("{tag}.lproj")),
        );
    }
    directories.sort();
    directories.dedup();
    while let Some(directory) = choose_lproj(&directories, languages) {
        let tag = directory.trim_end_matches(".lproj");
        let mut names = strings_names(&resources.join(&directory).join("InfoPlist.strings"));
        if let Some(dict) = table
            .as_ref()
            .and_then(|table| table.get(tag))
            .and_then(plist::Value::as_dictionary)
        {
            names.extend(NAME_KEYS.iter().filter_map(|key| string_field(dict, key)));
        }
        names = names
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        if !names.is_empty() {
            if tag
                .split(['-', '_'])
                .next()
                .is_some_and(|code| code.eq_ignore_ascii_case("en"))
            {
                return Vec::new();
            }
            return names;
        }
        directories.retain(|name| name != &directory);
    }
    Vec::new()
}

fn app_entry(path: &Path, languages: &[String], localized: Option<String>) -> Option<AppEntry> {
    let dictionary = info_dictionary(path);
    let fallback_title = path.file_stem()?.to_string_lossy().to_string();
    let display_name = dictionary
        .as_ref()
        .and_then(|value| string_field(value, "CFBundleDisplayName"))
        .or_else(|| {
            dictionary
                .as_ref()
                .and_then(|value| string_field(value, "CFBundleName"))
        });
    let title = localized
        .clone()
        .or_else(|| display_name.clone())
        .unwrap_or_else(|| fallback_title.clone());
    let mut keywords = Vec::new();
    for candidate in [localized, display_name, Some(fallback_title)]
        .into_iter()
        .flatten()
        .chain(localized_names(path, languages))
    {
        if candidate != title && !keywords.contains(&candidate) {
            keywords.push(candidate);
        }
    }
    Some(AppEntry {
        path: path.to_string_lossy().to_string(),
        bundle_id: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleIdentifier")),
        title,
        version: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleShortVersionString")),
        keywords,
    })
}

fn localized_display_name(path: &Path) -> Option<String> {
    let text = path.to_string_lossy().to_string();
    autoreleasepool(|_| {
        if let Some(name) = launch_services_name(&text) {
            return Some(name);
        }
        let bundle_name = NSBundle::bundleWithPath(&NSString::from_str(&text))
            .and_then(|bundle| bundle.localizedInfoDictionary())
            .and_then(|info| info.objectForKey(&NSString::from_str("CFBundleDisplayName")))
            .and_then(|value| {
                value
                    .downcast_ref::<NSString>()
                    .map(|value| value.to_string())
            });
        if let Some(name) = bundle_name {
            if !name.is_empty() {
                return Some(name);
            }
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&text));
        let mut value: Option<Retained<AnyObject>> = None;
        unsafe {
            url.getResourceValue_forKey_error(
                &mut value,
                &NSString::from_str("NSURLLocalizedNameKey"),
            )
        }
        .ok()?;
        let value = value?;
        let name = value.downcast_ref::<NSString>()?.to_string();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    })
}

fn launch_services_name(path: &str) -> Option<String> {
    let function = localized_name_fn()?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let mut out: *const core::ffi::c_void = std::ptr::null();
        let status = unsafe { function(Retained::as_ptr(&url) as *const _, 1, &mut out) };
        if status != 0 || out.is_null() {
            return None;
        }
        let name = unsafe {
            let object = &*(out as *const AnyObject);
            let text = object.downcast_ref::<NSString>()?.to_string();
            CFRelease(out);
            text
        };
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    })
}

fn collect_directory(
    directory: &Path,
    languages: &[String],
    depth: usize,
    entries: &mut Vec<AppEntry>,
    seen: &mut HashSet<PathBuf>,
) {
    let Ok(children) = std::fs::read_dir(directory) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        if is_app_bundle(&path) {
            if seen.insert(path.clone()) {
                if let Some(entry) = app_entry(&path, languages, localized_display_name(&path)) {
                    entries.push(entry);
                }
            }
            continue;
        }
        if depth < MAX_SCOPE_DEPTH && path.is_dir() && !path.is_symlink() {
            collect_directory(&path, languages, depth + 1, entries, seen);
        }
    }
}

pub fn scan_applications() -> Vec<AppEntry> {
    scan_applications_with_options(false)
}

pub fn scan_applications_with_options(include_system_settings: bool) -> Vec<AppEntry> {
    let languages: Vec<_> = objc2_foundation::NSLocale::preferredLanguages()
        .iter()
        .map(|language| language.to_string())
        .collect();
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for scope in default_search_scopes() {
        if is_app_bundle(&scope) {
            if seen.insert(scope.clone()) {
                if let Some(entry) = app_entry(&scope, &languages, localized_display_name(&scope)) {
                    entries.push(entry);
                }
            }
            continue;
        }
        collect_directory(&scope, &languages, 0, &mut entries, &mut seen);
    }
    if include_system_settings {
        for scope in preference_pane_scopes() {
            let Ok(children) = std::fs::read_dir(&scope) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if is_preference_pane(&path) && seen.insert(path.clone()) {
                    if let Some(entry) =
                        app_entry(&path, &languages, localized_display_name(&path))
                    {
                        entries.push(entry);
                    }
                }
            }
        }
    }
    entries
}

fn open_url(url: &NSURL, description: &str) -> Result<(), PlatformError> {
    let opened = autoreleasepool(|_| NSWorkspace::sharedWorkspace().openURL(url));
    if opened {
        Ok(())
    } else {
        Err(PlatformError::OpenFailed(description.to_string()))
    }
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        open_url(&url, path)
    })
}

pub fn open_target(target: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let string = NSString::from_str(target);
        let url = match NSURL::URLWithString(&string) {
            Some(url) if url.scheme().is_some() => url,
            _ => NSURL::fileURLWithPath(&string),
        };
        open_url(&url, target)
    })
}

pub fn frontmost_application() -> Option<FrontmostApp> {
    autoreleasepool(|_| {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let id = application.bundleIdentifier()?.to_string();
        let name = application
            .localizedName()
            .map(|value| value.to_string())
            .unwrap_or_default();
        Some(FrontmostApp { id, name })
    })
}

pub fn frontmost_application_pid() -> Option<u32> {
    autoreleasepool(|_| {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = application.processIdentifier();
        if pid > 0 {
            Some(pid as u32)
        } else {
            None
        }
    })
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let applications = NSWorkspace::sharedWorkspace().runningApplications();
        for application in applications.iter() {
            let matches = application
                .bundleIdentifier()
                .map(|value| value.to_string() == id)
                .unwrap_or(false);
            if matches {
                let activated = application
                    .activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
                return if activated {
                    Ok(())
                } else {
                    Err(PlatformError::LaunchFailed(id.to_string()))
                };
            }
        }
        Err(PlatformError::ApplicationNotRunning(id.to_string()))
    })
}

fn running_app_matches(
    application: &objc2_app_kit::NSRunningApplication,
    id: &str,
) -> bool {
    if application
        .bundleIdentifier()
        .map(|value| value.to_string() == id)
        .unwrap_or(false)
    {
        return true;
    }
    application
        .bundleURL()
        .and_then(|url| url.path())
        .map(|path| path.to_string() == id)
        .unwrap_or(false)
}

pub fn is_application_running(id: &str) -> bool {
    autoreleasepool(|_| {
        let applications = NSWorkspace::sharedWorkspace().runningApplications();
        applications
            .iter()
            .any(|application| running_app_matches(&application, id))
    })
}

pub fn hide_application(id: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let applications = NSWorkspace::sharedWorkspace().runningApplications();
        for application in applications.iter() {
            if running_app_matches(&application, id) {
                let hidden = application.hide();
                return if hidden {
                    Ok(())
                } else {
                    Err(PlatformError::OpenFailed(id.to_string()))
                };
            }
        }
        Err(PlatformError::ApplicationNotRunning(id.to_string()))
    })
}

pub fn quit_application(id: &str, force: bool) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let applications = NSWorkspace::sharedWorkspace().runningApplications();
        let mut matched = false;
        let mut succeeded = false;
        for application in applications.iter() {
            if running_app_matches(&application, id) {
                matched = true;
                let ok = if force {
                    application.forceTerminate()
                } else {
                    application.terminate()
                };
                if ok {
                    succeeded = true;
                }
            }
        }
        if !matched {
            return Err(PlatformError::ApplicationNotRunning(id.to_string()));
        }
        if succeeded {
            Ok(())
        } else {
            Err(PlatformError::OpenFailed(id.to_string()))
        }
    })
}

pub fn restart_application(id: &str, path: &str) -> Result<(), PlatformError> {
    if is_application_running(id) {
        quit_application(id, false)?;
        for _ in 0..20 {
            if !is_application_running(id) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    launch_application(path)
}

pub fn activate_self() -> Result<(), PlatformError> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| PlatformError::Unsupported("must run on the main thread".into()))?;
    autoreleasepool(|_| {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        Ok(())
    })
}


/// The edge length of a rendered icon in pixels.
///
/// The list shows the icons at 30 points. Rendering the full size image of
/// every application would use far more memory than the panel needs, so the
/// image is scaled down before it is encoded.
pub const ICON_SIZE: f64 = 64.0;

/// Renders the application icon as PNG bytes. The web view cannot load
/// `file://` URLs, so the caller turns this into a data URL.
pub fn application_icon(path: &str) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSImage};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};

    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let source = workspace.iconForFile(&NSString::from_str(path));
        // Draw the icon into a canvas of the size the list shows. Changing
        // the logical size of the image would leave the pixels at the
        // original resolution, which is far more than the panel needs.
        let size = NSSize::new(ICON_SIZE, ICON_SIZE);
        let canvas = NSImage::initWithSize(NSImage::alloc(), size);
        #[allow(deprecated)]
        {
            canvas.lockFocus();
            source.drawInRect_fromRect_operation_fraction(
                NSRect::new(NSPoint::new(0.0, 0.0), size),
                NSRect::new(NSPoint::new(0.0, 0.0), source.size()),
                NSCompositingOperation::SourceOver,
                1.0,
            );
            canvas.unlockFocus();
        }
        let tiff = canvas.TIFFRepresentation()?;
        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
        let properties = NSDictionary::new();
        let data = unsafe {
            bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
        }?;
        Some(data.to_vec())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_placement_recenters_same_screen_offsets_at_every_height() {
        use objc2_foundation::{NSRect, NSSize};

        for screen_origin in [NSPoint::new(0.0, 25.0), NSPoint::new(-1920.0, -900.0)] {
            let area = NSRect::new(screen_origin, NSSize::new(1920.0, 1055.0));
            for height in [112.0, 460.0, 480.0, 520.0] {
                let shifted = NSRect::new(
                    NSPoint::new(screen_origin.x + 250.0, screen_origin.y + 20.0),
                    NSSize::new(720.0, height),
                );
                let centered = panel_frame_for_show(area, shifted, None).unwrap();
                assert_eq!(centered.size, shifted.size);
                assert_eq!(centered.origin.x + 360.0, screen_origin.x + 960.0);
                assert_eq!(
                    centered.origin.y + height / 2.0,
                    screen_origin.y + 1055.0 / 2.0
                );
                assert_eq!(centered_panel_frame(area, centered).unwrap(), centered);
            }
        }
    }

    #[test]
    fn panel_placement_rejects_screens_smaller_than_panel() {
        use objc2_foundation::{NSRect, NSSize};

        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(720.0, 460.0));
        for size in [NSSize::new(700.0, 1080.0), NSSize::new(1920.0, 400.0)] {
            let area = NSRect::new(NSPoint::new(0.0, 0.0), size);
            assert!(centered_panel_frame(area, frame).is_err());
        }
    }

    #[test]
    fn panel_placement_restores_user_position_despite_automatic_moves_and_resizes() {
        use objc2_foundation::{NSRect, NSSize};

        let area = NSRect::new(NSPoint::new(-1920.0, 25.0), NSSize::new(1920.0, 1055.0));
        let saved_top_left = NSPoint::new(-1600.0, 800.0);
        for height in [112.0, 460.0, 480.0, 520.0, 460.0] {
            let shifted = NSRect::new(NSPoint::new(-1000.0, 25.0), NSSize::new(720.0, height));
            let restored = panel_frame_for_show(area, shifted, Some(saved_top_left)).unwrap();
            assert_eq!(restored.origin.x, -1600.0);
            assert_eq!(restored.origin.y + height, 800.0);
        }
    }

    #[test]
    fn panel_placement_clamps_user_position_without_losing_saved_anchor() {
        use objc2_foundation::{NSRect, NSSize};

        let area = NSRect::new(NSPoint::new(0.0, 25.0), NSSize::new(1920.0, 1055.0));
        let saved_top_left = NSPoint::new(1500.0, 200.0);
        let large = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(720.0, 520.0));
        let clamped = panel_frame_for_show(area, large, Some(saved_top_left)).unwrap();
        assert_eq!(clamped.origin, NSPoint::new(1200.0, 25.0));
        let small = NSRect::new(clamped.origin, NSSize::new(720.0, 112.0));
        let restored = panel_frame_for_show(area, small, Some(saved_top_left)).unwrap();
        assert_eq!(restored.origin, NSPoint::new(1200.0, 88.0));
    }

    fn fixture() -> PathBuf {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let root = tempfile::tempdir_in(target).unwrap().keep();
        let path = root.join("Notes.app");
        std::fs::create_dir_all(path.join("Contents")).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleName".into(), "Notes".into());
        plist::Value::Dictionary(info)
            .to_file_xml(path.join("Contents/Info.plist"))
            .unwrap();
        path
    }

    #[test]
    fn chooses_language_before_base_and_english() {
        let choices = ["en.lproj", "Base.lproj", "zh-Hans.lproj", "fr.lproj"].map(String::from);
        let preferences = ["zh-Hans-CN", "fr"].map(String::from);
        assert_eq!(
            choose_lproj(&choices, &preferences),
            Some(choices[2].clone())
        );
        assert_eq!(
            choose_lproj(&choices[3..], &preferences),
            Some(choices[3].clone())
        );
        assert_eq!(choose_lproj(&choices, &[]), Some(choices[1].clone()));
        assert_eq!(choose_lproj(&choices[..1], &[]), Some(choices[0].clone()));
        assert_eq!(choose_lproj(&choices[2..], &[]), None);
    }

    #[test]
    fn matches_chinese_regions_and_scripts() {
        let choices = ["zh_CN.lproj", "zh_TW.lproj", "zh_HK.lproj"].map(String::from);
        for (language, index) in [("zh-Hans-CN", 0), ("zh-Hant", 1), ("zh-Hant-HK", 2)] {
            assert_eq!(
                choose_lproj(&choices, &[language.into()]),
                Some(choices[index].clone())
            );
        }
    }

    #[test]
    fn adds_both_strings_names_without_changing_title() {
        let path = fixture();
        let directory = path.join("Contents/Resources/zh-Hans.lproj");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("InfoPlist.strings"),
            r#""CFBundleDisplayName" = "备忘录"; "CFBundleName" = "便签";"#,
        )
        .unwrap();
        let entry = app_entry(&path, &["zh-Hans-CN".into()], None).unwrap();
        assert_eq!(entry.title, "Notes");
        assert_eq!(entry.keywords, ["备忘录", "便签"]);
    }

    #[test]
    fn missing_resources_preserve_existing_keywords() {
        let entry = app_entry(&fixture(), &["zh".into()], Some("Original".into())).unwrap();
        assert_eq!(entry.title, "Original");
        assert_eq!(entry.keywords, ["Notes"]);
    }

    #[test]
    fn reads_compiled_localizations_once_per_name() {
        let path = fixture();
        let resources = path.join("Contents/Resources");
        std::fs::create_dir_all(resources.join("zh_CN.lproj")).unwrap();
        let mut names = plist::Dictionary::new();
        for key in NAME_KEYS {
            names.insert(key.into(), "备忘录".into());
        }
        let mut table = plist::Dictionary::new();
        table.insert("zh_CN".into(), names.into());
        plist::Value::Dictionary(table)
            .to_file_binary(resources.join("InfoPlist.loctable"))
            .unwrap();
        let entry = app_entry(&path, &["zh-Hans-CN".into()], None).unwrap();
        assert_eq!(entry.keywords, ["备忘录"]);
    }

    #[test]
    fn reads_localized_display_name() {
        let path = Path::new("/System/Applications/Notes.app");
        if !path.exists() {
            return;
        }
        let name = localized_display_name(path).expect("localized display name");
        assert!(!name.is_empty(), "localized name should not be empty");
    }

    #[test]
    fn recognises_builtin_screen_names() {
        assert!(looks_builtin("Built-in Retina Display"));
        assert!(looks_builtin("内建显示器"));
        assert!(looks_builtin("Liquid Retina XDR Display"));
        assert!(!looks_builtin("DELL U2720QM"));
        assert!(!looks_builtin("LG HDR 4K"));
    }

    #[test]
    fn renders_a_small_png_icon() {
        let path = "/System/Applications/Calculator.app";
        if !Path::new(path).exists() {
            return;
        }
        let bytes = application_icon(path).expect("icon bytes");
        assert!(bytes.len() > 100, "icon should not be empty");
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
        );
        // Width and height are the first two 32 bit big endian fields of the
        // IHDR chunk.
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        assert!(width <= 256 && height <= 256, "icon is {width}x{height}");
        println!("icon png: {width}x{height}, {} bytes", bytes.len());
    }

    #[test]
    fn restores_and_snapshots_panel_positions_round_trip() {
        let entries = vec![
            ([-1920.0, 0.0, 1920.0, 1080.0], [-1600.0, 800.0]),
            ([0.0, 25.0, 1440.0, 875.0], [120.0, 760.0]),
        ];
        restore_panel_positions(&entries);
        assert_eq!(snapshot_panel_positions(), entries);
        restore_panel_positions(&[([f64::NAN, 0.0, 1.0, 1.0], [0.0, 0.0])]);
        assert!(snapshot_panel_positions().is_empty());
    }
}
