//! In-process Spotlight document search backed by `NSMetadataQuery`.

use super::SearchError;
use block2::RcBlock;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_foundation::{
    NSArray, NSMetadataItem, NSMetadataItemPathKey, NSMetadataItemURLKey, NSMetadataQuery,
    NSMetadataQueryDidFinishGatheringNotification, NSNotification, NSNotificationCenter,
    NSObjectProtocol, NSOperationQueue, NSPredicate, NSString, NSURL,
};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const WAIT_SLICE: Duration = Duration::from_millis(15);

/// `NSMetadataQuery` is not marked `Send`/`Sync` by `objc2-foundation`. All
/// accesses from our code are serialized through the mutex and the query's
/// dedicated operation queue, so moving the retained handle between blocks is
/// sound.
struct SendQuery(Retained<NSMetadataQuery>);
// SAFETY: every call on the wrapped query is serialized by the mutex. The
// query's own internal work runs on the operation queue configured below.
unsafe impl Send for SendQuery {}
unsafe impl Sync for SendQuery {}

struct QueryShared {
    outcome: Mutex<Option<Result<Vec<PathBuf>, SearchError>>>,
    ready: Condvar,
    cancelled: AtomicBool,
}

impl QueryShared {
    fn new() -> Self {
        Self {
            outcome: Mutex::new(None),
            ready: Condvar::new(),
            cancelled: AtomicBool::new(false),
        }
    }

    fn complete(&self, outcome: Result<Vec<PathBuf>, SearchError>) {
        if let Ok(mut slot) = self.outcome.lock() {
            if slot.is_none() {
                *slot = Some(outcome);
                self.ready.notify_all();
            }
        }
    }
}

struct ObserverGuard {
    center: Retained<NSNotificationCenter>,
    token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

impl Drop for ObserverGuard {
    fn drop(&mut self) {
        let Some(token) = self.token.take() else {
            return;
        };
        // SAFETY: `token` is the observer object returned by `addObserver...`.
        let raw: &AnyObject = unsafe { &*(Retained::as_ptr(&token).cast::<AnyObject>()) };
        // SAFETY: `raw` is the exact observer token registered above.
        unsafe {
            self.center.removeObserver(raw);
        }
    }
}

fn item_path(item: &NSMetadataItem) -> Option<PathBuf> {
    // SAFETY: both are immutable Foundation key constants.
    let path_key = unsafe { NSMetadataItemPathKey };
    // SAFETY: `NSMetadataItemURLKey` is an immutable Foundation key constant.
    let url_key = unsafe { NSMetadataItemURLKey };
    if let Some(value) = item.valueForAttribute(path_key) {
        if let Some(text) = value.downcast_ref::<NSString>() {
            return Some(PathBuf::from(text.to_string()));
        }
    }
    let value = item.valueForAttribute(url_key)?;
    let url = value.downcast_ref::<NSURL>()?;
    url.path().map(|path| PathBuf::from(path.to_string()))
}

fn collect_results(
    query: &NSMetadataQuery,
    max_output_bytes: usize,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> Result<Vec<PathBuf>, SearchError> {
    use std::os::unix::ffi::OsStrExt;

    let count = query.resultCount();
    let mut paths = Vec::with_capacity(count.min(4096));
    let mut output_bytes = 0usize;
    for index in 0..count {
        if cancelled.load(Ordering::Acquire) {
            return Err(SearchError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(SearchError::TimedOut);
        }
        let result = query.resultAtIndex(index);
        let Ok(item) = result.downcast::<NSMetadataItem>() else {
            continue;
        };
        let Some(path) = item_path(&item) else {
            continue;
        };
        let path_bytes = path.as_os_str().as_bytes().len() + 1;
        if path_bytes > max_output_bytes.saturating_sub(output_bytes) {
            return Err(SearchError::TooBroad);
        }
        output_bytes += path_bytes;
        paths.push(path);
    }
    Ok(paths)
}

fn build_scopes(roots: &[PathBuf]) -> Result<Vec<Retained<NSURL>>, SearchError> {
    let mut urls = Vec::with_capacity(roots.len());
    for root in roots {
        let Some(text) = root.to_str() else {
            return Err(SearchError::Unavailable);
        };
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(text), true);
        urls.push(url);
    }
    Ok(urls)
}

fn content_predicate(query: &str) -> Retained<NSPredicate> {
    let format = NSString::from_str("kMDItemTextContent CONTAINS[cd] %@");
    let argument = NSString::from_str(query);
    let arguments = NSArray::from_slice(&[argument.as_ref()]);
    // SAFETY: the predicate format has exactly one `%@` placeholder and
    // `arguments` contains exactly one `NSString`, matching the format.
    unsafe { NSPredicate::predicateWithFormat_argumentArray(&format, Some(&arguments)) }
}

/// Runs one Spotlight metadata query in this process. Returns `Unavailable`
/// only when the native query could not be configured or started, so callers
/// can fall back to `mdfind`; timeout, cancellation and size caps are final.
pub(super) fn search(
    roots: &[PathBuf],
    query: &str,
    deadline: Instant,
    max_output_bytes: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    autoreleasepool(|_pool| {
        let predicate = content_predicate(query);
        run_query(roots, &predicate, deadline, max_output_bytes, cancelled)
    })
}

fn run_query(
    roots: &[PathBuf],
    predicate: &NSPredicate,
    deadline: Instant,
    max_output_bytes: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<PathBuf>, SearchError> {
    if cancelled() {
        return Err(SearchError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(SearchError::TimedOut);
    }
    let scopes = build_scopes(roots)?;
    let scope_array = NSArray::from_retained_slice(&scopes);

    let queue = NSOperationQueue::new();
    let query = NSMetadataQuery::new();
    query.setPredicate(Some(predicate));
    query.setNotificationBatchingInterval(0.02);
    // SAFETY: every element in `scope_array` is an `NSURL` file URL, which is
    // the documented element type of `searchScopes`.
    unsafe {
        query.setSearchScopes(scope_array.cast_unchecked::<AnyObject>());
        query.setOperationQueue(Some(&queue));
    }

    let query_object: *const NSMetadataQuery = &*query;
    let handle = Arc::new(Mutex::new(SendQuery(query)));
    let shared = Arc::new(QueryShared::new());

    let observer_handle = Arc::clone(&handle);
    let observer_shared = Arc::clone(&shared);
    let observer = RcBlock::new(move |_notification: NonNull<NSNotification>| {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Ok(query) = observer_handle.lock() else {
                return Err(SearchError::Unavailable);
            };
            query.0.disableUpdates();
            let result = collect_results(
                &query.0,
                max_output_bytes,
                deadline,
                &observer_shared.cancelled,
            );
            query.0.stopQuery();
            result
        }))
        .unwrap_or(Err(SearchError::Unavailable));
        observer_shared.complete(outcome);
    });

    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: `handle` keeps the query alive for as long as the observer token
    // is registered, and `query_object` came from the retained query above.
    let observer_object: &AnyObject = unsafe { &*query_object.cast::<AnyObject>() };
    // SAFETY: the observer block only captures `Arc`/`'static` values; the
    // notification center delivers it on the dedicated operation queue.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSMetadataQueryDidFinishGatheringNotification),
            Some(observer_object),
            Some(&queue),
            &observer,
        )
    };
    let _observer_guard = ObserverGuard {
        center: center.clone(),
        token: Some(token),
    };

    let start_handle = Arc::clone(&handle);
    let start_shared = Arc::clone(&shared);
    let start = RcBlock::new(move || {
        let started = match start_handle.lock() {
            Ok(query) => query.0.startQuery(),
            Err(_) => false,
        };
        if !started {
            start_shared.complete(Err(SearchError::Unavailable));
        }
    });
    // SAFETY: the block captures only `Arc` values and runs on the query's
    // dedicated operation queue.
    unsafe {
        queue.addOperationWithBlock(&start);
    }

    let guard = match shared.outcome.lock() {
        Ok(guard) => guard,
        Err(_) => return Err(SearchError::Unavailable),
    };
    let mut guard = guard;
    loop {
        if let Some(outcome) = guard.take() {
            return outcome;
        }
        let stop_reason = if cancelled() {
            Some(SearchError::Cancelled)
        } else if Instant::now() >= deadline {
            Some(SearchError::TimedOut)
        } else {
            None
        };
        if let Some(reason) = stop_reason {
            shared.cancelled.store(true, Ordering::Release);
            let stop_handle = Arc::clone(&handle);
            let stop = RcBlock::new(move || {
                if let Ok(query) = stop_handle.lock() {
                    query.0.stopQuery();
                }
            });
            // SAFETY: the block only captures an `Arc`, and `stopQuery` is
            // delivered to the query's operation queue below.
            unsafe {
                queue.addOperationWithBlock(&stop);
            }
            return Err(reason);
        }
        let (next, _) = match shared.ready.wait_timeout(guard, WAIT_SLICE) {
            Ok(result) => result,
            Err(_) => return Err(SearchError::Unavailable),
        };
        guard = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_predicate_is_case_and_diacritic_insensitive_contains() {
        let predicate = autoreleasepool(|_pool| content_predicate(r#"文档 "quote"*?\text"#));
        let format = predicate.predicateFormat().to_string();
        assert!(format.starts_with("kMDItemTextContent CONTAINS[cd] "));
        assert!(format.contains("文档"));
        assert!(format.contains("quote"));
    }
}
