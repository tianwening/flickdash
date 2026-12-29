//! macOS ScreenCaptureKit capture in device-pixel coordinates.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCRunningApplication, SCShareableContent, SCStream,
    SCStreamConfiguration, SCStreamOutput, SCStreamOutputType, SCWindow,
};

use super::{crop_frozen, FrozenFrame, ScreenError, ScreenPoint, ScreenSample};

const PIXEL_BUFFER_LOCK_READ_ONLY: u64 = 0x0000_0001;
const PIXEL_FORMAT_BGRA: u32 = 0x4247_5241;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    fn CGWarpMouseCursorPosition(point: CGPoint) -> i32;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGDisplayCopyDisplayMode(display: u32) -> *mut c_void;
    fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
    fn CGDisplayModeGetPixelHeight(mode: *mut c_void) -> usize;
    fn CGDisplayPixelsWide(display: u32) -> usize;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(buffer: *mut c_void) -> *mut c_void;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
}

#[derive(Debug, Clone, Copy)]
struct DisplayInfo {
    frame: CGRect,
    pixel_width: usize,
    pixel_height: usize,
}

impl DisplayInfo {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.frame.origin.x
            && x < self.frame.origin.x + self.frame.size.width
            && y >= self.frame.origin.y
            && y < self.frame.origin.y + self.frame.size.height
    }
}

pub struct Session {
    radius: u32,
    targets: Vec<DisplayTarget>,
    own_applications: Vec<Retained<SCRunningApplication>>,
    capture: Arc<Mutex<CaptureState>>,
    running: Mutex<Option<RunningStream>>,
    lifecycle: Mutex<()>,
}

struct DisplayTarget {
    display: Retained<SCDisplay>,
    info: DisplayInfo,
}

struct CaptureState {
    radius: u32,
    active_index: Option<usize>,
    active: Option<DisplayInfo>,
    stream_id: u64,
    generation: u64,
    latest: Option<ScreenSample>,
    unavailable_index: Option<usize>,
    stopped: bool,
    frozen: Option<FrozenView>,
    freeze_waiter: Option<mpsc::Sender<Result<(), ScreenError>>>,
    fine_anchor: Option<CGPoint>,
    fine_offset: (i32, i32),
}

struct FrozenView {
    display: DisplayInfo,
    frame: FrozenFrame,
}

struct RunningStream {
    stream: Retained<SCStream>,
    _output: Retained<ScreenStreamOutput>,
    _queue: DispatchRetained<DispatchQueue>,
    stream_id: u64,
}

impl RunningStream {
    fn stop(self) {
        let (sender, receiver) = mpsc::channel();
        let block = RcBlock::new(move |error: *mut NSError| {
            let _ = sender.send(error.is_null());
        });
        unsafe {
            self.stream.stopCaptureWithCompletionHandler(Some(&block));
        }
        let _ = receiver.recv_timeout(Duration::from_secs(2));
    }
}

static NEXT_STREAM_ID: AtomicU64 = AtomicU64::new(1);

fn pointer_location() -> Option<CGPoint> {
    let event = unsafe { CGEventCreate(std::ptr::null()) };
    if event.is_null() {
        return None;
    }
    let location = unsafe { CGEventGetLocation(event) };
    unsafe { CFRelease(event.cast()) };
    Some(location)
}

fn local_point(pointer: CGPoint, display: DisplayInfo) -> Option<ScreenPoint> {
    if !display.contains(pointer.x, pointer.y)
        || display.pixel_width == 0
        || display.pixel_height == 0
    {
        return None;
    }
    Some(local_point_clamped(pointer, display))
}

fn local_point_clamped(pointer: CGPoint, display: DisplayInfo) -> ScreenPoint {
    if display.frame.size.width <= 0.0
        || display.frame.size.height <= 0.0
        || display.pixel_width == 0
        || display.pixel_height == 0
    {
        return ScreenPoint { x: 0, y: 0 };
    }
    let scale_x = display.pixel_width as f64 / display.frame.size.width;
    let scale_y = display.pixel_height as f64 / display.frame.size.height;
    let x = ((pointer.x - display.frame.origin.x) * scale_x).round() as i64;
    let y = ((pointer.y - display.frame.origin.y) * scale_y).round() as i64;
    ScreenPoint {
        x: x.clamp(0, display.pixel_width as i64 - 1) as u32,
        y: y.clamp(0, display.pixel_height as i64 - 1) as u32,
    }
}

fn apply_fine_offset(point: ScreenPoint, display: DisplayInfo, offset: (i32, i32)) -> ScreenPoint {
    if offset == (0, 0) {
        return point;
    }
    ScreenPoint {
        x: (i64::from(point.x) + i64::from(offset.0)).clamp(0, display.pixel_width as i64 - 1)
            as u32,
        y: (i64::from(point.y) + i64::from(offset.1)).clamp(0, display.pixel_height as i64 - 1)
            as u32,
    }
}

/// The macOS cursor only lands on whole points, so a Retina display can only
/// be reached at even device pixels. Remember the sub-point remainder from the
/// last warp while the cursor stays at that anchor; any real pointer movement
/// clears it.
fn sync_fine_offset(state: &mut CaptureState, pointer: CGPoint) -> (i32, i32) {
    let same = state
        .fine_anchor
        .is_some_and(|anchor| anchor.x == pointer.x && anchor.y == pointer.y);
    if !same {
        state.fine_anchor = None;
        state.fine_offset = (0, 0);
    }
    state.fine_offset
}

fn copy_frame_rgba(base: *const u8, width: usize, height: usize, row_bytes: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    for y in 0..height {
        let source = unsafe { std::slice::from_raw_parts(base.add(y * row_bytes), width * 4) };
        let destination = &mut rgba[y * width * 4..(y + 1) * width * 4];
        for (pixel, source) in destination
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
        {
            pixel[0] = source[2];
            pixel[1] = source[1];
            pixel[2] = source[0];
            pixel[3] = 255;
        }
    }
    rgba
}

fn store_sample(capture: &Arc<Mutex<CaptureState>>, stream_id: u64, pixel_buffer: *mut c_void) {
    let Some((active, radius, generation, wants_freeze)) = capture.lock().ok().and_then(|state| {
        if state.stopped || state.stream_id != stream_id {
            return None;
        }
        Some((
            state.active?,
            state.radius,
            state.generation,
            state.frozen.is_none() && state.freeze_waiter.is_some(),
        ))
    }) else {
        return;
    };
    let width = unsafe { CVPixelBufferGetWidth(pixel_buffer) };
    let height = unsafe { CVPixelBufferGetHeight(pixel_buffer) };
    if width == 0 || height == 0 {
        return;
    }
    let row_bytes = unsafe { CVPixelBufferGetBytesPerRow(pixel_buffer) };
    let base = unsafe { CVPixelBufferGetBaseAddress(pixel_buffer) }.cast::<u8>();
    if base.is_null() || row_bytes < width * 4 {
        return;
    }

    if wants_freeze {
        let frame = FrozenFrame {
            width,
            height,
            rgba: copy_frame_rgba(base, width, height, row_bytes),
            captured_at: Instant::now(),
        };
        if let Ok(mut state) = capture.lock() {
            if state.stopped || state.stream_id != stream_id || state.generation != generation {
                if let Some(waiter) = state.freeze_waiter.take() {
                    let _ = waiter.send(Err(ScreenError::CaptureFailed));
                }
                return;
            }
            let Some(waiter) = state.freeze_waiter.take() else {
                return;
            };
            state.frozen = Some(FrozenView {
                display: active,
                frame,
            });
            state.latest = None;
            let _ = waiter.send(Ok(()));
        }
        return;
    }

    if capture
        .lock()
        .ok()
        .is_some_and(|state| state.frozen.is_some())
    {
        return;
    }
    let Some(pointer) = pointer_location() else {
        return;
    };
    let fine_offset = capture
        .lock()
        .ok()
        .map(|mut state| sync_fine_offset(&mut state, pointer))
        .unwrap_or((0, 0));
    let Some(point) =
        local_point(pointer, active).map(|point| apply_fine_offset(point, active, fine_offset))
    else {
        return;
    };
    let radius = i64::from(radius);
    let center_x = point.x as i64;
    let center_y = point.y as i64;
    let left = (center_x - radius).max(0);
    let top = (center_y - radius).max(0);
    let right = (center_x + radius + 1).min(width as i64);
    let bottom = (center_y + radius + 1).min(height as i64);
    if right <= left || bottom <= top {
        return;
    }
    let columns = (right - left) as usize;
    let rows = (bottom - top) as usize;
    let mut rgba = Vec::with_capacity(columns * rows * 4);
    for y in top..bottom {
        for x in left..right {
            let offset = y as usize * row_bytes + x as usize * 4;
            let pixel = unsafe { base.add(offset) };
            rgba.extend_from_slice(&[
                unsafe { *pixel.add(2) },
                unsafe { *pixel.add(1) },
                unsafe { *pixel.add(0) },
                255,
            ]);
        }
    }
    let sample = ScreenSample {
        width: columns,
        height: rows,
        rgba,
        hotspot_x: (center_x - left) as usize,
        hotspot_y: (center_y - top) as usize,
        point,
        captured_at: Instant::now(),
    };
    if let Ok(mut state) = capture.lock() {
        if !state.stopped && state.stream_id == stream_id && state.generation == generation {
            state.latest = Some(sample);
        }
    }
}

struct ScreenStreamOutputIvars {
    capture: Weak<Mutex<CaptureState>>,
    stream_id: u64,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FlickdashScreenStreamOutput"]
    #[ivars = ScreenStreamOutputIvars]
    struct ScreenStreamOutput;

    unsafe impl NSObjectProtocol for ScreenStreamOutput {}

    unsafe impl SCStreamOutput for ScreenStreamOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        #[allow(non_snake_case)]
        unsafe fn stream_didOutputSampleBuffer_ofType(
            &self,
            _stream: &SCStream,
            sample_buffer: &CMSampleBuffer,
            _output_type: SCStreamOutputType,
        ) {
            let Some(capture) = self.ivars().capture.upgrade() else {
                return;
            };
            let raw = sample_buffer as *const CMSampleBuffer as *mut c_void;
            let image = unsafe { CMSampleBufferGetImageBuffer(raw) };
            if image.is_null() {
                return;
            }
            unsafe {
                CVPixelBufferLockBaseAddress(image, PIXEL_BUFFER_LOCK_READ_ONLY);
                store_sample(&capture, self.ivars().stream_id, image);
                CVPixelBufferUnlockBaseAddress(image, PIXEL_BUFFER_LOCK_READ_ONLY);
            }
        }
    }
);

impl ScreenStreamOutput {
    fn new(capture: Weak<Mutex<CaptureState>>, stream_id: u64) -> Retained<Self> {
        let output = Self::alloc().set_ivars(ScreenStreamOutputIvars { capture, stream_id });
        unsafe { msg_send![super(output), init] }
    }
}

fn shareable_content() -> Result<Retained<SCShareableContent>, ScreenError> {
    let (sender, receiver) = mpsc::channel();
    let block = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // The completion handler lends both objects. Retain them before the
            // autorelease pool goes away, then transfer ownership through sender.
            let content = unsafe { Retained::retain(content) }
                .map(|value| Retained::into_raw(value) as usize)
                .unwrap_or(0);
            let error = unsafe { Retained::retain(error) }
                .map(|value| Retained::into_raw(value) as usize)
                .unwrap_or(0);
            let _ = sender.send((content, error));
        },
    );
    unsafe {
        SCShareableContent::getShareableContentWithCompletionHandler(&block);
    }
    let (content, error) = receiver
        .recv_timeout(Duration::from_secs(120))
        .map_err(|_| {
            eprintln!("flickdash: screen capture: the system did not answer");
            ScreenError::CaptureFailed
        })?;
    let content = if content == 0 {
        None
    } else {
        unsafe { Retained::from_raw(content as *mut SCShareableContent) }
    };
    let error = if error == 0 {
        None
    } else {
        unsafe { Retained::from_raw(error as *mut NSError) }
    };
    let Some(content) = content else {
        let description = error
            .as_deref()
            .map(|error| {
                format!(
                    "{} {} {}",
                    error.domain(),
                    error.code(),
                    error.localizedDescription()
                )
            })
            .unwrap_or_else(|| "no error object".to_string());
        eprintln!("flickdash: screen capture: shareable content failed: {description}");
        if description.starts_with("-3801") || !unsafe { CGPreflightScreenCaptureAccess() } {
            return Err(ScreenError::PermissionDenied);
        }
        return Err(ScreenError::CaptureFailed);
    };
    Ok(content)
}

fn display_info(display: &SCDisplay) -> Option<DisplayInfo> {
    let id = unsafe { display.displayID() };
    let frame = unsafe { display.frame() };
    let (pixel_width, pixel_height) = native_pixel_size(id).unwrap_or_else(|| {
        let width = unsafe { CGDisplayPixelsWide(id) };
        let height = unsafe { CGDisplayPixelsHigh(id) };
        if width > 0 && height > 0 {
            (width, height)
        } else {
            (
                unsafe { display.width() }.max(1) as usize,
                unsafe { display.height() }.max(1) as usize,
            )
        }
    });
    (frame.size.width > 0.0 && frame.size.height > 0.0).then_some(DisplayInfo {
        frame,
        pixel_width,
        pixel_height,
    })
}

fn native_pixel_size(display: u32) -> Option<(usize, usize)> {
    let mode = unsafe { CGDisplayCopyDisplayMode(display) };
    if mode.is_null() {
        return None;
    }
    let width = unsafe { CGDisplayModeGetPixelWidth(mode) };
    let height = unsafe { CGDisplayModeGetPixelHeight(mode) };
    unsafe { CFRelease(mode.cast()) };
    (width > 0 && height > 0).then_some((width, height))
}

fn own_applications(content: &SCShareableContent) -> Vec<Retained<SCRunningApplication>> {
    let own_pid = std::process::id() as i32;
    unsafe { content.applications() }
        .iter()
        .filter(|application| unsafe { application.processID() } == own_pid)
        .collect()
}

pub fn ensure_supported() -> Result<(), ScreenError> {
    if unsafe { CGPreflightScreenCaptureAccess() } {
        return Ok(());
    }
    if unsafe { CGRequestScreenCaptureAccess() } {
        return Ok(());
    }
    Err(ScreenError::PermissionDenied)
}

impl Session {
    pub fn start(radius: u32) -> Result<Self, ScreenError> {
        if radius > 256 {
            return Err(ScreenError::Unsupported);
        }
        let content = shareable_content()?;
        let displays: Vec<Retained<SCDisplay>> = unsafe { content.displays() }.iter().collect();
        let targets: Vec<DisplayTarget> = displays
            .into_iter()
            .filter_map(|display| {
                display_info(&display).map(|info| DisplayTarget { display, info })
            })
            .collect();
        if targets.is_empty() {
            return Err(ScreenError::CaptureFailed);
        }
        let pointer = pointer_location().ok_or(ScreenError::CaptureFailed)?;
        let index = targets
            .iter()
            .position(|target| target.info.contains(pointer.x, pointer.y))
            .unwrap_or(0);
        let capture = Arc::new(Mutex::new(CaptureState {
            radius,
            active_index: None,
            active: None,
            stream_id: 0,
            generation: 0,
            latest: None,
            unavailable_index: None,
            stopped: false,
            frozen: None,
            freeze_waiter: None,
            fine_anchor: None,
            fine_offset: (0, 0),
        }));
        let session = Self {
            radius,
            targets,
            own_applications: own_applications(&content),
            capture,
            running: Mutex::new(None),
            lifecycle: Mutex::new(()),
        };
        let _guard = session
            .lifecycle
            .lock()
            .map_err(|_| ScreenError::CaptureFailed)?;
        session.switch_to_locked(index)?;
        drop(_guard);
        Ok(session)
    }

    pub fn pointer(&self) -> Option<ScreenPoint> {
        let _guard = self.lifecycle.lock().ok()?;
        let pointer = pointer_location()?;
        let frozen = self
            .capture
            .lock()
            .ok()
            .and_then(|state| state.frozen.as_ref().map(|view| view.display));
        if let Some(display) = frozen {
            let mut state = self.capture.lock().ok()?;
            let offset = sync_fine_offset(&mut state, pointer);
            return local_point(pointer, display)
                .map(|point| apply_fine_offset(point, display, offset));
        }
        let index = self.display_index(pointer.x, pointer.y)?;
        self.ensure_active_locked(index).ok()?;
        let mut state = self.capture.lock().ok()?;
        let offset = sync_fine_offset(&mut state, pointer);
        let active = state.active?;
        local_point(pointer, active).map(|point| apply_fine_offset(point, active, offset))
    }

    pub fn latest_sample(&self, radius: u32) -> Option<ScreenSample> {
        if radius > self.radius {
            return None;
        }
        let mut state = self.capture.lock().ok()?;
        if state.stopped {
            return None;
        }
        if state.frozen.is_some() {
            let pointer = pointer_location()?;
            let offset = sync_fine_offset(&mut state, pointer);
            let frozen = state.frozen.as_ref()?;
            let point = local_point(pointer, frozen.display)
                .map(|point| apply_fine_offset(point, frozen.display, offset))?;
            return crop_frozen(&frozen.frame, point, radius);
        }
        state.latest.clone()
    }

    pub fn move_pointer(&self, dx: i32, dy: i32) -> Option<ScreenPoint> {
        let _guard = self.lifecycle.lock().ok()?;
        let pointer = pointer_location()?;
        let frozen = self
            .capture
            .lock()
            .ok()
            .and_then(|state| state.frozen.as_ref().map(|view| view.display));
        let active = match frozen {
            Some(display) => display,
            None => {
                let index = self.display_index(pointer.x, pointer.y)?;
                self.ensure_active_locked(index).ok()?;
                self.capture.lock().ok()?.active?
            }
        };
        let current = {
            let mut state = self.capture.lock().ok()?;
            let offset = sync_fine_offset(&mut state, pointer);
            let base = if frozen.is_some() {
                local_point_clamped(pointer, active)
            } else {
                local_point(pointer, active)?
            };
            apply_fine_offset(base, active, offset)
        };
        let x = (i64::from(current.x) + i64::from(dx)).clamp(0, active.pixel_width as i64 - 1);
        let y = (i64::from(current.y) + i64::from(dy)).clamp(0, active.pixel_height as i64 - 1);
        let global = CGPoint::new(
            active.frame.origin.x
                + (x as f64 + 0.25) * active.frame.size.width / active.pixel_width as f64,
            active.frame.origin.y
                + (y as f64 + 0.25) * active.frame.size.height / active.pixel_height as f64,
        );
        if unsafe { CGWarpMouseCursorPosition(global) } != 0 {
            return None;
        }
        let actual = pointer_location().unwrap_or(global);
        let actual_pixel =
            local_point(actual, active).unwrap_or_else(|| local_point_clamped(actual, active));
        if let Ok(mut state) = self.capture.lock() {
            state.fine_anchor = Some(actual);
            state.fine_offset = (
                x as i32 - actual_pixel.x as i32,
                y as i32 - actual_pixel.y as i32,
            );
        }
        Some(ScreenPoint {
            x: x as u32,
            y: y as u32,
        })
    }

    pub fn freeze(&self) -> Result<(), ScreenError> {
        let _guard = self
            .lifecycle
            .lock()
            .map_err(|_| ScreenError::CaptureFailed)?;
        let (sender, receiver) = mpsc::channel();
        {
            let mut state = self
                .capture
                .lock()
                .map_err(|_| ScreenError::CaptureFailed)?;
            if state.stopped {
                return Err(ScreenError::CaptureFailed);
            }
            if state.frozen.is_some() {
                return Ok(());
            }
            state.freeze_waiter = Some(sender);
        }
        match receiver.recv_timeout(Duration::from_secs(3)) {
            Ok(result) => result,
            Err(_) => {
                let mut state = self
                    .capture
                    .lock()
                    .map_err(|_| ScreenError::CaptureFailed)?;
                if state.frozen.is_some() {
                    return Ok(());
                }
                state.freeze_waiter = None;
                Err(ScreenError::CaptureFailed)
            }
        }
    }

    pub fn resume(&self) {
        let Ok(_guard) = self.lifecycle.lock() else {
            return;
        };
        if let Ok(mut state) = self.capture.lock() {
            state.frozen = None;
            state.latest = None;
            state.generation = state.generation.wrapping_add(1);
        }
    }

    pub fn is_frozen(&self) -> bool {
        self.capture
            .lock()
            .map(|state| state.frozen.is_some())
            .unwrap_or(false)
    }

    pub fn stop(&self) {
        let Ok(_guard) = self.lifecycle.lock() else {
            return;
        };
        if let Ok(mut state) = self.capture.lock() {
            if state.stopped {
                return;
            }
            state.stopped = true;
            state.stream_id = 0;
            state.active_index = None;
            state.active = None;
            state.fine_anchor = None;
            state.fine_offset = (0, 0);
            state.latest = None;
            state.frozen = None;
            if let Some(waiter) = state.freeze_waiter.take() {
                let _ = waiter.send(Err(ScreenError::CaptureFailed));
            }
            state.generation = state.generation.wrapping_add(1);
        }
        if let Some(stream) = self.running.lock().ok().and_then(|mut slot| slot.take()) {
            stream.stop();
        }
    }

    fn display_index(&self, x: f64, y: f64) -> Option<usize> {
        self.targets
            .iter()
            .position(|target| target.info.contains(x, y))
    }

    fn ensure_active_locked(&self, index: usize) -> Result<(), ScreenError> {
        {
            let state = self
                .capture
                .lock()
                .map_err(|_| ScreenError::CaptureFailed)?;
            if state.stopped {
                return Err(ScreenError::CaptureFailed);
            }
            if state.active_index == Some(index) && state.stream_id != 0 {
                return Ok(());
            }
            if state.unavailable_index == Some(index) {
                return Err(ScreenError::CaptureFailed);
            }
        }
        self.switch_to_locked(index)
    }

    fn switch_to_locked(&self, index: usize) -> Result<(), ScreenError> {
        {
            let mut state = self
                .capture
                .lock()
                .map_err(|_| ScreenError::CaptureFailed)?;
            state.stream_id = 0;
            state.active_index = None;
            state.active = None;
            state.fine_anchor = None;
            state.fine_offset = (0, 0);
            state.latest = None;
            state.frozen = None;
            if let Some(waiter) = state.freeze_waiter.take() {
                let _ = waiter.send(Err(ScreenError::CaptureFailed));
            }
            state.generation = state.generation.wrapping_add(1);
        }
        if let Some(previous) = self.running.lock().ok().and_then(|mut slot| slot.take()) {
            previous.stop();
        }
        let new_stream = match self.create_stream(index) {
            Ok(stream) => stream,
            Err(error) => {
                if let Ok(mut state) = self.capture.lock() {
                    state.unavailable_index = Some(index);
                }
                return Err(error);
            }
        };
        let mut state = self
            .capture
            .lock()
            .map_err(|_| ScreenError::CaptureFailed)?;
        if state.stopped {
            drop(state);
            new_stream.stop();
            return Err(ScreenError::CaptureFailed);
        }
        state.stream_id = new_stream.stream_id;
        state.active_index = Some(index);
        state.active = Some(self.targets[index].info);
        state.latest = None;
        state.unavailable_index = None;
        state.generation = state.generation.wrapping_add(1);
        drop(state);
        let mut running = self
            .running
            .lock()
            .map_err(|_| ScreenError::CaptureFailed)?;
        *running = Some(new_stream);
        Ok(())
    }

    fn create_stream(&self, index: usize) -> Result<RunningStream, ScreenError> {
        let target = &self.targets[index];
        let filter = if self.own_applications.is_empty() {
            unsafe {
                SCContentFilter::initWithDisplay_excludingWindows(
                    SCContentFilter::alloc(),
                    &target.display,
                    &NSArray::<SCWindow>::new(),
                )
            }
        } else {
            let applications = NSArray::from_retained_slice(&self.own_applications);
            unsafe {
                SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                    SCContentFilter::alloc(),
                    &target.display,
                    &applications,
                    &NSArray::<SCWindow>::new(),
                )
            }
        };
        let configuration = unsafe { SCStreamConfiguration::new() };
        unsafe {
            configuration.setSourceRect(CGRect::new(
                CGPoint::new(0.0, 0.0),
                CGSize::new(target.info.frame.size.width, target.info.frame.size.height),
            ));
            configuration.setWidth(target.info.pixel_width);
            configuration.setHeight(target.info.pixel_height);
            configuration.setMinimumFrameInterval(CMTime::new(1, 30));
            configuration.setQueueDepth(3);
            configuration.setPixelFormat(PIXEL_FORMAT_BGRA);
            configuration.setShowsCursor(false);
            configuration.setCapturesAudio(false);
        }
        let stream = unsafe {
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &configuration,
                None,
            )
        };
        let stream_id = NEXT_STREAM_ID.fetch_add(1, Ordering::Relaxed).max(1);
        let output = ScreenStreamOutput::new(Arc::downgrade(&self.capture), stream_id);
        let queue = DispatchQueue::new("flickdash.screen-capture", None);
        unsafe {
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::<dyn SCStreamOutput>::from_ref(&*output),
                    SCStreamOutputType::Screen,
                    Some(&queue),
                )
                .map_err(|_| ScreenError::CaptureFailed)?;
        }
        let (sender, receiver) = mpsc::channel();
        let block = RcBlock::new(move |error: *mut NSError| {
            let error = unsafe { Retained::retain(error) }
                .map(|value| Retained::into_raw(value) as usize)
                .unwrap_or(0);
            let _ = sender.send(error);
        });
        unsafe {
            stream.startCaptureWithCompletionHandler(Some(&block));
        }
        let error = receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| ScreenError::CaptureFailed)?;
        if error != 0 {
            let description = unsafe { Retained::from_raw(error as *mut NSError) }
                .as_deref()
                .map(|error| {
                    format!(
                        "{} {} {}",
                        error.domain(),
                        error.code(),
                        error.localizedDescription()
                    )
                })
                .unwrap_or_else(|| "no error object".to_string());
            eprintln!("flickdash: screen capture: start failed: {description}");
            if description.starts_with("-3801") || !unsafe { CGPreflightScreenCaptureAccess() } {
                return Err(ScreenError::PermissionDenied);
            }
            return Err(ScreenError::CaptureFailed);
        }
        Ok(RunningStream {
            stream,
            _output: output,
            _queue: queue,
            stream_id,
        })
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

    fn display(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        pixel_width: usize,
        pixel_height: usize,
    ) -> DisplayInfo {
        DisplayInfo {
            frame: CGRect::new(CGPoint::new(x, y), CGSize::new(width, height)),
            pixel_width,
            pixel_height,
        }
    }

    #[test]
    fn display_hit_testing_handles_negative_origins_and_boundaries() {
        let left = display(-1512.0, 0.0, 1512.0, 982.0, 3024, 1964);
        let right = display(0.0, 0.0, 1440.0, 900.0, 2880, 1800);
        assert!(left.contains(-1512.0, 0.0));
        assert!(!left.contains(0.0, 0.0));
        assert!(right.contains(0.0, 0.0));
        assert!(!right.contains(1440.0, 0.0));
    }

    #[test]
    fn local_points_use_the_selected_displays_device_pixels() {
        let left = display(-1512.0, 0.0, 1512.0, 982.0, 3024, 1964);
        let point = local_point(CGPoint::new(-1.0, 100.0), left).unwrap();
        assert_eq!(point, ScreenPoint { x: 3022, y: 200 });
        let clamped = local_point_clamped(CGPoint::new(0.0, 100.0), left);
        assert_eq!(clamped, ScreenPoint { x: 3023, y: 200 });
    }

    #[test]
    fn fine_offsets_reach_the_odd_device_pixel_a_retina_warp_cannot() {
        let left = display(-1512.0, 0.0, 1512.0, 982.0, 3024, 1964);
        let quantized = local_point(CGPoint::new(-799.0, 680.0), left).unwrap();
        assert_eq!(quantized, ScreenPoint { x: 1426, y: 1360 });
        let nudged = apply_fine_offset(quantized, left, (-1, 0));
        assert_eq!(nudged, ScreenPoint { x: 1425, y: 1360 });
        assert_eq!(
            apply_fine_offset(ScreenPoint { x: 0, y: 0 }, left, (-1, -1)),
            ScreenPoint { x: 0, y: 0 }
        );
        assert_eq!(
            apply_fine_offset(ScreenPoint { x: 3023, y: 1963 }, left, (4, 4)),
            ScreenPoint { x: 3023, y: 1963 }
        );
    }

    #[test]
    fn copying_bgra_rows_ignores_padding_and_marks_every_pixel_opaque() {
        let width = 2;
        let height = 2;
        let row_bytes = width * 4 + 4;
        let mut source = vec![0u8; row_bytes * height];
        source[0..4].copy_from_slice(&[1, 2, 3, 4]);
        source[4..8].copy_from_slice(&[5, 6, 7, 8]);
        let padded_row = row_bytes;
        source[padded_row..padded_row + 4].copy_from_slice(&[9, 10, 11, 12]);
        source[padded_row + 4..padded_row + 8].copy_from_slice(&[13, 14, 15, 16]);

        let rgba = copy_frame_rgba(source.as_ptr(), width, height, row_bytes);
        assert_eq!(
            rgba,
            vec![3, 2, 1, 255, 7, 6, 5, 255, 11, 10, 9, 255, 15, 14, 13, 255]
        );
    }
}
