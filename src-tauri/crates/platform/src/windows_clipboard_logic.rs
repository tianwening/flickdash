//! Platform independent parts of the Windows clipboard adapter.
//!
//! The Win32 calls live in [`crate::windows_clipboard`], which only exists
//! on Windows. Everything that can be decided without the operating system
//! lives here, so it is covered by the same tests on every platform.

// The Windows adapter is the only production user of these helpers, so on
// every other platform they are exercised by the tests below alone.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::clipboard::{dib_to_rgba_image, MAX_CLIPBOARD_TEXT_BYTES};

/// `CF_UNICODETEXT`, the Win32 clipboard format holding UTF-16 text.
pub const CF_UNICODETEXT: u32 = 13;

/// `CF_DIB`, the Win32 clipboard format holding a device independent bitmap.
pub const CF_DIB: u32 = 8;

/// `CF_DIBV5`, the Win32 clipboard format holding a V5 device independent
/// bitmap.
pub const CF_DIBV5: u32 = 17;

/// The image formats the clipboard reader tries, most preferred first.
///
/// `CF_DIBV5` carries an alpha channel, so it is preferred over the older
/// `CF_DIB`.
pub const IMAGE_FORMAT_PRIORITY: [u32; 2] = [CF_DIBV5, CF_DIB];

/// Picks the image format to read from the formats the clipboard offers.
///
/// Returns `None` when none of the known image formats is available.
#[allow(dead_code)]
pub fn select_image_format(available: &[u32]) -> Option<u32> {
    IMAGE_FORMAT_PRIORITY
        .iter()
        .copied()
        .find(|format| available.contains(format))
}

/// Converts the bytes of a device independent bitmap into a PNG.
///
/// Returns `None` when the bitmap cannot be parsed or the pixels cannot be
/// encoded.
pub fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let (width, height, pixels) = dib_to_rgba_image(dib)?;
    crate::png::encode_rgba(&pixels, width, height)
}

/// Tells whether the text is too large for the clipboard.
pub fn text_exceeds_limit(text: &str) -> bool {
    text.len() > MAX_CLIPBOARD_TEXT_BYTES
}

/// The number of UTF-16 code units the clipboard stores for the text.
///
/// The trailing null terminator is part of the format, so it is counted.
pub fn utf16_unit_count(text: &str) -> usize {
    text.encode_utf16().count() + 1
}

/// The number of bytes the clipboard stores for the text.
pub fn utf16_byte_len(text: &str) -> usize {
    utf16_unit_count(text) * std::mem::size_of::<u16>()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn clipboard_format_constants_match_win32() {
        assert_eq!(CF_UNICODETEXT, 13);
        assert_eq!(CF_DIB, 8);
        assert_eq!(CF_DIBV5, 17);
    }

    #[test]
    fn image_format_priority_prefers_the_v5_format() {
        assert_eq!(IMAGE_FORMAT_PRIORITY, [CF_DIBV5, CF_DIB]);
        assert_eq!(
            select_image_format(&[CF_UNICODETEXT, CF_DIB, CF_DIBV5]),
            Some(CF_DIBV5)
        );
    }

    #[test]
    fn image_format_selection_covers_the_partial_cases() {
        assert_eq!(select_image_format(&[CF_DIB]), Some(CF_DIB));
        assert_eq!(select_image_format(&[CF_UNICODETEXT]), None);
        assert_eq!(select_image_format(&[]), None);
        assert_eq!(select_image_format(&[1, 2, 3]), None);
    }

    #[test]
    fn dib_bytes_are_converted_into_a_png() {
        let pixels = [0x11u8, 0x22, 0x33, 0x44];
        let buffer = dib(&bitmap_header(1, 1, 32, 0), &pixels);
        let png = dib_to_png(&buffer).expect("png");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(crate::png::png_size(&png), Some((1, 1)));
    }

    #[test]
    fn broken_dib_bytes_do_not_produce_a_png() {
        assert!(dib_to_png(&[]).is_none());
        assert!(dib_to_png(&[0u8; 8]).is_none());
        assert!(dib_to_png(&bitmap_header(1, 1, 8, 0)).is_none());
        assert!(dib_to_png(&bitmap_header(0, 0, 32, 0)).is_none());
        // A header without pixel data cannot be encoded.
        assert!(dib_to_png(&bitmap_header(2, 2, 32, 0)).is_none());
    }

    #[test]
    fn oversized_text_is_rejected() {
        assert!(!text_exceeds_limit("short"));
        assert!(!text_exceeds_limit(&"a".repeat(MAX_CLIPBOARD_TEXT_BYTES)));
        assert!(text_exceeds_limit(
            &"a".repeat(MAX_CLIPBOARD_TEXT_BYTES + 1)
        ));
    }

    #[test]
    fn utf16_byte_length_counts_the_terminator() {
        assert_eq!(utf16_unit_count(""), 1);
        assert_eq!(utf16_byte_len(""), 2);
        assert_eq!(utf16_unit_count("abc"), 4);
        assert_eq!(utf16_byte_len("abc"), 8);
        // A character outside the basic plane needs a surrogate pair.
        assert_eq!(utf16_unit_count("\u{1F600}"), 3);
        assert_eq!(utf16_byte_len("\u{1F600}"), 6);
        // The count matches what the clipboard encoder writes.
        assert_eq!(
            utf16_byte_len("héllo"),
            crate::clipboard::text_to_utf16_units("héllo").len() * 2
        );
    }
}
