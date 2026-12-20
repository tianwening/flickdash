//! The icon cache and the limit on concurrent icon extractions.
//!
//! Every visible result asks for its application icon. Two things have to be
//! kept under control: how many extractions run at the same time, and how
//! much memory the rendered images take up.
//!
//! * A request for an icon that is already being extracted waits for that
//!   extraction instead of starting a second one.
//! * The cache is bounded. When it is full the oldest entries are dropped.
//! * At most a few extractions run in parallel, so the window thread stays
//!   free.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Condvar, Mutex};

/// The largest number of icons kept in memory.
pub const ICON_CACHE_LIMIT: usize = 256;

/// The number of icons that are extracted at the same time.
pub const ICON_CONCURRENCY: usize = 4;

/// The cache of rendered icons, keyed by command id.
#[derive(Default)]
pub struct IconCache {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// The rendered icons in the order they were added.
    entries: HashMap<String, Option<String>>,
    /// The order in which the entries were added, for the capacity limit.
    order: Vec<String>,
    /// The waiting requests of an extraction that is already running.
    pending: HashMap<String, Vec<Sender<Option<String>>>>,
}

impl IconCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the cached icon when it is already known.
    pub fn get(&self, id: &str) -> Option<Option<String>> {
        let inner = self.inner.lock().ok()?;
        inner.entries.get(id).cloned()
    }

    /// Registers interest in an icon that is not cached yet.
    ///
    /// The first caller gets `None` and does the extraction. Every further
    /// caller gets a receiver and waits for the result of that extraction.
    pub fn subscribe(&self, id: &str) -> Option<Receiver<Option<String>>> {
        let mut inner = self.inner.lock().ok()?;
        if inner.entries.contains_key(id) {
            return None;
        }
        match inner.pending.get_mut(id) {
            Some(waiters) => {
                let (sender, receiver) = channel();
                waiters.push(sender);
                Some(receiver)
            }
            None => {
                // The first caller does the extraction. It is on record so
                // the next callers wait for its result instead of starting
                // a second extraction.
                inner.pending.insert(id.to_string(), Vec::new());
                None
            }
        }
    }

    /// Stores the result of an extraction and wakes up everyone who waited
    /// for it.
    pub fn store(&self, id: &str, icon: Option<String>) {
        let waiters = {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            let key = id.to_string();
            let is_new = inner.entries.insert(key.clone(), icon.clone()).is_none();
            if is_new {
                inner.order.push(key);
            }
            while inner.order.len() > ICON_CACHE_LIMIT {
                let oldest = inner.order.remove(0);
                inner.entries.remove(&oldest);
            }
            inner.pending.remove(id).unwrap_or_default()
        };
        for waiter in waiters {
            let _ = waiter.send(icon.clone());
        }
    }

    /// The number of cached icons.
    pub fn len(&self) -> usize {
        self.inner.lock().map(|inner| inner.entries.len()).unwrap_or(0)
    }

}

/// Limits how many icon extractions run at the same time.
pub struct IconLimiter {
    state: Mutex<usize>,
    signal: Condvar,
    limit: usize,
}

impl IconLimiter {
    pub fn new(limit: usize) -> Self {
        IconLimiter {
            state: Mutex::new(0),
            signal: Condvar::new(),
            limit: limit.max(1),
        }
    }

    /// Waits until a slot is free and takes it.
    pub fn acquire(&self) -> IconSlot<'_> {
        let mut active = match self.state.lock() {
            Ok(active) => active,
            Err(poisoned) => poisoned.into_inner(),
        };
        while *active >= self.limit {
            active = match self.signal.wait(active) {
                Ok(active) => active,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        *active += 1;
        IconSlot { limiter: self }
    }
}

/// The slot of one running extraction. It is released when it is dropped.
pub struct IconSlot<'a> {
    limiter: &'a IconLimiter,
}

impl Drop for IconSlot<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.limiter.state.lock() {
            *active = active.saturating_sub(1);
            self.limiter.signal.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_request_waits_for_the_running_extraction() {
        let cache = IconCache::new();
        assert!(cache.get("app:one").is_none());
        // The first caller does the work itself.
        assert!(cache.subscribe("app:one").is_none());
        // A caller that arrives while the extraction runs waits for it.
        let second = cache.subscribe("app:one").expect("second waits");
        cache.store("app:one", Some("data:icon".to_string()));
        assert_eq!(second.recv().expect("result"), Some("data:icon".to_string()));
        assert_eq!(
            cache.get("app:one"),
            Some(Some("data:icon".to_string()))
        );
        // A request after the result is known does not wait.
        assert!(cache.subscribe("app:one").is_none());
    }

    #[test]
    fn an_empty_result_is_remembered_and_wakes_the_waiters() {
        let cache = IconCache::new();
        assert!(cache.subscribe("app:missing").is_none());
        let second = cache.subscribe("app:missing").expect("second waits");
        cache.store("app:missing", None);
        assert_eq!(second.recv().expect("result"), None);
        assert_eq!(cache.get("app:missing"), Some(None));
        assert!(cache.subscribe("app:missing").is_none());
    }

    #[test]
    fn the_cache_is_bounded() {
        let cache = IconCache::new();
        for index in 0..(ICON_CACHE_LIMIT + 10) {
            cache.store(&format!("app:{index}"), Some(format!("data:{index}")));
        }
        assert_eq!(cache.len(), ICON_CACHE_LIMIT);
        assert!(cache.get("app:0").is_none(), "the oldest entry is dropped");
        assert!(cache.get(&format!("app:{}", ICON_CACHE_LIMIT + 9)).is_some());
    }

    #[test]
    fn the_limiter_never_runs_more_than_the_limit() {
        let limiter = IconLimiter::new(2);
        let slot = limiter.acquire();
        let other = limiter.acquire();
        assert_eq!(*limiter.state.lock().expect("state"), 2);
        drop(slot);
        drop(other);
        assert_eq!(*limiter.state.lock().expect("state"), 0);
    }
}
