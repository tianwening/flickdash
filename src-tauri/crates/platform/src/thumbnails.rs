//! Native video cover frames.
//!
//! Decoding runs inside an isolated helper subprocess
//! (`--flickdash-thumbnail-helper`) so malformed media files, codec bugs,
//! third-party Windows shell extensions, or decoder caches never crash or bloat
//! the main launcher process. Callers own caching; this module only decodes one
//! frame.

use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "windows", test))]
use std::io::{self, Read, Write};
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::{Command, Stdio};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::sync::mpsc;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::time::{Duration, Instant};

pub const THUMBNAIL_HELPER_ARG: &str = "--flickdash-thumbnail-helper";

#[cfg(any(target_os = "macos", target_os = "windows", test))]
const PROTOCOL_VERSION: u8 = 1;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const STATUS_EMPTY: u8 = 0;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const STATUS_RGBA: u8 = 1;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const MAX_THUMBNAIL_EDGE: u32 = 1024;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const MAX_PATH_BYTES: usize = 32 * 1024;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
const MAX_RGBA_BYTES: usize = (MAX_THUMBNAIL_EDGE as usize) * (MAX_THUMBNAIL_EDGE as usize) * 4;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const HELPER_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(any(target_os = "macos", target_os = "windows"))]
const POLL_SLICE: Duration = Duration::from_millis(20);

#[cfg(any(target_os = "macos", target_os = "windows"))]
static ACTIVE_HELPER_PID: AtomicU32 = AtomicU32::new(0);
#[cfg(any(target_os = "macos", target_os = "windows"))]
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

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

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn write_request(writer: &mut impl Write, path: &Path, max_edge: u32) -> io::Result<()> {
    let path_text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "non-utf8 path"))?;
    let path_bytes = path_text.as_bytes();
    if path_bytes.is_empty() || path_bytes.len() > MAX_PATH_BYTES || max_edge == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid thumbnail request",
        ));
    }
    let capped_edge = max_edge.min(MAX_THUMBNAIL_EDGE);
    let path_len = path_bytes.len() as u32;
    writer.write_all(&[PROTOCOL_VERSION])?;
    writer.write_all(&capped_edge.to_le_bytes())?;
    writer.write_all(&path_len.to_le_bytes())?;
    writer.write_all(path_bytes)?;
    writer.flush()
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn read_request(reader: &mut impl Read) -> io::Result<(PathBuf, u32)> {
    let mut header = [0u8; 9];
    reader.read_exact(&mut header)?;
    if header[0] != PROTOCOL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported thumbnail protocol version",
        ));
    }
    let max_edge = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
    let path_len = u32::from_le_bytes([header[5], header[6], header[7], header[8]]) as usize;
    if max_edge == 0 || max_edge > MAX_THUMBNAIL_EDGE || path_len == 0 || path_len > MAX_PATH_BYTES
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid thumbnail request parameters",
        ));
    }
    let mut path_bytes = vec![0u8; path_len];
    reader.read_exact(&mut path_bytes)?;
    let path_text = String::from_utf8(path_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 path"))?;
    Ok((PathBuf::from(path_text), max_edge))
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn write_response(writer: &mut impl Write, thumbnail: Option<&Thumbnail>) -> io::Result<()> {
    match thumbnail {
        None => {
            writer.write_all(&[PROTOCOL_VERSION, STATUS_EMPTY])?;
        }
        Some(frame) => {
            let expected_len = (frame.width as usize)
                .checked_mul(frame.height as usize)
                .and_then(|pixels| pixels.checked_mul(4))
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "size overflow"))?;
            if frame.width == 0
                || frame.height == 0
                || frame.width > MAX_THUMBNAIL_EDGE
                || frame.height > MAX_THUMBNAIL_EDGE
                || expected_len > MAX_RGBA_BYTES
                || frame.rgba.len() != expected_len
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid thumbnail frame",
                ));
            }
            writer.write_all(&[PROTOCOL_VERSION, STATUS_RGBA])?;
            writer.write_all(&frame.width.to_le_bytes())?;
            writer.write_all(&frame.height.to_le_bytes())?;
            writer.write_all(&frame.rgba)?;
        }
    }
    writer.flush()
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn read_response(reader: &mut impl Read, max_edge: u32) -> io::Result<Option<Thumbnail>> {
    let mut header = [0u8; 2];
    reader.read_exact(&mut header)?;
    if header[0] != PROTOCOL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported thumbnail response version",
        ));
    }
    match header[1] {
        STATUS_EMPTY => Ok(None),
        STATUS_RGBA => {
            let mut dims = [0u8; 8];
            reader.read_exact(&mut dims)?;
            let width = u32::from_le_bytes([dims[0], dims[1], dims[2], dims[3]]);
            let height = u32::from_le_bytes([dims[4], dims[5], dims[6], dims[7]]);
            let cap = max_edge.min(MAX_THUMBNAIL_EDGE);
            if width == 0 || height == 0 || width > cap || height > cap {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "thumbnail dimensions out of bounds",
                ));
            }
            let byte_len = (width as usize)
                .checked_mul(height as usize)
                .and_then(|pixels| pixels.checked_mul(4))
                .filter(|len| *len <= MAX_RGBA_BYTES)
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "thumbnail size out of bounds")
                })?;
            let mut rgba = vec![0u8; byte_len];
            reader.read_exact(&mut rgba)?;
            Ok(Some(Thumbnail {
                width,
                height,
                rgba,
            }))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown thumbnail response status",
        )),
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn run_helper_once(
    reader: &mut impl Read,
    writer: &mut impl Write,
    decode: impl FnOnce(&Path, u32) -> Option<Thumbnail>,
) -> io::Result<()> {
    let (path, max_edge) = read_request(reader)?;
    let frame = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode(&path, max_edge)))
        .ok()
        .flatten();
    if let Err(err) = write_response(writer, frame.as_ref()) {
        if err.kind() == io::ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(err);
    }
    Ok(())
}

/// Runs the isolated native video thumbnail helper when spawned with
/// [`THUMBNAIL_HELPER_ARG`]. Must be checked before Tauri starts.
pub fn run_thumbnail_helper_if_requested() -> Option<i32> {
    if !std::env::args()
        .skip(1)
        .any(|arg| arg == THUMBNAIL_HELPER_ARG)
    {
        return None;
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let outcome = std::panic::catch_unwind(|| {
            let stdin = io::stdin();
            let stdout = io::stdout();
            let mut reader = io::BufReader::new(stdin.lock());
            let mut writer = io::BufWriter::new(stdout.lock());
            run_helper_once(&mut reader, &mut writer, imp::video_thumbnail_in_process)
        });
        Some(match outcome {
            Ok(Ok(())) => 0,
            Ok(Err(_)) | Err(_) => 1,
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Some(1)
    }
}

/// Stops any running video thumbnail helper subprocess when the launcher exits.
pub fn shutdown_thumbnail_helper() {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        SHUTTING_DOWN.store(true, Ordering::SeqCst);
        let pid = ACTIVE_HELPER_PID.swap(0, Ordering::SeqCst);
        if pid != 0 {
            let _ = crate::processes::kill_process(pid, true);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run_thumbnail_command(
    mut command: Command,
    path: &Path,
    max_edge: u32,
    timeout: Duration,
) -> Option<Thumbnail> {
    let capped_edge = max_edge.min(MAX_THUMBNAIL_EDGE);
    if capped_edge == 0 || SHUTTING_DOWN.load(Ordering::Acquire) {
        return None;
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let pid = child.id();
    ACTIVE_HELPER_PID.store(pid, Ordering::SeqCst);
    let write_ok = write_request(&mut stdin, path, capped_edge).is_ok();
    drop(stdin);
    if !write_ok {
        let _ = child.kill();
        let _ = child.wait();
        let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
        return None;
    }
    let (sender, receiver) = mpsc::sync_channel::<io::Result<Option<Thumbnail>>>(1);
    let reader = std::thread::Builder::new()
        .name("flickdash-thumbnail-reader".into())
        .spawn(move || {
            let mut buffered = io::BufReader::new(stdout);
            let _ = sender.send(read_response(&mut buffered, capped_edge));
        })
        .ok();
    let Some(reader) = reader else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
        return None;
    };
    let deadline = Instant::now() + timeout;
    let outcome = loop {
        if SHUTTING_DOWN.load(Ordering::Acquire) || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        let slice = POLL_SLICE.min(deadline.saturating_duration_since(Instant::now()));
        match receiver.recv_timeout(slice) {
            Ok(Ok(frame)) => {
                let status = child.wait().ok();
                break if status.is_some_and(|code| code.success()) {
                    frame
                } else {
                    None
                };
            }
            Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        }
    };
    let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
    drop(receiver);
    let _ = reader.join();
    outcome
}

pub fn video_thumbnail(path: &Path, max_edge: u32) -> Option<Thumbnail> {
    if max_edge == 0 || !path.is_file() {
        return None;
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let executable = std::env::current_exe().ok()?;
        let mut command = Command::new(executable);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW.0);
        }
        command.arg(THUMBNAIL_HELPER_ARG);
        run_thumbnail_command(command, path, max_edge, HELPER_TIMEOUT)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        None
    }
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

    pub(super) fn video_thumbnail_in_process(path: &Path, max_edge: u32) -> Option<Thumbnail> {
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
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY,
    };

    pub(super) fn video_thumbnail_in_process(path: &Path, max_edge: u32) -> Option<Thumbnail> {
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

    #[test]
    fn protocol_round_trips_rgba_and_rejects_malformed_frames() {
        let mut req_wire = Vec::new();
        write_request(&mut req_wire, Path::new("/tmp/clip.mp4"), 480).unwrap();
        let expected = Thumbnail {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        };
        let mut resp_wire = Vec::new();
        run_helper_once(
            &mut io::Cursor::new(req_wire),
            &mut resp_wire,
            |path, edge| {
                assert_eq!(path, Path::new("/tmp/clip.mp4"));
                assert_eq!(edge, 480);
                Some(expected.clone())
            },
        )
        .unwrap();
        assert_eq!(
            read_response(&mut io::Cursor::new(resp_wire), 480).unwrap(),
            Some(expected)
        );

        assert!(read_response(&mut io::Cursor::new(vec![99, STATUS_EMPTY]), 480).is_err());
        assert!(read_response(&mut io::Cursor::new(vec![PROTOCOL_VERSION, 7]), 480).is_err());
        let mut oversized = vec![PROTOCOL_VERSION, STATUS_RGBA];
        oversized.extend_from_slice(&500u32.to_le_bytes());
        oversized.extend_from_slice(&10u32.to_le_bytes());
        assert!(read_response(&mut io::Cursor::new(oversized), 480).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn crashing_hanging_and_malformed_thumbnail_helpers_degrade_safely() {
        let mut crash = Command::new("/bin/sh");
        crash.args(["-c", "kill -BUS $$"]);
        assert!(
            run_thumbnail_command(crash, Path::new("/tmp/a.mp4"), 480, Duration::from_secs(2))
                .is_none()
        );

        let mut hang = Command::new("/bin/sleep");
        hang.arg("10");
        let started = Instant::now();
        assert!(run_thumbnail_command(
            hang,
            Path::new("/tmp/a.mp4"),
            480,
            Duration::from_millis(120)
        )
        .is_none());
        assert!(started.elapsed() < Duration::from_secs(2));

        let mut garbage = Command::new("/bin/sh");
        garbage.args(["-c", "cat >/dev/null; printf '\\377\\377'"]);
        assert!(run_thumbnail_command(
            garbage,
            Path::new("/tmp/a.mp4"),
            480,
            Duration::from_secs(2)
        )
        .is_none());

        let mut ok_cmd = Command::new("/bin/sh");
        ok_cmd.args([
            "-c",
            "cat >/dev/null; printf '\\001\\001\\001\\000\\000\\000\\001\\000\\000\\000\\012\\024\\036\\377'",
        ]);
        assert_eq!(
            run_thumbnail_command(ok_cmd, Path::new("/tmp/a.mp4"), 480, Duration::from_secs(2)),
            Some(Thumbnail {
                width: 1,
                height: 1,
                rgba: vec![10, 20, 30, 255],
            })
        );
    }
}
