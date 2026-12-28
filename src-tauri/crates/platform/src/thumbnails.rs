//! Native video cover frames.
//!
//! The cover is decoded by the operating system's media stack, so the web
//! view can paint a thumbnail before the video element has loaded the stream.
//! Callers own the caching; this module only decodes one frame.

use std::path::Path;

/// A decoded cover frame, scaled to fit a square of the requested edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Top-down RGBA pixels, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Scales `(width, height)` down so its longest side is at most `max_edge`.
///
/// Returns `None` for empty or zero-bounded inputs. Smaller images keep their
/// original size; a cover is never upscaled.
pub fn fit_within(width: u32, height: u32, max_edge: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 || max_edge == 0 {
        return None;
    }
    let longest = width.max(height);
    if longest <= max_edge {
        return Some((width, height));
    }
    let scale = max_edge as f64 / longest as f64;
    let scaled_width = ((width as f64 * scale).round() as u32).max(1);
    let scaled_height = ((height as f64 * scale).round() as u32).max(1);
    Some((scaled_width, scaled_height))
}

pub fn video_thumbnail(path: &Path, max_edge: u32) -> Option<Thumbnail> {
    imp::video_thumbnail(path, max_edge)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{fit_within, Thumbnail};
    use std::path::Path;

    use objc2::rc::autoreleasepool;
    use objc2_av_foundation::{AVAssetImageGenerator, AVURLAsset};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
        CGImageByteOrderInfo,
    };
    use objc2_core_media::CMTime;
    use objc2_foundation::{NSString, NSURL};

    pub fn video_thumbnail(path: &Path, max_edge: u32) -> Option<Thumbnail> {
        let path = path.to_str()?;
        if max_edge == 0 {
            return None;
        }
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
            let generator = unsafe { AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset) };
            unsafe {
                generator.setAppliesPreferredTrackTransform(true);
                generator.setMaximumSize(CGSize::new(max_edge as f64, max_edge as f64));
            }
            let requested = unsafe { CMTime::new(1, 10) };
            // Generation runs on a blocking worker; asking for one frame at
            // the start is what creates a cover without playing the video.
            #[allow(deprecated)]
            let image = unsafe {
                generator.copyCGImageAtTime_actualTime_error(requested, core::ptr::null_mut())
            }
            .ok()?;
            let natural_width = CGImage::width(Some(&*image));
            let natural_height = CGImage::height(Some(&*image));
            let (width, height) = fit_within(
                u32::try_from(natural_width).ok()?,
                u32::try_from(natural_height).ok()?,
                max_edge,
            )?;
            let color_space = CGColorSpace::new_device_rgb()?;
            let mut rgba = vec![
                0u8;
                (width as usize)
                    .checked_mul(height as usize)?
                    .checked_mul(4)?
            ];
            let bitmap_info =
                CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
            let context = unsafe {
                CGBitmapContextCreate(
                    rgba.as_mut_ptr().cast(),
                    width as usize,
                    height as usize,
                    8,
                    width as usize * 4,
                    Some(&*color_space),
                    bitmap_info,
                )
            }?;
            CGContext::draw_image(
                Some(&*context),
                CGRect::new(
                    CGPoint::new(0.0, 0.0),
                    CGSize::new(width as f64, height as f64),
                ),
                Some(&*image),
            );
            Some(Thumbnail {
                width,
                height,
                rgba,
            })
        })
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{fit_within, Thumbnail};
    use std::path::Path;

    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY,
    };

    pub fn video_thumbnail(path: &Path, max_edge: u32) -> Option<Thumbnail> {
        let path = path.to_str()?;
        if max_edge == 0 {
            return None;
        }
        unsafe {
            // Thumbnail providers are COM objects. Initialise this worker
            // thread once per call and balance it again below.
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let initialized = init.is_ok();
            let result = thumbnail_for(path, max_edge);
            if initialized {
                CoUninitialize();
            }
            result
        }
    }

    unsafe fn thumbnail_for(path: &str, max_edge: u32) -> Option<Thumbnail> {
        let wide = HSTRING::from(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let bitmap = factory
            .GetImage(
                SIZE {
                    cx: max_edge as i32,
                    cy: max_edge as i32,
                },
                SIIGBF_THUMBNAILONLY,
            )
            .ok()?;
        let result = bitmap_to_thumbnail(bitmap, max_edge);
        let _ = DeleteObject(bitmap.into());
        result
    }

    unsafe fn bitmap_to_thumbnail(bitmap: HBITMAP, max_edge: u32) -> Option<Thumbnail> {
        if bitmap.is_invalid() {
            return None;
        }
        let mut description = BITMAP::default();
        let written = GetObjectW(
            bitmap.into(),
            core::mem::size_of::<BITMAP>() as i32,
            Some(&mut description as *mut BITMAP as *mut core::ffi::c_void),
        );
        if (written as usize) < core::mem::size_of::<BITMAP>() {
            return None;
        }
        let raw_width = description.bmWidth.max(0) as u32;
        let raw_height = description.bmHeight.unsigned_abs();
        fit_within(raw_width, raw_height, max_edge)?;

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: raw_width as i32,
                // Negative height asks GDI for a top-down bitmap, matching
                // the byte order `dib_to_rgba` expects with `bottom_up=false`.
                biHeight: -(raw_height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let stride = (raw_width as usize).checked_mul(4)?;
        let mut pixels = vec![0u8; stride.checked_mul(raw_height as usize)?];
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            raw_height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        let rgba = crate::png::dib_to_rgba(&pixels, raw_width, raw_height, stride, false)?;
        Some(Thumbnail {
            width: raw_width,
            height: raw_height,
            rgba,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::Thumbnail;
    use std::path::Path;

    pub fn video_thumbnail(_path: &Path, _max_edge: u32) -> Option<Thumbnail> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_down_preserving_aspect_and_never_upscales() {
        assert_eq!(fit_within(1920, 1080, 480), Some((480, 270)));
        assert_eq!(fit_within(1080, 1920, 480), Some((270, 480)));
        assert_eq!(fit_within(480, 270, 480), Some((480, 270)));
        assert_eq!(fit_within(320, 180, 480), Some((320, 180)));
        assert_eq!(fit_within(1001, 1, 480), Some((480, 1)));
        assert_eq!(fit_within(0, 100, 480), None);
        assert_eq!(fit_within(100, 0, 480), None);
        assert_eq!(fit_within(100, 100, 0), None);
    }

    #[test]
    fn missing_or_unsupported_paths_yield_no_thumbnail() {
        assert!(video_thumbnail(Path::new("/definitely/not/a/video.mp4"), 480).is_none());
    }
}
