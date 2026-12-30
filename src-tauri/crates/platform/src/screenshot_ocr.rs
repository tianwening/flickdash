//! Local OCR adapters. Callers supply bounded image bytes, never raw shell input.

use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "windows"))]
const MAX_TEXT_BYTES: usize = 16 * 1024;
const MAX_IMAGE_PIXELS: u64 = 30_000_000;
#[cfg(any(target_os = "macos", test))]
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

pub const OCR_HELPER_ARG: &str = "--flickdash-ocr-helper";

#[cfg(any(target_os = "macos", test))]
mod protocol {
    use std::io::{self, Read, Write};

    use super::MAX_IMAGE_BYTES;

    pub(super) const PROTOCOL_VERSION: u8 = 1;
    pub(super) const STATUS_EMPTY: u8 = 0;
    pub(super) const STATUS_TEXT: u8 = 1;
    pub(super) const MAX_RESPONSE_TEXT_BYTES: usize = 16 * 1024;

    pub(super) fn write_request(writer: &mut impl Write, image_bytes: &[u8]) -> io::Result<()> {
        if image_bytes.is_empty() || image_bytes.len() > MAX_IMAGE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid image byte length",
            ));
        }
        let len = image_bytes.len() as u32;
        writer.write_all(&[PROTOCOL_VERSION])?;
        writer.write_all(&len.to_le_bytes())?;
        writer.write_all(image_bytes)?;
        writer.flush()
    }

    pub(super) fn read_request(reader: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
        let mut version = [0u8; 1];
        match reader.read(&mut version)? {
            0 => return Ok(None),
            1 => {}
            _ => unreachable!(),
        }
        if version[0] != PROTOCOL_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported ocr protocol version",
            ));
        }
        let mut len_bytes = [0u8; 4];
        reader.read_exact(&mut len_bytes)?;
        let len = u32::from_le_bytes(len_bytes) as usize;
        if len == 0 || len > MAX_IMAGE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid ocr request length",
            ));
        }
        let mut bytes = vec![0u8; len];
        reader.read_exact(&mut bytes)?;
        Ok(Some(bytes))
    }

    pub(super) fn write_response(writer: &mut impl Write, text: Option<&str>) -> io::Result<()> {
        match text {
            None => {
                writer.write_all(&[PROTOCOL_VERSION, STATUS_EMPTY])?;
            }
            Some(body) => {
                let bytes = body.as_bytes();
                if bytes.len() > MAX_RESPONSE_TEXT_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "ocr response exceeds cap",
                    ));
                }
                let len = bytes.len() as u32;
                writer.write_all(&[PROTOCOL_VERSION, STATUS_TEXT])?;
                writer.write_all(&len.to_le_bytes())?;
                writer.write_all(bytes)?;
            }
        }
        writer.flush()
    }

    pub(super) fn read_response(reader: &mut impl Read) -> io::Result<Option<String>> {
        let mut header = [0u8; 2];
        reader.read_exact(&mut header)?;
        if header[0] != PROTOCOL_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported ocr response version",
            ));
        }
        match header[1] {
            STATUS_EMPTY => Ok(None),
            STATUS_TEXT => {
                let mut len_bytes = [0u8; 4];
                reader.read_exact(&mut len_bytes)?;
                let len = u32::from_le_bytes(len_bytes) as usize;
                if len > MAX_RESPONSE_TEXT_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "ocr response exceeds cap",
                    ));
                }
                let mut bytes = vec![0u8; len];
                reader.read_exact(&mut bytes)?;
                let text = String::from_utf8(bytes).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 ocr text")
                })?;
                Ok(Some(text))
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown ocr response status",
            )),
        }
    }

    pub(super) fn run_helper_loop(
        reader: &mut impl Read,
        writer: &mut impl Write,
        mut recognize: impl FnMut(Vec<u8>) -> Option<String>,
    ) -> io::Result<()> {
        while let Some(bytes) = read_request(reader)? {
            let text = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| recognize(bytes)))
                .ok()
                .flatten();
            if let Err(err) = write_response(writer, text.as_deref()) {
                if err.kind() == io::ErrorKind::BrokenPipe {
                    return Ok(());
                }
                return Err(err);
            }
        }
        Ok(())
    }
}

/// Runs the isolated macOS Vision OCR helper when spawned with
/// [`OCR_HELPER_ARG`]. Must be checked before Tauri starts.
pub fn run_ocr_helper_if_requested() -> Option<i32> {
    if !std::env::args().skip(1).any(|arg| arg == OCR_HELPER_ARG) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let outcome = std::panic::catch_unwind(|| {
            let Some(vision) = imp::VisionEngine::load() else {
                return Err(std::io::Error::other("vision unavailable"));
            };
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            let mut reader = std::io::BufReader::new(stdin.lock());
            let mut writer = std::io::BufWriter::new(stdout.lock());
            protocol::run_helper_loop(&mut reader, &mut writer, |bytes| {
                if !valid_image_dimensions(&bytes) {
                    return None;
                }
                vision.recognize(bytes)
            })
        });
        Some(match outcome {
            Ok(Ok(())) => 0,
            Ok(Err(_)) | Err(_) => 1,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(1)
    }
}

/// Stops any running OCR helper subprocess when the launcher exits.
pub fn shutdown_ocr_helper() {
    #[cfg(target_os = "macos")]
    imp::shutdown_helper();
}

fn valid_image_dimensions(bytes: &[u8]) -> bool {
    let Some((width, height)) = crate::png_size(bytes).or_else(|| jpeg_dimensions(bytes)) else {
        return false;
    };
    width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_IMAGE_PIXELS
}

pub struct Engine(imp::Engine);

impl Engine {
    pub fn detect() -> Option<Self> {
        imp::Engine::detect().map(Self)
    }

    pub fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
        if !valid_image_dimensions(&bytes) {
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
    use super::protocol::{read_response, write_request};
    use super::{MAX_IMAGE_BYTES, MAX_TEXT_BYTES, OCR_HELPER_ARG};
    use objc2::rc::{autoreleasepool, Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSArray, NSBundle, NSData, NSDictionary, NSError, NSString};
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{mpsc, Mutex, Once};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    const VISION_FRAMEWORK_PATH: &str = "/System/Library/Frameworks/Vision.framework";
    const COREML_FRAMEWORK_PATH: &str = "/System/Library/Frameworks/CoreML.framework";
    const PER_IMAGE_TIMEOUT: Duration = Duration::from_secs(20);
    const POLL_SLICE: Duration = Duration::from_millis(20);
    const SHUTDOWN_GRACE: Duration = Duration::from_millis(200);
    const MAX_IMAGES_PER_HELPER: usize = 32;
    const MAX_CONSECUTIVE_FAILURES: u32 = 3;

    static ACTIVE_HELPER_PID: AtomicU32 = AtomicU32::new(0);
    static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

    pub(super) fn shutdown_helper() {
        SHUTTING_DOWN.store(true, Ordering::SeqCst);
        let pid = ACTIVE_HELPER_PID.swap(0, Ordering::SeqCst);
        if pid != 0 {
            let _ = crate::processes::kill_process(pid, true);
        }
    }

    struct OcrHelperWorker {
        child: Child,
        requests: Option<mpsc::SyncSender<Vec<u8>>>,
        responses: Option<mpsc::Receiver<Result<Option<String>, ()>>>,
        writer: Option<JoinHandle<()>>,
        reader: Option<JoinHandle<()>>,
        processed: usize,
        reaped: bool,
    }

    impl OcrHelperWorker {
        fn spawn(mut command: Command) -> Option<Self> {
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            };
            let pid = child.id();
            ACTIVE_HELPER_PID.store(pid, Ordering::SeqCst);
            let (req_tx, req_rx) = mpsc::sync_channel::<Vec<u8>>(1);
            let (resp_tx, resp_rx) = mpsc::sync_channel::<Result<Option<String>, ()>>(1);
            let writer = std::thread::Builder::new()
                .name("flickdash-ocr-helper-writer".into())
                .spawn(move || {
                    let mut buffered = io::BufWriter::new(stdin);
                    while let Ok(bytes) = req_rx.recv() {
                        if write_request(&mut buffered, &bytes).is_err() {
                            break;
                        }
                    }
                })
                .ok();
            let reader = std::thread::Builder::new()
                .name("flickdash-ocr-helper-reader".into())
                .spawn(move || {
                    let mut buffered = io::BufReader::new(stdout);
                    loop {
                        match read_response(&mut buffered) {
                            Ok(text) => {
                                if resp_tx.send(Ok(text)).is_err() {
                                    break;
                                }
                            }
                            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                                break;
                            }
                            Err(_) => {
                                let _ = resp_tx.send(Err(()));
                                break;
                            }
                        }
                    }
                })
                .ok();
            let (Some(writer), Some(reader)) = (writer, reader) else {
                drop(req_tx);
                let _ = child.kill();
                let _ = child.wait();
                let _ =
                    ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
                return None;
            };
            Some(Self {
                child,
                requests: Some(req_tx),
                responses: Some(resp_rx),
                writer: Some(writer),
                reader: Some(reader),
                processed: 0,
                reaped: false,
            })
        }

        fn finish(&mut self, graceful: bool) {
            if self.reaped {
                return;
            }
            self.reaped = true;
            let pid = self.child.id();
            drop(self.requests.take());
            if graceful {
                if let Some(writer) = self.writer.take() {
                    let _ = writer.join();
                }
                let deadline = Instant::now() + SHUTDOWN_GRACE;
                loop {
                    match self.child.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        _ => {
                            let _ = self.child.kill();
                            let _ = self.child.wait();
                            break;
                        }
                    }
                }
            } else {
                let _ = self.child.kill();
                let _ = self.child.wait();
                if let Some(writer) = self.writer.take() {
                    let _ = writer.join();
                }
            }
            let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
            drop(self.responses.take());
            if let Some(reader) = self.reader.take() {
                let _ = reader.join();
            }
        }
    }

    impl Drop for OcrHelperWorker {
        fn drop(&mut self) {
            self.finish(true);
        }
    }

    pub(super) struct OcrHelperSession {
        worker: Option<OcrHelperWorker>,
        pub(super) consecutive_failures: u32,
        pub(super) disabled: bool,
        pub(super) timeout: Duration,
        pub(super) max_images_per_helper: usize,
        #[cfg(test)]
        pub(super) command_builder: Option<Box<dyn FnMut() -> Command + Send>>,
    }

    impl OcrHelperSession {
        pub(super) fn new() -> Self {
            Self {
                worker: None,
                consecutive_failures: 0,
                disabled: false,
                timeout: PER_IMAGE_TIMEOUT,
                max_images_per_helper: MAX_IMAGES_PER_HELPER,
                #[cfg(test)]
                command_builder: None,
            }
        }

        fn build_command(&mut self) -> Option<Command> {
            #[cfg(test)]
            if let Some(builder) = self.command_builder.as_mut() {
                return Some(builder());
            }
            let executable = std::env::current_exe().ok()?;
            let mut command = Command::new(executable);
            command.arg(OCR_HELPER_ARG);
            Some(command)
        }

        fn reset_worker(&mut self, graceful: bool) {
            if let Some(mut worker) = self.worker.take() {
                worker.finish(graceful);
            }
        }

        fn record_failure(&mut self) {
            self.reset_worker(false);
            self.consecutive_failures += 1;
            if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                self.disabled = true;
            }
        }

        pub(super) fn recognize(&mut self, bytes: Vec<u8>) -> Option<String> {
            if self.disabled
                || SHUTTING_DOWN.load(Ordering::Acquire)
                || bytes.is_empty()
                || bytes.len() > MAX_IMAGE_BYTES
            {
                return None;
            }
            if self.worker.is_none() {
                let Some(command) = self.build_command() else {
                    self.disabled = true;
                    return None;
                };
                let Some(worker) = OcrHelperWorker::spawn(command) else {
                    self.disabled = true;
                    return None;
                };
                self.worker = Some(worker);
            }
            let sent = self
                .worker
                .as_ref()
                .and_then(|worker| worker.requests.as_ref())
                .is_some_and(|sender| sender.send(bytes).is_ok());
            if !sent {
                self.record_failure();
                return None;
            }
            let deadline = Instant::now() + self.timeout;
            loop {
                if SHUTTING_DOWN.load(Ordering::Acquire) {
                    self.reset_worker(false);
                    return None;
                }
                let now = Instant::now();
                if now >= deadline {
                    self.record_failure();
                    return None;
                }
                let slice = POLL_SLICE.min(deadline.saturating_duration_since(now));
                let received = self
                    .worker
                    .as_ref()
                    .and_then(|worker| worker.responses.as_ref())
                    .map(|receiver| receiver.recv_timeout(slice));
                match received {
                    Some(Ok(Ok(maybe_text))) => {
                        self.consecutive_failures = 0;
                        let should_recycle = self.worker.as_mut().is_some_and(|worker| {
                            worker.processed += 1;
                            worker.processed >= self.max_images_per_helper
                        });
                        if should_recycle {
                            self.reset_worker(true);
                        }
                        return maybe_text;
                    }
                    Some(Ok(Err(()))) | Some(Err(mpsc::RecvTimeoutError::Disconnected)) | None => {
                        self.record_failure();
                        return None;
                    }
                    Some(Err(mpsc::RecvTimeoutError::Timeout)) => continue,
                }
            }
        }
    }

    pub struct Engine {
        session: Mutex<OcrHelperSession>,
    }

    impl Engine {
        pub fn detect() -> Option<Self> {
            if !Path::new(VISION_FRAMEWORK_PATH).exists() {
                return None;
            }
            Some(Self {
                session: Mutex::new(OcrHelperSession::new()),
            })
        }

        pub fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
            self.session.lock().ok()?.recognize(bytes)
        }
    }

    pub(super) struct VisionEngine {
        request_class: &'static AnyClass,
        handler_class: &'static AnyClass,
    }

    impl VisionEngine {
        pub(super) fn load() -> Option<Self> {
            static LOAD_VISION: Once = Once::new();
            static VISION_LOADED: AtomicBool = AtomicBool::new(false);
            LOAD_VISION.call_once(|| {
                // SAFETY: `bundleWithPath:` and `load` are standard Foundation
                // calls against constant system framework paths inside the
                // isolated OCR helper process.
                let loaded = unsafe {
                    let vision =
                        NSBundle::bundleWithPath(&NSString::from_str(VISION_FRAMEWORK_PATH))
                            .map(|bundle| bundle.load())
                            .unwrap_or(false);
                    let _ = NSBundle::bundleWithPath(&NSString::from_str(COREML_FRAMEWORK_PATH))
                        .map(|bundle| bundle.load());
                    vision
                };
                VISION_LOADED.store(loaded, Ordering::Release);
            });
            if !VISION_LOADED.load(Ordering::Acquire) {
                return None;
            }
            Some(Self {
                request_class: AnyClass::get(c"VNRecognizeTextRequest")?,
                handler_class: AnyClass::get(c"VNImageRequestHandler")?,
            })
        }

        pub(super) fn recognize(&self, bytes: Vec<u8>) -> Option<String> {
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
    use super::protocol::{
        read_response, run_helper_loop, write_request, PROTOCOL_VERSION, STATUS_EMPTY, STATUS_TEXT,
    };
    use super::*;
    use std::io;

    #[test]
    fn reads_dimensions_before_decoding_a_jpeg() {
        let jpeg_header = [0xff, 0xd8, 0xff, 0xc0, 0, 7, 8, 0, 20, 0, 40];
        assert_eq!(jpeg_dimensions(&jpeg_header), Some((40, 20)));
        for len in 0..jpeg_header.len() {
            assert_eq!(jpeg_dimensions(&jpeg_header[..len]), None);
        }
        assert_eq!(jpeg_dimensions(&[0xff, 0xd8, 0xff, 0xda, 0, 50]), None);
    }

    #[test]
    fn protocol_round_trips_and_rejects_malformed_ocr_frames() {
        let mut wire = Vec::new();
        write_request(&mut wire, b"img1").unwrap();
        write_request(&mut wire, b"img2").unwrap();

        let mut out = Vec::new();
        run_helper_loop(&mut io::Cursor::new(wire), &mut out, |bytes| {
            if bytes == b"img1" {
                Some("HELLO".into())
            } else {
                None
            }
        })
        .unwrap();

        let mut reader = io::Cursor::new(out);
        assert_eq!(read_response(&mut reader).unwrap(), Some("HELLO".into()));
        assert_eq!(read_response(&mut reader).unwrap(), None);

        assert!(read_response(&mut io::Cursor::new(vec![99, STATUS_EMPTY])).is_err());
        assert!(read_response(&mut io::Cursor::new(vec![PROTOCOL_VERSION, 7])).is_err());
        let mut bad_utf8 = vec![PROTOCOL_VERSION, STATUS_TEXT];
        bad_utf8.extend_from_slice(&2u32.to_le_bytes());
        bad_utf8.extend_from_slice(&[0xff, 0xfe]);
        assert!(read_response(&mut io::Cursor::new(bad_utf8)).is_err());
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
        let engine = imp::VisionEngine::load().expect("Visual text recognition");
        let text = engine
            .recognize(image.clone())
            .expect("Readable synthetic PNG");
        assert!(text.to_uppercase().contains("HELLO"), "{text:?}");

        let mut req_wire = Vec::new();
        write_request(&mut req_wire, &image).unwrap();
        let mut resp_wire = Vec::new();
        run_helper_loop(&mut io::Cursor::new(req_wire), &mut resp_wire, |bytes| {
            engine.recognize(bytes)
        })
        .unwrap();
        let framed = read_response(&mut io::Cursor::new(resp_wire))
            .unwrap()
            .expect("framed ocr text");
        assert!(framed.to_uppercase().contains("HELLO"), "{framed:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn crashing_and_hanging_ocr_helpers_degrade_safely() {
        use std::process::Command;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::{Duration, Instant};

        let spawns = Arc::new(AtomicUsize::new(0));
        let spawns_for_builder = Arc::clone(&spawns);
        let mut crash_session = imp::OcrHelperSession::new();
        crash_session.command_builder = Some(Box::new(move || {
            spawns_for_builder.fetch_add(1, Ordering::SeqCst);
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "kill -BUS $$"]);
            cmd
        }));
        for _ in 0..5 {
            assert!(crash_session.recognize(b"fake-image".to_vec()).is_none());
        }
        assert_eq!(spawns.load(Ordering::SeqCst), 3);
        assert!(crash_session.disabled);

        let mut hang_session = imp::OcrHelperSession::new();
        hang_session.timeout = Duration::from_millis(120);
        hang_session.command_builder = Some(Box::new(|| {
            let mut cmd = Command::new("/bin/sleep");
            cmd.arg("10");
            cmd
        }));
        let started = Instant::now();
        assert!(hang_session.recognize(b"fake-image".to_vec()).is_none());
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(hang_session.consecutive_failures, 1);
    }
}
