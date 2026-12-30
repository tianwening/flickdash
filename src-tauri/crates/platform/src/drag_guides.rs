//! Screen-space dashed guide overlay shown while the launcher panel is dragged.
//!
//! Geometry calculations are pure Rust so they are unit-tested on every platform.
//! Rendering is delegated to a native transparent, click-through overlay window
//! behind the launcher panel on macOS; other platforms keep clean no-op stubs
//! until their native overlay is implemented.

/// Axis-aligned floating-point rectangle in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuideRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A single screen-local dashed guide segment shared by every platform renderer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuideSegment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub aligned: bool,
}

/// Computes the four full-span dashed guide segments in overlay-local coordinates:
/// left vertical, right vertical, top horizontal, and bottom horizontal.
pub fn guide_segments(layout: GuideLayout) -> [GuideSegment; 4] {
    let local_x = layout.center_box.x - layout.screen.x;
    let local_y = layout.center_box.y - layout.screen.y;
    let left_x = local_x.round() + 0.5;
    let right_x = (local_x + layout.center_box.width).round() - 0.5;
    let bottom_y = local_y.round() + 0.5;
    let top_y = (local_y + layout.center_box.height).round() - 0.5;

    [
        GuideSegment {
            x1: left_x,
            y1: 0.0,
            x2: left_x,
            y2: layout.screen.height,
            aligned: layout.aligned_x,
        },
        GuideSegment {
            x1: right_x,
            y1: 0.0,
            x2: right_x,
            y2: layout.screen.height,
            aligned: layout.aligned_x,
        },
        GuideSegment {
            x1: 0.0,
            y1: top_y,
            x2: layout.screen.width,
            y2: top_y,
            aligned: layout.aligned_y,
        },
        GuideSegment {
            x1: 0.0,
            y1: bottom_y,
            x2: layout.screen.width,
            y2: bottom_y,
            aligned: layout.aligned_y,
        },
    ]
}

/// Calculated position and alignment state for the dashed center guides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuideLayout {
    /// Full screen frame covered by the transparent overlay.
    pub screen: GuideRect,
    /// Target centered rectangle of the launcher panel (in screen coordinates).
    pub center_box: GuideRect,
    /// True when the panel's horizontal position matches the center box.
    pub aligned_x: bool,
    /// True when the panel's vertical position matches the center box.
    pub aligned_y: bool,
}

/// Minimum pointer/window movement (points) before showing guides so a plain
/// click on the panel background does not flash the overlay.
pub const DRAG_SHOW_THRESHOLD_PT: f64 = 1.5;

/// Tolerance (points) for highlighting the dashed guides when the panel lands
/// on the exact center coordinates.
pub const ALIGN_TOLERANCE_PT: f64 = 2.5;

/// Gentle snap distance (points) applied on mouse release so the panel settles
/// onto the center guide when dropped nearby without feeling sticky while dragging.
pub const SNAP_TOLERANCE_PT: f64 = 12.0;

/// Returns the snapped panel origin when either axis is within `threshold` of
/// `layout.center_box`, or `None` if neither axis should snap.
pub fn snap_origin_to_center(
    layout: GuideLayout,
    panel_frame: GuideRect,
    threshold: f64,
) -> Option<(f64, f64)> {
    if threshold <= 0.0 {
        return None;
    }
    let dx = (panel_frame.x - layout.center_box.x).abs();
    let dy = (panel_frame.y - layout.center_box.y).abs();
    let snap_x = dx > 0.0 && dx <= threshold;
    let snap_y = dy > 0.0 && dy <= threshold;
    if !snap_x && !snap_y {
        return None;
    }
    Some((
        if snap_x {
            layout.center_box.x
        } else {
            panel_frame.x
        },
        if snap_y {
            layout.center_box.y
        } else {
            panel_frame.y
        },
    ))
}

/// Returns whether the panel has moved far enough from the drag start origin to
/// be treated as an actual drag rather than a click.
#[inline]
pub fn has_moved_enough(start_x: f64, start_y: f64, current_x: f64, current_y: f64) -> bool {
    let dx = (current_x - start_x).abs();
    let dy = (current_y - start_y).abs();
    dx >= DRAG_SHOW_THRESHOLD_PT || dy >= DRAG_SHOW_THRESHOLD_PT
}

/// Computes the centered target box inside `visible_area` and reports whether
/// `panel_frame` is currently aligned with it horizontally and/or vertically.
pub fn compute_guide_layout(
    screen: GuideRect,
    visible_area: GuideRect,
    panel_frame: GuideRect,
) -> GuideLayout {
    let center_x = visible_area.x + (visible_area.width - panel_frame.width) / 2.0;
    let center_y = visible_area.y + (visible_area.height - panel_frame.height) / 2.0;
    let center_box = GuideRect {
        x: center_x,
        y: center_y,
        width: panel_frame.width,
        height: panel_frame.height,
    };
    let aligned_x = (panel_frame.x - center_x).abs() <= ALIGN_TOLERANCE_PT;
    let aligned_y = (panel_frame.y - center_y).abs() <= ALIGN_TOLERANCE_PT;
    GuideLayout {
        screen,
        center_box,
        aligned_x,
        aligned_y,
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use objc2::rc::Retained;
    use objc2::{define_class, msg_send, DeclaredClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSBackingStoreType, NSBezierPath, NSColor, NSScreen, NSView, NSWindow,
        NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::guide_segments;
    use super::{compute_guide_layout, has_moved_enough, GuideLayout, GuideRect};

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    }

    // CombinedSessionState (0), Left mouse button (0).
    fn left_mouse_button_down() -> bool {
        unsafe { CGEventSourceButtonState(0, 0) }
    }

    static WATCH_GEN: AtomicU64 = AtomicU64::new(0);

    struct GuideViewIvars {
        layout: RefCell<Option<GuideLayout>>,
    }

    define_class!(
        #[unsafe(super(NSView))]
        #[name = "FlickdashDragGuideView"]
        #[ivars = GuideViewIvars]
        struct DragGuideView;

        impl DragGuideView {
            #[unsafe(method(drawRect:))]
            fn draw_rect(&self, _dirty: NSRect) {
                let bounds = self.bounds();
                if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
                    return;
                }
                let Some(layout) = *self.ivars().layout.borrow() else {
                    return;
                };

                let draw_dashed = |p1: NSPoint, p2: NSPoint, aligned: bool| {
                    // Dark backing dash so guides stay crisp on pure white/light backgrounds.
                    let backing = NSBezierPath::bezierPath();
                    backing.moveToPoint(p1);
                    backing.lineToPoint(p2);
                    backing.setLineWidth(if aligned { 2.5 } else { 2.0 });
                    let backing_pattern: [f64; 2] = [6.0, 5.0];
                    unsafe {
                        backing.setLineDash_count_phase(backing_pattern.as_ptr(), 2, 0.0);
                    }
                    if aligned {
                        NSColor::colorWithSRGBRed_green_blue_alpha(0.31, 0.27, 0.90, 0.90)
                            .setStroke();
                    } else {
                        NSColor::colorWithCalibratedWhite_alpha(0.0, 0.42).setStroke();
                    }
                    backing.stroke();

                    // Foreground crisp light dashed stroke (brighter when aligned to center).
                    let path = NSBezierPath::bezierPath();
                    path.moveToPoint(p1);
                    path.lineToPoint(p2);
                    path.setLineWidth(if aligned { 1.25 } else { 1.0 });
                    let pattern: [f64; 2] = [6.0, 5.0];
                    unsafe {
                        path.setLineDash_count_phase(pattern.as_ptr(), 2, 0.0);
                    }
                    let stroke_alpha = if aligned { 0.95 } else { 0.72 };
                    NSColor::colorWithCalibratedWhite_alpha(1.0, stroke_alpha).setStroke();
                    path.stroke();
                };

                for seg in guide_segments(layout) {
                    draw_dashed(
                        NSPoint::new(seg.x1, seg.y1),
                        NSPoint::new(seg.x2, seg.y2),
                        seg.aligned,
                    );
                }
            }
        }
    );

    impl DragGuideView {
        fn new(thread: MainThreadMarker, frame: NSRect) -> Retained<Self> {
            let view = Self::alloc(thread).set_ivars(GuideViewIvars {
                layout: RefCell::new(None),
            });
            unsafe { msg_send![super(view), initWithFrame: frame] }
        }

        fn update_layout(&self, layout: GuideLayout) {
            *self.ivars().layout.borrow_mut() = Some(layout);
            self.setNeedsDisplay(true);
        }
    }

    struct OverlayState {
        armed: bool,
        visible: bool,
        start_origin: Option<(f64, f64)>,
        launcher_ptr: usize,
        layout: Option<GuideLayout>,
        window: Option<Retained<NSWindow>>,
        view: Option<Retained<DragGuideView>>,
    }

    thread_local! {
        static STATE: RefCell<OverlayState> = const {
            RefCell::new(OverlayState {
                armed: false,
                visible: false,
                start_origin: None,
                launcher_ptr: 0,
                layout: None,
                window: None,
                view: None,
            })
        };
    }

    fn rect_from_ns(rect: NSRect) -> GuideRect {
        GuideRect {
            x: rect.origin.x,
            y: rect.origin.y,
            width: rect.size.width,
            height: rect.size.height,
        }
    }

    fn screen_containing(thread: MainThreadMarker, point: NSPoint) -> Option<Retained<NSScreen>> {
        let screens = NSScreen::screens(thread);
        screens
            .iter()
            .find(|screen| {
                let frame = screen.frame();
                point.x >= frame.origin.x
                    && point.x < frame.origin.x + frame.size.width
                    && point.y >= frame.origin.y
                    && point.y < frame.origin.y + frame.size.height
            })
            .or_else(|| screens.firstObject())
    }

    fn ns_window_for_pointer(
        thread: MainThreadMarker,
        pointer: *mut core::ffi::c_void,
    ) -> Option<Retained<NSWindow>> {
        objc2_app_kit::NSApplication::sharedApplication(thread)
            .windows()
            .iter()
            .find(|candidate| Retained::as_ptr(candidate).cast::<core::ffi::c_void>() == pointer)
    }

    fn ensure_overlay(
        thread: MainThreadMarker,
        frame: NSRect,
    ) -> (Retained<NSWindow>, Retained<DragGuideView>) {
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            if let (Some(window), Some(view)) = (state.window.clone(), state.view.clone()) {
                window.setFrame_display(frame, false);
                view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
                return (window, view);
            }

            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(thread),
                    frame,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setHasShadow(false);
            window.setIgnoresMouseEvents(true);
            unsafe {
                window.setReleasedWhenClosed(false);
            }
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );

            let view = DragGuideView::new(
                thread,
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(frame.size.width, frame.size.height),
                ),
            );
            window.setContentView(Some(&view));

            state.window = Some(window.clone());
            state.view = Some(view.clone());
            (window, view)
        })
    }

    pub fn begin<F>(pointer: *mut core::ffi::c_void, on_release: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let Some(thread) = MainThreadMarker::new() else {
            return;
        };
        let Some(launcher) = ns_window_for_pointer(thread, pointer) else {
            return;
        };
        let origin = launcher.frame().origin;
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            state.armed = true;
            state.visible = false;
            state.start_origin = Some((origin.x, origin.y));
            state.launcher_ptr = pointer as usize;
            state.layout = None;
        });

        // `performWindowDragWithEvent:` / `start_dragging()` returns before the
        // user releases the mouse button on macOS, so poll the button state on a
        // short-lived thread only while a drag session is active.
        let gen = WATCH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            // Small grace window so a fast event handoff does not cancel before drag starts.
            std::thread::sleep(Duration::from_millis(60));
            while WATCH_GEN.load(Ordering::SeqCst) == gen {
                if !left_mouse_button_down() {
                    let _ = WATCH_GEN.compare_exchange(
                        gen,
                        gen.wrapping_add(1),
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                    on_release();
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
    }

    pub fn update(pointer: *mut core::ffi::c_void) {
        let should_proceed = STATE.with(|cell| {
            let state = cell.borrow();
            state.armed
        });
        if !should_proceed {
            return;
        }
        let Some(thread) = MainThreadMarker::new() else {
            return;
        };
        let Some(launcher) = ns_window_for_pointer(thread, pointer) else {
            return;
        };
        let panel_frame = launcher.frame();
        let was_visible = STATE.with(|cell| {
            let state = cell.borrow();
            if state.visible {
                return true;
            }
            match state.start_origin {
                Some((start_x, start_y)) => {
                    has_moved_enough(start_x, start_y, panel_frame.origin.x, panel_frame.origin.y)
                }
                None => false,
            }
        });
        if !was_visible {
            return;
        }
        crate::macos::remember_panel_position(pointer);
        let center = NSPoint::new(
            panel_frame.origin.x + panel_frame.size.width / 2.0,
            panel_frame.origin.y + panel_frame.size.height / 2.0,
        );
        let Some(screen) = screen_containing(thread, center) else {
            return;
        };
        let screen_ns = screen.frame();
        let visible_ns = screen.visibleFrame();
        let layout = compute_guide_layout(
            rect_from_ns(screen_ns),
            rect_from_ns(visible_ns),
            rect_from_ns(panel_frame),
        );

        let (overlay, view) = ensure_overlay(thread, screen_ns);
        overlay.setLevel(launcher.level());
        view.update_layout(layout);
        overlay.orderWindow_relativeTo(NSWindowOrderingMode::Below, launcher.windowNumber());
        view.displayIfNeeded();

        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            state.visible = true;
            state.launcher_ptr = pointer as usize;
            state.layout = Some(layout);
        });
    }

    pub fn end() {
        WATCH_GEN.fetch_add(1, Ordering::SeqCst);
        let snap_info = STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            let info = if state.visible && state.launcher_ptr != 0 {
                state.layout.map(|layout| (state.launcher_ptr, layout))
            } else {
                None
            };
            state.armed = false;
            state.visible = false;
            state.start_origin = None;
            state.launcher_ptr = 0;
            state.layout = None;
            if let Some(window) = state.window.as_ref() {
                window.orderOut(None);
            }
            info
        });
        if let Some((launcher_ptr, layout)) = snap_info {
            if let Some(thread) = MainThreadMarker::new() {
                let pointer = launcher_ptr as *mut core::ffi::c_void;
                if let Some(launcher) = ns_window_for_pointer(thread, pointer) {
                    let panel = rect_from_ns(launcher.frame());
                    if let Some((nx, ny)) =
                        super::snap_origin_to_center(layout, panel, super::SNAP_TOLERANCE_PT)
                    {
                        launcher.setFrameOrigin(NSPoint::new(nx, ny));
                        crate::macos::remember_panel_position(pointer);
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::Duration;

    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
        GetMonitorInfoW, LineTo, MonitorFromWindow, MoveToEx, SelectObject, SetBkMode,
        InvalidateRect, UpdateWindow, HBRUSH, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        PAINTSTRUCT, PS_DASH, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetWindowRect, RegisterClassW, SetLayeredWindowAttributes,
        SetWindowPos, ShowWindow, LWA_COLORKEY, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    use super::{
        compute_guide_layout, guide_segments, has_moved_enough, snap_origin_to_center,
        GuideLayout, GuideRect, SNAP_TOLERANCE_PT,
    };

    const COLOR_KEY: u32 = 0x00FF_00FF;
    const COLOR_ALIGNED: u32 = 0x00FF_840A; // BGR for #0A84FF
    const COLOR_IDLE: u32 = 0x0093_8E8E; // BGR for #8E8E93

    static GENERATION: AtomicU64 = AtomicU64::new(0);
    static CLASS_REGISTERED: std::sync::Once = std::sync::Once::new();

    struct OverlayState {
        hwnd: HWND,
        launcher: HWND,
        active: bool,
        shown: bool,
        start_x: f64,
        start_y: f64,
        layout: Option<GuideLayout>,
    }

    thread_local! {
        static STATE: RefCell<OverlayState> = const {
            RefCell::new(OverlayState {
                hwnd: HWND(std::ptr::null_mut()),
                launcher: HWND(std::ptr::null_mut()),
                active: false,
                shown: false,
                start_x: 0.0,
                start_y: 0.0,
                layout: None,
            })
        };
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_invalid() {
                let key_brush = CreateSolidBrush(COLORREF(COLOR_KEY));
                FillRect(hdc, &ps.rcPaint, key_brush);
                let _ = DeleteObject(key_brush.into());

                let layout = STATE.with(|cell| cell.borrow().layout);
                if let Some(layout) = layout {
                    let _ = SetBkMode(hdc, TRANSPARENT);
                    let segments = guide_segments(layout);
                    let pen_aligned = CreatePen(PS_DASH, 1, COLORREF(COLOR_ALIGNED));
                    let pen_idle = CreatePen(PS_DASH, 1, COLORREF(COLOR_IDLE));
                    let old_pen = SelectObject(hdc, pen_idle.into());
                    for seg in segments {
                        let pen = if seg.aligned { pen_aligned } else { pen_idle };
                        SelectObject(hdc, pen.into());
                        let _ = MoveToEx(hdc, seg.x1.round() as i32, seg.y1.round() as i32, None);
                        let _ = LineTo(hdc, seg.x2.round() as i32, seg.y2.round() as i32);
                    }
                    SelectObject(hdc, old_pen);
                    let _ = DeleteObject(pen_aligned.into());
                    let _ = DeleteObject(pen_idle.into());
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe fn ensure_overlay() -> HWND {
        let existing = STATE.with(|cell| cell.borrow().hwnd);
        if !existing.is_invalid() {
            return existing;
        }
        let hmodule = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("FlickdashDragGuides");
        CLASS_REGISTERED.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hmodule.into(),
                lpszClassName: class_name,
                hbrBackground: HBRUSH(std::ptr::null_mut()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("FlickdashDragGuides"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hmodule.into()),
            None,
        )
        .unwrap_or_default();
        if !hwnd.is_invalid() {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(COLOR_KEY), 255, LWA_COLORKEY);
        }
        STATE.with(|cell| cell.borrow_mut().hwnd = hwnd);
        hwnd
    }

    fn rect_to_guide(rect: RECT) -> GuideRect {
        GuideRect {
            x: rect.left as f64,
            y: rect.top as f64,
            width: (rect.right - rect.left) as f64,
            height: (rect.bottom - rect.top) as f64,
        }
    }

    pub fn begin<F>(pointer: *mut core::ffi::c_void, on_release: F)
    where
        F: FnOnce() + Send + 'static,
    {
        if pointer.is_null() {
            return;
        }
        let launcher = HWND(pointer);
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(launcher, &mut rect) }.is_err() {
            return;
        }
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            state.launcher = launcher;
            state.active = true;
            state.shown = false;
            state.start_x = rect.left as f64;
            state.start_y = rect.top as f64;
            state.layout = None;
        });
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(16));
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
            if !down {
                if GENERATION.load(Ordering::SeqCst) == generation {
                    on_release();
                }
                return;
            }
        });
    }

    pub fn update(pointer: *mut core::ffi::c_void) {
        if pointer.is_null() {
            return;
        }
        let (active, start_x, start_y, prev_layout) = STATE.with(|cell| {
            let state = cell.borrow();
            (state.active, state.start_x, state.start_y, state.layout)
        });
        if !active {
            return;
        }
        let launcher = HWND(pointer);
        let mut panel_rect = RECT::default();
        if unsafe { GetWindowRect(launcher, &mut panel_rect) }.is_err() {
            return;
        }
        if !has_moved_enough(start_x, start_y, panel_rect.left as f64, panel_rect.top as f64) {
            return;
        }
        let monitor = unsafe { MonitorFromWindow(launcher, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return;
        }
        let screen = rect_to_guide(info.rcMonitor);
        let visible = rect_to_guide(info.rcWork);
        let panel = rect_to_guide(panel_rect);
        let layout = compute_guide_layout(screen, visible, panel);
        if prev_layout == Some(layout) {
            return;
        }
        let overlay = unsafe { ensure_overlay() };
        if overlay.is_invalid() {
            return;
        }
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            state.launcher = launcher;
            state.layout = Some(layout);
            state.shown = true;
        });
        unsafe {
            let _ = SetWindowPos(
                overlay,
                Some(launcher),
                screen.x.round() as i32,
                screen.y.round() as i32,
                screen.width.round() as i32,
                screen.height.round() as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(Some(overlay), None, false);
            let _ = UpdateWindow(overlay);
        }
    }

    pub fn end() {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        let snap_info = STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            let info = if state.shown && !state.launcher.is_invalid() {
                state.layout.map(|layout| (state.launcher, layout))
            } else {
                None
            };
            state.active = false;
            state.layout = None;
            state.launcher = HWND(std::ptr::null_mut());
            if state.shown && !state.hwnd.is_invalid() {
                state.shown = false;
                unsafe {
                    let _ = ShowWindow(state.hwnd, SW_HIDE);
                }
            }
            info
        });
        if let Some((launcher, layout)) = snap_info {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(launcher, &mut rect) }.is_ok() {
                let dpi = unsafe { GetDpiForWindow(launcher) };
                let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
                let panel = rect_to_guide(rect);
                if let Some((nx, ny)) =
                    snap_origin_to_center(layout, panel, SNAP_TOLERANCE_PT * scale)
                {
                    unsafe {
                        let _ = SetWindowPos(
                            launcher,
                            None,
                            nx.round() as i32,
                            ny.round() as i32,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    pub fn begin<F>(_pointer: *mut core::ffi::c_void, _on_release: F)
    where
        F: FnOnce() + Send + 'static,
    {
    }
    pub fn update(_pointer: *mut core::ffi::c_void) {}
    pub fn end() {}
}

/// Arms drag guide tracking for the launcher window without flashing on a plain click.
/// `on_release` is invoked from a short-lived watcher thread once the left mouse
/// button is released so the caller can dispatch `drag_guides_end` on the main thread.
pub fn drag_guides_begin<F>(pointer: *mut core::ffi::c_void, on_release: F)
where
    F: FnOnce() + Send + 'static,
{
    imp::begin(pointer, on_release);
}

/// Updates the guide overlay position and center-alignment highlight during a drag.
pub fn drag_guides_update(pointer: *mut core::ffi::c_void) {
    imp::update(pointer);
}

/// Disarms tracking and hides the guide overlay immediately.
pub fn drag_guides_end() {
    imp::end();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_centered_box_and_alignment_flags() {
        let screen = GuideRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let visible = GuideRect {
            x: 0.0,
            y: 50.0,
            width: 1440.0,
            height: 825.0,
        };
        let panel = GuideRect {
            x: 360.0,
            y: 232.5,
            width: 720.0,
            height: 460.0,
        };
        let layout = compute_guide_layout(screen, visible, panel);
        assert_eq!(layout.center_box.x, 360.0);
        assert_eq!(layout.center_box.y, 232.5);
        assert!(layout.aligned_x);
        assert!(layout.aligned_y);
    }

    #[test]
    fn highlights_only_aligned_axis_when_offset() {
        let screen = GuideRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let panel = GuideRect {
            x: 361.0,
            y: 120.0,
            width: 720.0,
            height: 460.0,
        };
        let layout = compute_guide_layout(screen, screen, panel);
        assert!(layout.aligned_x);
        assert!(!layout.aligned_y);
    }

    #[test]
    fn movement_threshold_ignores_plain_clicks() {
        assert!(!has_moved_enough(100.0, 200.0, 100.0, 200.0));
        assert!(!has_moved_enough(100.0, 200.0, 101.0, 200.5));
        assert!(has_moved_enough(100.0, 200.0, 102.0, 200.0));
        assert!(has_moved_enough(100.0, 200.0, 100.0, 198.0));
    }

    #[test]
    fn guide_segments_snap_to_half_pixels_with_screen_offset() {
        let screen = GuideRect {
            x: 1440.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let panel = GuideRect {
            x: 2040.0,
            y: 310.0,
            width: 720.0,
            height: 460.0,
        };
        let layout = compute_guide_layout(screen, screen, panel);
        let segments = guide_segments(layout);

        assert_eq!(segments[0].x1, 600.5);
        assert_eq!(segments[0].y2, 1080.0);
        assert_eq!(segments[1].x1, 1319.5);
        assert_eq!(segments[2].y1, 769.5);
        assert_eq!(segments[2].x2, 1920.0);
        assert_eq!(segments[3].y1, 310.5);
        assert!(segments.iter().all(|seg| seg.aligned));
    }

    #[test]
    fn snap_origin_to_center_is_gentle_and_axis_independent() {
        let screen = GuideRect {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let center_panel = GuideRect {
            x: 360.0,
            y: 220.0,
            width: 720.0,
            height: 460.0,
        };
        let layout = compute_guide_layout(screen, screen, center_panel);

        let near_both = GuideRect {
            x: 369.0,
            y: 211.0,
            ..center_panel
        };
        assert_eq!(
            snap_origin_to_center(layout, near_both, SNAP_TOLERANCE_PT),
            Some((360.0, 220.0))
        );

        let near_x_only = GuideRect {
            x: 352.0,
            y: 150.0,
            ..center_panel
        };
        assert_eq!(
            snap_origin_to_center(layout, near_x_only, SNAP_TOLERANCE_PT),
            Some((360.0, 150.0))
        );

        let far = GuideRect {
            x: 390.0,
            y: 260.0,
            ..center_panel
        };
        assert_eq!(snap_origin_to_center(layout, far, SNAP_TOLERANCE_PT), None);
    }
}
