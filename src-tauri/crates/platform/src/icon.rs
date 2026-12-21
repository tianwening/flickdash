//! Pure geometry and layout maths behind the platform icon extraction.
//!
//! Windows renders an icon through GDI into a device independent bitmap and
//! then hands the pixels to [`crate::png`]. Both ends of that pipeline are
//! FFI, but the numbers they need — the row stride GDI expects, the size of
//! the image buffer, and the rectangle an icon is scaled into — are plain
//! arithmetic. Keeping them here means a wrong stride shows up as a failed
//! test instead of as a garbled icon that only appears on a Windows machine.

use crate::ICON_SIZE;

/// Size, in pixels, that icons are drawn and encoded at.
pub const TARGET_SIZE: u32 = ICON_SIZE;

/// Layout of a 24 or 32 bpp device independent bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DibLayout {
    pub width: u32,
    pub height: u32,
    /// Bytes per row. GDI rounds every row up to a multiple of four, so this
    /// is usually larger than `width * bytes_per_pixel`.
    pub stride: usize,
    /// Size of the pixel buffer: `stride * height`.
    pub size_image: usize,
}

impl DibLayout {
    /// Builds the layout for an uncompressed bitmap of the given depth.
    ///
    /// Only 24 and 32 bits per pixel are supported: those are the depths the
    /// icon path draws into, and every other depth needs a colour table that
    /// this crate has no reason to write.
    pub fn new(width: u32, height: u32, bits_per_pixel: u16) -> Option<Self> {
        if width == 0 || height == 0 || !matches!(bits_per_pixel, 24 | 32) {
            return None;
        }
        let bits_per_row = (width as usize).checked_mul(bits_per_pixel as usize)?;
        // Round the row up to a 32 bit boundary, which is what GDI requires.
        let stride = bits_per_row.div_ceil(32).checked_mul(4)?;
        let size_image = stride.checked_mul(height as usize)?;
        Some(Self {
            width,
            height,
            stride,
            size_image,
        })
    }

    /// The 32 bpp layout the icon path uses, sized for [`TARGET_SIZE`].
    pub fn target() -> Option<Self> {
        Self::new(TARGET_SIZE, TARGET_SIZE, 32)
    }
}

/// Rectangle an icon is drawn into, as `(x, y, width, height)`.
///
/// Icons are not always the size we want: the shell hands back 32x32 for a
/// "large" icon at standard DPI, and 48x48 or more when the display is scaled
/// up. Leaving one at its natural size would make it appear half the height of
/// its neighbours in the result list, so the icon is scaled until its longer
/// side reaches the target box, keeping its aspect ratio, and is then centred.
pub fn icon_destination(natural: Option<(u32, u32)>) -> (i32, i32, i32, i32) {
    let target = TARGET_SIZE as i32;
    let Some((width, height)) = natural.filter(|(width, height)| *width > 0 && *height > 0) else {
        return (0, 0, target, target);
    };
    let width = width as i32;
    let height = height as i32;
    let (drawn_width, drawn_height) = if width >= height {
        (target, scaled_side(height, width, target))
    } else {
        (scaled_side(width, height, target), target)
    };
    (
        (target - drawn_width) / 2,
        (target - drawn_height) / 2,
        drawn_width,
        drawn_height,
    )
}

/// Scales `shorter` by the same factor that takes `longer` to `target`, never
/// returning zero: a 1 pixel side still has to be drawn as something.
fn scaled_side(shorter: i32, longer: i32, target: i32) -> i32 {
    let scaled = (i64::from(shorter) * i64::from(target)) / i64::from(longer);
    i32::try_from(scaled).unwrap_or(target).clamp(1, target)
}

/// Natural size of an icon, from the bitmaps `GetIconInfo` reports.
///
/// A colour icon carries an X bitmap at the icon's own size. A monochrome icon
/// has no colour bitmap at all, and its mask bitmap stacks the AND mask above
/// the XOR mask, so it is twice as tall as the icon: reading that height
/// literally would draw the icon squashed into half its height.
pub fn icon_natural_size(
    color: Option<(u32, u32)>,
    mask: Option<(u32, u32)>,
) -> Option<(u32, u32)> {
    if let Some((width, height)) = color.filter(|(width, height)| *width > 0 && *height > 0) {
        return Some((width, height));
    }
    let (width, height) = mask.filter(|(width, height)| *width > 0 && *height > 0)?;
    // Only a mask that is exactly twice as tall as it is wide can be a stacked
    // pair; anything else is reported as it is rather than guessed at.
    let height = if height == width * 2 { width } else { height };
    Some((width, height))
}

/// Which GDI bitmaps the caller has to release after `GetIconInfo`.
///
/// The call transfers ownership of both bitmaps, so each has to be deleted
/// once. A monochrome icon can report the same handle in both fields, and
/// deleting that handle twice corrupts the GDI handle table, so duplicates are
/// collapsed. Null handles are never returned.
pub fn icon_bitmaps_to_release(color: usize, mask: usize) -> Vec<usize> {
    let mut handles = Vec::with_capacity(2);
    for handle in [color, mask] {
        if handle != 0 && !handles.contains(&handle) {
            handles.push(handle);
        }
    }
    handles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_colour_bitmap_and_halves_a_stacked_mask() {
        assert_eq!(
            icon_natural_size(Some((32, 32)), Some((32, 32))),
            Some((32, 32))
        );
        assert_eq!(icon_natural_size(Some((64, 48)), None), Some((64, 48)));
        assert_eq!(icon_natural_size(None, Some((32, 64))), Some((32, 32)));
        assert_eq!(icon_natural_size(None, Some((16, 16))), Some((16, 16)));
        assert_eq!(icon_natural_size(None, Some((48, 32))), Some((48, 32)));
        assert_eq!(
            icon_natural_size(Some((0, 0)), Some((32, 64))),
            Some((32, 32))
        );
        assert_eq!(icon_natural_size(None, None), None);
        assert_eq!(icon_natural_size(None, Some((0, 0))), None);
    }

    #[test]
    fn releases_each_bitmap_once() {
        assert_eq!(icon_bitmaps_to_release(0x10, 0x20), vec![0x10, 0x20]);
        assert_eq!(
            icon_bitmaps_to_release(0x10, 0x10),
            vec![0x10],
            "the same handle must not be deleted twice"
        );
        assert_eq!(icon_bitmaps_to_release(0, 0x20), vec![0x20]);
        assert_eq!(icon_bitmaps_to_release(0x10, 0), vec![0x10]);
        assert_eq!(icon_bitmaps_to_release(0, 0), Vec::<usize>::new());
    }

    /// Both platforms promise the same icon size to the front end, and each
    /// keeps its own constant for the platform API it has to call. This ties
    /// them together so one cannot drift away from the other.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_macos_icon_size_matches_the_target() {
        assert_eq!(crate::macos::ICON_SIZE, TARGET_SIZE as f64);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_shell_is_asked_for_the_target_size() {
        assert_eq!(crate::windows::REQUESTED_ICON_SIZE, TARGET_SIZE);
    }

    #[test]
    fn rounds_the_row_stride_up_to_four_bytes() {
        let layout = DibLayout::new(64, 64, 32).expect("layout");
        assert_eq!(layout.stride, 256);
        assert_eq!(layout.size_image, 256 * 64);

        let layout = DibLayout::new(65, 1, 32).expect("layout");
        assert_eq!(layout.stride, 260);
        assert_eq!(layout.size_image, 260);

        // 24 bpp rows need padding once the width is not a multiple of four.
        let layout = DibLayout::new(1, 1, 24).expect("layout");
        assert_eq!(layout.stride, 4);
        let layout = DibLayout::new(4, 3, 24).expect("layout");
        assert_eq!(layout.stride, 12);
        assert_eq!(layout.size_image, 36);
    }

    #[test]
    fn rejects_sizes_and_depths_it_cannot_lay_out() {
        assert_eq!(DibLayout::new(0, 64, 32), None);
        assert_eq!(DibLayout::new(64, 0, 32), None);
        assert_eq!(DibLayout::new(64, 64, 16), None);
        assert_eq!(DibLayout::new(64, 64, 8), None);
        assert_eq!(DibLayout::new(64, 64, 0), None);
        assert_eq!(DibLayout::new(u32::MAX, u32::MAX, 32), None);
    }

    #[test]
    fn the_target_layout_feeds_the_png_encoder() {
        let layout = DibLayout::target().expect("layout");
        assert_eq!((layout.width, layout.height), (64, 64));
        let pixels = vec![0u8; layout.size_image];
        let png = crate::png::encode_rgba(
            &crate::png::dib_to_rgba(&pixels, layout.width, layout.height, layout.stride, true)
                .expect("rgba"),
            layout.width,
            layout.height,
        )
        .expect("png");
        assert_eq!(crate::png::png_size(&png), Some((64, 64)));
    }

    #[test]
    fn scales_to_fill_the_box_and_keeps_the_aspect_ratio() {
        assert_eq!(icon_destination(Some((32, 32))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((64, 64))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((48, 48))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((256, 256))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((128, 64))), (0, 16, 64, 32));
        assert_eq!(icon_destination(Some((64, 128))), (16, 0, 32, 64));
        assert_eq!(icon_destination(Some((3, 1))), (0, 21, 64, 21));
        assert_eq!(icon_destination(Some((1, 3))), (21, 0, 21, 64));
    }

    #[test]
    fn fills_the_box_when_the_size_is_unknown_or_degenerate() {
        assert_eq!(icon_destination(None), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((0, 0))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((1, 0))), (0, 0, 64, 64));
        assert_eq!(icon_destination(Some((0, 64))), (0, 0, 64, 64));
    }

    #[test]
    fn every_icon_size_yields_a_drawable_centred_rectangle() {
        for side in 1..=512u32 {
            for (width, height) in [(side, 1), (1, side), (side, side)] {
                let (x, y, drawn_width, drawn_height) = icon_destination(Some((width, height)));
                assert!(drawn_width > 0, "{width}x{height} drew nothing");
                assert!(drawn_height > 0, "{width}x{height} drew nothing");
                assert!(drawn_width <= 64 && drawn_height <= 64);
                assert!(x >= 0 && y >= 0);
                assert!(x + drawn_width <= 64);
                assert!(y + drawn_height <= 64);
                assert_eq!(
                    drawn_width.max(drawn_height),
                    64,
                    "the longer side should reach the box"
                );
            }
        }
    }
}
