//! Platform text extraction for formats that need a native framework.
//!
//! Only macOS needs this today: PDF bodies come from PDFKit inside an isolated
//! helper subprocess (`--flickdash-pdf-text-helper`) so malformed PDFs, native
//! crashes, ObjC exceptions, or framework caches never affect the main launcher
//! process. Other platforms return `None` and leave PDFs to the system search
//! backend.

use std::path::Path;

#[cfg(any(target_os = "macos", test))]
use std::io::{self, Read, Write};
#[cfg(any(target_os = "macos", test))]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::{Child, ChildStdin, Command, Stdio};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
#[cfg(target_os = "macos")]
use std::sync::mpsc;
#[cfg(target_os = "macos")]
use std::thread::JoinHandle;
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

pub const PDF_TEXT_HELPER_ARG: &str = "--flickdash-pdf-text-helper";

#[cfg(any(target_os = "macos", test))]
const PROTOCOL_VERSION: u8 = 1;
#[cfg(any(target_os = "macos", test))]
const STATUS_EMPTY: u8 = 0;
#[cfg(any(target_os = "macos", test))]
const STATUS_TEXT: u8 = 1;
#[cfg(any(target_os = "macos", test))]
const MAX_PROTOCOL_TEXT_BYTES: usize = 1024 * 1024;
#[cfg(any(target_os = "macos", test))]
const MAX_PROTOCOL_PATH_BYTES: usize = 32 * 1024;

#[cfg(target_os = "macos")]
const PER_DOCUMENT_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(target_os = "macos")]
const POLL_SLICE: Duration = Duration::from_millis(20);
#[cfg(target_os = "macos")]
const SHUTDOWN_GRACE: Duration = Duration::from_millis(200);
#[cfg(target_os = "macos")]
const MAX_DOCS_PER_HELPER: usize = 64;
#[cfg(target_os = "macos")]
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

#[cfg(target_os = "macos")]
static ACTIVE_HELPER_PID: AtomicU32 = AtomicU32::new(0);
#[cfg(target_os = "macos")]
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

#[cfg(any(target_os = "macos", test))]
fn write_request(writer: &mut impl Write, path: &Path, max_bytes: usize) -> io::Result<()> {
    let path_text = path
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "non-utf8 path"))?;
    let path_bytes = path_text.as_bytes();
    if path_bytes.is_empty() || path_bytes.len() > MAX_PROTOCOL_PATH_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid path length",
        ));
    }
    let capped = max_bytes.min(MAX_PROTOCOL_TEXT_BYTES) as u32;
    let path_len = path_bytes.len() as u32;
    writer.write_all(&[PROTOCOL_VERSION])?;
    writer.write_all(&capped.to_le_bytes())?;
    writer.write_all(&path_len.to_le_bytes())?;
    writer.write_all(path_bytes)?;
    writer.flush()
}

#[cfg(any(target_os = "macos", test))]
fn read_request(reader: &mut impl Read) -> io::Result<Option<(PathBuf, usize)>> {
    let mut version = [0u8; 1];
    match reader.read(&mut version)? {
        0 => return Ok(None),
        1 => {}
        _ => unreachable!(),
    }
    if version[0] != PROTOCOL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported protocol version",
        ));
    }
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let max_bytes = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let path_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if path_len == 0 || path_len > MAX_PROTOCOL_PATH_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid path length",
        ));
    }
    let mut path_bytes = vec![0u8; path_len];
    reader.read_exact(&mut path_bytes)?;
    let path_text = String::from_utf8(path_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 path"))?;
    Ok(Some((
        PathBuf::from(path_text),
        max_bytes.min(MAX_PROTOCOL_TEXT_BYTES),
    )))
}

#[cfg(any(target_os = "macos", test))]
fn write_response(writer: &mut impl Write, text: Option<&str>) -> io::Result<()> {
    match text {
        None => {
            writer.write_all(&[PROTOCOL_VERSION, STATUS_EMPTY])?;
        }
        Some(body) => {
            let bytes = body.as_bytes();
            if bytes.len() > MAX_PROTOCOL_TEXT_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "response exceeds protocol cap",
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

#[cfg(any(target_os = "macos", test))]
fn read_response(reader: &mut impl Read, max_bytes_cap: usize) -> io::Result<Option<String>> {
    let mut header = [0u8; 2];
    reader.read_exact(&mut header)?;
    if header[0] != PROTOCOL_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported response version",
        ));
    }
    match header[1] {
        STATUS_EMPTY => Ok(None),
        STATUS_TEXT => {
            let mut len_bytes = [0u8; 4];
            reader.read_exact(&mut len_bytes)?;
            let len = u32::from_le_bytes(len_bytes) as usize;
            let limit = max_bytes_cap.min(MAX_PROTOCOL_TEXT_BYTES);
            if len > limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "response exceeds cap",
                ));
            }
            let mut text_bytes = vec![0u8; len];
            reader.read_exact(&mut text_bytes)?;
            let text = String::from_utf8(text_bytes)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 body"))?;
            Ok(Some(text))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unknown response status",
        )),
    }
}

#[cfg(any(target_os = "macos", test))]
fn run_helper_loop(
    reader: &mut impl Read,
    writer: &mut impl Write,
    mut extract: impl FnMut(&Path, usize) -> Option<String>,
) -> io::Result<()> {
    while let Some((path, max_bytes)) = read_request(reader)? {
        let text =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| extract(&path, max_bytes)))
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

/// Runs the isolated PDFKit text extraction helper when spawned with
/// [`PDF_TEXT_HELPER_ARG`]. Must be checked before Tauri starts.
pub fn run_pdf_text_helper_if_requested() -> Option<i32> {
    if !std::env::args()
        .skip(1)
        .any(|arg| arg == PDF_TEXT_HELPER_ARG)
    {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let outcome = std::panic::catch_unwind(|| {
            let stdin = io::stdin();
            let stdout = io::stdout();
            let mut reader = io::BufReader::new(stdin.lock());
            let mut writer = io::BufWriter::new(stdout.lock());
            run_helper_loop(&mut reader, &mut writer, extract_pdf_text_in_process)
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

/// Stops any running PDF text helper subprocess when the launcher exits.
pub fn shutdown_pdf_text_helper() {
    #[cfg(target_os = "macos")]
    {
        SHUTTING_DOWN.store(true, Ordering::SeqCst);
        let pid = ACTIVE_HELPER_PID.swap(0, Ordering::SeqCst);
        if pid != 0 {
            let _ = crate::processes::kill_process(pid, true);
        }
    }
}

#[cfg(target_os = "macos")]
struct PdfHelperWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: Option<mpsc::Receiver<Result<Option<String>, ()>>>,
    reader: Option<JoinHandle<()>>,
    processed: usize,
    reaped: bool,
}

#[cfg(target_os = "macos")]
impl PdfHelperWorker {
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
        let (sender, receiver) = mpsc::sync_channel::<Result<Option<String>, ()>>(1);
        let reader = std::thread::Builder::new()
            .name("flickdash-pdf-helper-reader".into())
            .spawn(move || {
                let mut buffered = io::BufReader::new(stdout);
                loop {
                    match read_response(&mut buffered, MAX_PROTOCOL_TEXT_BYTES) {
                        Ok(text) => {
                            if sender.send(Ok(text)).is_err() {
                                break;
                            }
                        }
                        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                            break;
                        }
                        Err(_) => {
                            let _ = sender.send(Err(()));
                            break;
                        }
                    }
                }
            })
            .ok();
        let Some(reader) = reader else {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
            return None;
        };
        Some(Self {
            child,
            stdin: Some(stdin),
            responses: Some(receiver),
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
        drop(self.stdin.take());
        if graceful {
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
        }
        let _ = ACTIVE_HELPER_PID.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
        drop(self.responses.take());
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for PdfHelperWorker {
    fn drop(&mut self) {
        self.finish(true);
    }
}

/// Isolated per-pass session for extracting PDF text through a helper
/// subprocess. Lazily starts the helper only when a PDF is encountered and
/// exits it on drop or after a bounded document count so PDFKit memory is
/// reclaimed by the operating system.
#[cfg(target_os = "macos")]
pub struct PdfTextSession {
    worker: Option<PdfHelperWorker>,
    consecutive_failures: u32,
    disabled: bool,
    timeout: Duration,
    max_docs_per_helper: usize,
    #[cfg(test)]
    command_builder: Option<Box<dyn FnMut() -> Command>>,
}

#[cfg(target_os = "macos")]
impl Default for PdfTextSession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
impl PdfTextSession {
    pub fn new() -> Self {
        Self {
            worker: None,
            consecutive_failures: 0,
            disabled: false,
            timeout: PER_DOCUMENT_TIMEOUT,
            max_docs_per_helper: MAX_DOCS_PER_HELPER,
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
        command.arg(PDF_TEXT_HELPER_ARG);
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

    pub fn extract(
        &mut self,
        path: &Path,
        max_bytes: usize,
        cancelled: &impl Fn() -> bool,
    ) -> Option<String> {
        if self.disabled || SHUTTING_DOWN.load(Ordering::Acquire) || cancelled() {
            return None;
        }
        let effective_max = max_bytes.min(MAX_PROTOCOL_TEXT_BYTES);
        if effective_max == 0 {
            return None;
        }
        if self.worker.is_none() {
            let Some(command) = self.build_command() else {
                self.disabled = true;
                return None;
            };
            let Some(worker) = PdfHelperWorker::spawn(command) else {
                self.disabled = true;
                return None;
            };
            self.worker = Some(worker);
        }
        let write_ok = self
            .worker
            .as_mut()
            .and_then(|worker| worker.stdin.as_mut())
            .is_some_and(|stdin| write_request(stdin, path, effective_max).is_ok());
        if !write_ok {
            self.record_failure();
            return None;
        }
        let deadline = Instant::now() + self.timeout;
        loop {
            if cancelled() || SHUTTING_DOWN.load(Ordering::Acquire) {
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
                    if let Some(ref text) = maybe_text {
                        if text.len() > effective_max {
                            self.record_failure();
                            return None;
                        }
                    }
                    self.consecutive_failures = 0;
                    let should_recycle = self.worker.as_mut().is_some_and(|worker| {
                        worker.processed += 1;
                        worker.processed >= self.max_docs_per_helper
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

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
pub struct PdfTextSession;

#[cfg(not(target_os = "macos"))]
impl PdfTextSession {
    pub fn new() -> Self {
        Self
    }

    pub fn extract(
        &mut self,
        _path: &Path,
        _max_bytes: usize,
        _cancelled: &impl Fn() -> bool,
    ) -> Option<String> {
        None
    }
}

#[cfg(target_os = "macos")]
fn extract_pdf_text_in_process(path: &Path, max_bytes: usize) -> Option<String> {
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSBundle, NSString, NSURL};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Once;

    static LOAD_PDFKIT: Once = Once::new();
    static PDFKIT_LOADED: AtomicBool = AtomicBool::new(false);
    LOAD_PDFKIT.call_once(|| {
        // SAFETY: `bundleWithPath:` and `load` are ordinary Foundation calls;
        // the path is a constant system framework location.
        let loaded = unsafe {
            NSBundle::bundleWithPath(&NSString::from_str(
                "/System/Library/Frameworks/PDFKit.framework",
            ))
            .map(|bundle| bundle.load())
            .unwrap_or(false)
        };
        PDFKIT_LOADED.store(loaded, Ordering::Release);
    });
    if !PDFKIT_LOADED.load(Ordering::Acquire) {
        return None;
    }
    let path_text = path.to_str()?;
    autoreleasepool(|_pool| {
        let class = objc2::runtime::AnyClass::get(c"PDFDocument")?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path_text));
        // SAFETY: `PDFDocument` is an NSObject subclass; `alloc` and
        // `initWithURL:` are its documented initializer sequence. `url` is a
        // live file URL for the duration of the call.
        let document: Option<Retained<AnyObject>> = unsafe {
            let allocated: *mut AnyObject = objc2::msg_send![class, alloc];
            if allocated.is_null() {
                return None;
            }
            let initialized: *mut AnyObject = objc2::msg_send![allocated, initWithURL: &*url];
            Retained::from_raw(initialized)
        };
        let document = document?;
        // SAFETY: `string` is a documented PDFDocument property returning an
        // NSString (or nil for documents without extractable text).
        let raw: *mut AnyObject = unsafe { objc2::msg_send![&*document, string] };
        if raw.is_null() {
            return None;
        }
        // SAFETY: PDFKit documents return an NSString here.
        let text = unsafe { &*(raw as *const NSString) }.to_string();
        let mut output = String::with_capacity(text.len().min(max_bytes));
        for character in text.chars() {
            if output.len() + character.len_utf8() > max_bytes {
                break;
            }
            output.push(character);
        }
        if output.is_empty() {
            None
        } else {
            Some(output)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    fn minimal_pdf(text: &str) -> Vec<u8> {
        let content = format!("BT /F1 18 Tf 20 100 Td ({text}) Tj ET");
        let mut objects: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (index, object) in objects.drain(..).enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, object));
        }
        let xref_offset = pdf.len();
        pdf.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            offsets.len() + 1
        ));
        for offset in &offsets {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            offsets.len() + 1
        ));
        pdf.into_bytes()
    }

    #[test]
    fn protocol_round_trips_requests_responses_and_rejects_malformed_frames() {
        let mut wire = Vec::new();
        write_request(&mut wire, Path::new("/tmp/report.pdf"), 4096).unwrap();
        write_request(&mut wire, Path::new("/tmp/empty.pdf"), 128).unwrap();

        let mut input = io::Cursor::new(wire);
        let mut output = Vec::new();
        run_helper_loop(&mut input, &mut output, |path, max_bytes| {
            if path.ends_with("report.pdf") {
                assert_eq!(max_bytes, 4096);
                Some("Quarterly Needle".into())
            } else {
                None
            }
        })
        .unwrap();

        let mut response_reader = io::Cursor::new(output);
        assert_eq!(
            read_response(&mut response_reader, 4096).unwrap(),
            Some("Quarterly Needle".into())
        );
        assert_eq!(read_response(&mut response_reader, 128).unwrap(), None);

        assert!(read_response(&mut io::Cursor::new(vec![99, STATUS_EMPTY]), 1024).is_err());
        assert!(read_response(&mut io::Cursor::new(vec![PROTOCOL_VERSION, 7]), 1024).is_err());
        let mut oversized = vec![PROTOCOL_VERSION, STATUS_TEXT];
        oversized.extend_from_slice(&50u32.to_le_bytes());
        oversized.extend_from_slice(&[b'a'; 50]);
        assert!(read_response(&mut io::Cursor::new(oversized), 16).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn extracts_text_from_a_pdf_document() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("sample.pdf");
        std::fs::write(&path, minimal_pdf("Quarterly Needle Report")).unwrap();
        let text = extract_pdf_text_in_process(&path, 1024 * 1024)
            .expect("PDFKit should expose page text");
        assert!(text.contains("Quarterly"), "extracted: {text:?}");
        assert!(text.contains("Needle"), "extracted: {text:?}");
        assert!(extract_pdf_text_in_process(&temp.path().join("missing.pdf"), 1024).is_none());

        let mut req_buf = Vec::new();
        write_request(&mut req_buf, &path, 4096).unwrap();
        let mut resp_buf = Vec::new();
        run_helper_loop(
            &mut io::Cursor::new(req_buf),
            &mut resp_buf,
            extract_pdf_text_in_process,
        )
        .unwrap();
        let framed = read_response(&mut io::Cursor::new(resp_buf), 4096)
            .unwrap()
            .expect("framed helper response");
        assert!(framed.contains("Quarterly"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn crashing_helper_degrades_safely_and_trips_circuit_breaker() {
        let spawns = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let spawns_for_builder = std::sync::Arc::clone(&spawns);
        let mut session = PdfTextSession::new();
        session.command_builder = Some(Box::new(move || {
            spawns_for_builder.fetch_add(1, Ordering::SeqCst);
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "kill -BUS $$"]);
            cmd
        }));
        let path = Path::new("/tmp/malformed.pdf");
        for _ in 0..(MAX_CONSECUTIVE_FAILURES + 2) {
            assert!(session.extract(path, 1024, &|| false).is_none());
        }
        assert_eq!(
            spawns.load(Ordering::SeqCst),
            MAX_CONSECUTIVE_FAILURES as usize
        );
        assert!(session.disabled);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hanging_helper_is_killed_on_timeout_and_cancel() {
        let mut session = PdfTextSession::new();
        session.timeout = Duration::from_millis(120);
        session.command_builder = Some(Box::new(|| {
            let mut cmd = Command::new("/bin/sleep");
            cmd.arg("10");
            cmd
        }));
        let started = Instant::now();
        assert!(session
            .extract(Path::new("/tmp/slow.pdf"), 1024, &|| false)
            .is_none());
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(session.consecutive_failures, 1);

        let cancelled_after = Instant::now() + Duration::from_millis(80);
        session.timeout = Duration::from_secs(5);
        let cancel_started = Instant::now();
        assert!(session
            .extract(Path::new("/tmp/cancel.pdf"), 1024, &|| {
                Instant::now() >= cancelled_after
            })
            .is_none());
        assert!(cancel_started.elapsed() < Duration::from_secs(2));
        assert_eq!(session.consecutive_failures, 1);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn malformed_helper_output_is_rejected_and_recovers_on_next_doc() {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let calls_for_builder = std::sync::Arc::clone(&calls);
        let mut session = PdfTextSession::new();
        session.max_docs_per_helper = 2;
        session.command_builder = Some(Box::new(move || {
            let attempt = calls_for_builder.fetch_add(1, Ordering::SeqCst);
            let mut cmd = Command::new("/bin/sh");
            if attempt == 0 {
                cmd.args(["-c", "printf '\\377\\377'"]);
            } else {
                cmd.args([
                    "-c",
                    "while [ \"$(dd bs=1 count=1 2>/dev/null | wc -c)\" -eq 1 ]; do \
                        dd bs=1 count=18 >/dev/null 2>&1; \
                        printf '\\001\\001\\002\\000\\000\\000ok'; \
                     done",
                ]);
            }
            cmd
        }));

        assert!(session
            .extract(Path::new("/tmp/a.pdf"), 1024, &|| false)
            .is_none());
        assert_eq!(session.consecutive_failures, 1);
        assert!(!session.disabled);

        assert_eq!(
            session.extract(Path::new("/tmp/a.pdf"), 1024, &|| false),
            Some("ok".into())
        );
        assert_eq!(session.consecutive_failures, 0);
        assert_eq!(
            session.extract(Path::new("/tmp/a.pdf"), 1024, &|| false),
            Some("ok".into())
        );
        assert!(session.worker.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
