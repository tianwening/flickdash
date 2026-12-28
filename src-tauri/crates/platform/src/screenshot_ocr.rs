//! Local OCR adapters. Callers supply bounded image bytes, never raw shell input.

use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const MAX_TEXT_BYTES: usize = 16 * 1024;
const MAX_IMAGE_PIXELS: u64 = 30_000_000;

pub struct Engine(imp::Engine);

impl Engine {
    pub fn detect() -> Option<Self> {
        imp::Engine::detect().map(Self)
    }

    pub fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
        let (width, height) = crate::png_size(&bytes).or_else(|| jpeg_dimensions(&bytes))?;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
            return None;
        }
        self.0.recognize(bytes)
    }
}

pub fn has_capture_metadata(path: &Path) -> bool {
    imp::has_capture_metadata(path)
}

pub fn open_local_image(path: &Path) -> std::io::Result<std::fs::File> {
    imp::open_local_image(path)
}

fn jpeg_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let mut bytes = data.strip_prefix(&[0xff, 0xd8])?;
    while bytes.first() == Some(&0xff) {
        bytes = bytes
            .iter()
            .position(|&byte| byte != 0xff)
            .map(|n| &bytes[n..])?;
        let (&marker, segment) = bytes.split_first()?;
        // Image data follows SOS. Dimension headers must precede it.
        if matches!(marker, 0xd9 | 0xda) {
            return None;
        }
        let length = usize::from(u16::from_be_bytes(segment.get(..2)?.try_into().ok()?));
        if length < 2 {
            return None;
        }
        let segment_head = segment.get(..length)?;
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let height = u16::from_be_bytes(segment_head.get(3..5)?.try_into().ok()?);
            let width = u16::from_be_bytes(segment_head.get(5..7)?.try_into().ok()?);
            return Some((width.into(), height.into()));
        }
        bytes = &segment[length..];
    }
    None
}

#[cfg(target_os = "macos")]
mod imp {
    use super::MAX_TEXT_BYTES;
    use objc2::rc::{autoreleasepool, Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSString};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    #[link(name = "Vision", kind = "framework")]
    extern "C" {}
    #[link(name = "CoreML", kind = "framework")]
    extern "C" {}

    pub struct Engine {
        request_class: &'static AnyClass,
        handler_class: &'static AnyClass,
    }

    impl Engine {
        pub fn detect() -> Option<Self> {
            Some(Self {
                request_class: AnyClass::get(c"VNRecognizeTextRequest")?,
                handler_class: AnyClass::get(c"VNImageRequestHandler")?,
            })
        }

        pub fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
            autoreleasepool(|_| self.recognize_in_pool(bytes))
        }

        fn recognize_in_pool(&self, bytes: Vec<u8>) -> Option<String> {
            let data = NSData::from_vec(bytes);
            let options = NSDictionary::<NSString, AnyObject>::new();
            // SAFETY: These are public Vision initializers with the same ABI
            // as their Objective-C declarations. The OS classes were resolved
            // at detection time to allow unavailable hosts to fall back.
            let request: Retained<AnyObject> = unsafe { msg_send![self.request_class, new] };
            let handler: Allocated<AnyObject> = unsafe { msg_send![self.handler_class, alloc] };
            let handler: Option<Retained<AnyObject>> =
                unsafe { msg_send![handler, initWithData: &*data, options: &*options] };
            let handler = handler?;
            unsafe { self.configure_languages(&request) };
            unsafe { configure_compute_device(&request) };
            let requests = NSArray::from_slice(&[&*request]);
            let mut error: Option<Retained<NSError>> = None;
            let success: Bool =
                unsafe { msg_send![&*handler, performRequests: &*requests, error: &mut error] };
            if !success.as_bool() {
                return None;
            }
            let results: Option<Retained<NSArray<AnyObject>>> =
                unsafe { msg_send![&*request, results] };
            let mut text = String::new();
            if let Some(results) = results {
                for observation in results.iter() {
                    let candidates: Retained<NSArray<AnyObject>> =
                        unsafe { msg_send![&*observation, topCandidates: 1usize] };
                    let Some(candidate) = candidates.firstObject() else {
                        continue;
                    };
                    let text_line: Retained<NSString> = unsafe { msg_send![&*candidate, string] };
                    let line = text_line.to_string();
                    let remaining = (MAX_TEXT_BYTES - text.len()).saturating_sub(1);
                    let mut end = remaining.min(line.len());
                    while !line.is_char_boundary(end) {
                        end -= 1;
                    }
                    text.push_str(&line[..end]);
                    text.push('\n');
                    if line.len() >= remaining {
                        break;
                    }
                }
            }
            Some(text)
        }

        unsafe fn configure_languages(&self, request: &AnyObject) {
            let auto: Bool =
                msg_send![request, respondsToSelector: sel!(setAutomaticallyDetectsLanguage:)];
            if auto.as_bool() {
                let _: () = msg_send![request, setAutomaticallyDetectsLanguage: Bool::YES];
            }
            let supports: Bool = msg_send![request, respondsToSelector: sel!(supportedRecognitionLanguagesAndReturnError:)];
            if supports.as_bool() {
                let mut error: Option<Retained<NSError>> = None;
                let result: Option<Retained<NSArray<NSString>>> =
                    msg_send![request, supportedRecognitionLanguagesAndReturnError: &mut error];
                if let Some(supported) = result {
                    let languages: Vec<_> = supported
                        .iter()
                        .filter(|language| {
                            matches!(
                                language.to_string().as_str(),
                                "zh-Hans" | "zh-Hant" | "en-US"
                            )
                        })
                        .collect();
                    if !languages.is_empty() {
                        let list = NSArray::from_retained_slice(&languages);
                        let _: () = msg_send![request, setRecognitionLanguages: &*list];
                    }
                }
            }
        }
    }

    unsafe fn configure_compute_device(request: &AnyObject) {
        // Vision's accelerated text detector can wait indefinitely on the
        // Neural Engine in virtualized or unavailable-device contexts. Use
        // a supported CPU device for each stage on the background worker.
        let _: () = msg_send![request, setUsesCPUOnly: Bool::YES];
        let supports: Bool = msg_send![request, respondsToSelector: sel!(supportedComputeStageDevicesAndReturnError:)];
        if !supports.as_bool() {
            return;
        }
        let Some(cpu_class) = AnyClass::get(c"MLCPUComputeDevice") else {
            return;
        };
        let mut error: Option<Retained<NSError>> = None;
        let devices: Option<Retained<NSDictionary<NSString, NSArray<AnyObject>>>> =
            msg_send![request, supportedComputeStageDevicesAndReturnError: &mut error];
        if let Some(stages) = devices {
            for stage in stages.keys() {
                if let Some(supported) = stages.objectForKey(&stage) {
                    if let Some(device) = supported.iter().find(|device| {
                        let is_cpu: Bool = msg_send![&**device, isKindOfClass: cpu_class];
                        is_cpu.as_bool()
                    }) {
                        let _: () = msg_send![request, setComputeDevice: &*device, forComputeStage: &*stage];
                    }
                }
            }
        }
    }

    pub fn open_local_image(path: &Path) -> std::io::Result<std::fs::File> {
        use std::fs::OpenOptions;
        use std::io;
        use std::mem::MaybeUninit;
        use std::os::unix::fs::OpenOptionsExt;

        // Darwin sys/stat.h. Reading a dataless placeholder could fetch it
        // from a cloud provider, which screenshot indexing must not trigger.
        const SF_DATALESS: libc::c_uint = 0x4000_0000;
        let c_path =
            CString::new(path.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let mut info = MaybeUninit::<libc::stat>::uninit();
        // SAFETY: lstat initializes the provided buffer when it succeeds.
        if unsafe { libc::lstat(c_path.as_ptr(), info.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if unsafe { info.assume_init() }.st_flags & SF_DATALESS != 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }

    pub fn has_capture_metadata(path: &Path) -> bool {
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: query the attribute length only on a NUL-terminated path.
        unsafe {
            libc::getxattr(
                path.as_ptr(),
                c"com.apple.metadata:kMDItemIsScreenCapture".as_ptr(),
                ptr::null_mut(),
                0,
                0,
                libc::XATTR_NOFOLLOW,
            ) > 0
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::MAX_TEXT_BYTES;
    use std::io::{self, Read, Write};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    // Windows.Media.Ocr requires package identity and isn't supported in the
    // NSIS/MSI builds. Use a locally installed executable directly with pipes.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const TIMEOUT: Duration = Duration::from_secs(15);

    pub struct Engine {
        executable: PathBuf,
        languages: String,
    }

    impl Engine {
        pub fn detect() -> Option<Self> {
            ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
                .into_iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from)
                .filter(|root| root.is_absolute())
                .find_map(|root| {
                    let folder = root.join("Tesseract-OCR");
                    let executable = folder.join("tesseract.exe");
                    if !executable.is_file() {
                        return None;
                    }
                    let data = folder.join("tessdata");
                    let languages = ["eng", "chi_sim", "chi_tra"]
                        .into_iter()
                        .filter(|language| data.join(format!("{language}.traineddata")).is_file())
                        .collect::<Vec<_>>()
                        .join("+");
                    if languages.is_empty() {
                        return None;
                    }
                    Some(Self {
                        executable,
                        languages,
                    })
                })
        }

        pub fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
            let mut child = Command::new(&self.executable)
                .args(["stdin", "stdout", "-l", &self.languages])
                .arg("--tessdata-dir")
                .arg(self.executable.parent()?.join("tessdata"))
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut stdin = child.stdin.take()?;
            let mut stdout = child.stdout.take()?;
            thread::scope(|scope| {
                let writer = scope.spawn(move || stdin.write_all(&bytes));
                let reader = scope.spawn(move || -> io::Result<_> {
                    let mut output = Vec::new();
                    stdout
                        .by_ref()
                        .take(MAX_TEXT_BYTES as u64)
                        .read_to_end(&mut output)?;
                    io::copy(&mut stdout, &mut io::sink())?;
                    Ok(output)
                });
                let start = Instant::now();
                let success = loop {
                    match child.try_wait() {
                        Ok(Some(status)) => break status.success(),
                        Ok(None) if start.elapsed() < TIMEOUT => {
                            thread::sleep(Duration::from_millis(20))
                        }
                        _ => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break false;
                        }
                    }
                };
                writer.join().ok()?.ok()?;
                let output = reader.join().ok()?.ok()?;
                success.then(|| String::from_utf8_lossy(&output).into_owned())
            })
        }
    }

    pub fn has_capture_metadata(_path: &Path) -> bool {
        false
    }

    pub fn open_local_image(path: &Path) -> io::Result<std::fs::File> {
        use std::fs::OpenOptions;
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_FLAG_OPEN_REPARSE_POINT,
        };

        let skip = FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        if std::fs::symlink_metadata(path)?.file_attributes() & skip.0 != 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use std::path::Path;

    pub struct Engine;

    impl Engine {
        pub fn detect() -> Option<Self> {
            None
        }

        pub fn recognize(&self, _: Vec<u8>) -> Option<String> {
            None
        }
    }

    pub fn has_capture_metadata(_path: &Path) -> bool {
        false
    }

    pub fn open_local_image(_path: &Path) -> std::io::Result<std::fs::File> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::jpeg_dimensions;

    #[test]
    fn reads_dimensions_before_decoding_a_jpeg() {
        let jpeg_header = [0xff, 0xd8, 0xff, 0xc0, 0, 7, 8, 0, 20, 0, 40];
        assert_eq!(jpeg_dimensions(&jpeg_header), Some((40, 20)));
        for len in 0..jpeg_header.len() {
            assert_eq!(jpeg_dimensions(&jpeg_header[..len]), None);
        }
        assert_eq!(jpeg_dimensions(&[0xff, 0xd8, 0xff, 0xda, 0, 50]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn recognizes_synthetic_image_with_apple_vision() {
        let hello = [
            [17, 17, 17, 31, 17, 17, 17],
            [31, 16, 16, 30, 16, 16, 31],
            [16, 16, 16, 16, 16, 16, 31],
            [16, 16, 16, 16, 16, 16, 31],
            [14, 17, 17, 17, 17, 17, 14],
        ];
        let width = 288;
        let height = 96;
        let mut pixels = vec![255; width * height * 4];
        for (letter, rows) in hello.iter().enumerate() {
            for (row, pattern) in rows.iter().enumerate() {
                for column in 0..5 {
                    if pattern & (1 << (4 - column)) == 0 {
                        continue;
                    }
                    for y in 0..8 {
                        for x in 0..8 {
                            let pixel =
                                ((20 + row * 8 + y) * width + 24 + letter * 48 + column * 8 + x)
                                    * 4;
                            pixels[pixel..pixel + 3].fill(0);
                        }
                    }
                }
            }
        }
        let image = crate::encode_rgba(&pixels, width as u32, height as u32).unwrap();
        let engine = super::Engine::detect().expect("Visual text recognition");
        let text = engine.recognize(image).expect("Readable synthetic PNG");
        assert!(text.to_uppercase().contains("HELLO"), "{text:?}");
    }
}
