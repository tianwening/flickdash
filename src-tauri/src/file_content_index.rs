//! Background builder for the local document-content index.
//!
//! The file name index (FSEvents / USN driven) decides which files exist; this
//! worker mirrors that set into the FTS database, extracting text only for
//! new or changed files. It never runs on the UI thread: `Tools` schedules a
//! full pass after startup or root changes and small deltas after incremental
//! refreshes, and each call returns immediately.

#[cfg(any(target_os = "macos", test))]
use flickdash_core::content_index::{
    self, ContentDocument, ContentState, ContentStore, SourceKind,
};
use flickdash_core::files::FileEntry;
#[cfg(any(target_os = "macos", test))]
use flickdash_core::store::Store;
#[cfg(any(target_os = "macos", test))]
use flickdash_platform::file_text::PdfTextSession;
#[cfg(any(target_os = "macos", test))]
use std::collections::HashMap;
#[cfg(target_os = "macos")]
use std::collections::HashSet;
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_os = "macos"))]
use std::sync::Arc;
#[cfg(target_os = "macos")]
use std::sync::{Arc, Mutex};
#[cfg(any(target_os = "macos", test))]
use std::time::{Duration, Instant};

#[cfg(any(target_os = "macos", test))]
pub const CONTENT_INDEX_DB: &str = "content_index.sqlite3";

#[cfg(any(target_os = "macos", test))]
const BATCH_DOCS: usize = 64;
#[cfg(any(target_os = "macos", test))]
const BATCH_SOURCE_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(any(target_os = "macos", test))]
const DEFAULT_MAX_TOTAL_INDEXED_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(any(target_os = "macos", test))]
const BASE_BATCH_PAUSE: Duration = Duration::from_millis(5);
#[cfg(any(target_os = "macos", test))]
const MAX_BATCH_PAUSE: Duration = Duration::from_millis(50);

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy)]
pub(crate) struct ContentIndexPolicy {
    pub enabled: bool,
    pub max_total_indexed_bytes: u64,
    pub batch_pause: Duration,
}

#[cfg(any(target_os = "macos", test))]
impl Default for ContentIndexPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            max_total_indexed_bytes: DEFAULT_MAX_TOTAL_INDEXED_BYTES,
            batch_pause: BASE_BATCH_PAUSE,
        }
    }
}

#[cfg(any(target_os = "macos", test))]
impl ContentIndexPolicy {
    #[cfg(target_os = "macos")]
    pub(crate) fn from_env() -> Self {
        let mut policy = Self::default();
        if let Ok(raw) = std::env::var("FLICKDASH_CONTENT_INDEX") {
            let value = raw.trim().to_ascii_lowercase();
            if matches!(value.as_str(), "0" | "false" | "off" | "no") {
                policy.enabled = false;
            }
        }
        if let Ok(raw) = std::env::var("FLICKDASH_CONTENT_INDEX_MAX_MB") {
            if let Ok(mb) = raw.trim().parse::<u64>() {
                if mb == 0 {
                    policy.enabled = false;
                } else {
                    policy.max_total_indexed_bytes = mb.saturating_mul(1024 * 1024);
                }
            }
        }
        policy
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn content_index_enabled() -> bool {
    ContentIndexPolicy::from_env().enabled
}

#[cfg(target_os = "macos")]
enum Task {
    Full {
        data_dir: PathBuf,
        scopes: Vec<PathBuf>,
        generation: u64,
    },
    Delta {
        data_dir: PathBuf,
        signature: String,
        removed: Vec<String>,
        upserted: Vec<FileEntry>,
    },
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct Queue {
    data_dir: Option<PathBuf>,
    scopes: Option<Vec<PathBuf>>,
    full: bool,
    removed: HashSet<String>,
    upserted: HashMap<String, FileEntry>,
    running: bool,
}

#[derive(Default)]
pub struct ContentIndexer {
    #[cfg(target_os = "macos")]
    queue: Mutex<Queue>,
    #[cfg(target_os = "macos")]
    full_generation: AtomicU64,
}

impl ContentIndexer {
    #[cfg(target_os = "macos")]
    fn policy() -> ContentIndexPolicy {
        ContentIndexPolicy::from_env()
    }

    pub fn schedule_full(self: &Arc<Self>, data_dir: PathBuf, scopes: Vec<PathBuf>) {
        #[cfg(not(target_os = "macos"))]
        {
            // Windows keeps using its native Windows Search COM helper.
            let _ = (data_dir, scopes);
        }
        #[cfg(target_os = "macos")]
        {
            if !Self::policy().enabled {
                return;
            }
            self.full_generation.fetch_add(1, Ordering::AcqRel);
            let Ok(mut queue) = self.queue.lock() else {
                return;
            };
            queue.data_dir = Some(data_dir);
            queue.scopes = Some(scopes);
            queue.full = true;
            queue.removed.clear();
            queue.upserted.clear();
            self.kick_locked(queue);
        }
    }

    pub fn schedule_delta(
        self: &Arc<Self>,
        data_dir: PathBuf,
        removed: &[PathBuf],
        upserted: &[FileEntry],
    ) {
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (data_dir, removed, upserted);
        }
        #[cfg(target_os = "macos")]
        {
            if !Self::policy().enabled {
                return;
            }
            let Ok(mut queue) = self.queue.lock() else {
                return;
            };
            if queue.full {
                // A full pass is already queued and will read the committed file
                // index, which already contains this diff.
                return;
            }
            if queue.data_dir.is_none() {
                queue.data_dir = Some(data_dir);
            }
            for path in removed {
                let key = path.to_string_lossy().into_owned();
                queue.upserted.remove(&key);
                queue.removed.insert(key);
            }
            for entry in upserted {
                let key = entry.path.to_string_lossy().into_owned();
                queue.removed.remove(&key);
                queue.upserted.insert(key, entry.clone());
            }
            if queue.removed.is_empty() && queue.upserted.is_empty() {
                return;
            }
            self.kick_locked(queue);
        }
    }

    #[cfg(target_os = "macos")]
    fn kick_locked(self: &Arc<Self>, mut queue: std::sync::MutexGuard<'_, Queue>) {
        if queue.running {
            return;
        }
        queue.running = true;
        drop(queue);
        let this = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("flickdash-content-index".into())
            .spawn(move || this.run());
        if spawned.is_err() {
            if let Ok(mut queue) = self.queue.lock() {
                queue.running = false;
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn next_task(&self) -> Option<Task> {
        let mut queue = self.queue.lock().ok()?;
        let data_dir = queue.data_dir.clone()?;
        if queue.full {
            queue.full = false;
            let scopes = queue.scopes.clone().unwrap_or_default();
            queue.removed.clear();
            queue.upserted.clear();
            let generation = self.full_generation.load(Ordering::Acquire);
            return Some(Task::Full {
                data_dir,
                scopes,
                generation,
            });
        }
        if !queue.removed.is_empty() || !queue.upserted.is_empty() {
            let removed = queue.removed.drain().collect();
            let upserted = queue.upserted.drain().map(|(_, entry)| entry).collect();
            let signature = queue
                .scopes
                .as_ref()
                .map(|scopes| content_index::scope_signature(scopes))
                .unwrap_or_default();
            return Some(Task::Delta {
                data_dir,
                signature,
                removed,
                upserted,
            });
        }
        queue.running = false;
        None
    }

    #[cfg(target_os = "macos")]
    fn run(&self) {
        let policy = Self::policy();
        if !policy.enabled {
            if let Ok(mut queue) = self.queue.lock() {
                queue.running = false;
            }
            return;
        }
        while let Some(task) = self.next_task() {
            match task {
                Task::Full {
                    data_dir,
                    scopes,
                    generation,
                } => run_full(&data_dir, &scopes, policy, || {
                    self.full_generation.load(Ordering::Acquire) != generation
                }),
                Task::Delta {
                    data_dir,
                    signature,
                    removed,
                    upserted,
                } => run_delta(&data_dir, &signature, removed, upserted, policy),
            }
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn source_limit(kind: SourceKind) -> u64 {
    match kind {
        SourceKind::Text => content_index::MAX_TEXT_SOURCE_BYTES,
        SourceKind::ZipOffice | SourceKind::Rtf | SourceKind::Pdf => {
            content_index::MAX_RICH_SOURCE_BYTES
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn indexable_entry(entry: &FileEntry) -> Option<(SourceKind, i64, u64)> {
    if entry.is_dir {
        return None;
    }
    let mtime = entry.modified?;
    let size = entry.size?;
    let kind = content_index::source_kind(&entry.path)?;
    if size > source_limit(kind) {
        return None;
    }
    Some((kind, mtime, size))
}

#[cfg(any(target_os = "macos", test))]
fn extract_document(
    entry: &FileEntry,
    kind: SourceKind,
    pdf_session: &mut PdfTextSession,
    cancelled: &impl Fn() -> bool,
) -> ContentDocument {
    let body = match kind {
        SourceKind::Pdf => pdf_session
            .extract(
                &entry.path,
                content_index::MAX_INDEXED_TEXT_BYTES,
                cancelled,
            )
            .map(|text| content_index::normalize_body(&text))
            .unwrap_or_default(),
        SourceKind::Text | SourceKind::ZipOffice | SourceKind::Rtf => {
            content_index::extract_text(&entry.path).unwrap_or_default()
        }
    };
    ContentDocument {
        path: entry.path.to_string_lossy().into_owned(),
        mtime: entry.modified.unwrap_or(0),
        size: entry.size.unwrap_or(0) as i64,
        body,
    }
}

#[cfg(any(target_os = "macos", test))]
fn adaptive_batch_pause(base: Duration, elapsed: Duration) -> Duration {
    if base.is_zero() {
        return Duration::ZERO;
    }
    if elapsed > Duration::from_millis(100) {
        MAX_BATCH_PAUSE.max(base)
    } else if elapsed > Duration::from_millis(30) {
        base.saturating_mul(2).min(MAX_BATCH_PAUSE)
    } else {
        base
    }
}

#[cfg(any(target_os = "macos", test))]
fn run_full(
    data_dir: &std::path::Path,
    scopes: &[PathBuf],
    policy: ContentIndexPolicy,
    cancelled: impl Fn() -> bool,
) {
    if !policy.enabled || cancelled() {
        return;
    }
    let Ok(store) = ContentStore::open(&data_dir.join(CONTENT_INDEX_DB)) else {
        return;
    };
    let Ok(file_store) = Store::open(&data_dir.join("flickdash.sqlite3")) else {
        return;
    };
    let Ok(entries) = file_store.load_file_index() else {
        return;
    };
    let Ok(existing) = store.metadata() else {
        return;
    };
    let signature = content_index::scope_signature(scopes);
    let previous = store.state().unwrap_or_default();
    if previous.signature != signature || !previous.complete {
        let _ = store.set_state(&ContentState {
            signature: signature.clone(),
            complete: false,
        });
    }

    let mut wanted: HashMap<String, (i64, i64)> = HashMap::new();
    let mut work: Vec<(FileEntry, SourceKind)> = Vec::new();
    for entry in entries {
        if cancelled() {
            return;
        }
        let Some((kind, mtime, size)) = indexable_entry(&entry) else {
            continue;
        };
        let path = entry.path.to_string_lossy().into_owned();
        wanted.insert(path.clone(), (mtime, size as i64));
        if existing.get(&path) != Some(&(mtime, size as i64)) {
            work.push((entry, kind));
        }
    }
    // Prefer the most recently modified files when approaching the total text
    // budget on very large trees.
    work.sort_unstable_by(|left, right| {
        right
            .0
            .modified
            .cmp(&left.0.modified)
            .then_with(|| left.0.path.cmp(&right.0.path))
    });

    let stale: Vec<String> = existing
        .keys()
        .filter(|path| !wanted.contains_key(*path))
        .cloned()
        .collect();
    for chunk in stale.chunks(BATCH_DOCS) {
        if cancelled() {
            return;
        }
        if store.delete_paths(chunk).is_err() {
            return;
        }
    }

    let mut total_body_bytes = store.total_body_bytes().unwrap_or(0);
    let mut pdf_session = PdfTextSession::new();
    let mut batch: Vec<ContentDocument> = Vec::with_capacity(BATCH_DOCS);
    let mut batch_source_bytes = 0u64;
    let mut batch_started = Instant::now();
    for (entry, kind) in work {
        if cancelled() {
            return;
        }
        if total_body_bytes >= policy.max_total_indexed_bytes {
            break;
        }
        batch_source_bytes += entry.size.unwrap_or(0);
        let document = extract_document(&entry, kind, &mut pdf_session, &cancelled);
        if cancelled() {
            return;
        }
        total_body_bytes = total_body_bytes.saturating_add(document.body.len() as u64);
        batch.push(document);
        if batch.len() >= BATCH_DOCS || batch_source_bytes >= BATCH_SOURCE_BYTES {
            if store.upsert_batch(&batch).is_err() {
                return;
            }
            batch.clear();
            batch_source_bytes = 0;
            let pause = adaptive_batch_pause(policy.batch_pause, batch_started.elapsed());
            if !pause.is_zero() {
                std::thread::sleep(pause);
            }
            batch_started = Instant::now();
        }
    }
    if cancelled() {
        return;
    }
    if !batch.is_empty() && store.upsert_batch(&batch).is_err() {
        return;
    }
    let _ = store.set_state(&ContentState {
        signature,
        complete: true,
    });
}

#[cfg(target_os = "macos")]
fn run_delta(
    data_dir: &std::path::Path,
    signature: &str,
    removed: Vec<String>,
    upserted: Vec<FileEntry>,
    policy: ContentIndexPolicy,
) {
    if !policy.enabled {
        return;
    }
    let Ok(store) = ContentStore::open(&data_dir.join(CONTENT_INDEX_DB)) else {
        return;
    };
    let state = store.state().unwrap_or_default();
    if !state.complete || state.signature != signature {
        // The full pass that is queued or still running will pick up the
        // committed file index, so a delta without a usable base is dropped.
        return;
    }
    if !removed.is_empty() {
        let _ = store.delete_paths(&removed);
    }
    let mut total_body_bytes = store.total_body_bytes().unwrap_or(0);
    let mut pdf_session = PdfTextSession::new();
    let mut gone: Vec<String> = Vec::new();
    let mut batch: Vec<ContentDocument> = Vec::with_capacity(BATCH_DOCS);
    let mut batch_source_bytes = 0u64;
    for entry in upserted {
        let path = entry.path.to_string_lossy().into_owned();
        let Some((kind, _, _)) = indexable_entry(&entry) else {
            gone.push(path);
            continue;
        };
        if total_body_bytes >= policy.max_total_indexed_bytes {
            continue;
        }
        batch_source_bytes += entry.size.unwrap_or(0);
        let document = extract_document(&entry, kind, &mut pdf_session, &|| false);
        total_body_bytes = total_body_bytes.saturating_add(document.body.len() as u64);
        batch.push(document);
        if batch.len() >= BATCH_DOCS || batch_source_bytes >= BATCH_SOURCE_BYTES {
            if store.upsert_batch(&batch).is_err() {
                return;
            }
            batch.clear();
            batch_source_bytes = 0;
        }
    }
    if !batch.is_empty() && store.upsert_batch(&batch).is_err() {
        return;
    }
    if !gone.is_empty() {
        let _ = store.delete_paths(&gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::files::FileEntry;
    use std::time::UNIX_EPOCH;

    fn file_entry(root: &std::path::Path, name: &str) -> FileEntry {
        let path = root.join(name);
        let metadata = std::fs::metadata(&path).unwrap();
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64);
        FileEntry {
            name: name.to_string(),
            path,
            is_dir: false,
            size: Some(metadata.len()),
            modified,
            depth: 1,
        }
    }

    #[cfg(target_os = "macos")]
    fn wait_for<F: Fn() -> bool>(predicate: F) -> bool {
        for _ in 0..200 {
            if predicate() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn full_and_delta_passes_keep_the_content_index_in_sync() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("notes.txt"), "Quarterly revenue needle").unwrap();
        std::fs::write(root.join("other.md"), "unrelated body").unwrap();
        let notes = file_entry(&root, "notes.txt");
        let other = file_entry(&root, "other.md");

        let store = Store::open(&temp.path().join("flickdash.sqlite3")).unwrap();
        store
            .save_file_index(&[notes.clone(), other.clone()])
            .unwrap();

        let indexer = Arc::new(ContentIndexer::default());
        let scopes = vec![root.clone()];
        indexer.schedule_full(temp.path().to_path_buf(), scopes.clone());
        let content_store = ContentStore::open(&temp.path().join(CONTENT_INDEX_DB)).unwrap();
        assert!(wait_for(|| {
            content_store
                .state()
                .map(|state| state.complete)
                .unwrap_or(false)
        }));
        assert_eq!(content_store.count().unwrap(), 2);
        assert_eq!(content_store.query("needle", 10).unwrap().len(), 1);

        // Delete one file and change the other; the delta pass should update
        // both the rows and the FTS bodies.
        std::fs::remove_file(root.join("other.md")).unwrap();
        std::fs::write(root.join("notes.txt"), "Updated body with freshterm").unwrap();
        let updated = file_entry(&root, "notes.txt");
        indexer.schedule_delta(
            temp.path().to_path_buf(),
            std::slice::from_ref(&other.path),
            std::slice::from_ref(&updated),
        );
        assert!(wait_for(|| {
            content_store
                .count()
                .map(|count| count == 1)
                .unwrap_or(false)
                && content_store
                    .query("freshterm", 10)
                    .map(|hits| hits.len() == 1)
                    .unwrap_or(false)
        }));
        assert_eq!(content_store.query("needle", 10).unwrap().len(), 0);
        assert_eq!(content_store.query("unrelated", 10).unwrap().len(), 0);
    }

    #[test]
    fn delta_without_a_complete_base_is_ignored() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("notes.txt"), "needle").unwrap();
        let entry = file_entry(&root, "notes.txt");
        let indexer = Arc::new(ContentIndexer::default());
        indexer.schedule_delta(temp.path().to_path_buf(), &[], std::slice::from_ref(&entry));
        std::thread::sleep(Duration::from_millis(80));
        let content_store = ContentStore::open(&temp.path().join(CONTENT_INDEX_DB)).unwrap();
        assert_eq!(content_store.count().unwrap(), 0);
    }

    #[test]
    fn full_pass_respects_budget_prefers_newest_and_honors_cancel() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("older.txt"), "older alpha body").unwrap();
        std::fs::write(root.join("newer.txt"), "newer beta body").unwrap();
        let mut older = file_entry(&root, "older.txt");
        older.modified = Some(100);
        let mut newer = file_entry(&root, "newer.txt");
        newer.modified = Some(200);
        let store = Store::open(&temp.path().join("flickdash.sqlite3")).unwrap();
        store.save_file_index(&[older, newer]).unwrap();

        let capped = ContentIndexPolicy {
            enabled: true,
            max_total_indexed_bytes: 10,
            batch_pause: Duration::ZERO,
        };
        run_full(temp.path(), std::slice::from_ref(&root), capped, || false);
        let content_store = ContentStore::open(&temp.path().join(CONTENT_INDEX_DB)).unwrap();
        assert_eq!(content_store.query("beta", 10).unwrap().len(), 1);
        assert_eq!(content_store.query("alpha", 10).unwrap().len(), 0);
        assert!(content_store.state().unwrap().complete);

        let temp_cancelled = tempfile::tempdir().unwrap();
        let root_cancelled = temp_cancelled.path().join("root");
        std::fs::create_dir_all(&root_cancelled).unwrap();
        std::fs::write(root_cancelled.join("doc.txt"), "should not index").unwrap();
        let entry = file_entry(&root_cancelled, "doc.txt");
        let file_store = Store::open(&temp_cancelled.path().join("flickdash.sqlite3")).unwrap();
        file_store.save_file_index(&[entry]).unwrap();
        run_full(
            temp_cancelled.path(),
            &[root_cancelled],
            ContentIndexPolicy::default(),
            || true,
        );
        let cancelled_store =
            ContentStore::open(&temp_cancelled.path().join(CONTENT_INDEX_DB)).unwrap();
        assert_eq!(cancelled_store.count().unwrap(), 0);
    }
}
