use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

/// Recursive snapshot of directory modification times under watched roots.
pub type DirMtimeSnapshot = BTreeMap<PathBuf, SystemTime>;

/// Default cap on directories tracked by the recursive watcher so a huge root
/// cannot starve background I/O.
pub const DEFAULT_MAX_WATCHED_DIRS: usize = 4_096;
/// Default cap on directory depth tracked by the recursive watcher.
pub const DEFAULT_MAX_WATCH_DEPTH: usize = 6;
/// Default poll interval between recursive directory mtime checks.
pub const DEFAULT_WATCH_INTERVAL: Duration = Duration::from_secs(2);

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

/// Cross-platform recursive directory watcher that tracks nested directory
/// modification times on a background thread without external dependencies.
///
/// The API intentionally exposes a coarse dirty flag and changed-directory list
/// so OS-native backends (FSEvents on macOS, ReadDirectoryChangesW on Windows)
/// can drop in later without changing callers.
pub struct FsWatcher {
    stop: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
    changed_dirs: Arc<Mutex<Vec<PathBuf>>>,
    handle: Option<JoinHandle<()>>,
}

impl FsWatcher {
    pub fn start(roots: Vec<PathBuf>, ignored_names: Vec<String>, interval: Duration) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(roots.is_empty()));
        let dirty = Arc::new(AtomicBool::new(false));
        let changed_dirs = Arc::new(Mutex::new(Vec::new()));

        if roots.is_empty() {
            return Self {
                stop,
                ready,
                dirty,
                changed_dirs,
                handle: None,
            };
        }

        let stop_bg = Arc::clone(&stop);
        let ready_bg = Arc::clone(&ready);
        let dirty_bg = Arc::clone(&dirty);
        let changed_bg = Arc::clone(&changed_dirs);
        let step = Duration::from_millis(50);

        let handle = thread::Builder::new()
            .name("flickdash-fs-watch".into())
            .spawn(move || {
                let ignored_refs: Vec<&str> = ignored_names.iter().map(String::as_str).collect();
                let mut previous = snapshot_dir_mtimes(
                    &roots,
                    &ignored_refs,
                    DEFAULT_MAX_WATCH_DEPTH,
                    DEFAULT_MAX_WATCHED_DIRS,
                );
                ready_bg.store(true, Ordering::Release);
                let mut waited = Duration::ZERO;
                while !stop_bg.load(Ordering::Relaxed) {
                    thread::sleep(step.min(interval));
                    waited += step.min(interval);
                    if waited < interval {
                        continue;
                    }
                    waited = Duration::ZERO;
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    let current = snapshot_dir_mtimes(
                        &roots,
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
                        if let Ok(mut pending) = changed_bg.lock() {
                            for path in diff {
                                if !pending.contains(&path) {
                                    pending.push(path);
                                }
                            }
                        }
                        dirty_bg.store(true, Ordering::Release);
                        previous = current;
                    }
                }
            })
            .ok();

        Self {
            stop,
            ready,
            dirty,
            changed_dirs,
            handle,
        }
    }

    /// Returns true once the initial baseline snapshot has been captured.
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    /// Atomically returns and clears whether any watched directory changed.
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    /// Drains the list of changed directories collected since the last call.
    pub fn drain_changed_dirs(&self) -> Vec<PathBuf> {
        self.dirty.store(false, Ordering::Release);
        self.changed_dirs
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }

    /// Stops the background watcher thread and waits for it to exit.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FsWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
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
}
