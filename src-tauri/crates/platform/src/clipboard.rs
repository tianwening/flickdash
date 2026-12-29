//! Thin cross-platform clipboard read/write and change-detection adapter.
//!
//! Tests and unattended runs use [`MemoryClipboardBackend`] so real user
//! clipboard contents are never read or modified.

use std::sync::{Arc, Mutex};
use thiserror::Error;

/// Maximum text size accepted by the clipboard adapter (4 MiB).
pub const MAX_CLIPBOARD_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// Maximum image size accepted by the clipboard adapter (16 MiB).
pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 16 * 1024 * 1024;

/// Normalized multi-format clipboard snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    Text(String),
    Image { png: Vec<u8>, byte_size: usize },
    Files(Vec<String>),
}

/// The application that was in front when a clipboard change was noticed.
///
/// Only the display name and the bundle id are kept: they are what a history
/// panel shows next to an entry, and they never contain user content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardOwner {
    /// The display name of the application, for example `Safari`.
    pub process_name: String,
    /// The bundle identifier, when the platform reports one.
    pub bundle_id: Option<String>,
}

/// Decodes a UTF-16 buffer as the Windows clipboard stores it.
///
/// The buffer is null terminated, so the terminator is dropped and an empty
/// buffer means "no text". The decoding is pure, which keeps the Windows
/// specific code testable on every platform.
pub fn utf16_units_to_text(units: &[u16]) -> Option<String> {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    if end == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&units[..end]))
}

/// Encodes text as the UTF-16 code units the Windows clipboard expects.
///
/// The trailing null is part of the format, not of the text.
pub fn text_to_utf16_units(text: &str) -> Vec<u16> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    units
}

/// Parses a Windows device independent bitmap into RGBA pixels.
///
/// Both the 24 bit `BI_RGB` and the 32 bit `BI_RGB` / `BI_BITFIELDS` layouts
/// are understood. The function is pure, so the conversion is covered by the
/// test suite on every platform instead of only on Windows.
pub fn dib_to_rgba_image(dib: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    const BITMAPINFOHEADER_SIZE: usize = 40;
    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;

    if dib.len() < BITMAPINFOHEADER_SIZE {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_size < BITMAPINFOHEADER_SIZE || dib.len() < header_size {
        return None;
    }
    let width = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    let bit_count = u16::from_le_bytes(dib[14..16].try_into().ok()?) as u32;
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let width = u32::try_from(width).ok()?;
    let bottom_up = height > 0;
    let height = height.unsigned_abs();
    if width == 0 || height == 0 {
        return None;
    }
    // The colour masks of a `BI_BITFIELDS` bitmap follow the classic header,
    // so the pixels start behind them.
    let pixel_offset = if compression == BI_BITFIELDS && header_size < 52 {
        header_size + 12
    } else {
        header_size
    };

    match bit_count {
        24 => {
            if compression != BI_RGB {
                return None;
            }
            let stride = (width as usize * 3).div_ceil(4) * 4;
            let pixels = dib.get(pixel_offset..)?;
            let mut output = Vec::with_capacity(width as usize * height as usize * 4);
            for row in 0..height as usize {
                let source_row = if bottom_up {
                    height as usize - 1 - row
                } else {
                    row
                };
                let line =
                    pixels.get(source_row * stride..source_row * stride + width as usize * 3)?;
                for pixel in line.as_chunks::<3>().0 {
                    output.push(pixel[2]);
                    output.push(pixel[1]);
                    output.push(pixel[0]);
                    output.push(255);
                }
            }
            Some((width, height, output))
        }
        32 => {
            let (red_mask, green_mask, blue_mask, alpha_mask) = match compression {
                BI_RGB => (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0),
                BI_BITFIELDS => {
                    if dib.len() < 52 {
                        return None;
                    }
                    // The alpha mask only exists in the V5 header; the
                    // classic header carries the three colour masks alone.
                    let alpha_mask = if header_size >= 56 && dib.len() >= 56 {
                        u32::from_le_bytes(dib[52..56].try_into().ok()?)
                    } else {
                        0
                    };
                    (
                        u32::from_le_bytes(dib[40..44].try_into().ok()?),
                        u32::from_le_bytes(dib[44..48].try_into().ok()?),
                        u32::from_le_bytes(dib[48..52].try_into().ok()?),
                        alpha_mask,
                    )
                }
                _ => return None,
            };
            if red_mask == 0 || green_mask == 0 || blue_mask == 0 {
                return None;
            }
            let stride = width as usize * 4;
            let pixels = dib.get(pixel_offset..)?;
            let mut output = Vec::with_capacity(width as usize * height as usize * 4);
            for row in 0..height as usize {
                let source_row = if bottom_up {
                    height as usize - 1 - row
                } else {
                    row
                };
                let line = pixels.get(source_row * stride..source_row * stride + stride)?;
                for pixel in line.as_chunks::<4>().0 {
                    let value = u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]);
                    output.push(channel(value, red_mask));
                    output.push(channel(value, green_mask));
                    output.push(channel(value, blue_mask));
                    let alpha = if alpha_mask == 0 {
                        255
                    } else {
                        channel(value, alpha_mask)
                    };
                    output.push(alpha);
                }
            }
            Some((width, height, output))
        }
        _ => None,
    }
}

/// Extracts one channel of a packed pixel using a colour mask.
fn channel(value: u32, mask: u32) -> u8 {
    let shift = mask.trailing_zeros();
    let width = (mask >> shift).count_ones();
    if width == 0 {
        return 0;
    }
    let raw = (value & mask) >> shift;
    if width >= 8 {
        (raw >> (width - 8)) as u8
    } else {
        (raw * 255 / ((1u32 << width) - 1)) as u8
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    #[error("clipboard access is disabled")]
    Disabled,
    #[error("clipboard backend is unsupported on this platform")]
    Unsupported,
    #[error("clipboard text exceeds {limit} bytes (got {size})")]
    TooLarge { size: usize, limit: usize },
    #[error("clipboard backend error")]
    Backend,
}

/// Platform-agnostic clipboard read/write and change-count interface.
pub trait ClipboardBackend: Send + Sync {
    /// Monotonic counter incremented when clipboard contents change.
    fn change_count(&self) -> Result<u64, ClipboardError>;
    /// Reads the current plain-text representation, if any.
    fn read_text(&self) -> Result<Option<String>, ClipboardError>;
    /// Replaces the clipboard plain-text content.
    fn write_text(&self, text: &str) -> Result<(), ClipboardError>;
}

#[derive(Debug, Default)]
struct MemoryState {
    change_count: u64,
    text: Option<String>,
}

/// In-memory clipboard backend for tests and `FLICKDASH_CLIPBOARD=memory`.
#[derive(Debug, Clone, Default)]
pub struct MemoryClipboardBackend {
    state: Arc<Mutex<MemoryState>>,
}

impl MemoryClipboardBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Simulates an external copy event in tests.
    pub fn simulate_copy(&self, text: impl Into<String>) -> Result<u64, ClipboardError> {
        let text = text.into();
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        let mut state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        state.change_count = state.change_count.saturating_add(1);
        state.text = Some(text);
        Ok(state.change_count)
    }
}

impl ClipboardBackend for MemoryClipboardBackend {
    fn change_count(&self) -> Result<u64, ClipboardError> {
        let state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        Ok(state.change_count)
    }

    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        let state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        Ok(state.text.clone())
    }

    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        let mut state = self.state.lock().map_err(|_| ClipboardError::Backend)?;
        state.change_count = state.change_count.saturating_add(1);
        state.text = Some(text.to_owned());
        Ok(())
    }
}

/// Gated system clipboard backend stub that refuses access when disabled.
#[derive(Debug, Clone, Copy)]
pub struct SystemClipboardBackend {
    enabled: bool,
}

impl SystemClipboardBackend {
    pub const fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The application that is in front right now.
    ///
    /// A clipboard change is noticed by a polling loop, so the foreground
    /// application at that moment is the one the user copied from. A platform
    /// that cannot report it returns `None`, and the history simply has no
    /// source to show.
    pub fn frontmost_app(&self) -> Option<ClipboardOwner> {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSWorkspace;
            let workspace = NSWorkspace::sharedWorkspace();
            let app = workspace.frontmostApplication()?;
            let process_name = app.localizedName()?.to_string();
            if process_name.is_empty() {
                return None;
            }
            let bundle_id = app
                .bundleIdentifier()
                .map(|value| value.to_string())
                .filter(|value| !value.is_empty());
            Some(ClipboardOwner {
                process_name,
                bundle_id,
            })
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::frontmost_app()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            None
        }
    }

    /// The application that owns the current clipboard content.
    ///
    /// This is the process that wrote the item, which is the exact answer to
    /// "where did this come from". A platform that cannot report the owner
    /// returns `None`.
    pub fn owner_app(&self) -> Option<ClipboardOwner> {
        #[cfg(target_os = "macos")]
        {
            // AppKit does not expose a public pasteboard-owner PID API;
            // callers fall back to `frontmost_app()` on macOS.
            None
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::owner_app()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            None
        }
    }

    /// Reads raw PNG or TIFF image bytes from the system pasteboard when present.
    pub fn read_image(&self) -> Result<Option<Vec<u8>>, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{
                NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
                NSPasteboardTypeTIFF,
            };
            use objc2_foundation::NSDictionary;
            let pasteboard = NSPasteboard::generalPasteboard();
            let png_type = unsafe { NSPasteboardTypePNG };
            if let Some(data) = pasteboard.dataForType(png_type) {
                let bytes = unsafe { data.as_bytes_unchecked() };
                if !bytes.is_empty() && bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
                    return Ok(Some(bytes.to_vec()));
                }
            }
            let tiff_type = unsafe { NSPasteboardTypeTIFF };
            if let Some(data) = pasteboard.dataForType(tiff_type) {
                let bytes = unsafe { data.as_bytes_unchecked() };
                if !bytes.is_empty() && bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES {
                    if let Some(rep) = NSBitmapImageRep::imageRepWithData(&data) {
                        let empty_props = NSDictionary::new();
                        if let Some(png_data) = unsafe {
                            rep.representationUsingType_properties(
                                NSBitmapImageFileType::PNG,
                                &empty_props,
                            )
                        } {
                            let png_bytes = unsafe { png_data.as_bytes_unchecked() };
                            if !png_bytes.is_empty() && png_bytes.len() <= MAX_CLIPBOARD_IMAGE_BYTES
                            {
                                return Ok(Some(png_bytes.to_vec()));
                            }
                        }
                    }
                    return Ok(Some(bytes.to_vec()));
                }
            }
            Ok(None)
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::read_image()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err(ClipboardError::Unsupported)
        }
    }

    /// Replaces the system clipboard with PNG image bytes.
    pub fn write_image_png(&self, png: &[u8]) -> Result<(), ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        if png.len() > MAX_CLIPBOARD_IMAGE_BYTES {
            return Err(ClipboardError::TooLarge {
                size: png.len(),
                limit: MAX_CLIPBOARD_IMAGE_BYTES,
            });
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
            use objc2_foundation::NSData;
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            let png_type = unsafe { NSPasteboardTypePNG };
            let ns_data = NSData::with_bytes(png);
            if pasteboard.setData_forType(Some(&ns_data), png_type) {
                Ok(())
            } else {
                Err(ClipboardError::Backend)
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(ClipboardError::Unsupported)
        }
    }

    /// Reads file URL paths from the system pasteboard when present.
    pub fn read_files(&self) -> Result<Option<Vec<String>>, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSPasteboard, NSPasteboardTypeFileURL};
            use objc2_foundation::NSURL;
            let pasteboard = NSPasteboard::generalPasteboard();
            let Some(items) = pasteboard.pasteboardItems() else {
                return Ok(None);
            };
            let file_url_type = unsafe { NSPasteboardTypeFileURL };
            let mut paths = Vec::new();
            for item in items.iter() {
                if let Some(url_str) = item.stringForType(file_url_type) {
                    if let Some(url) = NSURL::URLWithString(&url_str) {
                        if let Some(path) = url.path() {
                            let value = path.to_string();
                            if !value.is_empty() {
                                paths.push(value);
                            }
                        }
                    }
                }
            }
            if paths.is_empty() {
                Ok(None)
            } else {
                Ok(Some(paths))
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(ClipboardError::Unsupported)
        }
    }

    /// Respect the platform privacy markers set by credential managers.
    pub fn is_private(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            let Some(types) = objc2_app_kit::NSPasteboard::generalPasteboard().types() else {
                return true;
            };
            types.iter().any(|ty| {
                matches!(
                    ty.to_string().as_str(),
                    "org.nspasteboard.ConcealedType"
                        | "org.nspasteboard.TransientType"
                        | "org.nspasteboard.AutoGeneratedType"
                )
            })
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::is_private()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            true
        }
    }

    /// Reads the highest-priority supported payload (files, then image, then text).
    pub fn read_payload(&self) -> Result<Option<ClipboardPayload>, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        if let Ok(Some(files)) = self.read_files() {
            if !files.is_empty() {
                return Ok(Some(ClipboardPayload::Files(files)));
            }
        }
        if let Ok(Some(bytes)) = self.read_image() {
            if !bytes.is_empty() {
                let byte_size = bytes.len();
                return Ok(Some(ClipboardPayload::Image {
                    png: bytes,
                    byte_size,
                }));
            }
        }
        if let Some(text) = self.read_text()? {
            if !text.is_empty() {
                return Ok(Some(ClipboardPayload::Text(text)));
            }
        }
        Ok(None)
    }
}

impl Default for SystemClipboardBackend {
    fn default() -> Self {
        Self::new(false)
    }
}

impl ClipboardBackend for SystemClipboardBackend {
    fn change_count(&self) -> Result<u64, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSPasteboard;
            let pasteboard = NSPasteboard::generalPasteboard();
            let count = pasteboard.changeCount();
            Ok(count.max(0) as u64)
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::change_count()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err(ClipboardError::Unsupported)
        }
    }

    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
            let pasteboard = NSPasteboard::generalPasteboard();
            let string_type = unsafe { NSPasteboardTypeString };
            let value = pasteboard.stringForType(string_type).map(|s| s.to_string());
            if let Some(ref text) = value {
                if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
                    return Err(ClipboardError::TooLarge {
                        size: text.len(),
                        limit: MAX_CLIPBOARD_TEXT_BYTES,
                    });
                }
            }
            Ok(value)
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::read_text()
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err(ClipboardError::Unsupported)
        }
    }

    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        if !self.enabled {
            return Err(ClipboardError::Disabled);
        }
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(ClipboardError::TooLarge {
                size: text.len(),
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            });
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
            use objc2_foundation::NSString;
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            let string_type = unsafe { NSPasteboardTypeString };
            let ns_text = NSString::from_str(text);
            if pasteboard.setString_forType(&ns_text, string_type) {
                Ok(())
            } else {
                Err(ClipboardError::Backend)
            }
        }
        #[cfg(target_os = "windows")]
        {
            crate::windows_clipboard::write_text(text)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err(ClipboardError::Unsupported)
        }
    }
}

/// Change-detection wrapper around any [`ClipboardBackend`].
///
/// Reads clipboard text only when `change_count` advances past the last seen
/// value, preventing redundant reads and accidental loops.
#[derive(Debug)]
pub struct ClipboardMonitor<B> {
    backend: B,
    last_change_count: Option<u64>,
}

impl<B: ClipboardBackend> ClipboardMonitor<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            last_change_count: None,
        }
    }

    /// Initializes the baseline change count without reading current text.
    pub fn sync_baseline(&mut self) -> Result<u64, ClipboardError> {
        let count = self.backend.change_count()?;
        self.last_change_count = Some(count);
        Ok(count)
    }

    /// Checks whether the clipboard changed since the last poll and returns
    /// the new text when available.
    pub fn poll_change(&mut self) -> Result<Option<String>, ClipboardError> {
        let current = self.backend.change_count()?;
        if self.last_change_count == Some(current) {
            return Ok(None);
        }
        self.last_change_count = Some(current);
        let text = self.backend.read_text()?;
        if let Some(ref value) = text {
            if value.len() > MAX_CLIPBOARD_TEXT_BYTES {
                return Err(ClipboardError::TooLarge {
                    size: value.len(),
                    limit: MAX_CLIPBOARD_TEXT_BYTES,
                });
            }
        }
        Ok(text)
    }

    /// Writes text and advances the baseline so the monitor does not re-record
    /// its own write as an external copy.
    pub fn write_and_sync(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.backend.write_text(text)?;
        let count = self.backend.change_count()?;
        self.last_change_count = Some(count);
        Ok(())
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_detects_changes_and_skips_duplicates() {
        let backend = MemoryClipboardBackend::new();
        let mut monitor = ClipboardMonitor::new(backend.clone());
        assert_eq!(monitor.sync_baseline().unwrap(), 0);
        assert_eq!(monitor.poll_change().unwrap(), None);

        backend.simulate_copy("hello").unwrap();
        assert_eq!(monitor.poll_change().unwrap(), Some("hello".to_owned()));
        assert_eq!(monitor.poll_change().unwrap(), None);
    }

    #[test]
    fn write_and_sync_prevents_self_echo() {
        let backend = MemoryClipboardBackend::new();
        let mut monitor = ClipboardMonitor::new(backend);
        monitor.write_and_sync("internal").unwrap();
        assert_eq!(monitor.poll_change().unwrap(), None);
    }

    #[test]
    fn oversized_text_is_rejected_without_leaking_content() {
        let backend = MemoryClipboardBackend::new();
        let oversized = "x".repeat(MAX_CLIPBOARD_TEXT_BYTES + 1);
        let err = backend.write_text(&oversized).unwrap_err();
        assert_eq!(
            err,
            ClipboardError::TooLarge {
                size: MAX_CLIPBOARD_TEXT_BYTES + 1,
                limit: MAX_CLIPBOARD_TEXT_BYTES,
            }
        );
        assert!(!err.to_string().contains("xxx"));
    }

    #[test]
    fn system_backend_is_disabled_by_default() {
        let backend = SystemClipboardBackend::default();
        assert!(!backend.is_enabled());
        assert_eq!(backend.change_count(), Err(ClipboardError::Disabled));
        assert_eq!(backend.read_text(), Err(ClipboardError::Disabled));
        assert_eq!(backend.write_text("hi"), Err(ClipboardError::Disabled));
        assert_eq!(backend.read_image(), Err(ClipboardError::Disabled));
        assert_eq!(
            backend.write_image_png(&[1, 2, 3]),
            Err(ClipboardError::Disabled)
        );
        assert_eq!(backend.read_files(), Err(ClipboardError::Disabled));
        assert_eq!(backend.read_payload(), Err(ClipboardError::Disabled));
    }

    #[test]
    fn utf16_round_trip_keeps_the_clipboard_terminator() {
        let units = text_to_utf16_units("héllo");
        assert_eq!(units.last(), Some(&0));
        assert_eq!(utf16_units_to_text(&units).as_deref(), Some("héllo"));
    }

    #[test]
    fn utf16_text_stops_at_the_terminator_and_rejects_empty_input() {
        assert_eq!(
            utf16_units_to_text(&[b'a' as u16, b'b' as u16, 0, b'c' as u16]).as_deref(),
            Some("ab")
        );
        assert_eq!(utf16_units_to_text(&[0]), None);
        assert_eq!(utf16_units_to_text(&[]), None);
    }

    /// Builds a `BITMAPINFOHEADER` followed by the pixel data.
    fn dib(header: &[u8], pixels: &[u8]) -> Vec<u8> {
        let mut buffer = header.to_vec();
        buffer.extend_from_slice(pixels);
        buffer
    }

    fn bitmap_header(width: i32, height: i32, bit_count: u16, compression: u32) -> Vec<u8> {
        let mut header = vec![0u8; 40];
        header[0..4].copy_from_slice(&40u32.to_le_bytes());
        header[4..8].copy_from_slice(&width.to_le_bytes());
        header[8..12].copy_from_slice(&height.to_le_bytes());
        header[12..14].copy_from_slice(&1u16.to_le_bytes());
        header[14..16].copy_from_slice(&bit_count.to_le_bytes());
        header[16..20].copy_from_slice(&compression.to_le_bytes());
        header
    }

    #[test]
    fn dib_to_rgba_image_reads_a_bottom_up_24_bit_bitmap() {
        // Two rows of two pixels, stored bottom up, each row padded to four
        // bytes.
        let pixels = [
            1u8, 2, 3, 4, 5, 6, 0, 0, // bottom row
            7, 8, 9, 10, 11, 12, 0, 0, // top row
        ];
        let buffer = dib(&bitmap_header(2, 2, 24, 0), &pixels);
        let (width, height, rgba) = dib_to_rgba_image(&buffer).expect("bitmap parses");
        assert_eq!((width, height), (2, 2));
        // The top row comes first and every pixel is blue, green, red.
        assert_eq!(&rgba[..8], &[9, 8, 7, 255, 12, 11, 10, 255]);
        assert_eq!(&rgba[8..], &[3, 2, 1, 255, 6, 5, 4, 255]);
    }

    #[test]
    fn dib_to_rgba_image_reads_a_32_bit_bitmap() {
        let pixels = [0x11u8, 0x22, 0x33, 0x44];
        let buffer = dib(&bitmap_header(1, 1, 32, 0), &pixels);
        let (width, height, rgba) = dib_to_rgba_image(&buffer).expect("bitmap parses");
        assert_eq!((width, height), (1, 1));
        assert_eq!(rgba, vec![0x33, 0x22, 0x11, 255]);
    }

    #[test]
    fn dib_to_rgba_image_uses_the_colour_masks_of_a_bitfields_bitmap() {
        let mut header = bitmap_header(1, 1, 32, 3);
        header.extend_from_slice(&0x00FF_0000u32.to_le_bytes());
        header.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
        header.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
        let pixels = [0x11u8, 0x22, 0x33, 0x44];
        let buffer = dib(&header, &pixels);
        let (_, _, rgba) = dib_to_rgba_image(&buffer).expect("bitmap parses");
        assert_eq!(rgba, vec![0x33, 0x22, 0x11, 255]);
    }

    #[test]
    fn dib_to_rgba_image_rejects_truncated_and_unsupported_bitmaps() {
        assert!(dib_to_rgba_image(&[]).is_none());
        assert!(dib_to_rgba_image(&[0u8; 8]).is_none());
        assert!(dib_to_rgba_image(&bitmap_header(0, 0, 32, 0)).is_none());
        assert!(dib_to_rgba_image(&bitmap_header(2, 2, 8, 0)).is_none());
        let mut header = bitmap_header(1, 1, 32, 0);
        header[0..4].copy_from_slice(&12u32.to_le_bytes());
        assert!(dib_to_rgba_image(&header).is_none());
    }
}
