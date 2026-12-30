use crate::file_paging;
use crate::state::{now_seconds, AppState};
use flickdash_core::clipboard::{CaptureDecision, ClipboardLimits};
use flickdash_core::{
    clipboard::{
        AdmitOutcome, ClipboardEntry, ClipboardHistory, ClipboardKind, ClipboardPolicy,
        ClipboardPrivacy, PushOutcome, SourceApp,
    },
    files::{
        self, AuthorizedRoots, DirectoryListings, FileChange, FileEntry, FileIndex, IgnoreRules,
        ListedChild, ScanOptions,
    },
    fuzzy::Sensitivity,
    snippet::{Expansion, ExpansionContext, Snippet, SnippetOutcome},
    store::Store,
    window_layout::{layout_on, Insets, LayoutCommand, Rect, Screen},
};
use flickdash_platform::clipboard::{ClipboardBackend, ClipboardPayload};
use flickdash_platform::fs_scan::{self, BackgroundPriorityGuard};
use flickdash_platform::fs_watch::{
    current_watch_cursor, FsWatcher, WatchCursor, DEFAULT_WATCH_INTERVAL,
};
use flickdash_platform::windows_usn::{self, UsnCursor, UsnGap};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{Manager, State};
pub const PRIVACY_KEY: &str = "clipboard.policy.v1";

pub const AUTHORIZED_ROOTS_KEY: &str = "file.authorized_roots";
const FILE_INDEX_VERSION_KEY: &str = "file.index_version";
const FILE_INDEX_VERSION: &str = "3";
const FILE_USN_CURSORS_KEY: &str = "file.usn_cursors.v1";
const FILE_FSEVENT_CURSORS_KEY: &str = "file.fsevent_cursors";
const MAX_USN_CHANGED_FOLDERS: usize = 200_000;
const MAX_INCREMENTAL_REFRESH_DIRS: usize = 256;
const DEFAULT_FILE_INDEX_DOZE_MS: u64 = 5 * 60 * 1_000;

struct FileIndexUse(Arc<FileIndexMemory>);

impl Drop for FileIndexUse {
    fn drop(&mut self) {
        self.0.active_uses.fetch_sub(1, Ordering::AcqRel);
    }
}

struct FileIndexMemory {
    index: Mutex<Arc<FileIndex>>,
    dozed: AtomicBool,
    count: AtomicUsize,
    truncated: AtomicBool,
    active_uses: AtomicUsize,
    doze_generation: AtomicU64,
}

struct FileIndexSnapshotRequest {
    db_path: PathBuf,
    file_index: Arc<FileIndexMemory>,
    file_commit: Arc<Mutex<()>>,
}

#[derive(Default)]
struct DozeTimerState {
    deadline: Option<std::time::Instant>,
    generation: u64,
    started: bool,
    stopped: bool,
}

#[derive(Default)]
struct FileIndexDozeTimer {
    state: Mutex<DozeTimerState>,
    notify: std::sync::Condvar,
}

impl FileIndexDozeTimer {
    fn schedule(
        self: &Arc<Self>,
        delay: Duration,
        generation: u64,
        file_index: Arc<FileIndexMemory>,
        file_pages: Arc<Mutex<file_paging::FilePageRegistry>>,
        commit: Arc<Mutex<()>>,
        rescanning: Arc<AtomicBool>,
    ) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.stopped {
            return false;
        }
        state.deadline = Some(std::time::Instant::now() + delay);
        state.generation = generation;
        if !state.started {
            let timer = Arc::clone(self);
            let spawned = std::thread::Builder::new()
                .name("flickdash-file-doze".into())
                .spawn(move || {
                    doze_timer_loop(timer, file_index, file_pages, commit, rescanning);
                });
            if spawned.is_err() {
                state.deadline = None;
                return false;
            }
            state.started = true;
        }
        self.notify.notify_one();
        true
    }

    fn cancel(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.deadline = None;
            self.notify.notify_one();
        }
    }

    fn stop(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.stopped = true;
            state.deadline = None;
            self.notify.notify_all();
        }
    }
}

fn doze_timer_loop(
    timer: Arc<FileIndexDozeTimer>,
    file_index: Arc<FileIndexMemory>,
    file_pages: Arc<Mutex<file_paging::FilePageRegistry>>,
    commit: Arc<Mutex<()>>,
    rescanning: Arc<AtomicBool>,
) {
    let retry_delay = Duration::from_secs(30);
    loop {
        let generation = {
            let Ok(mut state) = timer.state.lock() else {
                return;
            };
            loop {
                if state.stopped {
                    return;
                }
                let Some(deadline) = state.deadline else {
                    let Ok(next) = timer.notify.wait(state) else {
                        return;
                    };
                    state = next;
                    continue;
                };
                let now = std::time::Instant::now();
                if now < deadline {
                    let Ok((next, _)) = timer.notify.wait_timeout(state, deadline - now) else {
                        return;
                    };
                    state = next;
                    continue;
                }
                let generation = state.generation;
                state.deadline = None;
                break generation;
            }
        };

        if file_index.doze_generation.load(Ordering::Acquire) != generation {
            continue;
        }
        let should_retry = if rescanning.load(Ordering::Acquire) {
            true
        } else {
            let Ok(_commit) = commit.lock() else {
                return;
            };
            if file_index.doze_generation.load(Ordering::Acquire) != generation {
                false
            } else {
                match file_index.doze_with_pages(generation, &file_pages) {
                    Ok(true) => false,
                    Ok(false) => file_index.doze_generation.load(Ordering::Acquire) == generation,
                    Err(_) => return,
                }
            }
        };
        if should_retry {
            if let Ok(mut state) = timer.state.lock() {
                if !state.stopped
                    && state.deadline.is_none()
                    && file_index.doze_generation.load(Ordering::Acquire) == generation
                {
                    state.deadline = Some(std::time::Instant::now() + retry_delay);
                    state.generation = generation;
                }
            }
        }
    }
}

#[derive(Default)]
struct FileIndexSnapshotWriter {
    sender: Mutex<Option<std::sync::mpsc::Sender<FileIndexSnapshotRequest>>>,
}

impl FileIndexSnapshotWriter {
    fn schedule(
        &self,
        db_path: PathBuf,
        file_index: Arc<FileIndexMemory>,
        file_commit: Arc<Mutex<()>>,
    ) {
        let Ok(mut sender) = self.sender.lock() else {
            return;
        };
        if sender.is_none() {
            let (next_sender, receiver) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("flickdash-file-snapshot".into())
                .spawn(move || snapshot_writer_loop(receiver));
            if spawned.is_ok() {
                *sender = Some(next_sender);
            }
        }
        if let Some(sender) = sender.as_ref() {
            let _ = sender.send(FileIndexSnapshotRequest {
                db_path,
                file_index,
                file_commit,
            });
        }
    }
}

fn snapshot_writer_loop(receiver: std::sync::mpsc::Receiver<FileIndexSnapshotRequest>) {
    loop {
        let Ok(mut latest) = receiver.recv() else {
            return;
        };
        let mut disconnected = false;
        loop {
            match receiver.recv_timeout(Duration::from_millis(250)) {
                Ok(next) => latest = next,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        let Ok(store) = Store::open(&latest.db_path) else {
            if disconnected {
                return;
            }
            continue;
        };
        let captured = latest.file_commit.lock().ok().and_then(|_commit| {
            if latest.file_index.is_dozed() {
                return None;
            }
            let generation = store.file_index_generation().ok()?;
            let index = latest.file_index.snapshot_arc().ok()?;
            Some((generation, index))
        });
        if let Some((generation, index)) = captured {
            store.save_cached_file_index(generation, &index);
        }
        if disconnected {
            return;
        }
    }
}

impl Default for FileIndexMemory {
    fn default() -> Self {
        Self {
            index: Mutex::new(Arc::new(FileIndex::default())),
            dozed: AtomicBool::new(false),
            count: AtomicUsize::new(0),
            truncated: AtomicBool::new(false),
            active_uses: AtomicUsize::new(0),
            doze_generation: AtomicU64::new(0),
        }
    }
}

impl FileIndexMemory {
    fn begin_use(self: &Arc<Self>) -> FileIndexUse {
        self.active_uses.fetch_add(1, Ordering::AcqRel);
        FileIndexUse(Arc::clone(self))
    }

    fn replace(&self, index: FileIndex) -> Result<(), String> {
        self.replace_arc(Arc::new(index))
    }

    fn replace_arc(&self, index: Arc<FileIndex>) -> Result<(), String> {
        let count = index.len();
        let truncated = index.is_truncated();
        *self
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")? = index;
        self.count.store(count, Ordering::Release);
        self.truncated.store(truncated, Ordering::Release);
        self.dozed.store(false, Ordering::Release);
        Ok(())
    }

    #[cfg(test)]
    fn snapshot(&self) -> Result<FileIndex, String> {
        self.index
            .lock()
            .map(|index| index.as_ref().clone())
            .map_err(|_| "error.files.index_unavailable".into())
    }

    fn snapshot_arc(&self) -> Result<Arc<FileIndex>, String> {
        self.index
            .lock()
            .map(|index| Arc::clone(&index))
            .map_err(|_| "error.files.index_unavailable".into())
    }

    /// Applies a planned incremental diff to the shared index. `Arc::make_mut`
    /// keeps the mutation in place when no reader currently holds a snapshot.
    fn apply_diff(
        &self,
        removed: &[PathBuf],
        upserted: &[FileEntry],
        truncated: bool,
    ) -> Result<(), String> {
        let mut guard = self
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        let index = Arc::make_mut(&mut guard);
        index.apply_incremental(removed, upserted, truncated);
        self.count.store(index.len(), Ordering::Release);
        self.truncated
            .store(index.is_truncated(), Ordering::Release);
        self.dozed.store(false, Ordering::Release);
        Ok(())
    }

    fn cancel_doze(&self) -> u64 {
        self.doze_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn is_dozed(&self) -> bool {
        self.dozed.load(Ordering::Acquire)
    }

    fn count(&self) -> usize {
        self.count.load(Ordering::Acquire)
    }

    fn is_truncated(&self) -> bool {
        self.truncated.load(Ordering::Acquire)
    }

    fn doze(&self, generation: u64) -> Result<bool, String> {
        if self.active_uses.load(Ordering::Acquire) != 0 {
            return Ok(false);
        }
        let mut index = self
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        if self.doze_generation.load(Ordering::Acquire) != generation {
            return Ok(false);
        }
        if self.active_uses.load(Ordering::Acquire) != 0 {
            return Ok(false);
        }
        *index = Arc::new(FileIndex::default());
        self.dozed.store(true, Ordering::Release);
        Ok(true)
    }

    fn doze_with_pages(
        &self,
        generation: u64,
        file_pages: &Mutex<file_paging::FilePageRegistry>,
    ) -> Result<bool, String> {
        if !self.doze(generation)? {
            return Ok(false);
        }
        if let Ok(mut pages) = file_pages.lock() {
            pages.clear();
        }
        Ok(true)
    }
}

fn file_index_doze_delay() -> Option<Duration> {
    let ms = std::env::var_os("FLICKDASH_FILE_INDEX_DOZE_MS")
        .and_then(|value| value.to_string_lossy().parse::<u64>().ok())
        .unwrap_or(DEFAULT_FILE_INDEX_DOZE_MS);
    (ms > 0).then(|| Duration::from_millis(ms))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct SavedUsnCursor {
    journal_id: u64,
    next_usn: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SavedWatchCursor {
    event_id: u64,
    history_id: String,
}

struct PlatformDirLister;

impl files::DirLister for PlatformDirLister {
    fn list_dir(&self, dir: &Path) -> Option<Vec<files::NativeDirEntry>> {
        fs_scan::list_dir_fast(dir).map(|entries| {
            entries
                .into_iter()
                .map(|entry| files::NativeDirEntry {
                    name: entry.name,
                    is_dir: entry.is_dir,
                    is_symlink: entry.is_symlink,
                    is_hidden: entry.is_hidden,
                    size: entry.size,
                    modified: entry.modified,
                    file_id: entry.file_id,
                })
                .collect()
        })
    }

    fn dir_file_id(&self, dir: &Path) -> Option<u64> {
        fs_scan::directory_file_id(dir)
    }
}

fn capture_usn_cursors(roots: &AuthorizedRoots) -> HashMap<PathBuf, UsnCursor> {
    let mut cursors = HashMap::new();
    for root in roots.roots() {
        if let Some(info) = windows_usn::query_journal(root) {
            cursors.insert(
                root.clone(),
                UsnCursor {
                    journal_id: info.journal_id,
                    next_usn: info.next_usn,
                },
            );
        }
    }
    cursors
}

fn serialize_usn_cursors(cursors: &HashMap<PathBuf, UsnCursor>) -> String {
    let encoded: HashMap<String, SavedUsnCursor> = cursors
        .iter()
        .map(|(root, cursor)| {
            (
                root.to_string_lossy().into_owned(),
                SavedUsnCursor {
                    journal_id: cursor.journal_id,
                    next_usn: cursor.next_usn,
                },
            )
        })
        .collect();
    serde_json::to_string(&encoded).unwrap_or_else(|_| "{}".into())
}

fn deserialize_usn_cursors(raw: &str) -> HashMap<PathBuf, UsnCursor> {
    let Ok(parsed) = serde_json::from_str::<HashMap<String, SavedUsnCursor>>(raw) else {
        return HashMap::new();
    };
    parsed
        .into_iter()
        .map(|(path, saved)| {
            (
                files::normalize(PathBuf::from(path)),
                UsnCursor {
                    journal_id: saved.journal_id,
                    next_usn: saved.next_usn,
                },
            )
        })
        .collect()
}

fn serialize_watch_cursors(cursors: &HashMap<PathBuf, WatchCursor>) -> String {
    let encoded: HashMap<String, SavedWatchCursor> = cursors
        .iter()
        .map(|(root, cursor)| {
            (
                root.to_string_lossy().into_owned(),
                SavedWatchCursor {
                    event_id: cursor.event_id,
                    history_id: cursor.history_id.clone(),
                },
            )
        })
        .collect();
    serde_json::to_string(&encoded).unwrap_or_else(|_| "{}".into())
}

fn deserialize_watch_cursors(raw: &str) -> HashMap<PathBuf, WatchCursor> {
    let Ok(parsed) = serde_json::from_str::<HashMap<String, SavedWatchCursor>>(raw) else {
        return HashMap::new();
    };
    parsed
        .into_iter()
        .map(|(path, saved)| {
            (
                files::normalize(PathBuf::from(path)),
                WatchCursor {
                    event_id: saved.event_id,
                    history_id: saved.history_id,
                },
            )
        })
        .collect()
}

fn any_root_has_seek_penalty(roots: &AuthorizedRoots) -> bool {
    roots
        .roots()
        .iter()
        .any(|root| fs_scan::incurs_seek_penalty(root) == Some(true))
}

pub(crate) fn scan_real_with_platform(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
) -> (files::ScanResult, HashMap<PathBuf, UsnCursor>) {
    if roots.is_empty() {
        return (files::ScanResult::default(), HashMap::new());
    }
    let cursors = capture_usn_cursors(roots);
    let _priority = BackgroundPriorityGuard::enter(any_root_has_seek_penalty(roots));
    let result = files::scan_authorized_dirs_with(roots, rules, options, &PlatformDirLister);
    (result, cursors)
}

fn load_file_index_for_wake(store: &Store) -> Option<FileIndex> {
    if let Some(index) = store.load_cached_file_index() {
        return Some(index);
    }
    let entries = store.load_file_index().ok()?;
    let index = FileIndex::new(entries);
    if let Ok(generation) = store.file_index_generation() {
        store.save_cached_file_index(generation, &index);
    }
    Some(index)
}

pub struct Tools {
    history: Mutex<ClipboardHistory>,
    privacy: Mutex<ClipboardPrivacy>,
    privacy_epoch: AtomicU64,
    capture_baseline: AtomicU64,
    files: Arc<FileIndex>,
    authorized_roots: Mutex<AuthorizedRoots>,
    file_commit: Arc<Mutex<()>>,
    roots_epoch: Arc<AtomicU64>,
    ignore_rules: Mutex<IgnoreRules>,
    file_index: Arc<FileIndexMemory>,
    file_pages: Arc<Mutex<file_paging::FilePageRegistry>>,
    dir_ids: Arc<Mutex<HashMap<u64, PathBuf>>>,
    usn_cursors: Arc<Mutex<HashMap<PathBuf, UsnCursor>>>,
    fsevent_cursors: Arc<Mutex<HashMap<PathBuf, WatchCursor>>>,
    file_index_revision: Arc<AtomicU64>,
    #[cfg(any(target_os = "windows", test))]
    has_pdf_cache: Arc<Mutex<Option<(u64, bool)>>>,
    file_search_generation: AtomicU64,
    doze_timer: Arc<FileIndexDozeTimer>,
    snapshot_writer: Arc<FileIndexSnapshotWriter>,
    pub(crate) content_indexer: Arc<crate::file_content_index::ContentIndexer>,
    pub(crate) screenshots: crate::screenshot_search::ScreenshotIndex,
    watcher: Mutex<Option<FsWatcher>>,
    rescanning: Arc<AtomicBool>,
    preview: bool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            history: Mutex::new(ClipboardHistory::default()),
            privacy: Mutex::new(ClipboardPrivacy::default()),
            privacy_epoch: AtomicU64::new(0),
            capture_baseline: AtomicU64::new(u64::MAX),
            files: Arc::new(FileIndex::default()),
            authorized_roots: Mutex::new(AuthorizedRoots::default()),
            file_commit: Default::default(),
            roots_epoch: Default::default(),
            ignore_rules: Mutex::new(IgnoreRules::default_rules()),
            file_index: Arc::new(FileIndexMemory::default()),
            file_pages: Arc::new(Mutex::new(file_paging::FilePageRegistry::default())),
            dir_ids: Arc::new(Mutex::new(HashMap::new())),
            usn_cursors: Arc::new(Mutex::new(HashMap::new())),
            fsevent_cursors: Arc::new(Mutex::new(HashMap::new())),
            file_index_revision: Arc::new(AtomicU64::new(0)),
            #[cfg(any(target_os = "windows", test))]
            has_pdf_cache: Arc::new(Mutex::new(None)),
            file_search_generation: AtomicU64::new(0),
            doze_timer: Arc::new(FileIndexDozeTimer::default()),
            snapshot_writer: Arc::new(FileIndexSnapshotWriter::default()),
            content_indexer: Arc::new(crate::file_content_index::ContentIndexer::default()),
            screenshots: Default::default(),
            watcher: Mutex::new(None),
            rescanning: Arc::new(AtomicBool::new(false)),
            preview: false,
        }
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.doze_timer.stop();
    }
}

/// Snapshot of the clipboard privacy state for settings UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPrivacySnapshot {
    pub policy: ClipboardPolicy,
    pub paused: bool,
}

impl ClipboardPrivacySnapshot {
    pub fn from_privacy(privacy: &ClipboardPrivacy) -> Self {
        Self {
            policy: privacy.policy().clone(),
            paused: privacy.is_paused(),
        }
    }
}

/// Applies a privacy policy update in memory.
pub fn update_privacy_policy(
    privacy: &mut ClipboardPrivacy,
    policy: ClipboardPolicy,
) -> ClipboardPrivacySnapshot {
    privacy.set_policy(policy);
    ClipboardPrivacySnapshot::from_privacy(privacy)
}

/// Evaluates the privacy policy and stores a simulated clipboard entry if allowed.
pub fn admit_simulated(
    memory: bool,
    privacy: &ClipboardPrivacy,
    history: &mut ClipboardHistory,
    mirror: &str,
    source: &SourceApp,
    now: i64,
) -> Result<AdmitOutcome, String> {
    if !memory {
        return Err("error.clipboard.memory_only".into());
    }
    if mirror.len() > history.limits().max_bytes {
        return Err("error.clipboard.limit_exceeded".into());
    }
    Ok(privacy.admit(history, ClipboardEntry::text(mirror, now), now, source))
}

/// Applies retention rules to the in-memory clipboard history.
pub fn apply_retention_now(
    privacy: &ClipboardPrivacy,
    history: &mut ClipboardHistory,
    now: i64,
) -> usize {
    privacy.apply_retention(history, now).len()
}

/// Filters and merges synthetic incremental file changes against authorized roots
/// and ignore rules without scanning any real directory.
pub fn merge_authorized_changes(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    index: &FileIndex,
    changes: &[FileChange],
) -> FileIndex {
    let accepted: Vec<FileChange> = changes
        .iter()
        .filter(|change| match change {
            FileChange::Added(entry) | FileChange::Modified(entry) => {
                roots.validate_lexical(&entry.path).is_ok()
                    && !rules.is_ignored(&entry.name, entry.is_dir)
            }
            FileChange::Deleted(path) => roots.validate_lexical(path).is_ok(),
        })
        .cloned()
        .collect();
    index.apply_changes(&accepted)
}

fn injected(raw: &str) -> Result<FileIndex, String> {
    if raw.len() > 1_000_000 {
        return Err("error.listing.too_large".into());
    }
    let roots: std::collections::BTreeMap<String, Vec<ListedChild>> =
        serde_json::from_str(raw).map_err(|_| "error.listing.invalid_format")?;
    if roots.len() > 64 {
        return Err("error.listing.too_many_dirs".into());
    }
    let mut listings = DirectoryListings::new();
    let mut paths = Vec::new();
    for (root, children) in roots {
        if root.trim().is_empty() {
            return Err("error.listing.empty_dirs".into());
        }
        paths.push(root.clone().into());
        listings.insert(root, children);
    }
    Ok(files::scan(&listings, &ScanOptions::with_roots(paths)))
}

/// Serialize both publications with authorization changes. A scan which lost
/// its grant cannot write even the persistent cache, including after restart.
fn publish_scan(
    commit: &Mutex<()>,
    epoch: &AtomicU64,
    expected: u64,
    publish: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let _guard = commit.lock().map_err(|_| "error.files.index_unavailable")?;
    if epoch.load(Ordering::Acquire) != expected {
        return Ok(false);
    }
    publish()?;
    Ok(true)
}

impl Tools {
    pub(crate) fn authorization_version(&self) -> u64 {
        self.roots_epoch.load(Ordering::Acquire)
    }

    pub(crate) fn authorized_file_roots(&self) -> Result<AuthorizedRoots, String> {
        self.authorized_roots
            .lock()
            .map(|roots| roots.clone())
            .map_err(|_| "error.listing.allowlist_unavailable".into())
    }

    pub(crate) fn file_ignore_rules(&self) -> Result<IgnoreRules, String> {
        self.ignore_rules
            .lock()
            .map(|rules| rules.clone())
            .map_err(|_| "error.file_content.unavailable".into())
    }

    pub(crate) fn file_index_revision(&self) -> u64 {
        self.file_index_revision.load(Ordering::Acquire)
    }

    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn pdf_presence_probe(&self) -> PdfPresenceProbe {
        PdfPresenceProbe {
            file_index: Arc::clone(&self.file_index),
            revision: Arc::clone(&self.file_index_revision),
            cache: Arc::clone(&self.has_pdf_cache),
        }
    }

    pub(crate) fn is_file_index_refreshing(&self) -> bool {
        self.rescanning.load(Ordering::Acquire)
    }

    pub fn cancel_file_doze(&self) {
        self.file_index.cancel_doze();
        self.doze_timer.cancel();
    }

    /// Starts the hidden-window idle timer. The timer can be cancelled by a
    /// show or any file search; zero disables it for diagnostics.
    pub fn schedule_file_doze(&self) {
        let Some(delay) = file_index_doze_delay() else {
            return;
        };
        if self.file_index.is_dozed() {
            return;
        }
        let generation = self.file_index.cancel_doze();
        if !self.doze_timer.schedule(
            delay,
            generation,
            Arc::clone(&self.file_index),
            Arc::clone(&self.file_pages),
            Arc::clone(&self.file_commit),
            Arc::clone(&self.rescanning),
        ) {
            self.file_index.cancel_doze();
        }
    }

    fn wake_file_index(&self, store: &Store, expected_epoch: u64) -> Result<bool, String> {
        let _use = self.file_index.begin_use();
        let _commit = self
            .file_commit
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        if !self.file_index.is_dozed() || self.roots_epoch.load(Ordering::Acquire) != expected_epoch
        {
            return Ok(false);
        }
        let index = load_file_index_for_wake(store)
            .ok_or_else(|| "error.files.index_unavailable".to_string())?;
        self.file_index.replace(index)?;
        Ok(true)
    }

    /// Rehydrates a dozed index from its SQLite snapshot before file-backed
    /// work. The caller is already on a blocking worker; no main-thread work
    /// happens here.
    pub fn ensure_file_index_awake(&self, data_dir: &Path) -> Result<(), String> {
        if !self.file_index.is_dozed() {
            return Ok(());
        }
        let _use = self.file_index.begin_use();
        self.file_index.cancel_doze();
        if !self.file_index.is_dozed() {
            return Ok(());
        }
        let store = Store::open(&data_dir.join("flickdash.sqlite3"))
            .map_err(|_| "error.database.unavailable")?;
        let epoch = self.roots_epoch.load(Ordering::Acquire);
        self.wake_file_index(&store, epoch)?;
        Ok(())
    }

    pub(crate) fn screenshot_index_candidates(
        &self,
        data_dir: &Path,
    ) -> Result<(u64, Vec<files::FileEntry>), String> {
        let _use = self.file_index.begin_use();
        self.file_index.cancel_doze();
        self.ensure_file_index_awake(data_dir)?;
        let index = self
            .file_index
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        Ok((
            self.file_index_revision(),
            index
                .iter()
                .filter(|entry| {
                    !entry.is_dir && crate::screenshot_search::is_supported_image(&entry.path)
                })
                .collect(),
        ))
    }

    /// The injected listing, so a caller outside this module can search it.
    pub fn files(&self) -> &FileIndex {
        self.files.as_ref()
    }

    fn restart_watcher(&self, roots: &AuthorizedRoots) {
        let ignored: Vec<String> = files::IGNORED_DIRECTORY_NAMES
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let cursors = self
            .fsevent_cursors
            .lock()
            .ok()
            .map(|cursors| {
                cursors
                    .iter()
                    .filter(|(root, _)| roots.roots().contains(root))
                    .map(|(root, cursor)| (root.clone(), cursor.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let next = FsWatcher::start_with_cursors(
            roots.roots().to_vec(),
            ignored,
            DEFAULT_WATCH_INTERVAL,
            cursors,
        );
        if let Ok(mut guard) = self.watcher.lock() {
            *guard = Some(next);
        }
    }

    /// Read small preferences only. Older clients implicitly granted Home.
    pub fn load_persisted_roots(&self, store: &Store) -> Result<(), String> {
        if let Ok(mut policy) = self.privacy.lock() {
            *policy = load_privacy(store);
        }
        let paths = match store
            .get_setting(AUTHORIZED_ROOTS_KEY)
            .map_err(|_| "error.read_failed")?
        {
            Some(raw) => serde_json::from_str::<Vec<std::path::PathBuf>>(&raw)
                .map_err(|_| "error.read_failed")?,
            None => Vec::new(),
        };
        let legacy = store
            .get_setting(FILE_INDEX_VERSION_KEY)
            .map_err(|_| "error.read_failed")?
            .as_deref()
            != Some(FILE_INDEX_VERSION);
        let implicit = legacy
            .then(files::default_home_dir)
            .flatten()
            .map(files::normalize);
        if let Ok(mut roots) = self.authorized_roots.lock() {
            for path in paths {
                if path.is_absolute()
                    && !files::has_parent_traversal(&path)
                    && Some(&files::normalize(path.clone())) != implicit.as_ref()
                {
                    roots.add_canonical_root(path);
                }
            }
        }
        Ok(())
    }

    pub fn bootstrap_files(app: tauri::AppHandle) {
        std::thread::spawn(move || {
            let tools = app.state::<Tools>();
            let state = app.state::<AppState>();
            let Ok(store) = Store::open(&state.data_dir.join("flickdash.sqlite3")) else {
                return;
            };
            let epoch = tools.roots_epoch.load(Ordering::Acquire);
            let Ok(roots) = tools.authorized_file_roots() else {
                return;
            };
            let Ok(rules) = tools.file_ignore_rules() else {
                return;
            };
            let current = store
                .get_setting(FILE_INDEX_VERSION_KEY)
                .ok()
                .flatten()
                .as_deref()
                == Some(FILE_INDEX_VERSION);
            if current && roots.is_empty() {
                return;
            }
            let (mut cached, loaded_from_snapshot) = if current {
                match store.load_cached_file_index() {
                    Some(index) => (Some(index), true),
                    None => (store.load_file_index().ok().map(FileIndex::new), false),
                }
            } else {
                (None, false)
            };
            cached = cached.filter(|index| {
                !index.is_empty()
                    && index
                        .iter()
                        .all(|entry| roots.validate_lexical(&entry.path).is_ok())
            });
            if cached.is_some() {
                let roots_list = roots.roots();
                let has_saved = store
                    .get_setting(FILE_FSEVENT_CURSORS_KEY)
                    .ok()
                    .flatten()
                    .map(|raw| deserialize_watch_cursors(&raw))
                    .unwrap_or_default();
                let missing_trackable_cursor = roots_list.iter().any(|root| {
                    !has_saved.contains_key(root) && current_watch_cursor(root).is_some()
                });
                if missing_trackable_cursor {
                    cached = None;
                }
            }
            if let Some(index) = cached.as_ref() {
                if !loaded_from_snapshot {
                    if let Ok(generation) = store.file_index_generation() {
                        store.save_cached_file_index(generation, index);
                    }
                }
            }
            let warm = cached.is_some();
            let (scan_result, cursors, watch_cursors) = if let Some(index) = cached {
                let dir_ids = store
                    .load_file_dir_ids()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(_, path)| roots.validate_lexical(path).is_ok())
                    .collect();
                let cursors = store
                    .get_setting(FILE_USN_CURSORS_KEY)
                    .ok()
                    .flatten()
                    .map(|raw| deserialize_usn_cursors(&raw))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(root, _)| roots.roots().contains(root))
                    .collect();
                let watch_cursors = store
                    .get_setting(FILE_FSEVENT_CURSORS_KEY)
                    .ok()
                    .flatten()
                    .map(|raw| deserialize_watch_cursors(&raw))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(root, _)| roots.roots().contains(root))
                    .collect();
                (files::ScanResult { index, dir_ids }, cursors, watch_cursors)
            } else {
                let watch_cursors = tools.capture_watch_cursors(&roots);
                let (scan_result, cursors) =
                    scan_real_with_platform(&roots, &rules, &ScanOptions::default());
                (scan_result, cursors, watch_cursors)
            };
            let has_usn_catch_up = warm && !cursors.is_empty();
            let has_fsevent_catch_up = warm && !watch_cursors.is_empty();
            let content_scopes = crate::file_contents::search_scopes(&roots);
            let result = publish_scan(&tools.file_commit, &tools.roots_epoch, epoch, || {
                if warm {
                    tools.file_index.replace(scan_result.index)?;
                    *tools
                        .dir_ids
                        .lock()
                        .map_err(|_| "error.files.index_unavailable")? = scan_result.dir_ids;
                    *tools
                        .usn_cursors
                        .lock()
                        .map_err(|_| "error.files.index_unavailable")? = cursors;
                    *tools
                        .fsevent_cursors
                        .lock()
                        .map_err(|_| "error.files.index_unavailable")? = watch_cursors;
                    tools.file_index_revision.fetch_add(1, Ordering::Release);
                    tools.restart_watcher(&roots);
                } else {
                    tools.publish_roots_with_state(
                        &store,
                        roots,
                        scan_result.index,
                        scan_result.dir_ids,
                        cursors,
                        watch_cursors,
                    )?;
                }
                Ok(())
            });
            if result.is_ok() {
                tools
                    .content_indexer
                    .schedule_full(state.data_dir.clone(), content_scopes);
            }
            if result.is_err() {
                use tauri::Emitter;
                let _ = app.emit(
                    "launcher://notice",
                    crate::Notice {
                        code: "error.files.index_unavailable".into(),
                        detail: String::new(),
                    },
                );
            } else if has_usn_catch_up {
                let _ = tools.schedule_refresh_worker(
                    state.data_dir.clone(),
                    Vec::new(),
                    false,
                    HashMap::new(),
                    true,
                );
            } else if has_fsevent_catch_up {
                let app = app.clone();
                let _ = std::thread::Builder::new()
                    .name("flickdash-fsevents-catchup".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(1_000));
                        let tools = app.state::<Tools>();
                        let state = app.state::<AppState>();
                        let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
                    });
            }
        });
    }

    // Called with file_commit held, never with the application's database lock.
    #[cfg(test)]
    fn publish_roots(
        &self,
        store: &Store,
        roots: AuthorizedRoots,
        index: FileIndex,
    ) -> Result<Vec<String>, String> {
        self.publish_roots_with_state(
            store,
            roots,
            index,
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
        )
    }

    /// Captures current FSEvents positions for roots that do not have a saved
    /// cursor yet, keeping existing cursors untouched. Call before scanning so
    /// changes that happen during the scan replay afterwards.
    fn capture_watch_cursors(&self, roots: &AuthorizedRoots) -> HashMap<PathBuf, WatchCursor> {
        let mut cursors: HashMap<PathBuf, WatchCursor> = self
            .fsevent_cursors
            .lock()
            .map(|guard| {
                guard
                    .iter()
                    .filter(|(root, _)| roots.roots().contains(root))
                    .map(|(root, cursor)| (root.clone(), cursor.clone()))
                    .collect()
            })
            .unwrap_or_default();
        for root in roots.roots() {
            if cursors.contains_key(root) {
                continue;
            }
            if let Some(cursor) = current_watch_cursor(root) {
                cursors.insert(root.clone(), cursor);
            }
        }
        cursors
    }

    // Called with file_commit held, never with the application's database lock.
    fn publish_roots_with_state(
        &self,
        store: &Store,
        roots: AuthorizedRoots,
        index: FileIndex,
        dir_ids: HashMap<u64, PathBuf>,
        usn_cursors: HashMap<PathBuf, UsnCursor>,
        watch_cursors: HashMap<PathBuf, WatchCursor>,
    ) -> Result<Vec<String>, String> {
        let list = roots
            .roots()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let json = serde_json::to_string(&list).map_err(|_| "error.save_failed")?;
        let cursors_json = serialize_usn_cursors(&usn_cursors);
        let watch_cursors: HashMap<PathBuf, WatchCursor> = watch_cursors
            .into_iter()
            .filter(|(root, _)| roots.roots().contains(root))
            .collect();
        let watch_json = serialize_watch_cursors(&watch_cursors);
        let generation = store
            .save_file_snapshot_with_dir_ids_and_generation(
                index.iter(),
                &dir_ids,
                &[
                    (AUTHORIZED_ROOTS_KEY, &json),
                    (FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION),
                    (FILE_USN_CURSORS_KEY, &cursors_json),
                    (FILE_FSEVENT_CURSORS_KEY, &watch_json),
                ],
            )
            .map_err(|_| "error.save_failed")?;
        store.save_cached_file_index(generation, &index);
        {
            let mut current = self
                .authorized_roots
                .lock()
                .map_err(|_| "error.listing.allowlist_unavailable")?;
            let mut ids_slot = self
                .dir_ids
                .lock()
                .map_err(|_| "error.files.index_unavailable")?;
            let mut cursors_slot = self
                .usn_cursors
                .lock()
                .map_err(|_| "error.files.index_unavailable")?;
            let mut watch_slot = self
                .fsevent_cursors
                .lock()
                .map_err(|_| "error.files.index_unavailable")?;
            *current = roots.clone();
            self.file_index.replace(index)?;
            *ids_slot = dir_ids;
            *cursors_slot = usn_cursors;
            *watch_slot = watch_cursors;
            self.roots_epoch.fetch_add(1, Ordering::Release);
            self.file_index_revision.fetch_add(1, Ordering::Release);
        }
        self.restart_watcher(&roots);
        Ok(list)
    }

    /// Schedules a non-blocking background rescan when the watcher reports
    /// changes so `file_search` never stalls a keystroke.
    pub fn schedule_refresh_if_changed(&self, data_dir: std::path::PathBuf) -> bool {
        if self
            .rescanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        let (dirty, changed_dirs, needs_rescan, watch_cursors) = self
            .watcher
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(FsWatcher::take_snapshot))
            .unwrap_or((false, Vec::new(), false, HashMap::new()));
        if !dirty {
            self.rescanning.store(false, Ordering::Release);
            return false;
        }
        self.schedule_refresh_worker_claimed(
            data_dir,
            changed_dirs,
            needs_rescan,
            watch_cursors,
            false,
        )
    }

    fn schedule_refresh_worker(
        &self,
        data_dir: std::path::PathBuf,
        mtime_changed_dirs: Vec<PathBuf>,
        needs_rescan: bool,
        watch_cursors: HashMap<PathBuf, WatchCursor>,
        usn_catch_up_only: bool,
    ) -> bool {
        if self
            .rescanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        self.schedule_refresh_worker_claimed(
            data_dir,
            mtime_changed_dirs,
            needs_rescan,
            watch_cursors,
            usn_catch_up_only,
        )
    }

    fn schedule_refresh_worker_claimed(
        &self,
        data_dir: std::path::PathBuf,
        mtime_changed_dirs: Vec<PathBuf>,
        needs_rescan: bool,
        watch_cursors: HashMap<PathBuf, WatchCursor>,
        usn_catch_up_only: bool,
    ) -> bool {
        let epoch = Arc::clone(&self.roots_epoch);
        let expected = epoch.load(Ordering::Acquire);
        let commit = Arc::clone(&self.file_commit);
        let roots_snapshot = match self.authorized_roots.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => {
                self.rescanning.store(false, Ordering::Release);
                return false;
            }
        };
        if roots_snapshot.is_empty() {
            self.rescanning.store(false, Ordering::Release);
            return false;
        }
        let rules_snapshot = match self.ignore_rules.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => {
                self.rescanning.store(false, Ordering::Release);
                return false;
            }
        };
        let file_index = Arc::clone(&self.file_index);
        let file_pages = Arc::clone(&self.file_pages);
        let dir_ids_slot = Arc::clone(&self.dir_ids);
        let cursors_slot = Arc::clone(&self.usn_cursors);
        let fsevent_cursors_slot = Arc::clone(&self.fsevent_cursors);
        let revision = Arc::clone(&self.file_index_revision);
        let flag = Arc::clone(&self.rescanning);
        let content_indexer = Arc::clone(&self.content_indexer);
        let snapshot_writer = Arc::clone(&self.snapshot_writer);
        let worker = std::thread::Builder::new()
            .name("flickdash-file-rescan".into())
            .spawn(move || {
                let _use = file_index.begin_use();
                file_index.cancel_doze();
                let db_path = data_dir.join("flickdash.sqlite3");
                let mut need_full_rescan = needs_rescan;
                if file_index.is_dozed() {
                    let restored = Store::open(&db_path)
                        .ok()
                        .and_then(|store| load_file_index_for_wake(&store));
                    if let Some(index) = restored {
                        if epoch.load(Ordering::Acquire) != expected {
                            flag.store(false, Ordering::Release);
                            return;
                        }
                        if file_index.replace(index).is_err() {
                            flag.store(false, Ordering::Release);
                            return;
                        }
                    } else {
                        need_full_rescan = true;
                    }
                }
                let existing_index = file_index.snapshot_arc().unwrap_or_default();
                let existing_dir_ids = dir_ids_slot
                    .lock()
                    .ok()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let existing_cursors = cursors_slot
                    .lock()
                    .ok()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let existing_fsevent_cursors: HashMap<PathBuf, WatchCursor> = fsevent_cursors_slot
                    .lock()
                    .ok()
                    .map(|guard| {
                        guard
                            .iter()
                            .filter(|(root, _)| roots_snapshot.roots().contains(root))
                            .map(|(root, cursor)| (root.clone(), cursor.clone()))
                            .collect()
                    })
                    .unwrap_or_default();

                let mut changed_dirs = mtime_changed_dirs;
                let mut updated_cursors = existing_cursors.clone();
                let mut cursor_advanced = false;
                let effective_diff_watch_cursors = if !watch_cursors.is_empty() {
                    watch_cursors.clone()
                } else {
                    existing_fsevent_cursors.clone()
                };
                let watch_json = serialize_watch_cursors(&effective_diff_watch_cursors);

                for root in roots_snapshot.roots() {
                    let Some(&saved_cursor) = existing_cursors.get(root) else {
                        continue;
                    };
                    match windows_usn::changed_parent_frns(
                        root,
                        saved_cursor,
                        MAX_USN_CHANGED_FOLDERS,
                    ) {
                        Ok(catch_up) => {
                            if catch_up.next_cursor != saved_cursor {
                                updated_cursors.insert(root.clone(), catch_up.next_cursor);
                                cursor_advanced = true;
                            }
                            for parent_frn in catch_up.changed_parent_frns {
                                if let Some(dir_path) = existing_dir_ids.get(&parent_frn) {
                                    changed_dirs.push(dir_path.clone());
                                }
                            }
                        }
                        Err(UsnGap::Lost) => {
                            need_full_rescan = true;
                            break;
                        }
                        Err(UsnGap::Unreadable) => {
                            if windows_usn::query_journal(root).is_some() {
                                need_full_rescan = true;
                                break;
                            }
                        }
                    }
                }

                let has_native_cursors = !existing_cursors.is_empty() || !watch_cursors.is_empty();
                if changed_dirs.len() > MAX_INCREMENTAL_REFRESH_DIRS
                    || (!usn_catch_up_only && !has_native_cursors && changed_dirs.is_empty())
                {
                    need_full_rescan = true;
                }

                if need_full_rescan {
                    let full_watch_cursors = if !watch_cursors.is_empty() {
                        watch_cursors.clone()
                    } else {
                        let mut captured = HashMap::new();
                        for root in roots_snapshot.roots() {
                            if let Some(cursor) = current_watch_cursor(root) {
                                captured.insert(root.clone(), cursor);
                            }
                        }
                        if captured.is_empty() {
                            existing_fsevent_cursors.clone()
                        } else {
                            captured
                        }
                    };
                    let full_watch_json = serialize_watch_cursors(&full_watch_cursors);
                    let (scan_result, fresh_cursors) = scan_real_with_platform(
                        &roots_snapshot,
                        &rules_snapshot,
                        &ScanOptions::default(),
                    );
                    let cursors_json = serialize_usn_cursors(&fresh_cursors);
                    let published = publish_scan(&commit, &epoch, expected, || {
                        let store =
                            Store::open(&db_path).map_err(|_| "error.database.unavailable")?;
                        let generation = store
                            .save_file_snapshot_with_dir_ids_and_generation(
                                scan_result.index.iter(),
                                &scan_result.dir_ids,
                                &[
                                    (FILE_USN_CURSORS_KEY, &cursors_json),
                                    (FILE_FSEVENT_CURSORS_KEY, &full_watch_json),
                                ],
                            )
                            .map_err(|_| "error.save_failed")?;
                        store.save_cached_file_index(generation, &scan_result.index);
                        file_index.replace(scan_result.index)?;
                        *dir_ids_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? = scan_result.dir_ids;
                        *cursors_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? = fresh_cursors;
                        *fsevent_cursors_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? =
                            full_watch_cursors.clone();
                        revision.fetch_add(1, Ordering::Release);
                        Ok(())
                    });
                    if published.is_ok() {
                        content_indexer.schedule_full(
                            data_dir.clone(),
                            crate::file_contents::search_scopes(&roots_snapshot),
                        );
                    }
                } else if !changed_dirs.is_empty() {
                    let _priority =
                        BackgroundPriorityGuard::enter(any_root_has_seek_penalty(&roots_snapshot));
                    let (outcome, truncated_after) = files::plan_authorized_dirs_refresh(
                        &existing_index,
                        &existing_dir_ids,
                        &roots_snapshot,
                        &rules_snapshot,
                        &ScanOptions::default(),
                        &changed_dirs,
                        &PlatformDirLister,
                    );
                    // Release the worker's own snapshot so the commit can
                    // mutate the shared index in place via `Arc::make_mut`.
                    drop(existing_index);
                    let cursors_json = serialize_usn_cursors(&updated_cursors);
                    let published = publish_scan(&commit, &epoch, expected, || {
                        if outcome.changed {
                            let store =
                                Store::open(&db_path).map_err(|_| "error.database.unavailable")?;
                            store
                                .apply_file_index_diff(
                                    &outcome.removed_paths,
                                    &outcome.upserted_entries,
                                    &outcome.removed_dir_frns,
                                    &outcome.upserted_dir_ids,
                                    &[
                                        (FILE_USN_CURSORS_KEY, &cursors_json),
                                        (FILE_FSEVENT_CURSORS_KEY, &watch_json),
                                    ],
                                )
                                .map_err(|_| "error.save_failed")?;
                            if let Ok(mut pages) = file_pages.lock() {
                                pages.expire(std::time::Instant::now());
                            }
                            file_index.apply_diff(
                                &outcome.removed_paths,
                                &outcome.upserted_entries,
                                truncated_after,
                            )?;
                            snapshot_writer.schedule(
                                db_path.clone(),
                                Arc::clone(&file_index),
                                Arc::clone(&commit),
                            );
                            *dir_ids_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? = outcome.dir_ids;
                            *cursors_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? = updated_cursors;
                            *fsevent_cursors_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? =
                                watch_cursors.clone();
                            revision.fetch_add(1, Ordering::Release);
                        } else if cursor_advanced {
                            *cursors_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? = updated_cursors;
                            *fsevent_cursors_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? =
                                watch_cursors.clone();
                        } else if !watch_cursors.is_empty() {
                            *fsevent_cursors_slot
                                .lock()
                                .map_err(|_| "error.files.index_unavailable")? =
                                watch_cursors.clone();
                        }
                        Ok(())
                    });
                    if published.is_ok() && outcome.changed {
                        content_indexer.schedule_delta(
                            data_dir.clone(),
                            &outcome.removed_paths,
                            &outcome.upserted_entries,
                        );
                    }
                } else if cursor_advanced {
                    let _ = publish_scan(&commit, &epoch, expected, || {
                        *cursors_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? = updated_cursors;
                        *fsevent_cursors_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? = watch_cursors.clone();
                        Ok(())
                    });
                } else if !watch_cursors.is_empty() {
                    let _ = publish_scan(&commit, &epoch, expected, || {
                        *fsevent_cursors_slot
                            .lock()
                            .map_err(|_| "error.files.index_unavailable")? = watch_cursors.clone();
                        Ok(())
                    });
                }
                flag.store(false, Ordering::Release);
            });
        if worker.is_err() {
            self.rescanning.store(false, Ordering::Release);
        }
        worker.is_ok()
    }

    pub fn from_env() -> Self {
        let mut tools = Self::default();
        tools.files = Arc::new(
            std::env::var("FLICKDASH_FILE_LISTINGS")
                .ok()
                .and_then(|raw| injected(&raw).ok())
                .unwrap_or_default(),
        );
        tools.preview = !matches!(
            std::env::var("FLICKDASH_WINDOW_LAYOUT")
                .ok()
                .as_deref()
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("0" | "false" | "off")
        );
        tools
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    memory: bool,
    simulated_clipboard: bool,
    files: usize,
    indexed_files: usize,
    authorized_roots: usize,
    truncated: bool,
    indexing: bool,
    /// The stable ids of the window layout commands.
    layouts: Vec<&'static str>,
}

impl Status {
    /// How many files are currently searchable (real index or injected listing).
    pub fn files(&self) -> usize {
        self.files
    }
}

fn build_status(state: &AppState, tools: &Tools) -> Status {
    let indexed_files = tools.file_index.count();
    let truncated = tools.file_index.is_truncated();
    let authorized_roots = tools
        .authorized_roots
        .lock()
        .map(|roots| roots.roots().len())
        .unwrap_or(0);
    let files = if indexed_files > 0 {
        indexed_files
    } else {
        tools.files.len()
    };
    Status {
        memory: true,
        simulated_clipboard: state.simulated_clipboard,
        files,
        indexed_files,
        authorized_roots,
        truncated,
        indexing: tools.is_file_index_refreshing(),
        layouts: if tools.preview {
            LayoutCommand::all()
                .into_iter()
                .map(|cmd| cmd.as_str())
                .collect()
        } else {
            vec![]
        },
    }
}

#[tauri::command]
pub fn tools_status(state: State<'_, AppState>, tools: State<'_, Tools>) -> Status {
    build_status(&state, &tools)
}

mod clipboard;
pub(crate) use clipboard::*;
fn db(state: &AppState) -> Result<MutexGuard<'_, Store>, String> {
    state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable".into())
}

#[tauri::command]
pub fn snippet_list(state: State<'_, AppState>) -> Result<Vec<Snippet>, String> {
    db(&state)?
        .snippets()
        .map_err(|_| "error.read_failed".into())
}

#[tauri::command]
pub fn snippet_save(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    keyword: String,
    body: String,
) -> Result<(), String> {
    let mut snippet = Snippet::new(name, keyword, body, now_seconds())?;
    let store = db(&state)?;
    let library = store.snippet_library().map_err(|_| "error.read_failed")?;
    if let Some(id) = id {
        let original = library.find(&id).ok_or("error.snippet.not_found")?;
        snippet.id = id;
        snippet.created_at = original.created_at;
    } else if library.find(&snippet.id).is_some() {
        return Err("error.snippet.exists".into());
    }
    match store
        .save_snippet(&snippet)
        .map_err(|_| "error.save_failed")?
    {
        SnippetOutcome::Saved { .. } => Ok(()),
        SnippetOutcome::Conflict { .. } => Err("error.snippet.keyword_taken".into()),
    }
}

#[tauri::command]
pub fn snippet_remove(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    db(&state)?
        .remove_snippet(&id)
        .map_err(|_| "error.delete_failed".into())
}

#[tauri::command]
pub fn snippet_expand(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    keyword: String,
    date: String,
    time: String,
    copy: bool,
) -> Result<Expansion, String> {
    if date.len() > 32 || time.len() > 32 {
        return Err("error.snippet.expand_failed".into());
    }
    let library = db(&state)?
        .snippet_library()
        .map_err(|_| "error.read_failed")?;
    let snippet = library
        .by_keyword(&keyword)
        .ok_or("error.snippet.keyword_not_found")?;
    let mut context = ExpansionContext::new().with_date(date).with_time(time);
    if snippet.body.contains("{clipboard}") {
        let clip_text = if state.simulated_clipboard {
            state
                .clipboard_mirror
                .lock()
                .map_err(|_| "error.clipboard.unavailable")?
                .clone()
        } else {
            crate::commands::read_clipboard(&app, &state).unwrap_or_default()
        };
        if clip_text
            .len()
            .saturating_mul(snippet.body.matches("{clipboard}").count())
            > 262144
        {
            return Err("error.snippet.expansion_too_long".into());
        }
        context = context.with_clipboard(clip_text.as_str());
    }
    let result = snippet.expand(&context);
    if copy {
        crate::commands::write_clipboard(&app, &state, result.text.clone())
            .map_err(|_| "error.clipboard.unavailable")?;
    }
    Ok(result)
}

/// One file row as the panel draws it.
///
/// The name plus the path is what lets the interface tell two files with the
/// same name apart. The subtitle is shortened here, by the same rules the core
/// applies everywhere else, so the frontend never has to walk a path itself.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRow {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub subtitle: String,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    pub depth: usize,
}

/// How much of the parent path a row may spend on its subtitle.
pub const FILE_SUBTITLE_WIDTH: usize = 56;

impl FileRow {
    pub fn from_entry(entry: files::FileEntry) -> Self {
        Self {
            subtitle: entry.subtitle(FILE_SUBTITLE_WIDTH),
            name: entry.name,
            path: entry.path.to_string_lossy().to_string(),
            is_dir: entry.is_dir,
            size: entry.size,
            modified: entry.modified,
            depth: entry.depth,
        }
    }
}

/// Searches the injected listing and maps the hits onto what the panel draws.
///
/// The bound on the query length is the core's: a second limit here would be a
/// second rule, and the two would disagree about what a search is. There is no
/// row cap either: an empty query is the complete recent listing, not a sample.
pub fn search_rows(index: &FileIndex, query: &str, sensitivity: Sensitivity) -> Vec<FileRow> {
    limited_rows(index, query, sensitivity, index.len(), None)
}

fn limited_rows(
    index: &FileIndex,
    query: &str,
    sensitivity: Sensitivity,
    limit: usize,
    recent_filter: Option<&RecentFileFilter>,
) -> Vec<FileRow> {
    limited_rows_cancellable(index, query, sensitivity, limit, recent_filter, || false)
}

fn limited_rows_cancellable<F: Fn() -> bool>(
    index: &FileIndex,
    query: &str,
    sensitivity: Sensitivity,
    limit: usize,
    recent_filter: Option<&RecentFileFilter>,
    cancelled: F,
) -> Vec<FileRow> {
    if query.trim().is_empty() {
        let entries = match recent_filter {
            Some(filter) => index.recent_matching_cancellable(
                limit,
                |name, _, is_dir| filter.matches(name, is_dir),
                &cancelled,
            ),
            None => index.recent_matching_cancellable(limit, |_, _, _| true, &cancelled),
        };
        return entries.into_iter().map(FileRow::from_entry).collect();
    }
    index
        .search_cancellable(query, sensitivity, limit, cancelled)
        .into_iter()
        .map(|hit| FileRow::from_entry(hit.entry))
        .collect()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HomeFiles {
    Preview,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RecentFileFilter {
    Directories,
    Extensions { extensions: Vec<String> },
    Other { excluded: Vec<String> },
}

impl RecentFileFilter {
    fn matches(&self, name: &str, is_dir: bool) -> bool {
        let (listed_extensions, exclude) = match self {
            Self::Directories => return is_dir,
            Self::Extensions { extensions } => (extensions, false),
            Self::Other { excluded } => (excluded, true),
        };
        let extension = std::path::Path::new(name)
            .extension()
            .and_then(|part| part.to_str())
            .unwrap_or_default();
        let listed = listed_extensions
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate));
        !is_dir && listed != exclude
    }

    fn key(&self) -> String {
        match self {
            Self::Directories => "directories".into(),
            Self::Extensions { extensions } => {
                format!("extensions:{}", canonical_extensions(extensions))
            }
            Self::Other { excluded } => format!("other:{}", canonical_extensions(excluded)),
        }
    }
}

fn canonical_extensions(values: &[String]) -> String {
    let mut list: Vec<String> = values
        .iter()
        .map(|value| value.to_ascii_lowercase())
        .collect();
    list.sort_unstable();
    list.dedup();
    list.join(",")
}

fn recent_filter_key(filter: Option<&RecentFileFilter>) -> String {
    filter
        .map(RecentFileFilter::key)
        .unwrap_or_else(|| "all".into())
}

/// The row budget of a file search. The home preview keeps its short sample;
/// the file page and the expanded home listing show every row in the index.
fn file_search_limit(home: Option<&HomeFiles>) -> usize {
    match home {
        Some(HomeFiles::Preview) => 8,
        Some(HomeFiles::All) | None => usize::MAX,
    }
}

fn file_page_limit(limit: Option<usize>) -> usize {
    limit
        .unwrap_or(file_paging::DEFAULT_PAGE_LIMIT)
        .clamp(1, file_paging::MAX_PAGE_LIMIT)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSearchPage {
    pub rows: Vec<FileRow>,
    pub total: Option<usize>,
    pub next_cursor: Option<String>,
    pub revision: u64,
    pub stale: bool,
}

impl FileSearchPage {
    fn empty(revision: u64) -> Self {
        Self {
            rows: Vec::new(),
            total: Some(0),
            next_cursor: None,
            revision,
            stale: false,
        }
    }

    fn preview(rows: Vec<FileRow>, revision: u64) -> Self {
        Self {
            rows,
            total: None,
            next_cursor: None,
            revision,
            stale: false,
        }
    }

    fn direct(rows: Vec<FileRow>, revision: u64) -> Self {
        let total = Some(rows.len());
        Self {
            rows,
            total,
            next_cursor: None,
            revision,
            stale: false,
        }
    }

    fn stale(revision: u64) -> Self {
        Self {
            rows: Vec::new(),
            total: Some(0),
            next_cursor: None,
            revision,
            stale: true,
        }
    }
}

fn current_file_index(tools: &Tools) -> Arc<FileIndex> {
    tools
        .file_index
        .snapshot_arc()
        .ok()
        .filter(|index| !index.is_empty())
        .unwrap_or_else(|| Arc::clone(&tools.files))
}

fn paged_file_slots<F: Fn() -> bool + Sync>(
    index: &FileIndex,
    query: &str,
    sensitivity: Sensitivity,
    recent_filter: Option<&RecentFileFilter>,
    cancelled: F,
) -> Vec<u32> {
    if query.trim().is_empty() {
        return match recent_filter {
            Some(filter) => index.recent_slots_cancellable(
                |name, _, is_dir| filter.matches(name, is_dir),
                cancelled,
            ),
            None => index.recent_slots_cancellable(|_, _, _| true, cancelled),
        };
    }
    match recent_filter {
        Some(filter) => index.search_slots_cancellable(
            query,
            sensitivity,
            |name, _, is_dir| filter.matches(name, is_dir),
            cancelled,
        ),
        None => index.search_slots_cancellable(query, sensitivity, |_, _, _| true, cancelled),
    }
}

fn complete_file_page(lookup: file_paging::PageLookup) -> FileSearchPage {
    match lookup {
        file_paging::PageLookup::Page(plan) => {
            let rows = plan
                .slots
                .iter()
                .filter_map(|slot| plan.index.entry_at_slot(*slot as usize))
                .map(FileRow::from_entry)
                .collect();
            FileSearchPage {
                rows,
                total: Some(plan.total),
                next_cursor: plan.next_cursor,
                revision: plan.revision,
                stale: false,
            }
        }
        file_paging::PageLookup::Stale { revision } => FileSearchPage::stale(revision),
    }
}

#[tauri::command]
pub async fn file_search(
    app: tauri::AppHandle,
    query: String,
    home: Option<HomeFiles>,
    recent_filter: Option<RecentFileFilter>,
    cursor: Option<String>,
    limit: Option<usize>,
) -> Result<FileSearchPage, String> {
    let search_generation = app
        .state::<Tools>()
        .file_search_generation
        .fetch_add(1, Ordering::AcqRel)
        + 1;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let tools = app.state::<Tools>();
        let cancelled =
            || tools.file_search_generation.load(Ordering::Acquire) != search_generation;
        if cancelled() {
            return Ok(FileSearchPage::empty(tools.file_index_revision()));
        }
        let epoch = tools.roots_epoch.load(Ordering::Acquire);
        let sensitivity = *state
            .sensitivity
            .read()
            .map_err(|_| "error.search.unavailable")?;
        if home.is_some() && query.trim().is_empty() {
            let revision = tools.file_index_revision();
            return Ok(if matches!(home.as_ref(), Some(HomeFiles::Preview)) {
                FileSearchPage::preview(Vec::new(), revision)
            } else {
                FileSearchPage::empty(revision)
            });
        }
        let revision = tools.file_index_revision();
        if let Some(direct) = files::resolve_direct_path(
            &query,
            file_search_limit(home.as_ref()),
            &tools.authorized_file_roots()?,
        ) {
            if tools.roots_epoch.load(Ordering::Acquire) != epoch {
                return Err("error.files.access_changed".into());
            }
            let rows = direct.into_iter().map(FileRow::from_entry).collect();
            return Ok(FileSearchPage::direct(rows, revision));
        }
        let _use = tools.file_index.begin_use();
        tools.file_index.cancel_doze();
        if matches!(home.as_ref(), Some(HomeFiles::Preview)) {
            tools.ensure_file_index_awake(&state.data_dir)?;
            let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
            let revision = tools.file_index_revision();
            let index = current_file_index(&tools);
            let rows = limited_rows_cancellable(
                &index,
                &query,
                sensitivity,
                8,
                recent_filter.as_ref(),
                cancelled,
            );
            return Ok(FileSearchPage::preview(rows, revision));
        }
        let scope = match home.as_ref() {
            Some(HomeFiles::All) => file_paging::PageScope::HomeAll,
            _ => file_paging::PageScope::Files,
        };
        let spec = file_paging::PageSpec {
            query: query.trim().to_string(),
            sensitivity,
            scope,
            filter_key: recent_filter_key(recent_filter.as_ref()),
        };
        let page_limit = file_page_limit(limit);
        if let Some(cursor) = cursor.as_deref() {
            let lookup = {
                let mut pages = tools
                    .file_pages
                    .lock()
                    .map_err(|_| "error.files.index_unavailable")?;
                pages.continue_page(
                    cursor,
                    &spec,
                    tools.file_index_revision(),
                    page_limit,
                    std::time::Instant::now(),
                )
            };
            return Ok(complete_file_page(lookup));
        }
        tools.ensure_file_index_awake(&state.data_dir)?;
        let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
        let revision = tools.file_index_revision();
        let index = current_file_index(&tools);
        let slots = paged_file_slots(
            &index,
            &query,
            sensitivity,
            recent_filter.as_ref(),
            cancelled,
        );
        if cancelled() {
            return Ok(FileSearchPage::empty(tools.file_index_revision()));
        }
        let lookup = {
            let mut pages = tools
                .file_pages
                .lock()
                .map_err(|_| "error.files.index_unavailable")?;
            pages.first_page(
                spec,
                index,
                revision,
                slots,
                page_limit,
                std::time::Instant::now(),
            )
        };
        Ok(complete_file_page(lookup))
    })
    .await
    .map_err(|_| "error.files.index_unavailable".to_string())?
}

fn preview(enabled: bool, command: &str) -> Result<Rect, String> {
    if !enabled {
        return Err("error.layout.preview_disabled".into());
    }
    let screen = Screen::without_insets(1, Rect::new(0, 0, 1440, 900), 1.0, true);
    Ok(layout_on(
        &screen,
        &Rect::new(0, 0, 800, 600),
        LayoutCommand::parse(command).ok_or("error.layout.unknown")?,
        Insets::zero(),
    ))
}

#[tauri::command]
pub fn layout_preview(tools: State<'_, Tools>, command: String) -> Result<Rect, String> {
    preview(tools.preview, &command)
}

mod file_access;
pub(crate) use file_access::*;

#[cfg(any(target_os = "windows", test))]
#[derive(Clone)]
pub(crate) struct PdfPresenceProbe {
    file_index: Arc<FileIndexMemory>,
    revision: Arc<AtomicU64>,
    cache: Arc<Mutex<Option<(u64, bool)>>>,
}

#[cfg(any(target_os = "windows", test))]
impl PdfPresenceProbe {
    /// Returns whether the indexed roots may contain any PDF files. Cached per
    /// file-index revision so steady-state searches stay O(1).
    pub(crate) fn may_contain_pdfs(&self) -> bool {
        let current_revision = self.revision.load(Ordering::Acquire);
        if let Ok(cache) = self.cache.lock() {
            if let Some((cached_revision, has_pdf)) = *cache {
                if cached_revision == current_revision {
                    return has_pdf;
                }
            }
        }
        if self.file_index.is_dozed() {
            return true;
        }
        let Ok(index) = self.file_index.snapshot_arc() else {
            return true;
        };
        let has_pdf = index.is_truncated() || index.has_file_extension(".pdf");
        if let Ok(mut cache) = self.cache.lock() {
            *cache = Some((current_revision, has_pdf));
        }
        has_pdf
    }
}

#[cfg(test)]
mod pdf_presence_tests {
    use super::*;

    #[test]
    fn caches_pdf_presence_per_revision_and_invalidates_on_change() {
        let tools = Tools::default();
        let probe = tools.pdf_presence_probe();
        assert!(!probe.may_contain_pdfs());

        let pdf = FileEntry {
            name: "manual.pdf".into(),
            path: PathBuf::from("/root/manual.pdf"),
            is_dir: false,
            size: Some(128),
            modified: Some(1),
            depth: 1,
        };
        tools.file_index.replace(FileIndex::new(vec![pdf])).unwrap();
        tools.file_index_revision.fetch_add(1, Ordering::Release);
        assert!(probe.may_contain_pdfs());

        tools
            .file_index
            .replace(FileIndex::with_truncated(Vec::new(), true))
            .unwrap();
        tools.file_index_revision.fetch_add(1, Ordering::Release);
        assert!(probe.may_contain_pdfs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::clipboard::{default_sensitive_rules, CaptureDecision, RetentionPolicy};
    use flickdash_core::files::FileEntry;
    use std::path::PathBuf;

    #[test]
    fn only_supplied_children_are_visible() {
        assert!(injected("{}").unwrap().is_empty());
        let index = injected(
            r#"{"demo":[{"name":"report","is_dir":false},{"name":"../escape","is_dir":false}]}"#,
        )
        .unwrap();
        assert_eq!(index.len(), 1);
        assert_eq!(index.entry_at(0).unwrap().name, "report");
    }
    #[test]
    fn preview_requires_explicit_opt_in() {
        let name = LayoutCommand::all()[0].as_str();
        assert!(preview(false, name).is_err());
        assert!(preview(true, name).is_ok());
        assert!(preview(true, "unknown").is_err());
    }

    /// A listing with two files of the same name in different directories.
    fn duplicated() -> FileIndex {
        injected(
            r#"{"a":[{"name":"report.pdf","is_dir":false}],"b":[{"name":"report.pdf","is_dir":false}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn rows_of_the_same_name_carry_the_path_that_tells_them_apart() {
        let rows = search_rows(&duplicated(), "report", Sensitivity::Medium);
        assert_eq!(rows.len(), 2);
        let subtitles: Vec<&str> = rows.iter().map(|row| row.subtitle.as_str()).collect();
        assert_ne!(subtitles[0], subtitles[1]);
        assert!(rows.iter().all(|row| row.name == "report.pdf"));
        assert!(rows.iter().all(|row| !row.is_dir));
    }

    #[test]
    fn home_files_keep_the_preview_separate_from_the_complete_listing() {
        let entries: Vec<_> = (0..120)
            .map(|i| serde_json::json!({"name": format!("report-{i:03}.pdf"), "is_dir":false}))
            .collect();
        let index = injected(&serde_json::json!({"demo": entries}).to_string()).unwrap();
        let query = "report";
        assert_eq!(
            limited_rows(&index, query, Sensitivity::Medium, 8, None).len(),
            8
        );
        assert_eq!(search_rows(&index, query, Sensitivity::Medium).len(), 120);
        let all = limited_rows(&index, query, Sensitivity::Medium, index.len(), None);
        assert_eq!(all.len(), 120);
        assert_eq!(all[119].name, "report-119.pdf");
        // An empty query is the complete recent listing, not a 50 row sample.
        assert_eq!(search_rows(&index, "", Sensitivity::Medium).len(), 120);
    }

    #[test]
    fn only_the_home_preview_keeps_a_row_budget() {
        assert_eq!(file_search_limit(None), usize::MAX);
        assert_eq!(file_search_limit(Some(&HomeFiles::All)), usize::MAX);
        assert_eq!(file_search_limit(Some(&HomeFiles::Preview)), 8);
        assert!(file_search_limit(None) > 50);
    }

    #[test]
    fn file_page_limit_defaults_and_clamps() {
        assert_eq!(file_page_limit(None), 100);
        assert_eq!(file_page_limit(Some(0)), 1);
        assert_eq!(file_page_limit(Some(1)), 1);
        assert_eq!(file_page_limit(Some(200)), 200);
        assert_eq!(file_page_limit(Some(999)), 200);
    }

    #[test]
    fn recent_filter_keys_are_canonical() {
        let images: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "extensions", "extensions": ["PNG", "jpg", "png"]
        }))
        .unwrap();
        let same: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "extensions", "extensions": ["jpg", "png"]
        }))
        .unwrap();
        assert_eq!(images.key(), same.key());
        assert_eq!(recent_filter_key(None), "all");
        assert_eq!(RecentFileFilter::Directories.key(), "directories");
        let other: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "other", "excluded": ["TXT", "png"]
        }))
        .unwrap();
        assert_eq!(other.key(), "other:png,txt");
    }

    #[test]
    fn paged_slots_match_and_page_through_the_complete_filtered_listing() {
        let mut entries: Vec<_> = (0..30)
            .map(|i| ListedChild::file(format!("report-{i:02}.txt"), 5, i + 10))
            .collect();
        entries.extend([
            ListedChild::file("photo.PNG", 68, 2),
            ListedChild::file("archive.jpg", 68, 1),
            ListedChild::directory("folder.png", 5),
            ListedChild::file("tool.bin", 4, 7),
        ]);
        let index = Arc::new(injected(&serde_json::json!({"demo": entries}).to_string()).unwrap());
        let images: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "extensions", "extensions": ["png", "jpg"]
        }))
        .unwrap();
        let other: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "other", "excluded": ["txt", "png", "jpg"]
        }))
        .unwrap();
        let directories = RecentFileFilter::Directories;
        let filters = [None, Some(&images), Some(&other), Some(&directories)];
        for query in ["", "report", "photo", "txt", "bin"] {
            for filter in filters {
                let expected: Vec<String> = limited_rows_cancellable(
                    &index,
                    query,
                    Sensitivity::Medium,
                    index.len(),
                    None,
                    || false,
                )
                .into_iter()
                .filter(|row| filter.map_or(true, |value| value.matches(&row.name, row.is_dir)))
                .map(|row| row.path)
                .collect();
                let slots = paged_file_slots(&index, query, Sensitivity::Medium, filter, || false);
                let actual: Vec<String> = slots
                    .into_iter()
                    .filter_map(|slot| index.entry_at_slot(slot as usize))
                    .map(|entry| entry.path.to_string_lossy().into_owned())
                    .collect();
                assert_eq!(actual, expected, "query {query:?} filter {filter:?}");
            }
        }

        let spec = file_paging::PageSpec {
            query: "report".into(),
            sensitivity: Sensitivity::Medium,
            scope: file_paging::PageScope::Files,
            filter_key: "all".into(),
        };
        let slots = paged_file_slots(&index, &spec.query, Sensitivity::Medium, None, || false);
        let expected: Vec<String> = slots
            .iter()
            .filter_map(|slot| index.entry_at_slot(*slot as usize))
            .map(|entry| entry.path.to_string_lossy().into_owned())
            .collect();
        let mut registry = file_paging::FilePageRegistry::default();
        let now = std::time::Instant::now();
        let mut lookup = registry.first_page(spec.clone(), Arc::clone(&index), 3, slots, 7, now);
        let mut collected = Vec::new();
        loop {
            match lookup {
                file_paging::PageLookup::Page(plan) => {
                    assert!(plan.slots.len() <= 7);
                    collected.extend(
                        plan.slots
                            .iter()
                            .filter_map(|slot| plan.index.entry_at_slot(*slot as usize))
                            .map(|entry| entry.path.to_string_lossy().into_owned()),
                    );
                    match plan.next_cursor {
                        Some(cursor) => {
                            lookup = registry.continue_page(&cursor, &spec, 99, 7, now);
                        }
                        None => break,
                    }
                }
                file_paging::PageLookup::Stale { .. } => panic!("unexpected stale page"),
            }
        }
        assert_eq!(collected, expected);
    }

    #[test]
    fn recent_file_type_filter_covers_the_complete_listing() {
        let mut entries: Vec<_> = (0..60)
            .map(|i| ListedChild::file(format!("report-{i:03}.txt"), 5, i + 10))
            .collect();
        entries.extend([
            ListedChild::file("older.PNG", 68, 2),
            ListedChild::file("oldest.jpg", 68, 1),
            ListedChild::directory("folder.png", 5),
            ListedChild::file("custom.bin", 4, 7),
            ListedChild::file("custom.ttf", 4, 8),
        ]);
        let index = injected(&serde_json::json!({"demo": entries}).to_string()).unwrap();
        let limit = file_search_limit(None).min(index.len());
        let all = limited_rows(&index, "", Sensitivity::Medium, limit, None);
        assert_eq!(all.len(), 65);
        assert_eq!(all[59].name, "report-000.txt");
        assert_eq!(all[60].name, "custom.ttf");
        assert_eq!(all[61].name, "custom.bin");
        assert_eq!(all[62].name, "folder.png");
        assert_eq!(all[63].name, "older.PNG");
        assert_eq!(all[64].name, "oldest.jpg");

        let images: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "extensions", "extensions": ["png", "jpg"]
        }))
        .unwrap();
        let rows = limited_rows(&index, "", Sensitivity::Medium, limit, Some(&images));
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["older.PNG", "oldest.jpg"]
        );
        let directories = RecentFileFilter::Directories;
        let rows = limited_rows(&index, "", Sensitivity::Medium, limit, Some(&directories));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "folder.png");

        let other: RecentFileFilter = serde_json::from_value(serde_json::json!({
            "kind": "other", "excluded": ["txt", "png", "jpg"]
        }))
        .unwrap();
        let rows = limited_rows(&index, "", Sensitivity::Medium, limit, Some(&other));
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["custom.ttf", "custom.bin"]
        );
    }

    #[test]
    fn a_paste_is_not_a_search() {
        // The bound belongs to the core matcher: a query it refuses yields no
        // row here either, and the app layer adds no rule of its own.
        let index = duplicated();
        assert_eq!(search_rows(&index, "report", Sensitivity::Medium).len(), 2);
        let paste = "r".repeat(4096);
        assert!(search_rows(&index, &paste, Sensitivity::Medium).is_empty());
    }

    #[test]
    fn an_illegal_child_never_becomes_a_row() {
        let index = injected(
            r#"{"demo":[{"name":"report","is_dir":false},{"name":"../escape","is_dir":false}]}"#,
        )
        .unwrap();
        let rows = search_rows(&index, "escape", Sensitivity::Medium);
        assert!(rows.is_empty());
        assert_eq!(search_rows(&index, "report", Sensitivity::Medium).len(), 1);
    }

    #[test]
    fn legacy_home_is_not_an_explicit_grant_and_invalid_settings_are_not_replaced() {
        let store = Store::open_in_memory().unwrap();
        let tools = Tools::default();
        store.set_setting(AUTHORIZED_ROOTS_KEY, "invalid").unwrap();
        assert!(tools.load_persisted_roots(&store).is_err());
        assert_eq!(
            store.get_setting(AUTHORIZED_ROOTS_KEY).unwrap().as_deref(),
            Some("invalid")
        );
        if let Some(home) = files::default_home_dir() {
            store
                .set_setting(
                    AUTHORIZED_ROOTS_KEY,
                    &serde_json::to_string(&[&home]).unwrap(),
                )
                .unwrap();
            tools.load_persisted_roots(&store).unwrap();
            assert!(tools.authorized_file_roots().unwrap().is_empty());
            store
                .set_setting(FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION)
                .unwrap();
            tools.load_persisted_roots(&store).unwrap();
            assert_eq!(
                tools.authorized_file_roots().unwrap().roots(),
                &[files::normalize(home)]
            );
        }
    }

    #[test]
    fn root_changes_survive_reopen_and_invalidate_old_snapshots() {
        let dir = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir()
            .unwrap();
        let path = dir.path().join("roots.sqlite3");
        let tools = Tools::default();
        let store = Store::open(&path).unwrap();
        tools.load_persisted_roots(&store).unwrap();
        assert!(tools.authorized_file_roots().unwrap().is_empty());
        let mut roots = AuthorizedRoots::new();
        let root = dir.path().join("synthetic");
        roots.add_canonical_root(root.clone());
        let entry = FileEntry {
            name: "old.txt".into(),
            path: root.join("old.txt"),
            is_dir: false,
            size: None,
            modified: None,
            depth: 1,
        };
        tools
            .publish_roots(&store, roots, FileIndex::new(vec![entry.clone()]))
            .unwrap();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let late = scope.spawn(|| {
                let old_epoch = tools.roots_epoch.load(Ordering::Acquire);
                let stale = FileIndex::new(vec![entry]);
                barrier.wait();
                barrier.wait();
                publish_scan(&tools.file_commit, &tools.roots_epoch, old_epoch, || {
                    Store::open(&path)
                        .unwrap()
                        .save_file_snapshot_with_dir_ids(stale.iter(), &HashMap::new(), &[])
                        .unwrap();
                    tools.file_index.replace(stale).unwrap();
                    Ok(())
                })
                .unwrap()
            });
            barrier.wait();
            {
                let _guard = tools.file_commit.lock().unwrap();
                tools
                    .publish_roots(&store, AuthorizedRoots::new(), FileIndex::default())
                    .unwrap();
            }
            barrier.wait();
            assert!(!late.join().unwrap());
        });
        assert_eq!(tools.file_index.count(), 0);
        assert!(tools.file_index.snapshot().unwrap().is_empty());
        drop(store);
        let store = Store::open(&path).unwrap();
        let next = Tools::default();
        next.load_persisted_roots(&store).unwrap();
        assert!(next.authorized_file_roots().unwrap().is_empty());
        assert!(store.load_file_index().unwrap().is_empty());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn publishing_roots_persists_initial_fsevent_cursors() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("synthetic");
        std::fs::create_dir_all(&root).unwrap();
        let cursor = current_watch_cursor(&root).expect("FSEvents history cursor");
        let mut roots = AuthorizedRoots::new();
        roots.add_canonical_root(root.clone());
        let mut cursors = HashMap::new();
        cursors.insert(root.clone(), cursor.clone());

        let store = Store::open_in_memory().unwrap();
        let tools = Tools::default();
        tools
            .publish_roots_with_state(
                &store,
                roots,
                FileIndex::default(),
                HashMap::new(),
                HashMap::new(),
                cursors,
            )
            .unwrap();

        let raw = store
            .get_setting(FILE_FSEVENT_CURSORS_KEY)
            .unwrap()
            .expect("persisted cursors");
        let persisted = deserialize_watch_cursors(&raw);
        assert_eq!(persisted.get(&root), Some(&cursor));
        assert_eq!(
            tools.fsevent_cursors.lock().unwrap().get(&root).cloned(),
            Some(cursor)
        );
    }

    #[test]
    fn dozed_file_index_wakes_from_sqlite_and_keeps_counts() {
        let dir = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir()
            .unwrap();
        let db = dir.path().join("flickdash.sqlite3");
        let store = Store::open(&db).unwrap();
        let entry = FileEntry {
            name: "notes.md".into(),
            path: dir.path().join("notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(99),
            depth: 1,
        };
        let expected = FileIndex::new(vec![entry]);
        store
            .save_file_snapshot_with_dir_ids(expected.iter(), &HashMap::new(), &[])
            .unwrap();
        let tools = Tools::default();
        tools.file_index.replace(expected.clone()).unwrap();

        let generation = tools.file_index.cancel_doze();
        let active = tools.file_index.begin_use();
        assert!(!tools.file_index.doze(generation).unwrap());
        drop(active);
        assert!(tools.file_index.doze(generation).unwrap());
        assert!(tools.file_index.is_dozed());
        assert_eq!(tools.file_index.count(), 1);
        assert!(tools.file_index.snapshot().unwrap().is_empty());

        tools.ensure_file_index_awake(dir.path()).unwrap();
        assert!(!tools.file_index.is_dozed());
        assert_eq!(tools.file_index.count(), 1);
        assert_eq!(tools.file_index.snapshot().unwrap(), expected);
    }

    #[test]
    fn background_snapshot_writer_persists_the_current_generation() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("flickdash.sqlite3");
        let store = Store::open(&db).unwrap();
        let entry = FileEntry {
            name: "notes.md".into(),
            path: dir.path().join("notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(99),
            depth: 1,
        };
        let expected = FileIndex::new(vec![entry]);
        let generation = store
            .save_file_snapshot_with_dir_ids_and_generation(expected.iter(), &HashMap::new(), &[])
            .unwrap();
        assert_eq!(store.file_index_generation().unwrap(), generation);

        let memory = Arc::new(FileIndexMemory::default());
        memory.replace(expected.clone()).unwrap();
        let commit = Arc::new(Mutex::new(()));
        let writer = FileIndexSnapshotWriter::default();
        writer.schedule(db.clone(), Arc::clone(&memory), Arc::clone(&commit));

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(loaded) = store.load_cached_file_index() {
                assert_eq!(loaded, expected);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "snapshot writer did not persist a readable snapshot"
            );
            std::thread::sleep(Duration::from_millis(10));
        }

        store.save_file_index(&[]).unwrap();
        assert!(store.load_cached_file_index().is_none());
        drop(writer);
    }

    #[test]
    fn cancelled_file_doze_generation_cannot_reach_sleep() {
        let tools = Tools::default();
        let generation = tools.file_index.cancel_doze();
        tools
            .file_index
            .replace(FileIndex::new(vec![FileEntry {
                name: "notes.md".into(),
                path: "C:\\synthetic\\notes.md".into(),
                is_dir: false,
                size: Some(12),
                modified: Some(99),
                depth: 1,
            }]))
            .unwrap();

        tools.file_index.cancel_doze();
        assert!(!tools.file_index.doze(generation).unwrap());
        assert!(!tools.file_index.is_dozed());
        assert_eq!(tools.file_index.snapshot().unwrap().len(), 1);
    }

    #[test]
    fn doze_clears_paging_leases_so_the_index_snapshot_is_released() {
        let tools = Tools::default();
        let entry = FileEntry {
            name: "notes.md".into(),
            path: PathBuf::from("/synthetic/notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(99),
            depth: 1,
        };
        let index = Arc::new(FileIndex::new(vec![entry]));
        let weak = Arc::downgrade(&index);
        tools.file_index.replace_arc(Arc::clone(&index)).unwrap();
        let spec = file_paging::PageSpec {
            query: String::new(),
            sensitivity: Sensitivity::Medium,
            scope: file_paging::PageScope::Files,
            filter_key: "all".into(),
        };
        {
            let mut pages = tools.file_pages.lock().unwrap();
            let _ = pages.first_page(
                spec,
                Arc::clone(&index),
                1,
                vec![0, 0, 0],
                1,
                std::time::Instant::now(),
            );
        }
        drop(index);
        assert!(weak.strong_count() >= 2);

        let generation = tools.file_index.cancel_doze();
        assert!(tools
            .file_index
            .doze_with_pages(generation, &tools.file_pages)
            .unwrap());
        assert_eq!(weak.strong_count(), 0);
    }

    #[test]
    fn snapshot_writer_skips_writing_an_empty_dozed_index() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("flickdash.sqlite3");
        let store = Store::open(&db).unwrap();
        let expected = FileIndex::new(vec![FileEntry {
            name: "notes.md".into(),
            path: dir.path().join("notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(99),
            depth: 1,
        }]);
        let generation = store
            .save_file_snapshot_with_dir_ids_and_generation(expected.iter(), &HashMap::new(), &[])
            .unwrap();
        store.save_cached_file_index(generation, &expected);

        let memory = Arc::new(FileIndexMemory::default());
        memory.replace(expected.clone()).unwrap();
        let doze_gen = memory.cancel_doze();
        assert!(memory.doze(doze_gen).unwrap());
        assert!(memory.is_dozed());

        let commit = Arc::new(Mutex::new(()));
        let writer = FileIndexSnapshotWriter::default();
        writer.schedule(db, Arc::clone(&memory), Arc::clone(&commit));
        drop(writer);
        std::thread::sleep(Duration::from_millis(320));

        let loaded = store
            .load_cached_file_index()
            .expect("original valid snapshot must remain intact");
        assert_eq!(loaded, expected);
    }

    #[test]
    fn doze_timer_reuses_one_thread_and_clears_pages_on_expiry() {
        let tools = Tools::default();
        let index = Arc::new(FileIndex::new(vec![FileEntry {
            name: "notes.md".into(),
            path: PathBuf::from("/synthetic/notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(99),
            depth: 1,
        }]));
        let weak = Arc::downgrade(&index);
        tools.file_index.replace_arc(Arc::clone(&index)).unwrap();
        {
            let mut pages = tools.file_pages.lock().unwrap();
            let _ = pages.first_page(
                file_paging::PageSpec {
                    query: String::new(),
                    sensitivity: Sensitivity::Medium,
                    scope: file_paging::PageScope::Files,
                    filter_key: "all".into(),
                },
                Arc::clone(&index),
                1,
                vec![0, 0],
                1,
                std::time::Instant::now(),
            );
        }
        drop(index);

        let first_gen = tools.file_index.cancel_doze();
        assert!(tools.doze_timer.schedule(
            Duration::from_millis(200),
            first_gen,
            Arc::clone(&tools.file_index),
            Arc::clone(&tools.file_pages),
            Arc::clone(&tools.file_commit),
            Arc::clone(&tools.rescanning),
        ));
        tools.cancel_file_doze();
        let second_gen = tools.file_index.cancel_doze();
        assert!(tools.doze_timer.schedule(
            Duration::from_millis(40),
            second_gen,
            Arc::clone(&tools.file_index),
            Arc::clone(&tools.file_pages),
            Arc::clone(&tools.file_commit),
            Arc::clone(&tools.rescanning),
        ));

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !tools.file_index.is_dozed() {
            assert!(
                std::time::Instant::now() < deadline,
                "doze timer did not fire"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(weak.strong_count(), 0);
    }

    #[test]
    fn privacy_policy_gates_sensitive_apps_pause_and_retention() {
        let mut privacy = ClipboardPrivacy::default();
        let mut history = ClipboardHistory::default();
        let normal = SourceApp::new("com.example.notes");
        let vault = SourceApp::new("com.1password.app");

        let disabled =
            admit_simulated(true, &privacy, &mut history, "hello", &normal, 100).unwrap();
        assert_eq!(disabled, AdmitOutcome::Skipped(CaptureDecision::Disabled));

        let policy = ClipboardPolicy {
            enabled: true,
            rules: default_sensitive_rules(),
            retention: RetentionPolicy {
                max_age_seconds: 60,
                max_items: 10,
            },
        };
        update_privacy_policy(&mut privacy, policy);

        let blocked = admit_simulated(true, &privacy, &mut history, "secret", &vault, 100).unwrap();
        assert!(matches!(
            blocked,
            AdmitOutcome::Skipped(CaptureDecision::Excluded { .. })
        ));

        privacy.pause();
        let paused = admit_simulated(true, &privacy, &mut history, "hello", &normal, 100).unwrap();
        assert_eq!(paused, AdmitOutcome::Skipped(CaptureDecision::Paused));

        privacy.resume();
        let stored = admit_simulated(true, &privacy, &mut history, "hello", &normal, 100).unwrap();
        assert!(stored.is_stored());
        assert_eq!(history.len(), 1);

        let dropped = apply_retention_now(&privacy, &mut history, 200);
        assert_eq!(dropped, 1);
        assert!(history.is_empty());
    }

    #[test]
    fn incremental_merge_respects_roots_and_ignore_rules() {
        let mut roots = AuthorizedRoots::new();
        roots.add_canonical_root("/virtual/workspace");
        let rules = IgnoreRules::default_rules();
        let base = FileIndex::default();

        let allowed = FileEntry {
            name: "notes.md".into(),
            path: PathBuf::from("/virtual/workspace/notes.md"),
            is_dir: false,
            size: Some(12),
            modified: Some(10),
            depth: 1,
        };
        let ignored = FileEntry {
            name: "draft.tmp".into(),
            path: PathBuf::from("/virtual/workspace/draft.tmp"),
            is_dir: false,
            size: Some(4),
            modified: Some(10),
            depth: 1,
        };
        let outside = FileEntry {
            name: "secret.txt".into(),
            path: PathBuf::from("/outside/secret.txt"),
            is_dir: false,
            size: Some(9),
            modified: Some(10),
            depth: 1,
        };

        let merged = merge_authorized_changes(
            &roots,
            &rules,
            &base,
            &[
                FileChange::Added(allowed.clone()),
                FileChange::Added(ignored),
                FileChange::Added(outside),
            ],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged.entry_at(0).unwrap().name, "notes.md");

        let after_delete = merge_authorized_changes(
            &roots,
            &rules,
            &merged,
            &[FileChange::Deleted(allowed.path)],
        );
        assert!(after_delete.is_empty());
    }

    #[test]
    fn ensure_authorized_file_rejects_empty_roots() {
        let tools = Tools::default();
        // The path has to be absolute on every platform, otherwise the
        // absolute-path check answers before the authorization check.
        let target = std::env::temp_dir().join("flickdash-empty-roots.txt");
        let result = ensure_authorized_file(&tools, &target.to_string_lossy());
        assert_eq!(result.unwrap_err(), "files.error.permissionDenied");
    }

    #[test]
    fn file_preview_text_reads_truncates_and_rejects_binary_or_traversal() {
        assert_eq!(
            file_preview_text_blocking("/tmp/../etc/passwd".into()).unwrap_err(),
            "error.target.not_absolute"
        );
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("flickdash-preview-test-{stamp}"));
        std::fs::create_dir_all(&base).unwrap();

        let text_path = base.join("hello.txt");
        std::fs::write(&text_path, "hello flickdash").unwrap();
        let preview = file_preview_text_blocking(text_path.to_string_lossy().into_owned())
            .unwrap()
            .unwrap();
        assert_eq!(preview.content, "hello flickdash");
        assert!(!preview.truncated);

        let big_path = base.join("big.log");
        let big_content = "a".repeat(MAX_TEXT_PREVIEW_BYTES + 128);
        std::fs::write(&big_path, big_content).unwrap();
        let big_preview = file_preview_text_blocking(big_path.to_string_lossy().into_owned())
            .unwrap()
            .unwrap();
        assert_eq!(big_preview.content.len(), MAX_TEXT_PREVIEW_BYTES);
        assert!(big_preview.truncated);

        let bin_path = base.join("data.bin");
        std::fs::write(&bin_path, [0x61u8, 0x00u8, 0x62u8]).unwrap();
        assert!(
            file_preview_text_blocking(bin_path.to_string_lossy().into_owned())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn file_preview_document_rejects_traversal_and_unsupported_or_missing_files() {
        assert_eq!(
            file_preview_document_blocking("/tmp/../etc/passwd.docx".into()).unwrap_err(),
            "error.target.not_absolute"
        );
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("flickdash-doc-preview-test-{stamp}"));
        std::fs::create_dir_all(&base).unwrap();
        let plain = base.join("notes.txt");
        std::fs::write(&plain, b"plain text").unwrap();
        assert!(
            file_preview_document_blocking(plain.to_string_lossy().into_owned())
                .unwrap()
                .is_none()
        );
        let broken = base.join("broken.docx");
        std::fs::write(&broken, b"not a zip").unwrap();
        assert!(
            file_preview_document_blocking(broken.to_string_lossy().into_owned())
                .unwrap()
                .is_none()
        );
        let missing = base.join("missing.docx");
        assert!(
            file_preview_document_blocking(missing.to_string_lossy().into_owned())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn usn_cursor_json_round_trip() {
        let mut cursors = HashMap::new();
        cursors.insert(
            PathBuf::from(r"C:\Users\Demo\Documents"),
            UsnCursor {
                journal_id: 0x01DB_0000_0000_1234,
                next_usn: 9_876_543_210,
            },
        );
        let raw = serialize_usn_cursors(&cursors);
        let restored = deserialize_usn_cursors(&raw);
        assert_eq!(
            restored.get(&files::normalize(PathBuf::from(r"C:\Users\Demo\Documents"))),
            Some(&UsnCursor {
                journal_id: 0x01DB_0000_0000_1234,
                next_usn: 9_876_543_210,
            })
        );
    }

    #[test]
    fn watch_cursor_json_round_trip() {
        let mut cursors = HashMap::new();
        cursors.insert(
            PathBuf::from("/Users/Demo/Documents"),
            WatchCursor {
                event_id: 9_876_543_210,
                history_id: "9D8F2B31-4A11-4FE0-8C17-6D2B8A1E4C90".into(),
            },
        );
        let raw = serialize_watch_cursors(&cursors);
        let restored = deserialize_watch_cursors(&raw);
        assert_eq!(
            restored.get(&files::normalize(PathBuf::from("/Users/Demo/Documents"))),
            Some(&WatchCursor {
                event_id: 9_876_543_210,
                history_id: "9D8F2B31-4A11-4FE0-8C17-6D2B8A1E4C90".into(),
            })
        );
    }
}
