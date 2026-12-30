use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

#[cfg(not(target_os = "macos"))]
use crate::windows_usn::{self, UsnCursor};

#[cfg(target_os = "macos")]
mod macos;

/// Recursive snapshot of directory modification times under watched roots.
pub type DirMtimeSnapshot = BTreeMap<PathBuf, SystemTime>;

/// Default cap on directories tracked by the recursive watcher so a huge root
/// cannot starve background I/O.
pub const DEFAULT_MAX_WATCHED_DIRS: usize = 4_096;
/// Default cap on directory depth tracked by the recursive watcher.
pub const DEFAULT_MAX_WATCH_DEPTH: usize = 6;
/// Default poll interval between recursive directory mtime checks.
pub const DEFAULT_WATCH_INTERVAL: Duration = Duration::from_secs(2);

/// Returns the current native change cursor for `root`, when the platform
/// can provide one. macOS FSEvents exposes a per-volume history UUID and event
/// ID; other platforms return `None`.
pub fn current_watch_cursor(root: &Path) -> Option<WatchCursor> {
    #[cfg(target_os = "macos")]
    {
        macos::current_cursor(root)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = root;
        None
    }
}

/// Saved position of an OS-native change stream. On macOS this is the
/// per-volume FSEvents history UUID plus the last delivered event ID; on
/// other platforms the map is simply empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchCursor {
    pub event_id: u64,
    pub history_id: String,
}

/// Captures modification times for `roots` and their non-ignored
/// subdirectories up to `max_depth` and `max_dirs`.
pub fn snapshot_dir_mtimes(
    roots: &[PathBuf],
    ignored_names: &[&str],
    max_depth: usize,
    max_dirs: usize,
) -> DirMtimeSnapshot {
    let mut map = DirMtimeSnapshot::new();
    if max_dirs == 0 {
        return map;
    }
    let mut stack: Vec<(PathBuf, usize)> = roots
        .iter()
        .filter(|path| path.is_dir())
        .map(|path| (path.clone(), 0))
        .collect();
    while let Some((dir, depth)) = stack.pop() {
        if map.len() >= max_dirs {
            break;
        }
        let Ok(meta) = std::fs::symlink_metadata(&dir) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        if let Ok(modified) = meta.modified() {
            map.insert(dir.clone(), modified);
        }
        if depth >= max_depth || map.len() >= max_dirs {
            continue;
        }
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        for child in read_dir.flatten() {
            if map.len() + stack.len() >= max_dirs {
                break;
            }
            let Ok(ft) = child.file_type() else {
                continue;
            };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let name = child.file_name().to_string_lossy().to_string();
            if ignored_names.contains(&name.as_str()) {
                continue;
            }
            stack.push((child.path(), depth + 1));
        }
    }
    map
}

/// Returns true when any tracked directory was added, removed, or modified.
pub fn has_dir_changes(previous: &DirMtimeSnapshot, current: &DirMtimeSnapshot) -> bool {
    previous != current
}

struct WatchShared {
    dirty: AtomicBool,
    rescan: AtomicBool,
    changed_dirs: Mutex<Vec<PathBuf>>,
    cursors: Mutex<std::collections::HashMap<PathBuf, WatchCursor>>,
}

impl WatchShared {
    fn new() -> Self {
        Self {
            dirty: AtomicBool::new(false),
            rescan: AtomicBool::new(false),
            changed_dirs: Mutex::new(Vec::new()),
            cursors: Mutex::new(std::collections::HashMap::new()),
        }
    }
}

/// Cross-platform recursive directory watcher. macOS uses FSEvents and falls
/// back to the directory-mtime polling below for roots/volumes where a stream
/// cannot start; Windows uses the NTFS USN journal with the same mtime fallback.
pub struct FsWatcher {
    stop: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    shared: Arc<WatchShared>,
    handle: Option<JoinHandle<()>>,
    #[cfg(target_os = "macos")]
    streams: Option<macos::Streams>,
}

impl FsWatcher {
    pub fn start(roots: Vec<PathBuf>, ignored_names: Vec<String>, interval: Duration) -> Self {
        Self::start_with_cursors(roots, ignored_names, interval, HashMap::new())
    }

    /// Starts watching with the last persisted native positions. The cursor
    /// map is only used by the macOS FSEvents backend.
    pub fn start_with_cursors(
        roots: Vec<PathBuf>,
        ignored_names: Vec<String>,
        interval: Duration,
        initial_cursors: HashMap<PathBuf, WatchCursor>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(roots.is_empty()));
        let shared = Arc::new(WatchShared::new());

        if roots.is_empty() {
            return Self {
                stop,
                ready,
                shared,
                handle: None,
                #[cfg(target_os = "macos")]
                streams: None,
            };
        }

        #[cfg(target_os = "macos")]
        let (streams, handle) = {
            let (mut started, failed) = macos::start_streams(
                &roots,
                &ignored_names,
                Arc::clone(&shared),
                &initial_cursors,
            );
            let handle = if failed.is_empty() {
                ready.store(true, Ordering::Release);
                None
            } else {
                spawn_mtime_thread(
                    failed,
                    ignored_names,
                    interval,
                    Arc::clone(&stop),
                    Arc::clone(&ready),
                    Arc::clone(&shared),
                )
            };
            (started.take(), handle)
        };
        #[cfg(target_os = "macos")]
        if streams.is_none() && handle.is_none() {
            ready.store(true, Ordering::Release);
        }

        #[cfg(not(target_os = "macos"))]
        let _ = &initial_cursors;
        #[cfg(not(target_os = "macos"))]
        let handle = spawn_native_watch_thread(
            roots,
            ignored_names,
            interval,
            Arc::clone(&stop),
            Arc::clone(&ready),
            Arc::clone(&shared),
        );
        #[cfg(not(target_os = "macos"))]
        if handle.is_none() {
            ready.store(true, Ordering::Release);
        }

        Self {
            stop,
            ready,
            shared,
            handle,
            #[cfg(target_os = "macos")]
            streams,
        }
    }

    /// Returns true once the initial baseline snapshot has been captured.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    /// Atomically returns and clears whether any watched directory changed.
    pub fn take_dirty(&self) -> bool {
        self.shared.dirty.swap(false, Ordering::AcqRel)
    }

    /// Drains the list of changed directories collected since the last call.
    pub fn drain_changed_dirs(&self) -> Vec<PathBuf> {
        self.shared.dirty.store(false, Ordering::Release);
        self.shared
            .changed_dirs
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }

    /// Atomically checks whether any watched root changed and drains the list
    /// of changed directories.
    pub fn take_dirty_and_changed_dirs(&self) -> (bool, Vec<PathBuf>) {
        let dirty = self.shared.dirty.swap(false, Ordering::AcqRel);
        let changed = self
            .shared
            .changed_dirs
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default();
        (dirty || !changed.is_empty(), changed)
    }

    /// Drains the dirty flag, changed directories and native cursors in one
    /// snapshot. `needs_rescan` is set when the OS reported dropped events or
    /// invalidated the saved history.
    pub fn take_snapshot(
        &self,
    ) -> (
        bool,
        Vec<PathBuf>,
        bool,
        std::collections::HashMap<PathBuf, WatchCursor>,
    ) {
        let dirty = self.shared.dirty.swap(false, Ordering::AcqRel);
        let changed = self
            .shared
            .changed_dirs
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default();
        let needs_rescan = self.shared.rescan.swap(false, Ordering::AcqRel);
        let cursors = self
            .shared
            .cursors
            .lock()
            .map(|cursors| cursors.clone())
            .unwrap_or_default();
        (
            dirty || needs_rescan || !changed.is_empty(),
            changed,
            needs_rescan,
            cursors,
        )
    }

    /// Stops the background watcher thread and waits for it to exit.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(target_os = "macos")]
        drop(self.streams.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FsWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(target_os = "macos")]
        drop(self.streams.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(target_os = "macos")]
fn spawn_mtime_thread(
    roots: Vec<PathBuf>,
    ignored_names: Vec<String>,
    interval: Duration,
    stop: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    shared: Arc<WatchShared>,
) -> Option<JoinHandle<()>> {
    let step = Duration::from_millis(50);
    thread::Builder::new()
        .name("flickdash-fs-watch".into())
        .spawn(move || {
            let ignored_refs: Vec<&str> = ignored_names.iter().map(String::as_str).collect();
            let mut previous = snapshot_dir_mtimes(
                &roots,
                &ignored_refs,
                DEFAULT_MAX_WATCH_DEPTH,
                DEFAULT_MAX_WATCHED_DIRS,
            );
            ready.store(true, Ordering::Release);
            let mut waited = Duration::ZERO;
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(step.min(interval));
                waited += step.min(interval);
                if waited < interval {
                    continue;
                }
                waited = Duration::ZERO;
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let current = snapshot_dir_mtimes(
                    &roots,
                    &ignored_refs,
                    DEFAULT_MAX_WATCH_DEPTH,
                    DEFAULT_MAX_WATCHED_DIRS,
                );
                if has_dir_changes(&previous, &current) {
                    if let Ok(mut pending) = shared.changed_dirs.lock() {
                        for (path, mtime) in &current {
                            if previous.get(path) != Some(mtime) && !pending.contains(path) {
                                pending.push(path.clone());
                            }
                        }
                        for path in previous.keys() {
                            if !current.contains_key(path) && !pending.contains(path) {
                                pending.push(path.clone());
                            }
                        }
                    }
                    shared.dirty.store(true, Ordering::Release);
                    previous = current;
                }
            }
        })
        .ok()
}

#[cfg(not(target_os = "macos"))]
fn spawn_native_watch_thread(
    roots: Vec<PathBuf>,
    ignored_names: Vec<String>,
    interval: Duration,
    stop: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    shared: Arc<WatchShared>,
) -> Option<JoinHandle<()>> {
    let step = Duration::from_millis(50);
    thread::Builder::new()
        .name("flickdash-fs-watch".into())
        .spawn(move || {
            let ignored_refs: Vec<&str> = ignored_names.iter().map(String::as_str).collect();
            let mut usn_roots: Vec<(PathBuf, UsnCursor)> = Vec::new();
            let mut mtime_roots: Vec<PathBuf> = Vec::new();
            for root in roots {
                if let Some(info) = windows_usn::query_journal(&root) {
                    usn_roots.push((
                        root,
                        UsnCursor {
                            journal_id: info.journal_id,
                            next_usn: info.next_usn,
                        },
                    ));
                } else {
                    mtime_roots.push(root);
                }
            }
            let mut previous = if mtime_roots.is_empty() {
                DirMtimeSnapshot::new()
            } else {
                snapshot_dir_mtimes(
                    &mtime_roots,
                    &ignored_refs,
                    DEFAULT_MAX_WATCH_DEPTH,
                    DEFAULT_MAX_WATCHED_DIRS,
                )
            };
            ready.store(true, Ordering::Release);
            let mut waited = Duration::ZERO;
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(step.min(interval));
                waited += step.min(interval);
                if waited < interval {
                    continue;
                }
                waited = Duration::ZERO;
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                for (root, cursor) in &mut usn_roots {
                    match windows_usn::query_journal(root) {
                        Some(info)
                            if info.journal_id != cursor.journal_id
                                || info.next_usn != cursor.next_usn =>
                        {
                            *cursor = UsnCursor {
                                journal_id: info.journal_id,
                                next_usn: info.next_usn,
                            };
                            shared.dirty.store(true, Ordering::Release);
                        }
                        None => {
                            shared.dirty.store(true, Ordering::Release);
                        }
                        _ => {}
                    }
                }
                if !mtime_roots.is_empty() {
                    let current = snapshot_dir_mtimes(
                        &mtime_roots,
                        &ignored_refs,
                        DEFAULT_MAX_WATCH_DEPTH,
                        DEFAULT_MAX_WATCHED_DIRS,
                    );
                    if has_dir_changes(&previous, &current) {
                        let mut diff = Vec::new();
                        for (path, mtime) in &current {
                            if previous.get(path) != Some(mtime) {
                                diff.push(path.clone());
                            }
                        }
                        for path in previous.keys() {
                            if !current.contains_key(path) {
                                diff.push(path.clone());
                            }
                        }
                        if let Ok(mut pending) = shared.changed_dirs.lock() {
                            for path in diff {
                                if !pending.contains(&path) {
                                    pending.push(path);
                                }
                            }
                        }
                        shared.dirty.store(true, Ordering::Release);
                        previous = current;
                    }
                }
            }
        })
        .ok()
}

/// Helper checking whether a path is directly ignored by directory name.
pub fn is_ignored_dir_name(path: &Path, ignored_names: &[&str]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| ignored_names.contains(&name))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_detects_nested_changes_and_skips_ignored_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let nested = root.join("a/b");
        let ignored = root.join("node_modules/pkg");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&ignored).unwrap();

        let ignored_names = &["node_modules"];
        let before = snapshot_dir_mtimes(
            std::slice::from_ref(&root),
            ignored_names,
            DEFAULT_MAX_WATCH_DEPTH,
            DEFAULT_MAX_WATCHED_DIRS,
        );
        assert!(before.contains_key(&nested));
        assert!(!before.contains_key(&ignored));

        std::fs::create_dir_all(nested.join("c")).unwrap();
        let after = snapshot_dir_mtimes(
            std::slice::from_ref(&root),
            ignored_names,
            DEFAULT_MAX_WATCH_DEPTH,
            DEFAULT_MAX_WATCHED_DIRS,
        );
        assert!(has_dir_changes(&before, &after));
        assert!(after.contains_key(&nested.join("c")));
    }

    #[test]
    fn watcher_reports_nested_directory_creation() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let nested = root.join("sub");
        std::fs::create_dir_all(&nested).unwrap();

        let watcher = FsWatcher::start(
            vec![root],
            vec!["node_modules".into()],
            Duration::from_millis(60),
        );
        for _ in 0..50 {
            if watcher.is_ready() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            watcher.is_ready(),
            "watcher should finish baseline snapshot"
        );
        std::fs::create_dir_all(nested.join("deep")).unwrap();

        let mut detected = false;
        for _ in 0..30 {
            if watcher.take_dirty() {
                detected = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        watcher.stop();
        assert!(
            detected,
            "expected watcher to detect nested directory creation"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn watcher_reports_changed_directory_path() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let nested = root.join("sub");
        std::fs::create_dir_all(&nested).unwrap();

        let watcher = FsWatcher::start(vec![root.clone()], vec![], Duration::from_millis(60));
        for _ in 0..100 {
            if watcher.is_ready() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(watcher.is_ready());
        std::fs::write(nested.join("file.txt"), b"x").unwrap();

        let mut found = false;
        for _ in 0..80 {
            let (dirty, changed, _, _) = watcher.take_snapshot();
            if dirty && changed.iter().any(|path| path.starts_with(&nested)) {
                found = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        watcher.stop();
        assert!(found, "expected FSEvents to report {nested:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn watcher_replays_changes_from_saved_cursor() {
        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let nested = root.join("sub");
        std::fs::create_dir_all(&nested).unwrap();
        let saved = macos::current_cursor(&root).expect("FSEvents history cursor");
        std::fs::write(nested.join("while-closed.txt"), b"x").unwrap();
        thread::sleep(Duration::from_millis(250));

        let mut initial = HashMap::new();
        initial.insert(root.clone(), saved);
        let watcher = FsWatcher::start_with_cursors(
            vec![root.clone()],
            vec![],
            Duration::from_millis(60),
            initial,
        );
        let mut found = false;
        for _ in 0..120 {
            let (dirty, changed, _, cursors) = watcher.take_snapshot();
            if dirty
                && changed.iter().any(|path| path.starts_with(&nested))
                && cursors.contains_key(&root)
            {
                found = true;
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        watcher.stop();
        assert!(found, "expected FSEvents replay after saved cursor");
    }
}
