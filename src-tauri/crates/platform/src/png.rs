//! Minimal PNG writer.
//!
//! macOS gets its icon PNGs from `NSBitmapImageRep`, which is not available
//! anywhere else. Windows renders an icon into a 32 bpp device independent
//! bitmap and needs the same output shape, so the encoding is written here:
//! pure, dependency free, and covered by tests on every platform.
//!
//! The pixel data is stored with uncompressed zlib blocks. A launcher icon is
//! 64x64, and the encoder is only reached when the icon cache misses, so
//! spending a few kilobytes to stay free of a compression dependency is the
//! right trade.

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Uncompressed deflate blocks carry at most this many payload bytes.
const MAX_STORED_BLOCK: usize = 0xFFFF;

/// Encodes top-down RGBA pixels as a PNG.
///
/// `pixels` holds `width * height * 4` bytes, row by row, starting at the top
/// left. Returns `None` when the dimensions disagree with the buffer, so a
/// caller can never encode a truncated image.
pub fn encode_rgba(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let width = width as usize;
    let height = height as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let row_bytes = width.checked_mul(4)?;
    let expected = row_bytes.checked_mul(height)?;
    if pixels.len() != expected {
        return None;
    }

    let mut output = Vec::with_capacity(expected + 512);
    output.extend_from_slice(&SIGNATURE);

    let mut header = [0u8; 13];
    header[0..4].copy_from_slice(&(width as u32).to_be_bytes());
    header[4..8].copy_from_slice(&(height as u32).to_be_bytes());
    // 8 bits per channel, truecolour with alpha, no interlacing.
    header[8] = 8;
    header[9] = 6;
    header[10] = 0;
    header[11] = 0;
    header[12] = 0;
    write_chunk(&mut output, b"IHDR", &header);

    let mut raw = Vec::with_capacity(expected + height);
    for row in 0..height {
        // Filter type 0: the row is stored as it is.
        raw.push(0);
        raw.extend_from_slice(&pixels[row * row_bytes..(row + 1) * row_bytes]);
    }
    write_chunk(&mut output, b"IDAT", &deflate_stored(&raw));
    write_chunk(&mut output, b"IEND", &[]);
    Some(output)
}

/// Wraps data in a zlib stream made only of uncompressed deflate blocks:
/// the two byte zlib header, then blocks of at most 65535 payload bytes, the
/// last one flagged final, then the Adler-32 of the input.
fn deflate_stored(data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(data.len() + 64);
    // CMF: deflate with a 32K window. FLG: check bits set, no compression.
    output.push(0x78);
    output.push(0x01);
    let mut rest = data;
    loop {
        let (block, tail) = rest.split_at(rest.len().min(MAX_STORED_BLOCK));
        let last = tail.is_empty();
        output.push(u8::from(last));
        let length = block.len() as u16;
        output.extend_from_slice(&length.to_le_bytes());
        output.extend_from_slice(&(!length).to_le_bytes());
        output.extend_from_slice(block);
        if last {
            break;
        }
        rest = tail;
    }
    output.extend_from_slice(&adler32(data).to_be_bytes());
    output
}

fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65521;
    let mut low = 1u32;
    let mut high = 0u32;
    for byte in data {
        low = (low + *byte as u32) % MODULUS;
        high = (high + low) % MODULUS;
    }
    (high << 16) | low
}

fn write_chunk(output: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    output.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    output.extend_from_slice(kind);
    output.extend_from_slice(payload);
    let mut table = CrcTable::default();
    table.update(kind);
    table.update(payload);
    output.extend_from_slice(&table.finish().to_be_bytes());
}

/// CRC-32 as PNG defines it, computed from a lazily built table so no static
/// initialiser or lookup constant has to be maintained by hand.
struct CrcTable {
    table: [u32; 256],
    value: u32,
}

impl Default for CrcTable {
    fn default() -> Self {
        let mut table = [0u32; 256];
        for (index, entry) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                let masked = value & 1;
                value >>= 1;
                if masked == 1 {
                    value ^= 0xED_B8_83_20;
                }
            }
            *entry = value;
        }
        Self {
            table,
            value: u32::MAX,
        }
    }
}

impl CrcTable {
    fn update(&mut self, bytes: &[u8]) {
        for byte in bytes {
            let index = ((self.value ^ *byte as u32) & 0xFF) as usize;
            self.value = (self.value >> 8) ^ self.table[index];
        }
    }

    fn finish(self) -> u32 {
        self.value ^ u32::MAX
    }
}

/// Reads the width and height back out of an encoded image. Used by tests and
/// by the Windows icon path, which must not hand back a PNG of the wrong size.
pub fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || png[..8] != SIGNATURE || &png[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let height = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// Converts a 32 bpp device independent bitmap into the top-down RGBA this
/// encoder takes.
///
/// A DIB stores pixels bottom-up and in blue-green-red-alpha order, which is
/// the opposite of a PNG on both counts. `stride` is the byte length of one
/// row, which GDI rounds up to a multiple of four, so it can exceed
/// `width * 4` and the padding has to be skipped rather than read as pixels.
pub fn dib_to_rgba(
    pixels: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    bottom_up: bool,
) -> Option<Vec<u8>> {
    let width = width as usize;
    let height = height as usize;
    let row_pixels = width.checked_mul(4)?;
    if width == 0 || height == 0 || stride < row_pixels {
        return None;
    }
    let mut output = Vec::with_capacity(row_pixels.checked_mul(height)?);
    for row in 0..height {
        let source_row = if bottom_up { height - 1 - row } else { row };
        let start = source_row.checked_mul(stride)?;
        let line = pixels.get(start..start.checked_add(row_pixels)?)?;
        // The row length was checked against `width * 4`, so there is no
        // remainder and every group is one pixel.
        let (pixels_in_row, _) = line.as_chunks::<4>();
        for pixel in pixels_in_row {
            output.push(pixel[2]);
            output.push(pixel[1]);
            output.push(pixel[0]);
            output.push(pixel[3]);
        }
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                pixels.push((x * 4) as u8);
                pixels.push((y * 4) as u8);
                pixels.push(((x + y) * 2) as u8);
                pixels.push(if x < width / 2 { 0 } else { 255 });
            }
        }
        pixels
    }

    fn chunk_header(png: &[u8], cursor: usize) -> Option<(usize, usize)> {
        if cursor + 12 > png.len() {
            return None;
        }
        let length = u32::from_be_bytes([
            png[cursor],
            png[cursor + 1],
            png[cursor + 2],
            png[cursor + 3],
        ]) as usize;
        Some((length, cursor + 8 + length))
    }

    /// Walks the chunks and checks every CRC, so a broken table shows up as a
    /// failed test rather than as an unreadable icon in the launcher.
    fn chunk_crcs_valid(png: &[u8]) -> bool {
        let mut cursor = 8;
        let mut saw_end = false;
        while let Some((length, end)) = chunk_header(png, cursor) {
            if end + 4 > png.len() {
                return false;
            }
            let kind = &png[cursor + 4..cursor + 8];
            let stored = u32::from_be_bytes([png[end], png[end + 1], png[end + 2], png[end + 3]]);
            let mut table = CrcTable::default();
            table.update(&png[cursor + 4..end]);
            if table.finish() != stored {
                return false;
            }
            if kind == b"IEND" {
                saw_end = true;
            }
            if length == 0 && !saw_end {
                return false;
            }
            cursor = end + 4;
        }
        saw_end && cursor == png.len()
    }

    /// Inflates the stored blocks back into raw scanlines and compares them
    /// with the input, proving the byte stream is a valid zlib stream.
    fn round_trip(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
        let png = encode_rgba(pixels, width, height)?;
        let mut cursor = 8usize;
        while let Some((_, end)) = chunk_header(&png, cursor) {
            if end > png.len() {
                return None;
            }
            if &png[cursor + 4..cursor + 8] == b"IDAT" {
                return decode_idat(&png[cursor + 8..end], width, height);
            }
            cursor = end + 4;
        }
        None
    }

    fn decode_idat(body: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
        if body.len() < 6 || body[0] != 0x78 {
            return None;
        }
        let payload = &body[2..body.len() - 4];
        let mut raw = Vec::new();
        let mut rest = payload;
        loop {
            if rest.len() < 5 {
                return None;
            }
            let last = rest[0] != 0;
            let size = u16::from_le_bytes([rest[1], rest[2]]) as usize;
            let complement = u16::from_le_bytes([rest[3], rest[4]]) as usize;
            if size ^ 0xFFFF != complement {
                return None;
            }
            let block = rest.get(5..5 + size)?;
            raw.extend_from_slice(block);
            rest = &rest[5 + size..];
            if last {
                break;
            }
        }
        let stride = width as usize * 4;
        if raw.len() != height as usize * (stride + 1) {
            return None;
        }
        let mut decoded = Vec::with_capacity(raw.len());
        for row in 0..height as usize {
            let line = &raw[row * (stride + 1)..(row + 1) * (stride + 1)];
            // Filter type must be 0: nothing else was written.
            if line[0] != 0 {
                return None;
            }
            decoded.extend_from_slice(&line[1..]);
        }
        Some(decoded)
    }

    #[test]
    fn encodes_a_64_by_64_icon() {
        let pixels = gradient(64, 64);
        let png = encode_rgba(&pixels, 64, 64).expect("png");
        assert_eq!(&png[..8], &SIGNATURE);
        assert_eq!(png_size(&png), Some((64, 64)));
        assert!(chunk_crcs_valid(&png));
        assert_eq!(
            round_trip(&pixels, 64, 64).as_deref(),
            Some(pixels.as_slice())
        );
    }

    #[test]
    fn encodes_non_square_and_single_pixel_images() {
        let pixels = vec![10, 20, 30, 255, 40, 50, 60, 128];
        let png = encode_rgba(&pixels, 2, 1).expect("png");
        assert_eq!(png_size(&png), Some((2, 1)));
        assert!(chunk_crcs_valid(&png));
        assert_eq!(
            round_trip(&pixels, 2, 1).as_deref(),
            Some(pixels.as_slice())
        );

        let single = encode_rgba(&[1, 2, 3, 4], 1, 1).expect("png");
        assert_eq!(png_size(&single), Some((1, 1)));
        assert!(chunk_crcs_valid(&single));
    }

    #[test]
    fn splits_large_buffers_into_multiple_stored_blocks() {
        // Well over the 65535 byte block limit, so the encoder has to split.
        let (width, height) = (200, 200);
        let pixels = gradient(width, height);
        let png = encode_rgba(&pixels, width, height).expect("png");
        assert!(chunk_crcs_valid(&png));
        assert_eq!(
            round_trip(&pixels, width, height).as_deref(),
            Some(pixels.as_slice())
        );
    }

    #[test]
    fn rejects_dimension_mismatches() {
        let pixels = gradient(4, 4);
        assert_eq!(encode_rgba(&pixels, 4, 5), None);
        assert_eq!(encode_rgba(&pixels, 5, 4), None);
        assert_eq!(encode_rgba(&pixels[..pixels.len() - 4], 4, 4), None);
        assert_eq!(encode_rgba(&[], 0, 0), None);
        assert_eq!(encode_rgba(&pixels, 0, 4), None);
        assert_eq!(png_size(&[]), None);
        assert_eq!(png_size(&SIGNATURE), None);
        assert_eq!(png_size(b"not a png at all, but long enough!"), None);
    }

    #[test]
    fn converts_a_bottom_up_bgra_bitmap_to_top_down_rgba() {
        // Two rows of two pixels, bottom row first as GDI reports it.
        let pixels = [
            // Bottom row (becomes the second PNG row).
            0x30, 0x31, 0x32, 0xFF, 0x40, 0x41, 0x42, 0x80,
            // Top row (becomes the first PNG row).
            0x10, 0x11, 0x12, 0xFF, 0x20, 0x21, 0x22, 0x00,
        ];
        let rgba = dib_to_rgba(&pixels, 2, 2, 8, true).expect("rgba");
        assert_eq!(
            rgba,
            vec![
                0x12, 0x11, 0x10, 0xFF, 0x22, 0x21, 0x20, 0x00, 0x32, 0x31, 0x30, 0xFF, 0x42, 0x41,
                0x40, 0x80,
            ]
        );
        let png = encode_rgba(&rgba, 2, 2).expect("png");
        assert_eq!(png_size(&png), Some((2, 2)));
        assert!(chunk_crcs_valid(&png));
    }

    #[test]
    fn honours_row_padding_and_top_down_bitmaps() {
        // One row of one pixel inside a 8 byte stride.
        let pixels = [0x01, 0x02, 0x03, 0x04, 0xAA, 0xBB, 0xCC, 0xDD];
        assert_eq!(
            dib_to_rgba(&pixels, 1, 1, 8, false).as_deref(),
            Some([0x03, 0x02, 0x01, 0x04].as_slice())
        );
        assert_eq!(
            dib_to_rgba(&pixels, 1, 1, 8, true).as_deref(),
            Some([0x03, 0x02, 0x01, 0x04].as_slice())
        );
        // A top-down bitmap keeps its own row order.
        let two_rows = [
            0x11, 0x12, 0x13, 0xFF, //
            0x21, 0x22, 0x23, 0xFF,
        ];
        assert_eq!(
            dib_to_rgba(&two_rows, 1, 2, 4, false).as_deref(),
            Some([0x13, 0x12, 0x11, 0xFF, 0x23, 0x22, 0x21, 0xFF].as_slice())
        );
        assert_eq!(
            dib_to_rgba(&two_rows, 1, 2, 4, true).as_deref(),
            Some([0x23, 0x22, 0x21, 0xFF, 0x13, 0x12, 0x11, 0xFF].as_slice())
        );
    }

    #[test]
    fn rejects_dib_buffers_that_do_not_hold_the_image() {
        assert_eq!(dib_to_rgba(&[], 1, 1, 4, true), None);
        assert_eq!(dib_to_rgba(&[0; 4], 0, 1, 4, true), None);
        assert_eq!(dib_to_rgba(&[0; 4], 1, 0, 4, true), None);
        assert_eq!(
            dib_to_rgba(&[0; 4], 1, 1, 3, true),
            None,
            "stride too small"
        );
        assert_eq!(dib_to_rgba(&[0; 4], 1, 2, 4, true), None, "row missing");
        assert_eq!(
            dib_to_rgba(&[0; 8], 1, 2, usize::MAX, false),
            None,
            "row offset overflow"
        );
        assert_eq!(
            dib_to_rgba(&[0; 8], u32::MAX, 1, 8, false),
            None,
            "dimension overflow"
        );
    }

    #[test]
    fn adler_and_crc_match_known_values() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11E60398);
        assert_eq!(adler32(b"a"), 0x00620062);
        let mut table = CrcTable::default();
        table.update(b"123456789");
        assert_eq!(table.finish(), 0xCB_F4_39_26);
    }
}
