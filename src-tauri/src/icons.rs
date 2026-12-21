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
//! * A rescan bumps the cache generation: cached icons are dropped, and an
//!   extraction that started before the rescan never re-enters the cache,
//!   so a rebuilt index cannot be served a stale icon. Waiters of such an
//!   in-flight extraction are woken with no value, and the front end asks
//!   again once the new index is published.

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
    /// Increased on every invalidation. Extractions record the generation
    /// they started at and may only cache under that same generation.
    generation: u64,
}

impl IconCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The current cache generation. Callers record it before starting an
    /// extraction and pass it back to [`IconCache::store_at`].
    pub fn generation(&self) -> u64 {
        self.inner.lock().map(|inner| inner.generation).unwrap_or(0)
    }

    /// Drops every cached icon and moves to a new generation. Returns the
    /// new generation number. Waiters of in-flight extractions are woken
    /// with no value so nobody hangs, and the results of extractions that
    /// started earlier are no longer cached.
    pub fn invalidate(&self) -> u64 {
        let waiters = {
            let Ok(mut inner) = self.inner.lock() else {
                return self.generation();
            };
            inner.generation += 1;
            inner.entries.clear();
            inner.order.clear();
            std::mem::take(&mut inner.pending)
        };
        for senders in waiters.into_values() {
            for sender in senders {
                let _ = sender.send(None);
            }
        }
        self.generation()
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
    /// for it. The result is only cached when `generation` is still current:
    /// after a rescan the extraction read an icon that may belong to the
    /// previous index, and a later request must re-extract instead.
    pub fn store_at(&self, id: &str, generation: u64, icon: Option<String>) {
        let waiters = {
            let Ok(mut inner) = self.inner.lock() else {
                return;
            };
            let key = id.to_string();
            if inner.generation == generation {
                let is_new = inner.entries.insert(key.clone(), icon.clone()).is_none();
                if is_new {
                    inner.order.push(key);
                }
                while inner.order.len() > ICON_CACHE_LIMIT {
                    let oldest = inner.order.remove(0);
                    inner.entries.remove(&oldest);
                }
            }
            inner.pending.remove(id).unwrap_or_default()
        };
        for waiter in waiters {
            let _ = waiter.send(icon.clone());
        }
    }

    /// The number of cached icons.
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .map(|inner| inner.entries.len())
            .unwrap_or(0)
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

    /// Stores under whatever generation is current. Production callers must
    /// use `store_at` with the generation they recorded before extracting.
    impl IconCache {
        fn store(&self, id: &str, icon: Option<String>) {
            let generation = self.generation();
            self.store_at(id, generation, icon);
        }
    }

    #[test]
    fn a_second_request_waits_for_the_running_extraction() {
        let cache = IconCache::new();
        assert!(cache.get("app:one").is_none());
        // The first caller does the work itself.
        assert!(cache.subscribe("app:one").is_none());
        // A caller that arrives while the extraction runs waits for it.
        let second = cache.subscribe("app:one").expect("second waits");
        cache.store("app:one", Some("data:icon".to_string()));
        assert_eq!(
            second.recv().expect("result"),
            Some("data:icon".to_string())
        );
        assert_eq!(cache.get("app:one"), Some(Some("data:icon".to_string())));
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
        assert!(cache
            .get(&format!("app:{}", ICON_CACHE_LIMIT + 9))
            .is_some());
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

    #[test]
    fn invalidation_drops_cached_icons_and_bumps_the_generation() {
        let cache = IconCache::new();
        cache.store("app:one", Some("data:old".to_string()));
        assert_eq!(cache.get("app:one"), Some(Some("data:old".to_string())));
        let next = cache.invalidate();
        assert_eq!(next, 1);
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.get("app:one"), None);
        // A request after the rescan extracts again and caches under the
        // new generation.
        assert!(cache.subscribe("app:one").is_none());
        cache.store("app:one", Some("data:new".to_string()));
        assert_eq!(cache.get("app:one"), Some(Some("data:new".to_string())));
    }

    #[test]
    fn an_in_flight_result_from_an_older_generation_is_not_cached() {
        let cache = IconCache::new();
        // The extraction starts under generation 0.
        let started = cache.generation();
        assert!(cache.subscribe("app:slow").is_none());
        let waiter = cache.subscribe("app:slow").expect("second waits");
        // A rescan happens while the extraction runs.
        cache.invalidate();
        // The waiter is woken with no value instead of hanging.
        assert_eq!(waiter.recv().expect("wake"), None);
        // The old extraction finishes with a stale icon.
        cache.store_at("app:slow", started, Some("data:stale".to_string()));
        // The stale icon never enters the cache of the new generation.
        assert_eq!(cache.get("app:slow"), None);
        assert_eq!(cache.len(), 0);
        // A fresh request under the new generation extracts again.
        assert!(cache.subscribe("app:slow").is_none());
    }

    #[test]
    fn invalidation_clears_pending_claims_so_a_rescan_can_extract() {
        let cache = IconCache::new();
        // An extraction was claimed but never finished (its thread died).
        assert!(cache.subscribe("app:dead").is_none());
        // Without invalidation a new caller would wait forever on the dead
        // claim; after a rescan the first caller again claims the work.
        cache.invalidate();
        assert!(
            cache.subscribe("app:dead").is_none(),
            "claim resets with the generation"
        );
        let waiter = cache.subscribe("app:dead").expect("second waits again");
        cache.store("app:dead", Some("data:fresh".to_string()));
        assert_eq!(
            waiter.recv().expect("result"),
            Some("data:fresh".to_string())
        );
    }
}
