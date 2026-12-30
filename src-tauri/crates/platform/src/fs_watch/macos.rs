//! macOS FSEvents stream backend.
//!
//! Watches each authorized root with directory-granularity events. A saved
//! `(history UUID, event ID)` cursor lets the stream replay changes that
//! happened while the application was closed. Dropped events, wrapped IDs,
//! changed roots or a replaced volume history ask the caller to rescan.

use super::{WatchCursor, WatchShared};
use dispatch2::{DispatchQueue, DispatchRetained};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const CREATE_NO_DEFER: u32 = 0x0000_0002;
const CREATE_WATCH_ROOT: u32 = 0x0000_0004;
const FSEVENTS_LATENCY: f64 = 0.2;

const EVENT_MUST_SCAN_SUBDIRS: u32 = 0x0000_0001;
const EVENT_USER_DROPPED: u32 = 0x0000_0002;
const EVENT_KERNEL_DROPPED: u32 = 0x0000_0004;
const EVENT_IDS_WRAPPED: u32 = 0x0000_0008;
const EVENT_HISTORY_DONE: u32 = 0x0000_0010;
const EVENT_ROOT_CHANGED: u32 = 0x0000_0020;
const RESCAN_FLAGS: u32 = EVENT_MUST_SCAN_SUBDIRS
    | EVENT_USER_DROPPED
    | EVENT_KERNEL_DROPPED
    | EVENT_IDS_WRAPPED
    | EVENT_ROOT_CHANGED;

const MAX_PENDING_CHANGED_DIRS: usize = 256;
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

type FSEventStreamCallback =
    extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *const u32, *const u64);

#[repr(C)]
struct FSEventStreamContext {
    version: isize,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*const c_void)>,
    copy_description: Option<extern "C" fn(*const c_void) -> *const c_void>,
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: FSEventStreamCallback,
        context: *const FSEventStreamContext,
        paths: *const c_void,
        since_when: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
    fn FSEventStreamStart(stream: *mut c_void) -> u8;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
    fn FSEventsGetCurrentEventId() -> u64;
    fn FSEventsCopyUUIDForDevice(dev: libc::dev_t) -> *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithFileSystemRepresentation(
        allocator: *const c_void,
        path: *const c_char,
    ) -> *const c_void;
    fn CFArrayCreate(
        allocator: *const c_void,
        values: *const *const c_void,
        num_values: isize,
        callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(value: *const c_void);
    fn CFUUIDCreateString(allocator: *const c_void, uuid: *const c_void) -> *const c_void;
    fn CFStringGetCString(
        string: *mut c_void,
        buffer: *mut u8,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    static kCFTypeArrayCallBacks: u8;
}

struct StreamContext {
    root: PathBuf,
    resolved_root: PathBuf,
    ignored: Vec<String>,
    history_id: String,
    device: libc::dev_t,
    shared: Arc<WatchShared>,
}

pub(super) struct Streams {
    streams: Vec<*mut c_void>,
    _queue: DispatchRetained<DispatchQueue>,
}

// SAFETY: FSEventStreamRef values are only accessed by the stream's dispatch
// queue or by `Drop`, which runs once after `FsWatcher` leaves its mutex.
unsafe impl Send for Streams {}

impl Drop for Streams {
    fn drop(&mut self) {
        for stream in self.streams.drain(..) {
            // SAFETY: each pointer was returned by FSEventStreamCreate and is
            // stopped/invalidated/released exactly once here.
            unsafe {
                FSEventStreamStop(stream);
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
            }
        }
    }
}

fn history_id_for_device(device: libc::dev_t) -> Option<String> {
    // SAFETY: CoreFoundation objects are queried and released in pairs.
    unsafe {
        let uuid = FSEventsCopyUUIDForDevice(device);
        if uuid.is_null() {
            return None;
        }
        let text = CFUUIDCreateString(std::ptr::null(), uuid);
        CFRelease(uuid);
        if text.is_null() {
            return None;
        }
        let mut buffer = [0u8; 64];
        let ok = CFStringGetCString(
            text.cast_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as isize,
            CF_STRING_ENCODING_UTF8,
        );
        CFRelease(text);
        if !ok {
            return None;
        }
        Some(
            CStr::from_ptr(buffer.as_ptr().cast())
                .to_string_lossy()
                .into_owned(),
        )
    }
}

pub(super) fn current_cursor(root: &Path) -> Option<WatchCursor> {
    let metadata = std::fs::metadata(root).ok()?;
    let history_id = history_id_for_device(metadata.dev() as libc::dev_t)?;
    // SAFETY: FSEventsGetCurrentEventId has no pointer arguments.
    let event_id = unsafe { FSEventsGetCurrentEventId() };
    Some(WatchCursor {
        event_id,
        history_id,
    })
}

fn cursor_start(
    saved: Option<&WatchCursor>,
    current_event: u64,
    current_history: Option<&str>,
) -> (u64, String, bool) {
    let history = current_history.unwrap_or("").to_string();
    match saved {
        Some(saved) => {
            let identity_changed =
                !history.is_empty() && !saved.history_id.is_empty() && saved.history_id != history;
            if saved.event_id > current_event || identity_changed {
                (current_event, history, true)
            } else {
                let resolved_history = if history.is_empty() {
                    saved.history_id.clone()
                } else {
                    history
                };
                (saved.event_id, resolved_history, false)
            }
        }
        None => (current_event, history, false),
    }
}

fn mark_rescan(shared: &WatchShared) {
    shared.rescan.store(true, Ordering::Release);
    shared.dirty.store(true, Ordering::Release);
}

fn update_cursor(shared: &WatchShared, root: &Path, cursor: WatchCursor) {
    if let Ok(mut cursors) = shared.cursors.lock() {
        cursors.insert(root.to_path_buf(), cursor);
    }
}

fn push_changed(shared: &WatchShared, path: PathBuf) -> bool {
    let Ok(mut pending) = shared.changed_dirs.lock() else {
        return false;
    };
    if pending.iter().any(|existing| existing == &path) {
        shared.dirty.store(true, Ordering::Release);
        return true;
    }
    if pending.len() >= MAX_PENDING_CHANGED_DIRS {
        return false;
    }
    pending.push(path);
    shared.dirty.store(true, Ordering::Release);
    true
}

fn event_is_ignored(context: &StreamContext, relative: &Path) -> bool {
    relative.components().any(|component| match component {
        Component::Normal(name) => name
            .to_str()
            .is_some_and(|name| context.ignored.iter().any(|ignored| ignored == name)),
        Component::ParentDir | Component::RootDir | Component::Prefix(_) => true,
        Component::CurDir => false,
    })
}

fn refresh_cursor_after_gap(context: &StreamContext, seen_event_id: u64) {
    // SAFETY: FSEventsGetCurrentEventId has no pointer arguments.
    let event_id = unsafe { FSEventsGetCurrentEventId() }.max(seen_event_id);
    let history_id =
        history_id_for_device(context.device).unwrap_or_else(|| context.history_id.clone());
    update_cursor(
        &context.shared,
        &context.root,
        WatchCursor {
            event_id,
            history_id,
        },
    );
}

extern "C" fn release_context(info: *const c_void) {
    if !info.is_null() {
        // SAFETY: `info` was created with Box::into_raw in start_stream.
        unsafe {
            drop(Box::from_raw(info as *mut StreamContext));
        }
    }
}

extern "C" fn on_events(
    _stream: *mut c_void,
    info: *mut c_void,
    num_events: usize,
    event_paths: *mut c_void,
    event_flags: *const u32,
    event_ids: *const u64,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if info.is_null() {
            return;
        }
        // SAFETY: `info` outlives this callback while the stream is alive.
        let context = unsafe { &*(info as *const StreamContext) };
        let mut max_event_id = 0u64;
        if !event_ids.is_null() {
            for index in 0..num_events {
                // SAFETY: FSEvents supplies `num_events` IDs.
                let event_id = unsafe { *event_ids.add(index) };
                max_event_id = max_event_id.max(event_id);
            }
        }
        if max_event_id > 0 {
            update_cursor(
                &context.shared,
                &context.root,
                WatchCursor {
                    event_id: max_event_id,
                    history_id: context.history_id.clone(),
                },
            );
        }
        if num_events == 0 || event_paths.is_null() || event_flags.is_null() {
            return;
        }
        let mut needs_rescan = false;
        // SAFETY: without kFSEventStreamCreateFlagUseCFTypes the callback
        // receives an array of C strings.
        let paths = event_paths as *const *const c_char;
        for index in 0..num_events {
            // SAFETY: FSEvents supplies `num_events` flags and paths.
            let flags = unsafe { *event_flags.add(index) };
            if flags & RESCAN_FLAGS != 0 {
                needs_rescan = true;
                continue;
            }
            if flags & EVENT_HISTORY_DONE != 0 {
                continue;
            }
            let raw_path = unsafe { *paths.add(index) };
            if raw_path.is_null() {
                continue;
            }
            // SAFETY: path pointers are valid NUL-terminated C strings.
            let bytes = unsafe { CStr::from_ptr(raw_path) }.to_bytes();
            let event_path = Path::new(std::ffi::OsStr::from_bytes(bytes));
            let relative = if let Ok(relative) = event_path.strip_prefix(&context.root) {
                relative
            } else if let Ok(relative) = event_path.strip_prefix(&context.resolved_root) {
                relative
            } else {
                continue;
            };
            if event_is_ignored(context, relative) {
                continue;
            }
            let mapped = context.root.join(relative);
            if !push_changed(&context.shared, mapped) {
                needs_rescan = true;
                break;
            }
        }
        if needs_rescan {
            mark_rescan(&context.shared);
            refresh_cursor_after_gap(context, max_event_id);
        }
    }));
    if result.is_err() && !info.is_null() {
        // SAFETY: the stream context stays alive for the duration of the
        // callback; a panic here must only degrade to a full rescan.
        unsafe {
            let context = &*(info as *const StreamContext);
            mark_rescan(&context.shared);
        }
    }
}

fn start_one(
    root: &Path,
    ignored: &[String],
    queue: &DispatchRetained<DispatchQueue>,
    shared: &Arc<WatchShared>,
    saved: Option<&WatchCursor>,
) -> Result<*mut c_void, ()> {
    let metadata = std::fs::metadata(root).map_err(|_| ())?;
    let device = metadata.dev() as libc::dev_t;
    let resolved_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    // SAFETY: FSEventsGetCurrentEventId has no pointer arguments.
    let current_event = unsafe { FSEventsGetCurrentEventId() };
    let current_history = history_id_for_device(device);
    let (since, history_id, needs_rescan) =
        cursor_start(saved, current_event, current_history.as_deref());
    update_cursor(
        shared,
        root,
        WatchCursor {
            event_id: since,
            history_id: history_id.clone(),
        },
    );
    if needs_rescan {
        mark_rescan(shared);
    }

    let path_bytes = resolved_root.as_os_str().as_bytes();
    let c_path = CString::new(path_bytes).map_err(|_| ())?;
    // SAFETY: the C string and CoreFoundation objects are kept alive for the
    // required range and released in pairs.
    let cf_array = unsafe {
        let cf_path = CFStringCreateWithFileSystemRepresentation(std::ptr::null(), c_path.as_ptr());
        if cf_path.is_null() {
            return Err(());
        }
        let values = [cf_path];
        let cf_array = CFArrayCreate(
            std::ptr::null(),
            values.as_ptr(),
            1,
            std::ptr::addr_of!(kCFTypeArrayCallBacks).cast(),
        );
        CFRelease(cf_path);
        if cf_array.is_null() {
            return Err(());
        }
        cf_array
    };
    let info = Box::into_raw(Box::new(StreamContext {
        root: root.to_path_buf(),
        resolved_root,
        ignored: ignored.to_vec(),
        history_id,
        device,
        shared: Arc::clone(shared),
    }));
    let context = FSEventStreamContext {
        version: 0,
        info: info.cast(),
        retain: None,
        release: Some(release_context),
        copy_description: None,
    };
    // SAFETY: all pointers are valid for the call; the stream retains the
    // context and calls release_context when it is released.
    let stream = unsafe {
        FSEventStreamCreate(
            std::ptr::null(),
            on_events,
            &context,
            cf_array,
            since,
            FSEVENTS_LATENCY,
            CREATE_NO_DEFER | CREATE_WATCH_ROOT,
        )
    };
    // SAFETY: cf_array is no longer needed after FSEventStreamCreate.
    unsafe {
        CFRelease(cf_array);
    }
    if stream.is_null() {
        // SAFETY: the stream was not created, so nothing else owns `info`.
        unsafe {
            drop(Box::from_raw(info));
        }
        return Err(());
    }
    // SAFETY: the queue is retained by `Streams` for the stream's lifetime.
    let queue_ptr = DispatchRetained::as_ptr(queue).as_ptr().cast::<c_void>();
    unsafe {
        FSEventStreamSetDispatchQueue(stream, queue_ptr);
        if FSEventStreamStart(stream) == 0 {
            FSEventStreamInvalidate(stream);
            FSEventStreamRelease(stream);
            return Err(());
        }
    }
    Ok(stream)
}

pub(super) fn start_streams(
    roots: &[PathBuf],
    ignored: &[String],
    shared: Arc<WatchShared>,
    initial: &HashMap<PathBuf, WatchCursor>,
) -> (Option<Streams>, Vec<PathBuf>) {
    let queue = DispatchQueue::new("flickdash.fsevents", None);
    let mut streams = Vec::new();
    let mut failed = Vec::new();
    for root in roots {
        match start_one(root, ignored, &queue, &shared, initial.get(root)) {
            Ok(stream) => streams.push(stream),
            Err(()) => failed.push(root.clone()),
        }
    }
    let streams = (!streams.is_empty()).then_some(Streams {
        streams,
        _queue: queue,
    });
    (streams, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_start_replays_saved_position_or_requests_rescan() {
        let saved = WatchCursor {
            event_id: 42,
            history_id: "uuid-a".into(),
        };
        assert_eq!(
            cursor_start(Some(&saved), 100, Some("uuid-a")),
            (42, "uuid-a".into(), false)
        );
        assert_eq!(
            cursor_start(Some(&saved), 100, Some("uuid-b")),
            (100, "uuid-b".into(), true)
        );
        assert_eq!(
            cursor_start(Some(&saved), 41, Some("uuid-a")),
            (41, "uuid-a".into(), true)
        );
        assert_eq!(
            cursor_start(None, 100, Some("uuid-a")),
            (100, "uuid-a".into(), false)
        );
    }

    #[test]
    fn dropped_and_wrapped_events_require_rescan() {
        for flag in [
            EVENT_MUST_SCAN_SUBDIRS,
            EVENT_USER_DROPPED,
            EVENT_KERNEL_DROPPED,
            EVENT_IDS_WRAPPED,
            EVENT_ROOT_CHANGED,
        ] {
            assert_ne!(flag & RESCAN_FLAGS, 0);
        }
        assert_eq!(EVENT_HISTORY_DONE & RESCAN_FLAGS, 0);
    }

    #[test]
    fn current_cursor_reports_history_uuid_and_event_id() {
        let temp = tempfile::tempdir().unwrap();
        let cursor = current_cursor(temp.path()).expect("FSEvents history cursor");
        assert!(cursor.event_id > 0);
        assert!(!cursor.history_id.is_empty());
    }
}
