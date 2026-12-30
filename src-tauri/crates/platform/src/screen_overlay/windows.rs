//! Win32 implementation of the reusable screen overlay.
//!
//! A full-virtual-screen layered shield receives pointer and keyboard input.
//! A separate colour-keyed card draws the retained scene and ignores the
//! mouse, so every click is consumed by the shield exactly once.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, GetStockObject, InvalidateRect, MonitorFromPoint, RoundRect, SelectObject,
    SetBkMode, SetStretchBltMode, SetTextColor, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, COLORONCOLOR, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, FW_MEDIUM,
    FW_NORMAL, FW_SEMIBOLD, MONITORINFO, MONITOR_DEFAULTTONEAREST, NULL_PEN, PAINTSTRUCT, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::Ime::ImmDisableIME;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_1, VK_2, VK_3, VK_A, VK_C, VK_CONTROL, VK_D,
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_S, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP, VK_W,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateCursor, CreateWindowExW, DefWindowProcW, DestroyCursor,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetCursor, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, HCURSOR, HWND_TOPMOST,
    IDC_ARROW, IDC_CROSS, LWA_ALPHA, LWA_COLORKEY, MSG, SM_CXCURSOR, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_SHOW, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WM_ACTIVATE, WM_APP, WM_DESTROY,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::{
    FontWeight, Modifiers, OverlayEvent, PhysicalKey, PointerButton, Rect, Rgb, Scene, SceneItem,
    TextAlignment,
};
use crate::screen_capture::ScreenError;

const WM_UPDATE: u32 = WM_APP + 1;
const WM_HIDE: u32 = WM_APP + 2;
const KEY_COLOR: COLORREF = COLORREF(0x00FF_00FF);

struct Shared {
    scene: Mutex<Option<Scene>>,
    sender: Mutex<Option<Sender<OverlayEvent>>>,
    shield: AtomicIsize,
    card: AtomicIsize,
    previous: AtomicIsize,
}

struct OwnedCursor(HCURSOR);

impl Drop for OwnedCursor {
    fn drop(&mut self) {
        let _ = unsafe { DestroyCursor(self.0) };
    }
}

fn crosshair_masks(size: i32) -> (Vec<u8>, Vec<u8>) {
    let width = size.max(1) as usize;
    let stride = width.div_ceil(16) * 2;
    let mut and = vec![0xFF; stride * width];
    let mut xor = vec![0_u8; stride * width];
    let scale = width as f32 / 32.0;
    let center = width as f32 / 2.0;
    let gap = 4.5 * scale;
    let extent = 13.5 * scale;
    let dark_radius = 1.6 * scale;
    let light_radius = 0.55 * scale;
    let dark_squared = dark_radius * dark_radius;
    let light_squared = light_radius * light_radius;
    for y in 0..width {
        for x in 0..width {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let horizontal = dx.abs().clamp(gap, extent) - dx.abs();
            let vertical = dy.abs().clamp(gap, extent) - dy.abs();
            let distance_squared =
                (horizontal * horizontal + dy * dy).min(dx * dx + vertical * vertical);
            if distance_squared <= dark_squared {
                let index = y * stride + x / 8;
                let bit = 0x80_u8 >> (x % 8);
                and[index] &= !bit;
                if distance_squared <= light_squared {
                    xor[index] |= bit;
                }
            }
        }
    }
    (and, xor)
}

fn create_crosshair_cursor() -> Option<OwnedCursor> {
    let reported = unsafe { GetSystemMetrics(SM_CXCURSOR) };
    let preferred = if reported >= 32 { reported.min(96) } else { 32 };
    for size in [preferred, 32] {
        let (and, xor) = crosshair_masks(size);
        let hotspot = size / 2;
        if let Ok(cursor) = unsafe {
            CreateCursor(
                None,
                hotspot,
                hotspot,
                size,
                size,
                and.as_ptr().cast(),
                xor.as_ptr().cast(),
            )
        } {
            return Some(OwnedCursor(cursor));
        }
    }
    None
}

fn shared() -> &'static Arc<Shared> {
    static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
    SHARED.get_or_init(|| {
        Arc::new(Shared {
            scene: Mutex::new(None),
            sender: Mutex::new(None),
            shield: AtomicIsize::new(0),
            card: AtomicIsize::new(0),
            previous: AtomicIsize::new(0),
        })
    })
}

fn handle(value: &AtomicIsize) -> HWND {
    HWND(value.load(Ordering::SeqCst) as *mut c_void)
}

fn send(event: OverlayEvent) {
    if let Ok(slot) = shared().sender.lock() {
        if let Some(sender) = slot.as_ref() {
            let _ = sender.send(event);
        }
    }
}

pub fn prepare_helper() -> Result<(), ScreenError> {
    crate::screen_capture::ensure_dpi_awareness();
    Ok(())
}

pub fn run_helper_loop() {}

pub fn finish_helper() {}

pub fn allow_helper_foreground(process_id: u32) {
    let _ = unsafe { AllowSetForegroundWindow(process_id) };
}

pub struct Overlay {
    _shared: Arc<Shared>,
}

impl Overlay {
    pub fn show(sender: Sender<OverlayEvent>) -> Result<Self, ScreenError> {
        crate::screen_capture::ensure_dpi_awareness();
        if let Ok(mut slot) = shared().sender.lock() {
            *slot = Some(sender);
        }
        std::thread::spawn(overlay_thread);
        for _ in 0..300 {
            if shared().shield.load(Ordering::SeqCst) != 0
                && shared().card.load(Ordering::SeqCst) != 0
            {
                return Ok(Self {
                    _shared: Arc::clone(shared()),
                });
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Err(ScreenError::CaptureFailed)
    }

    pub fn update(&self, scene: Scene) {
        if let Ok(mut slot) = shared().scene.lock() {
            *slot = Some(scene);
        }
        let card = handle(&shared().card);
        if !card.0.is_null() {
            unsafe {
                position_card(card, true);
                let _ = PostMessageW(Some(card), WM_UPDATE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn hide(&self) {
        let shield = handle(&shared().shield);
        if !shield.0.is_null() {
            unsafe {
                let _ = SendMessageW(shield, WM_HIDE, Some(WPARAM(0)), Some(LPARAM(0)));
            }
        }
    }

    pub fn poll(&self) {}

    pub fn clear(&self) {
        if let Ok(mut slot) = shared().scene.lock() {
            *slot = None;
        }
        let card = handle(&shared().card);
        if !card.0.is_null() {
            unsafe {
                let _ = ShowWindow(card, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            }
        }
    }
}

fn overlay_thread() {
    unsafe {
        let _ = ImmDisableIME(GetCurrentThreadId());
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let shield_class = w!("FlickdashScreenShield");
        let card_class = w!("FlickdashScreenCard");
        let custom_cursor = create_crosshair_cursor();
        let crosshair = custom_cursor
            .as_ref()
            .map(|cursor| cursor.0)
            .or_else(|| LoadCursorW(None, IDC_CROSS).ok())
            .unwrap_or_default();
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: HINSTANCE(instance.0),
            hCursor: crosshair,
            lpszClassName: shield_class,
            ..WNDCLASSW::default()
        };
        RegisterClassW(&class);
        let card_class_info = WNDCLASSW {
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: card_class,
            ..class
        };
        RegisterClassW(&card_class_info);

        shared()
            .previous
            .store(GetForegroundWindow().0 as isize, Ordering::SeqCst);
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        let Ok(shield) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            shield_class,
            w!("Flickdash screen input"),
            WS_POPUP,
            left,
            top,
            width,
            height,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ) else {
            return;
        };
        shared().shield.store(shield.0 as isize, Ordering::SeqCst);
        let _ = SetWindowDisplayAffinity(shield, WDA_EXCLUDEFROMCAPTURE);
        let _ = SetLayeredWindowAttributes(shield, COLORREF(0), 1, LWA_ALPHA);
        let _ = ShowWindow(shield, SW_SHOW);
        if !crosshair.0.is_null() {
            SetCursor(Some(crosshair));
        }
        let _ = SetForegroundWindow(shield);

        let Ok(card) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            card_class,
            w!("Flickdash screen card"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ) else {
            let _ = DestroyWindow(shield);
            return;
        };
        shared().card.store(card.0 as isize, Ordering::SeqCst);
        let _ = SetWindowDisplayAffinity(card, WDA_EXCLUDEFROMCAPTURE);
        let _ = SetLayeredWindowAttributes(card, KEY_COLOR, 0, LWA_COLORKEY);
        let _ = ShowWindow(card, SW_SHOWNOACTIVATE);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn modifiers() -> Modifiers {
    let down = |key: i32| unsafe { GetKeyState(key) } < 0;
    Modifiers {
        shift: down(VK_SHIFT.0 as i32),
        control: down(VK_CONTROL.0 as i32),
        alt: down(VK_MENU.0 as i32),
        command: down(VK_LWIN.0 as i32) || down(VK_RWIN.0 as i32),
    }
}

fn physical_key(code: usize) -> Option<PhysicalKey> {
    let code = code as u16;
    Some(match code {
        value if value == VK_A.0 => PhysicalKey::A,
        value if value == VK_C.0 => PhysicalKey::C,
        value if value == VK_D.0 => PhysicalKey::D,
        value if value == VK_S.0 => PhysicalKey::S,
        value if value == VK_W.0 => PhysicalKey::W,
        value if value == VK_1.0 => PhysicalKey::Digit1,
        value if value == VK_2.0 => PhysicalKey::Digit2,
        value if value == VK_3.0 => PhysicalKey::Digit3,
        value if value == VK_SPACE.0 => PhysicalKey::Space,
        value if value == VK_TAB.0 => PhysicalKey::Tab,
        value if value == VK_RETURN.0 => PhysicalKey::Enter,
        value if value == VK_ESCAPE.0 => PhysicalKey::Escape,
        value if value == VK_SHIFT.0 => PhysicalKey::Shift,
        value if value == VK_LEFT.0 => PhysicalKey::ArrowLeft,
        value if value == VK_RIGHT.0 => PhysicalKey::ArrowRight,
        value if value == VK_UP.0 => PhysicalKey::ArrowUp,
        value if value == VK_DOWN.0 => PhysicalKey::ArrowDown,
        _ => return None,
    })
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let is_shield = window == handle(&shared().shield);
    match message {
        WM_NCHITTEST if is_shield => LRESULT(1),
        WM_MOUSEMOVE if is_shield => LRESULT(0),
        WM_LBUTTONDOWN if is_shield => {
            SetCapture(window);
            send(OverlayEvent::ButtonPressed {
                button: PointerButton::Left,
                modifiers: modifiers(),
            });
            LRESULT(0)
        }
        WM_RBUTTONDOWN if is_shield => {
            SetCapture(window);
            send(OverlayEvent::ButtonPressed {
                button: PointerButton::Right,
                modifiers: modifiers(),
            });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP if is_shield => {
            let _ = ReleaseCapture();
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if is_shield => {
            if let Some(key) = physical_key(wparam.0 & 0xffff) {
                let repeat = (lparam.0 as u32 & (1 << 30)) != 0;
                send(OverlayEvent::KeyPressed {
                    key,
                    modifiers: modifiers(),
                    repeat,
                });
            }
            LRESULT(0)
        }
        WM_ACTIVATE if is_shield => {
            if (wparam.0 & 0xffff) == 0 {
                send(OverlayEvent::FocusLost);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS if is_shield => {
            send(OverlayEvent::FocusLost);
            LRESULT(0)
        }
        WM_UPDATE => {
            position_card(window, false);
            let _ = InvalidateRect(Some(window), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            if is_shield {
                let mut paint = PAINTSTRUCT::default();
                let _ = BeginPaint(window, &mut paint);
                let _ = EndPaint(window, &paint);
            } else {
                paint_card(window);
            }
            LRESULT(0)
        }
        WM_HIDE if is_shield => {
            let card = handle(&shared().card);
            if !card.0.is_null() {
                let _ = DestroyWindow(card);
            }
            if let Ok(cursor) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(Some(cursor));
            }
            let previous = HWND(shared().previous.load(Ordering::SeqCst) as *mut c_void);
            if GetForegroundWindow() == window && !previous.0.is_null() {
                let _ = SetForegroundWindow(previous);
            }
            let _ = DestroyWindow(window);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_DESTROY if !is_shield => LRESULT(0),
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

fn scale(window: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(window) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

fn position_card(window: HWND, show: bool) {
    let Some(scene) = shared().scene.lock().ok().and_then(|slot| slot.clone()) else {
        return;
    };
    let factor = scale(window);
    let width = (scene.width as f32 * factor).round().max(1.0) as i32;
    let height = (scene.height as f32 * factor).round().max(1.0) as i32;
    let mut pointer = POINT::default();
    if unsafe { GetCursorPos(&mut pointer) }.is_err() {
        return;
    }
    let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    let mut x = pointer.x + (28.0 * factor) as i32;
    let mut y = pointer.y - (28.0 * factor) as i32 - height;
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        if x + width > info.rcWork.right {
            x = pointer.x - (28.0 * factor) as i32 - width;
        }
        if y < info.rcWork.top {
            y = pointer.y + (28.0 * factor) as i32;
        }
        x = x.clamp(
            info.rcWork.left,
            (info.rcWork.right - width).max(info.rcWork.left),
        );
        y = y.clamp(
            info.rcWork.top,
            (info.rcWork.bottom - height).max(info.rcWork.top),
        );
    }
    let flags = if show {
        windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(
            SWP_NOACTIVATE.0 | SWP_SHOWWINDOW.0,
        )
    } else {
        SWP_NOACTIVATE
    };
    let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), x, y, width, height, flags) };
}

fn brush(color: Rgb) -> windows::Win32::Graphics::Gdi::HBRUSH {
    unsafe {
        CreateSolidBrush(COLORREF(
            u32::from(color.0) | (u32::from(color.1) << 8) | (u32::from(color.2) << 16),
        ))
    }
}

unsafe fn paint_card(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut paint);
    let Some(scene) = shared().scene.lock().ok().and_then(|slot| slot.clone()) else {
        let _ = EndPaint(window, &paint);
        return;
    };
    let factor = scale(window);
    let full = RECT {
        left: 0,
        top: 0,
        right: (scene.width as f32 * factor).ceil() as i32,
        bottom: (scene.height as f32 * factor).ceil() as i32,
    };
    let key_brush = CreateSolidBrush(KEY_COLOR);
    FillRect(dc, &full, key_brush);
    let _ = DeleteObject(key_brush.into());
    for item in &scene.items {
        match item {
            SceneItem::Fill {
                rect,
                radius,
                color,
            } => {
                let area = scaled_rect(*rect, factor);
                let fill = brush(*color);
                let previous_brush = SelectObject(dc, fill.into());
                let previous_pen = SelectObject(dc, GetStockObject(NULL_PEN));
                if *radius > 0 {
                    let diameter = ((radius * 2) as f32 * factor).round() as i32;
                    let _ = RoundRect(
                        dc,
                        area.left,
                        area.top,
                        area.right,
                        area.bottom,
                        diameter,
                        diameter,
                    );
                } else {
                    FillRect(dc, &area, fill);
                }
                SelectObject(dc, previous_pen);
                SelectObject(dc, previous_brush);
                let _ = DeleteObject(fill.into());
            }
            SceneItem::Pixels {
                rect,
                columns,
                rows,
                cell,
                pixels,
                hotspot,
            } => {
                if *columns == 0 || *rows == 0 || pixels.len() < columns * rows {
                    continue;
                }
                let mut bgra = Vec::with_capacity(columns * rows * 4);
                for pixel in pixels.iter().take(columns * rows) {
                    bgra.extend_from_slice(&[pixel.2, pixel.1, pixel.0, 255]);
                }
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: *columns as i32,
                        biHeight: -(*rows as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..BITMAPINFOHEADER::default()
                    },
                    ..BITMAPINFO::default()
                };
                SetStretchBltMode(dc, COLORONCOLOR);
                let area = scaled_rect(*rect, factor);
                let _ = StretchDIBits(
                    dc,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    0,
                    0,
                    *columns as i32,
                    *rows as i32,
                    Some(bgra.as_ptr() as *const c_void),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                if let Some((column, row)) = hotspot {
                    if *column < *columns && *row < *rows {
                        let center_x = rect.x + *column as i32 * *cell + *cell / 2;
                        let center_y = rect.y + *row as i32 * *cell + *cell / 2;
                        let gap = *cell / 2 + 2;
                        let extent = (*cell * 5).max(gap + 6);
                        let left = (center_x - extent).max(rect.x + 2);
                        let right = (center_x + extent).min(rect.x + rect.width - 2);
                        let top = (center_y - extent).max(rect.y + 2);
                        let bottom = (center_y + extent).min(rect.y + rect.height - 2);
                        for (thickness, color) in [(3, Rgb(18, 20, 24)), (1, Rgb(255, 255, 255))] {
                            let line_brush = brush(color);
                            let mut lines = Vec::with_capacity(4);
                            if center_x - gap > left {
                                lines.push(Rect::new(
                                    left,
                                    center_y - thickness / 2,
                                    center_x - gap - left,
                                    thickness,
                                ));
                            }
                            if right > center_x + gap {
                                lines.push(Rect::new(
                                    center_x + gap,
                                    center_y - thickness / 2,
                                    right - center_x - gap,
                                    thickness,
                                ));
                            }
                            if center_y - gap > top {
                                lines.push(Rect::new(
                                    center_x - thickness / 2,
                                    top,
                                    thickness,
                                    center_y - gap - top,
                                ));
                            }
                            if bottom > center_y + gap {
                                lines.push(Rect::new(
                                    center_x - thickness / 2,
                                    center_y + gap,
                                    thickness,
                                    bottom - center_y - gap,
                                ));
                            }
                            for line in lines {
                                let area = scaled_rect(line, factor);
                                FillRect(dc, &area, line_brush);
                            }
                            let _ = DeleteObject(line_brush.into());
                        }
                    }
                }
            }
            SceneItem::Text {
                rect,
                text,
                size,
                weight,
                color,
                monospaced,
                alignment,
            } => {
                let height = -((*size as f32 * factor).round() as i32).max(1);
                let face: Vec<u16> = if *monospaced {
                    "Consolas".encode_utf16().chain(Some(0)).collect()
                } else {
                    "Segoe UI".encode_utf16().chain(Some(0)).collect()
                };
                let font = CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    match weight {
                        FontWeight::Regular => FW_NORMAL.0 as i32,
                        FontWeight::Medium => FW_MEDIUM.0 as i32,
                        FontWeight::Strong => FW_SEMIBOLD.0 as i32,
                    },
                    0,
                    0,
                    0,
                    FONT_CHARSET(0),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    FONT_QUALITY(0),
                    0,
                    windows::core::PCWSTR(face.as_ptr()),
                );
                let previous = SelectObject(dc, font.into());
                let _ = SetBkMode(dc, TRANSPARENT);
                let _ = SetTextColor(
                    dc,
                    COLORREF(
                        u32::from(color.0) | (u32::from(color.1) << 8) | (u32::from(color.2) << 16),
                    ),
                );
                let mut area = scaled_rect(*rect, factor);
                let mut wide: Vec<u16> = text.encode_utf16().collect();
                let alignment = match alignment {
                    TextAlignment::Left => windows::Win32::Graphics::Gdi::DT_LEFT,
                    TextAlignment::Center => DT_CENTER,
                    TextAlignment::Right => DT_RIGHT,
                };
                let _ = DrawTextW(
                    dc,
                    &mut wide,
                    &mut area,
                    alignment | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
                SelectObject(dc, previous);
                let _ = DeleteObject(font.into());
            }
        }
    }
    let _ = EndPaint(window, &paint);
}

fn scaled_rect(rect: Rect, factor: f32) -> RECT {
    RECT {
        left: (rect.x as f32 * factor).round() as i32,
        top: (rect.y as f32 * factor).round() as i32,
        right: ((rect.x + rect.width) as f32 * factor).round() as i32,
        bottom: ((rect.y + rect.height) as f32 * factor).round() as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(mask: &[u8], stride: usize, x: usize, y: usize) -> u8 {
        (mask[y * stride + x / 8] >> (7 - (x % 8))) & 1
    }

    #[test]
    fn crosshair_masks_are_transparent_in_the_center_and_two_tone_on_the_arms() {
        let size: usize = 32;
        let stride = size.div_ceil(16) * 2;
        let (and, xor) = crosshair_masks(size as i32);
        assert_eq!((and.len(), xor.len()), (stride * size, stride * size));
        assert_eq!(bit(&and, stride, 15, 15), 1);
        assert_eq!(bit(&xor, stride, 15, 15), 0);
        assert_eq!(bit(&and, stride, 24, 15), 0);
        assert_eq!(bit(&xor, stride, 24, 15), 1);
        // Win32 CreateCursor bitmaps are MSB-first within each byte (x = 24 is bit 7 of byte 3).
        assert_eq!(and[15 * stride + 3] & 0x80, 0);
        assert_eq!(xor[15 * stride + 3] & 0x80, 0x80);
        assert_eq!(bit(&and, stride, 24, 14), 0);
        assert_eq!(bit(&xor, stride, 24, 14), 0);
        assert_eq!(bit(&and, stride, 2, 2), 1);
        assert_eq!(bit(&xor, stride, 2, 2), 0);
    }
}
