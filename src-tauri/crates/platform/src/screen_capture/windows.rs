//! Windows device-pixel capture backed by a reused top-down DIB.

use std::ffi::c_void;
use std::sync::{Mutex, Once};
use std::time::Instant;

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    GetMonitorInfoW, MonitorFromPoint, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{GetPhysicalCursorPos, SetPhysicalCursorPos};

use super::{crop_frozen, FrozenFrame, ScreenError, ScreenPoint, ScreenSample};

pub(crate) fn ensure_dpi_awareness() {
    static INITIALIZED: Once = Once::new();
    INITIALIZED.call_once(|| {
        let _ = unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        };
    });
}

#[derive(Debug, Clone, Copy)]
struct Geometry {
    origin: POINT,
    width: i32,
    height: i32,
}

impl Geometry {
    fn contains(&self, point: POINT) -> bool {
        point.x >= self.origin.x
            && point.x < self.origin.x + self.width
            && point.y >= self.origin.y
            && point.y < self.origin.y + self.height
    }
}

struct FrozenView {
    geometry: Geometry,
    frame: FrozenFrame,
}

fn geometry(point: POINT) -> Option<Geometry> {
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let RECT {
        left,
        top,
        right,
        bottom,
    } = info.rcMonitor;
    if right <= left || bottom <= top {
        return None;
    }
    Some(Geometry {
        origin: POINT { x: left, y: top },
        width: right - left,
        height: bottom - top,
    })
}

fn pointer() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetPhysicalCursorPos(&mut point) }.ok()?;
    Some(point)
}

fn device_point(point: POINT, geometry: &Geometry) -> ScreenPoint {
    ScreenPoint {
        x: (point.x - geometry.origin.x).clamp(0, geometry.width - 1) as u32,
        y: (point.y - geometry.origin.y).clamp(0, geometry.height - 1) as u32,
    }
}

pub struct Session {
    radius: u32,
    size: i32,
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    frozen: Mutex<Option<FrozenView>>,
}

unsafe fn capture_frame(screen: HDC, region: &Geometry) -> Result<FrozenFrame, ScreenError> {
    let memory = CreateCompatibleDC(Some(screen));
    if memory.is_invalid() {
        return Err(ScreenError::CaptureFailed);
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: region.width,
            biHeight: -region.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bitmap = match CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
        Ok(bitmap) if !bits.is_null() => bitmap,
        _ => {
            let _ = DeleteDC(memory);
            return Err(ScreenError::CaptureFailed);
        }
    };
    let previous = SelectObject(memory, bitmap.into());
    let copied = BitBlt(
        memory,
        0,
        0,
        region.width,
        region.height,
        Some(screen),
        region.origin.x,
        region.origin.y,
        windows::Win32::Graphics::Gdi::SRCCOPY,
    );
    let _ = GdiFlush();
    let frame = if copied.is_ok() {
        let stride = region.width as usize * 4;
        let mut rgba = Vec::with_capacity(stride * region.height as usize);
        for y in 0..region.height as usize {
            let row = std::slice::from_raw_parts(bits.cast::<u8>().add(y * stride), stride);
            for x in 0..region.width as usize {
                let offset = x * 4;
                rgba.extend_from_slice(&[row[offset + 2], row[offset + 1], row[offset], 255]);
            }
        }
        Ok(FrozenFrame {
            width: region.width as usize,
            height: region.height as usize,
            rgba,
            captured_at: Instant::now(),
        })
    } else {
        Err(ScreenError::CaptureFailed)
    };
    let _ = SelectObject(memory, previous);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(memory);
    frame
}

pub fn ensure_supported() -> Result<(), ScreenError> {
    Ok(())
}

impl Session {
    pub fn start(radius: u32) -> Result<Self, ScreenError> {
        ensure_dpi_awareness();
        if radius > 256 {
            return Err(ScreenError::Unsupported);
        }
        let size = i32::try_from(radius * 2 + 1).map_err(|_| ScreenError::Unsupported)?;
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(ScreenError::CaptureFailed);
            }
            let memory = CreateCompatibleDC(Some(screen));
            if memory.is_invalid() {
                let _ = DeleteDC(screen);
                return Err(ScreenError::CaptureFailed);
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..BITMAPINFOHEADER::default()
                },
                ..BITMAPINFO::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) =
                CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(memory);
                let _ = DeleteDC(screen);
                return Err(ScreenError::CaptureFailed);
            };
            if bits.is_null() {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory);
                let _ = DeleteDC(screen);
                return Err(ScreenError::CaptureFailed);
            }
            let previous = SelectObject(memory, bitmap.into());
            Ok(Self {
                radius,
                size,
                screen,
                memory,
                bitmap,
                previous,
                bits: bits.cast::<u8>(),
                frozen: Mutex::new(None),
            })
        }
    }

    pub fn pointer(&self) -> Option<ScreenPoint> {
        let point = pointer()?;
        if let Ok(frozen) = self.frozen.lock() {
            if let Some(view) = frozen.as_ref() {
                if !view.geometry.contains(point) {
                    return None;
                }
                return Some(device_point(point, &view.geometry));
            }
        }
        let geometry = geometry(point)?;
        Some(device_point(point, &geometry))
    }

    pub fn latest_sample(&self, radius: u32) -> Option<ScreenSample> {
        if radius > self.radius {
            return None;
        }
        if let Ok(frozen) = self.frozen.lock() {
            if let Some(view) = frozen.as_ref() {
                let point = pointer()?;
                if !view.geometry.contains(point) {
                    return None;
                }
                return crop_frozen(&view.frame, device_point(point, &view.geometry), radius);
            }
        }
        let point = pointer()?;
        let geometry = geometry(point)?;
        let radius = radius as i32;
        let display_left = geometry.origin.x;
        let display_top = geometry.origin.y;
        let display_right = display_left + geometry.width;
        let display_bottom = display_top + geometry.height;
        let wanted_left = point.x - radius;
        let wanted_top = point.y - radius;
        let left = wanted_left.max(display_left);
        let top = wanted_top.max(display_top);
        let right = (wanted_left + radius * 2 + 1).min(display_right);
        let bottom = (wanted_top + radius * 2 + 1).min(display_bottom);
        let columns = right - left;
        let rows = bottom - top;
        if columns <= 0 || rows <= 0 {
            return None;
        }
        unsafe {
            BitBlt(
                self.memory,
                0,
                0,
                columns,
                rows,
                Some(self.screen),
                left,
                top,
                windows::Win32::Graphics::Gdi::SRCCOPY,
            )
            .ok()?;
            let _ = GdiFlush();
            let stride = self.size as usize * 4;
            let mut rgba = Vec::with_capacity((columns * rows * 4) as usize);
            for y in 0..rows {
                for x in 0..columns {
                    let pixel = self.bits.add(y as usize * stride + x as usize * 4);
                    rgba.extend_from_slice(&[*pixel.add(2), *pixel.add(1), *pixel.add(0), 255]);
                }
            }
            Some(ScreenSample {
                width: columns as usize,
                height: rows as usize,
                rgba,
                hotspot_x: (point.x - left) as usize,
                hotspot_y: (point.y - top) as usize,
                point: device_point(point, &geometry),
                captured_at: Instant::now(),
            })
        }
    }

    pub fn move_pointer(&self, dx: i32, dy: i32) -> Option<ScreenPoint> {
        let current = pointer()?;
        let frozen_geometry = self
            .frozen
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|view| view.geometry));
        let geometry = match frozen_geometry {
            Some(geometry) => geometry,
            None => geometry(current)?,
        };
        let local = device_point(current, &geometry);
        let x = (i64::from(local.x) + i64::from(dx)).clamp(0, i64::from(geometry.width - 1));
        let y = (i64::from(local.y) + i64::from(dy)).clamp(0, i64::from(geometry.height - 1));
        let target = POINT {
            x: geometry.origin.x + x as i32,
            y: geometry.origin.y + y as i32,
        };
        unsafe { SetPhysicalCursorPos(target.x, target.y) }.ok()?;
        let updated = pointer().unwrap_or(target);
        Some(device_point(updated, &geometry))
    }

    pub fn freeze(&self) -> Result<(), ScreenError> {
        {
            let frozen = self.frozen.lock().map_err(|_| ScreenError::CaptureFailed)?;
            if frozen.is_some() {
                return Ok(());
            }
        }
        let point = pointer().ok_or(ScreenError::CaptureFailed)?;
        let geometry = geometry(point).ok_or(ScreenError::CaptureFailed)?;
        let frame = unsafe { capture_frame(self.screen, &geometry)? };
        let mut frozen = self.frozen.lock().map_err(|_| ScreenError::CaptureFailed)?;
        *frozen = Some(FrozenView { geometry, frame });
        Ok(())
    }

    pub fn resume(&self) {
        if let Ok(mut frozen) = self.frozen.lock() {
            *frozen = None;
        }
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
            .lock()
            .map(|frozen| frozen.is_some())
            .unwrap_or(false)
    }

    pub fn stop(&self) {
        self.resume();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.memory, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            let _ = DeleteDC(self.screen);
        }
    }
}
