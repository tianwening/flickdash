//! Reusable screen-pixel capture and pointer geometry.
//!
//! This module knows nothing about colors, formats or picker UI. It returns a
//! requested block of compositor pixels in device-pixel coordinates. Future
//! magnifiers can ask for a different radius without inheriting color-picker
//! state.

use std::time::Instant;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use unsupported as imp;
#[cfg(target_os = "windows")]
use windows as imp;
#[cfg(target_os = "windows")]
pub(crate) use windows::ensure_dpi_awareness;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenError {
    PermissionDenied,
    Unsupported,
    CaptureFailed,
}

/// A display-local device-pixel coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenPoint {
    pub x: u32,
    pub y: u32,
}

/// A block around the pointer. Alpha is always opaque because the desktop
/// compositor has already flattened the source windows.
#[derive(Debug, Clone)]
pub struct ScreenSample {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub hotspot_x: usize,
    pub hotspot_y: usize,
    /// Device-pixel coordinate at which this block was sampled.
    pub point: ScreenPoint,
    pub captured_at: Instant,
}

/// A complete display frame retained while the user freezes and fine-tunes a
/// selection. Pixels are row-major RGBA at device resolution.
#[derive(Debug, Clone)]
pub struct FrozenFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub captured_at: Instant,
}

pub(super) fn crop_frozen(
    frame: &FrozenFrame,
    point: ScreenPoint,
    radius: u32,
) -> Option<ScreenSample> {
    if frame.width == 0
        || frame.height == 0
        || point.x as usize >= frame.width
        || point.y as usize >= frame.height
        || frame.rgba.len() < frame.width * frame.height * 4
    {
        return None;
    }
    let radius = i64::from(radius);
    let center_x = i64::from(point.x);
    let center_y = i64::from(point.y);
    let left = (center_x - radius).max(0);
    let top = (center_y - radius).max(0);
    let right = (center_x + radius + 1).min(frame.width as i64);
    let bottom = (center_y + radius + 1).min(frame.height as i64);
    if right <= left || bottom <= top {
        return None;
    }
    let columns = (right - left) as usize;
    let rows = (bottom - top) as usize;
    let stride = frame.width * 4;
    let mut rgba = Vec::with_capacity(columns * rows * 4);
    for y in top..bottom {
        let start = y as usize * stride + left as usize * 4;
        let end = start + columns * 4;
        rgba.extend_from_slice(&frame.rgba[start..end]);
    }
    Some(ScreenSample {
        width: columns,
        height: rows,
        rgba,
        hotspot_x: (center_x - left) as usize,
        hotspot_y: (center_y - top) as usize,
        point,
        captured_at: frame.captured_at,
    })
}

pub struct Session {
    inner: imp::Session,
}

pub fn ensure_supported() -> Result<(), ScreenError> {
    imp::ensure_supported()
}

impl Session {
    /// Starts capture with a fixed maximum half-width in device pixels.
    ///
    /// A later magnifier chooses its own radius; it does not inherit the color
    /// picker's 7-pixel patch.
    pub fn start(radius: u32) -> Result<Self, ScreenError> {
        imp::Session::start(radius).map(|inner| Self { inner })
    }

    pub fn pointer(&self) -> Option<ScreenPoint> {
        self.inner.pointer()
    }

    /// Returns the newest pointer-centred block when it is at most the
    /// requested half-width. Platforms may clip the block at a display edge.
    pub fn latest_sample(&self, radius: u32) -> Option<ScreenSample> {
        self.inner.latest_sample(radius)
    }

    /// Moves the real pointer by device pixels, clamped to the active display.
    pub fn move_pointer(&self, dx: i32, dy: i32) -> Option<ScreenPoint> {
        self.inner.move_pointer(dx, dy)
    }

    /// Freezes the current display frame. Subsequent samples are cropped from
    /// that frame while pointer movement still selects other pixels.
    pub fn freeze(&self) -> Result<(), ScreenError> {
        self.inner.freeze()
    }

    pub fn resume(&self) {
        self.inner.resume();
    }

    pub fn is_frozen(&self) -> bool {
        self.inner.is_frozen()
    }

    pub fn stop(&self) {
        self.inner.stop();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> FrozenFrame {
        let mut rgba = Vec::new();
        for value in 0..12u8 {
            rgba.extend_from_slice(&[value, value + 1, value + 2, 255]);
        }
        FrozenFrame {
            width: 4,
            height: 3,
            rgba,
            captured_at: Instant::now(),
        }
    }

    #[test]
    fn cropping_a_frozen_frame_clamps_to_display_edges() {
        let frozen = frame();
        let sample = crop_frozen(&frozen, ScreenPoint { x: 0, y: 0 }, 2).unwrap();
        assert_eq!((sample.width, sample.height), (3, 3));
        assert_eq!((sample.hotspot_x, sample.hotspot_y), (0, 0));
        assert_eq!(&sample.rgba[0..4], &[0, 1, 2, 255]);
    }

    #[test]
    fn cropping_a_frozen_frame_returns_the_requested_hotspot() {
        let frozen = frame();
        let sample = crop_frozen(&frozen, ScreenPoint { x: 2, y: 1 }, 1).unwrap();
        assert_eq!((sample.width, sample.height), (3, 3));
        assert_eq!((sample.hotspot_x, sample.hotspot_y), (1, 1));
        let index = (sample.hotspot_y * sample.width + sample.hotspot_x) * 4;
        assert_eq!(&sample.rgba[index..index + 4], &[6, 7, 8, 255]);
        assert!(crop_frozen(&frozen, ScreenPoint { x: 4, y: 0 }, 1).is_none());
    }
}
