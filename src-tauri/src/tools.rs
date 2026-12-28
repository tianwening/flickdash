use crate::state::{now_seconds, AppState};
use flickdash_core::{
    clipboard::{
        AdmitOutcome, ClipboardEntry, ClipboardHistory, ClipboardKind, ClipboardPolicy,
        ClipboardPrivacy, PushOutcome, SourceApp,
    },
    files::{
        self, AuthorizedRoots, DirectoryListings, FileChange, FileIndex, IgnoreRules, ListedChild,
        ScanOptions,
    },
    fuzzy::Sensitivity,
    snippet::{Expansion, ExpansionContext, Snippet, SnippetOutcome},
    store::Store,
    window_layout::{layout_on, Insets, LayoutCommand, Rect, Screen},
};
use flickdash_platform::fs_watch::{FsWatcher, DEFAULT_WATCH_INTERVAL};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::{Mutex, MutexGuard};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::State;

pub const AUTHORIZED_ROOTS_KEY: &str = "file.authorized_roots";
const FILE_INDEX_VERSION_KEY: &str = "file.index_version";
const FILE_INDEX_VERSION: &str = "2";

pub struct Tools {
    history: Mutex<ClipboardHistory>,
    privacy: Mutex<ClipboardPrivacy>,
    files: FileIndex,
    authorized_roots: Mutex<AuthorizedRoots>,
    ignore_rules: Mutex<IgnoreRules>,
    incremental_files: Arc<Mutex<FileIndex>>,
    file_index_revision: Arc<AtomicU64>,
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
            files: FileIndex::default(),
            authorized_roots: Mutex::new(AuthorizedRoots::default()),
            ignore_rules: Mutex::new(IgnoreRules::default_rules()),
            incremental_files: Arc::new(Mutex::new(FileIndex::default())),
            file_index_revision: Arc::new(AtomicU64::new(0)),
            screenshots: Default::default(),
            watcher: Mutex::new(None),
            rescanning: Arc::new(AtomicBool::new(false)),
            preview: false,
        }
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

/// Polls a clipboard monitor and admits changed text only when privacy rules
/// allow it (enabled, not paused, source app not excluded).
///
/// Never logs clipboard contents.
/// Never logs clipboard contents.
#[allow(dead_code)]
pub fn poll_clipboard_with_privacy<B: flickdash_platform::clipboard::ClipboardBackend>(
    monitor: &mut flickdash_platform::clipboard::ClipboardMonitor<B>,
    privacy: &ClipboardPrivacy,
    history: &mut ClipboardHistory,
    source: &SourceApp,
    now: i64,
) -> Result<Option<AdmitOutcome>, String> {
    if !privacy.policy().enabled || privacy.is_paused() {
        return Ok(None);
    }
    let Some(text) = monitor.poll_change().map_err(|_| "error.clipboard.read_failed")? else {
        return Ok(None);
    };
    if text.len() > history.limits().max_bytes {
        return Err("error.clipboard.content_too_long".into());
    }
    Ok(Some(privacy.admit(
        history,
        ClipboardEntry::text(text, now),
        now,
        source,
    )))
}

/// Optional real-disk file index scan gated by explicitly authorized roots.
///
/// Returns an empty [`FileIndex`] without touching disk when `roots` is empty.
/// Returns an empty [`FileIndex`] without touching disk when `roots` is empty.
#[allow(dead_code)]
pub fn scan_real_if_authorized(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
) -> FileIndex {
    if roots.is_empty() {
        return FileIndex::default();
    }
    files::scan_authorized_dirs(roots, rules, options)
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

impl Tools {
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

    pub(crate) fn is_file_index_refreshing(&self) -> bool {
        self.rescanning.load(Ordering::Acquire)
    }

    pub(crate) fn screenshot_index_candidates(&self) -> Result<(u64, Vec<files::FileEntry>), String> {
        let index = self.incremental_files.lock().map_err(|_| "error.files.index_unavailable")?;
        Ok((
            self.file_index_revision(),
            index.entries().iter()
                .filter(|entry| !entry.is_dir && crate::screenshot_search::is_supported_image(&entry.path))
                .cloned()
                .collect(),
        ))
    }

    /// The injected listing, so a caller outside this module can search it.
    pub fn files(&self) -> &FileIndex {
        &self.files
    }

    fn restart_watcher(&self, roots: &AuthorizedRoots) {
        let ignored: Vec<String> = files::IGNORED_DIRECTORY_NAMES
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let next = FsWatcher::start(roots.roots().to_vec(), ignored, DEFAULT_WATCH_INTERVAL);
        if let Ok(mut guard) = self.watcher.lock() {
            *guard = Some(next);
        }
    }

    /// Loads persisted authorized roots from SQLite and indexes them.
    ///
    /// When no preference has ever been saved (`Ok(None)`), defaults to the
    /// user's Home directory and persists it so future explicit removals are
    /// respected.
    pub fn load_persisted_roots(&self, store: &Store) {
        let paths: Vec<String> = match store.get_setting(AUTHORIZED_ROOTS_KEY) {
            Ok(Some(value)) => match serde_json::from_str(&value) {
                Ok(list) => list,
                Err(_) => return,
            },
            Ok(None) => match files::default_home_dir() {
                Some(home) => {
                    let list = vec![home.to_string_lossy().to_string()];
                    if let Ok(json) = serde_json::to_string(&list) {
                        let _ = store.set_setting(AUTHORIZED_ROOTS_KEY, &json);
                    }
                    list
                }
                None => return,
            },
            _ => return,
        };
        let mut roots = match self.authorized_roots.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        for path in paths {
            let folder = std::path::Path::new(&path);
            if !folder.is_absolute() || files::has_parent_traversal(folder) {
                continue;
            }
            if roots.add_root(&path).is_err() {
                // Keep unavailable folders visible in settings.
                roots.add_canonical_root(path);
            }
        }
        if !roots.is_empty() {
            let cache_current = store
                .get_setting(FILE_INDEX_VERSION_KEY)
                .ok()
                .flatten()
                .as_deref()
                == Some(FILE_INDEX_VERSION);
            if cache_current {
                if let Ok(cached) = store.load_file_index() {
                    if !cached.is_empty() {
                        if let Ok(mut indexed) = self.incremental_files.lock() {
                            *indexed = FileIndex::new(cached);
                            self.file_index_revision.fetch_add(1, Ordering::Release);
                        }
                        self.restart_watcher(&roots);
                        return;
                    }
                }
            }
            let rules = match self.ignore_rules.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
            let _ = store.save_file_index(rebuilt.entries());
            let _ = store.set_setting(FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION);
            if let Ok(mut indexed) = self.incremental_files.lock() {
                *indexed = rebuilt;
                self.file_index_revision.fetch_add(1, Ordering::Release);
            }
        }
        self.restart_watcher(&roots);
    }

    /// Schedules a non-blocking background rescan when the watcher reports
    /// changes so `file_search` never stalls a keystroke.
    pub fn schedule_refresh_if_changed(&self, data_dir: std::path::PathBuf) -> bool {
        let dirty = self
            .watcher
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(FsWatcher::take_dirty))
            .unwrap_or(false);
        if !dirty {
            return false;
        }
        if self
            .rescanning
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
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
        let index_slot = Arc::clone(&self.incremental_files);
        let revision = Arc::clone(&self.file_index_revision);
        let flag = Arc::clone(&self.rescanning);
        let _ = std::thread::Builder::new()
            .name("flickdash-file-rescan".into())
            .spawn(move || {
                let rebuilt = files::scan_authorized_dirs(
                    &roots_snapshot,
                    &rules_snapshot,
                    &ScanOptions::default(),
                );
                let db_path = data_dir.join("flickdash.sqlite3");
                if let Ok(store) = Store::open(&db_path) {
                    let _ = store.save_file_index(rebuilt.entries());
                    let _ = store.set_setting(FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION);
                }
                if let Ok(mut guard) = index_slot.lock() {
                    *guard = rebuilt;
                    revision.fetch_add(1, Ordering::Release);
                }
                flag.store(false, Ordering::Release);
            });
        true
    }

    pub fn from_env() -> Self {
        Self {
            files: std::env::var("FLICKDASH_FILE_LISTINGS")
                .ok()
                .and_then(|raw| injected(&raw).ok())
                .unwrap_or_default(),
            preview: !matches!(
                std::env::var("FLICKDASH_WINDOW_LAYOUT")
                    .ok()
                    .as_deref()
                    .map(str::trim)
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("0" | "false" | "off")
            ),
            ..Self::default()
        }
    }
}

fn persist_roots(state: &AppState, list: &[String]) {
    if let Ok(json) = serde_json::to_string(list) {
        if let Ok(store) = state.store.lock() {
            let _ = store.set_setting(AUTHORIZED_ROOTS_KEY, &json);
        }
    }
}

fn persist_file_index(state: &AppState, index: &FileIndex) {
    if let Ok(store) = state.store.lock() {
        let _ = store.save_file_index(index.entries());
        let _ = store.set_setting(FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION);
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
    let (indexed_files, truncated) = tools
        .incremental_files
        .lock()
        .map(|index| (index.len(), index.is_truncated()))
        .unwrap_or((0, false));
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
        indexing: false,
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

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ClipAction {
    List,
    Capture,
    Pin { id: String, pinned: bool },
    Remove { id: String },
    Clear,
    Restore { id: String },
}

fn update_history(
    memory: bool,
    history: &mut ClipboardHistory,
    mirror: &mut String,
    action: ClipAction,
) -> Result<Vec<ClipboardEntry>, String> {
    if !memory {
        return Err("error.clipboard.memory_only".into());
    }
    let now = now_seconds();
    match action {
        ClipAction::List => {}
        ClipAction::Capture => {
            if mirror.len() > history.limits().max_bytes
                || !matches!(
                    history.push(
                        ClipboardEntry::text(mirror.as_str(), now).with_source(frontmost_source()),
                        now,
                    ),
                    PushOutcome::Added { .. } | PushOutcome::MovedToTop { .. }
                )
            {
                return Err("error.clipboard.empty_or_full".into());
            }
        }
        ClipAction::Pin { id, pinned } => {
            history.set_pinned(&id, pinned);
        }
        ClipAction::Remove { id } => {
            history.remove(&id);
        }
        ClipAction::Clear => {
            history.clear(true);
        }
        ClipAction::Restore { id } => {
            *mirror = history
                .find(&id)
                .and_then(|entry| entry.text.clone())
                .ok_or("error.record.not_found")?;
            history.touch(&id, now);
        }
    }
    Ok(history.entries().to_vec())
}

#[tauri::command]
pub fn clip_history(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    action: ClipAction,
) -> Result<Vec<ClipHistoryRow>, String> {
    if !state.simulated_clipboard {
        let limits = flickdash_core::clipboard::ClipboardLimits::default();
        let now = now_seconds();
        match action {
            ClipAction::List => {}
            ClipAction::Capture => {
                let text = crate::commands::read_clipboard(&app, &state)
                    .map_err(|_| "error.clipboard.read_failed")?;
                if text.is_empty() || text.len() > limits.max_bytes {
                    return Err("error.clipboard.empty_or_full".into());
                }
                let source = frontmost_source();
                let store = db(&state)?;
                store
                    .push_clipboard(
                        ClipboardEntry::text(text.as_str(), now).with_source(source),
                        &limits,
                        now,
                    )
                    .map_err(|_| "error.save_failed")?;
            }
            ClipAction::Pin { id, pinned } => {
                db(&state)?
                    .set_clipboard_pinned(&id, pinned, &limits)
                    .map_err(|_| "error.save_failed")?;
            }
            ClipAction::Remove { id } => {
                let hash = db(&state)?
                    .clipboard_history(limits.max_items)
                    .ok()
                    .and_then(|entries| {
                        entries
                            .into_iter()
                            .find(|entry| entry.id == id && entry.kind == flickdash_core::clipboard::ClipboardKind::Image)
                            .map(|entry| entry.content_hash)
                    });
                db(&state)?
                    .remove_clipboard(&id)
                    .map_err(|_| "error.delete_failed")?;
                if let Some(content_hash) = hash {
                    remove_cached_clipboard_image(&app, &content_hash);
                }
            }
            ClipAction::Clear => {
                db(&state)?
                    .clear_clipboard(true)
                    .map_err(|_| "error.delete_failed")?;
            }
            ClipAction::Restore { id } => {
                let entries = db(&state)?
                    .clipboard_history(limits.max_items)
                    .map_err(|_| "error.read_failed")?;
                let text = entries
                    .into_iter()
                    .find(|entry| entry.id == id)
                    .and_then(|entry| entry.text)
                    .ok_or("error.record.not_found")?;
                crate::commands::write_clipboard(&app, &state, text)
                    .map_err(|_| "error.clipboard.unavailable")?;
                let _ = db(&state)?.touch_clipboard(&id, now);
            }
        }
        let entries = db(&state)?
            .clipboard_history(limits.max_items)
            .map_err(|_| "error.read_failed")?;
        let cache_dir = clipboard_image_cache_dir(&app);
        return Ok(entries
            .into_iter()
            .map(|entry| ClipHistoryRow::new(entry, cache_dir.as_deref()))
            .collect());
    }
    let mut history = tools.history.lock().map_err(|_| "error.history.unavailable")?;
    let mut mirror = state
        .clipboard_mirror
        .lock()
        .map_err(|_| "error.clipboard.unavailable")?;
    update_history(state.simulated_clipboard, &mut history, &mut mirror, action)
        .map(|entries| {
            entries
                .into_iter()
                .map(|entry| ClipHistoryRow::new(entry, None))
                .collect()
        })
}

#[derive(Serialize)]
pub struct ClipHistoryRow {
    #[serde(flatten)]
    pub(crate) entry: ClipboardEntry,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_dimensions: Option<ImageDimensions>,
}

impl ClipHistoryRow {
    fn new(entry: ClipboardEntry, cache_dir: Option<&std::path::Path>) -> Self {
        let image_dimensions = if entry.kind == ClipboardKind::Image {
            cache_dir
                .and_then(|dir| safe_image_cache_path(dir, &entry.content_hash))
                .and_then(|path| png_dimensions(std::fs::File::open(path).ok()?))
        } else {
            None
        };
        Self {
            entry,
            image_dimensions,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ImageDimensions {
    width: u32,
    height: u32,
}

fn png_dimensions(mut png: impl Read) -> Option<ImageDimensions> {
    // PNG stores both dimensions in the first chunk. No pixel decode is needed.
    const IHDR_PREFIX: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";
    let mut header = [0; 33];
    png.read_exact(&mut header).ok()?;
    if !header.starts_with(IHDR_PREFIX) {
        return None;
    }
    let width = u32::from_be_bytes(header[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(header[20..24].try_into().ok()?);
    let valid = 1..=i32::MAX as u32;
    (valid.contains(&width) && valid.contains(&height)).then_some(ImageDimensions { width, height })
}

fn clipboard_image_cache_dir(handle: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    handle
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("clipboard_images"))
}

fn safe_image_cache_path(
    dir: &std::path::Path,
    content_hash: &str,
) -> Option<std::path::PathBuf> {
    if content_hash.is_empty()
        || !content_hash
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return None;
    }
    Some(dir.join(format!("{content_hash}.png")))
}

fn cache_clipboard_image(dir: &std::path::Path, content_hash: &str, png: &[u8]) {
    if png.is_empty() || png.len() > flickdash_platform::clipboard::MAX_CLIPBOARD_IMAGE_BYTES {
        return;
    }
    let Some(path) = safe_image_cache_path(dir, content_hash) else {
        return;
    };
    if path.exists() {
        return;
    }
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(path, png);
    }
}

fn remove_cached_clipboard_image(handle: &tauri::AppHandle, content_hash: &str) {
    let Some(dir) = clipboard_image_cache_dir(handle) else {
        return;
    };
    let Some(path) = safe_image_cache_path(&dir, content_hash) else {
        return;
    };
    if path.is_file() {
        let _ = std::fs::remove_file(path);
    }
}

fn read_cached_clipboard_image(
    dir: &std::path::Path,
    content_hash: &str,
) -> Option<Vec<u8>> {
    let path = safe_image_cache_path(dir, content_hash)?;
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > flickdash_platform::clipboard::MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    Some(bytes)
}

#[tauri::command]
pub async fn clip_image_preview(
    app: tauri::AppHandle,
    id: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let limits = flickdash_core::clipboard::ClipboardLimits::default();
        let entries = db(&state)?
            .clipboard_history(limits.max_items)
            .map_err(|_| "error.read_failed")?;
        let Some(entry) = entries
            .into_iter()
            .find(|e| e.id == id && e.kind == flickdash_core::clipboard::ClipboardKind::Image)
        else {
            return Ok(None);
        };
        Ok(clipboard_image_cache_dir(&app)
            .and_then(|dir| clipboard_preview_data_url(&dir, &entry.content_hash)))
    })
    .await
    .map_err(|_| "error.read_failed".to_string())?
}

fn clipboard_preview_data_url(dir: &std::path::Path, content_hash: &str) -> Option<String> {
    let bytes = read_cached_clipboard_image(dir, content_hash)?;
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{encoded}"))
}

#[tauri::command]
pub fn clip_restore_and_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    if state.simulated_clipboard {
        return Err("error.clipboard.memory_only".into());
    }
    let limits = flickdash_core::clipboard::ClipboardLimits::default();
    let now = now_seconds();
    let entries = db(&state)?
        .clipboard_history(limits.max_items)
        .map_err(|_| "error.read_failed")?;
    let entry = entries
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("error.record.not_found")?;
    if entry.kind == flickdash_core::clipboard::ClipboardKind::Image {
        let bytes = clipboard_image_cache_dir(&app)
            .and_then(|dir| read_cached_clipboard_image(&dir, &entry.content_hash))
            .ok_or("error.record.not_found")?;
        let backend = flickdash_platform::clipboard::SystemClipboardBackend::new(true);
        backend
            .write_image_png(&bytes)
            .map_err(|_| "error.clipboard.unavailable")?;
    } else if let Some(text) = entry.text {
        crate::commands::write_clipboard(&app, &state, text)
            .map_err(|_| "error.clipboard.unavailable")?;
    } else {
        return Err("error.record.not_found".into());
    }
    let _ = db(&state)?.touch_clipboard(&id, now);
    crate::hide_window(&app, true, true);
    std::thread::spawn(|| {
        #[cfg(target_os = "macos")]
        let settle = std::time::Duration::from_millis(20);
        #[cfg(not(target_os = "macos"))]
        let settle = std::time::Duration::from_millis(80);
        std::thread::sleep(settle);
        if let Err(error) = flickdash_platform::paste::paste_into_frontmost_app() {
            eprintln!("flickdash: paste failed: {error}");
        }
    });
    Ok(())
}

/// Writes text to the clipboard and, when the previous application had an
/// editable input focused before the panel opened, hides the panel and pastes
/// the text straight into it. Returns `true` when pasted and `false` when only
/// copied to the clipboard.
#[tauri::command]
pub fn clip_write_and_paste_if_focused(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<bool, String> {
    crate::commands::write_clipboard(&app, &state, text)
        .map_err(|_| "error.clipboard.unavailable".to_string())?;
    let should_paste = !state.simulated_clipboard
        && state
            .previous_input_focused
            .load(std::sync::atomic::Ordering::Relaxed);
    if !should_paste {
        return Ok(false);
    }
    crate::hide_window(&app, true, true);
    std::thread::spawn(|| {
        #[cfg(target_os = "macos")]
        let settle = std::time::Duration::from_millis(20);
        #[cfg(not(target_os = "macos"))]
        let settle = std::time::Duration::from_millis(80);
        std::thread::sleep(settle);
        if let Err(error) = flickdash_platform::paste::paste_into_frontmost_app() {
            eprintln!("flickdash: calculator paste failed: {error}");
        }
    });
    Ok(true)
}

/// Writes text to the clipboard, hides the panel, and pastes it straight into
/// the frontmost application. Used by Emoji & Symbols when primary action is paste.
#[tauri::command]
pub fn clip_write_and_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
    if text.len() > 1_048_576 {
        return Err("error.clipboard.content_too_long".into());
    }
    crate::commands::write_clipboard(&app, &state, text)
        .map_err(|_| "error.clipboard.unavailable".to_string())?;
    if state.simulated_clipboard {
        return Ok(());
    }
    crate::hide_window(&app, true, true);
    std::thread::spawn(|| {
        #[cfg(target_os = "macos")]
        let settle = std::time::Duration::from_millis(20);
        #[cfg(not(target_os = "macos"))]
        let settle = std::time::Duration::from_millis(80);
        std::thread::sleep(settle);
        if let Err(error) = flickdash_platform::paste::paste_into_frontmost_app() {
            eprintln!("flickdash: emoji paste failed: {error}");
        }
    });
    Ok(())
}

/// Starts a lightweight background loop that polls the system clipboard via
/// `NSPasteboard::changeCount` and stores new text entries in SQLite.
pub fn start_clipboard_watcher(handle: tauri::AppHandle) {
    use tauri::Manager;
    use flickdash_platform::clipboard::{ClipboardBackend, ClipboardPayload};
    std::thread::spawn(move || {
        let backend = flickdash_platform::clipboard::SystemClipboardBackend::new(true);
        let limits = flickdash_core::clipboard::ClipboardLimits::default();
        let mut last_change_count = backend.change_count().ok();
        let mut last_hash: Option<String> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let Ok(current) = backend.change_count() else {
                continue;
            };
            if last_change_count == Some(current) {
                continue;
            }
            last_change_count = Some(current);
            let state = handle.state::<AppState>();
            if state.quitting.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let now = now_seconds();
            // The application in front when the change is noticed is the one
            // the user copied from, so the panel can name it.
            let source = frontmost_source();
            let entry = match backend.read_payload() {
                Ok(Some(ClipboardPayload::Files(paths))) => {
                    let joined = paths.join("\n");
                    if !joined.is_empty() && joined.len() <= limits.max_bytes {
                        Some(ClipboardEntry::text(joined, now).with_source(source.clone()))
                    } else {
                        None
                    }
                }
                Ok(Some(ClipboardPayload::Image { png, byte_size })) => {
                    if !png.is_empty() {
                        let item =
                            ClipboardEntry::image(byte_size, &png, now).with_source(source.clone());
                        if let Some(dir) = clipboard_image_cache_dir(&handle) {
                            cache_clipboard_image(&dir, &item.content_hash, &png);
                        }
                        Some(item)
                    } else {
                        None
                    }
                }
                Ok(Some(ClipboardPayload::Text(text))) => {
                    if !text.is_empty() && text.len() <= limits.max_bytes {
                        Some(ClipboardEntry::text(text, now).with_source(source.clone()))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(entry) = entry else {
                continue;
            };
            if last_hash.as_deref() == Some(entry.content_hash.as_str()) {
                continue;
            }
            last_hash = Some(entry.content_hash.clone());
            if let Ok(store) = state.store.lock() {
                let _ = store.push_clipboard(entry, &limits, now);
            };
        }
    });
}

fn db(state: &AppState) -> Result<MutexGuard<'_, Store>, String> {
    state.store.lock().map_err(|_| "error.database.unavailable".into())
}

/// The application that is in front right now, as a history source.
///
/// A platform that cannot report the foreground application returns `None`,
/// so an entry simply has no source to show.
fn frontmost_source() -> Option<flickdash_core::clipboard::SourceApp> {
    let backend = flickdash_platform::clipboard::SystemClipboardBackend::new(true);
    // The application that wrote the clipboard item is the exact answer; the
    // foreground application is the fallback for a platform that cannot
    // report the owner.
    let owner = backend.owner_app().or_else(|| backend.frontmost_app())?;
    let mut source = flickdash_core::clipboard::SourceApp::new(owner.process_name);
    source.bundle_id = owner.bundle_id;
    Some(source)
}

#[tauri::command]
pub fn snippet_list(state: State<'_, AppState>) -> Result<Vec<Snippet>, String> {
    db(&state)?.snippets().map_err(|_| "error.read_failed".into())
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
    match store.save_snippet(&snippet).map_err(|_| "error.save_failed")? {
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
    let library = db(&state)?.snippet_library().map_err(|_| "error.read_failed")?;
    let snippet = library.by_keyword(&keyword).ok_or("error.snippet.keyword_not_found")?;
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
    if query.trim().is_empty() {
        let entries = match recent_filter {
            Some(filter) => index.recent_matching(limit, |entry| filter.matches(entry)),
            None => index.recent(limit),
        };
        return entries
            .into_iter()
            .cloned()
            .map(FileRow::from_entry)
            .collect();
    }
    index
        .search(query, sensitivity, limit)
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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RecentFileFilter {
    Directories,
    Extensions { extensions: Vec<String> },
    Other { excluded: Vec<String> },
}

impl RecentFileFilter {
    fn matches(&self, entry: &files::FileEntry) -> bool {
        let (listed_extensions, exclude) = match self {
            Self::Directories => return entry.is_dir,
            Self::Extensions { extensions } => (extensions, false),
            Self::Other { excluded } => (excluded, true),
        };
        let extension = std::path::Path::new(&entry.name)
            .extension()
            .and_then(|part| part.to_str())
            .unwrap_or_default();
        let listed = listed_extensions
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate));
        !entry.is_dir && listed != exclude
    }
}

/// The row budget of a file search. The home preview keeps its short sample;
/// the file page and the expanded home listing show every row in the index.
fn file_search_limit(home: Option<&HomeFiles>) -> usize {
    match home {
        Some(HomeFiles::Preview) => 8,
        Some(HomeFiles::All) | None => usize::MAX,
    }
}

#[tauri::command]
pub async fn file_search(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    query: String,
    home: Option<HomeFiles>,
    recent_filter: Option<RecentFileFilter>,
) -> Result<Vec<FileRow>, String> {
    let sensitivity = *state.sensitivity.read().map_err(|_| "error.search.unavailable")?;
    let limit = file_search_limit(home.as_ref());
    if home.is_some() && query.trim().is_empty() {
        return Ok(Vec::new());
    }
    if let Some(direct) = files::resolve_direct_path(&query, limit) {
        return Ok(direct.into_iter().map(FileRow::from_entry).collect());
    }
    let rows = |index: &FileIndex| {
        limited_rows(index, &query, sensitivity, limit.min(index.len()), recent_filter.as_ref())
    };
    let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
    if let Ok(indexed) = tools.incremental_files.lock() {
        if !indexed.is_empty() {
            return Ok(rows(&indexed));
        }
    }
    Ok(rows(&tools.files))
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

#[tauri::command]
pub fn clip_privacy_get(tools: State<'_, Tools>) -> Result<ClipboardPrivacySnapshot, String> {
    let privacy = tools.privacy.lock().map_err(|_| "error.privacy.policy_unavailable")?;
    Ok(ClipboardPrivacySnapshot::from_privacy(&privacy))
}

#[tauri::command]
pub fn clip_privacy_set(
    tools: State<'_, Tools>,
    policy: ClipboardPolicy,
) -> Result<ClipboardPrivacySnapshot, String> {
    let mut privacy = tools.privacy.lock().map_err(|_| "error.privacy.policy_unavailable")?;
    Ok(update_privacy_policy(&mut privacy, policy))
}

#[tauri::command]
pub fn clip_privacy_pause(
    tools: State<'_, Tools>,
    paused: bool,
) -> Result<ClipboardPrivacySnapshot, String> {
    let mut privacy = tools.privacy.lock().map_err(|_| "error.privacy.policy_unavailable")?;
    if paused {
        privacy.pause();
    } else {
        privacy.resume();
    }
    Ok(ClipboardPrivacySnapshot::from_privacy(&privacy))
}

#[tauri::command]
pub fn clip_admit_simulated(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    source: SourceApp,
) -> Result<AdmitOutcome, String> {
    let privacy = tools.privacy.lock().map_err(|_| "error.privacy.policy_unavailable")?;
    let mut history = tools.history.lock().map_err(|_| "error.history.unavailable")?;
    let mirror = state
        .clipboard_mirror
        .lock()
        .map_err(|_| "error.clipboard.unavailable")?;
    admit_simulated(
        state.simulated_clipboard,
        &privacy,
        &mut history,
        &mirror,
        &source,
        now_seconds(),
    )
}

#[tauri::command]
pub fn clip_apply_retention(tools: State<'_, Tools>) -> Result<usize, String> {
    let privacy = tools.privacy.lock().map_err(|_| "error.privacy.policy_unavailable")?;
    let mut history = tools.history.lock().map_err(|_| "error.history.unavailable")?;
    Ok(apply_retention_now(&privacy, &mut history, now_seconds()))
}

#[tauri::command]
pub async fn file_roots_add_canonical(
    app: tauri::AppHandle,
    root: String,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || add_authorized_root(&app, root))
        .await
        .map_err(|_| "error.listing.allowlist_unavailable".to_string())?
}

fn add_authorized_root(app: &tauri::AppHandle, root: String) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let state = app.state::<AppState>();
    let tools = app.state::<Tools>();
    if root.trim().is_empty() {
        return Err("error.listing.empty_dirs".into());
    }
    if files::has_parent_traversal(std::path::Path::new(&root)) {
        return Err("error.listing.parent_traversal".into());
    }
    let mut roots = tools
        .authorized_roots
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let folder = std::path::Path::new(&root);
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("error.listing.invalid_format".into());
    }
    roots.add_root(root).map_err(|_| "files.error.permissionDenied")?;
    let rules = tools
        .ignore_rules
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
    persist_file_index(&state, &rebuilt);
    if let Ok(mut indexed) = tools.incremental_files.lock() {
        *indexed = rebuilt;
        tools.file_index_revision.fetch_add(1, Ordering::Release);
    }
    tools.restart_watcher(&roots);
    let list: Vec<String> = roots
        .roots()
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    persist_roots(&state, &list);
    Ok(list)
}

/// The directories the user authorized.
#[tauri::command]
pub fn file_roots_list(tools: State<'_, Tools>) -> Result<Vec<String>, String> {
    let roots = tools
        .authorized_roots
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    Ok(roots
        .roots()
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect())
}

/// Withdraws the authorization of one directory.
#[tauri::command]
pub async fn file_roots_remove(
    app: tauri::AppHandle,
    root: String,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || remove_authorized_root(&app, root))
        .await
        .map_err(|_| "error.listing.allowlist_unavailable".to_string())?
}

fn remove_authorized_root(app: &tauri::AppHandle, root: String) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let state = app.state::<AppState>();
    let tools = app.state::<Tools>();
    let mut roots = tools
        .authorized_roots
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let wanted = files::normalize(std::path::PathBuf::from(&root));
    let kept: Vec<std::path::PathBuf> = roots
        .roots()
        .iter()
        .filter(|path| **path != wanted)
        .cloned()
        .collect();
    let mut next = AuthorizedRoots::new();
    for path in kept {
        next.add_canonical_root(path);
    }
    *roots = next;
    let rules = tools
        .ignore_rules
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
    persist_file_index(&state, &rebuilt);
    if let Ok(mut indexed) = tools.incremental_files.lock() {
        *indexed = rebuilt;
        tools.file_index_revision.fetch_add(1, Ordering::Release);
    }
    tools.restart_watcher(&roots);
    let list: Vec<String> = roots
        .roots()
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    persist_roots(&state, &list);
    Ok(list)
}

/// Opens a native folder picker dialog for authorizing a search root.
#[tauri::command]
pub fn file_roots_pick(app: tauri::AppHandle) -> Option<String> {
    let _dialog_guard = crate::state::NativeDialogGuard::acquire(&app);
    rfd::FileDialog::new()
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

fn ensure_authorized_file(tools: &Tools, path: &str) -> Result<std::path::PathBuf, String> {
    let candidate = std::path::PathBuf::from(path);
    if path.trim().is_empty() || !candidate.is_absolute() || files::has_parent_traversal(&candidate) {
        return Err("error.target.not_absolute".into());
    }
    let roots = tools
        .authorized_roots
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    if roots.is_empty() {
        return Err("files.error.permissionDenied".into());
    }
    roots
        .validate(&candidate)
        .map_err(|_| "files.error.permissionDenied".into())
}

#[tauri::command]
pub fn file_open(tools: State<'_, Tools>, path: String) -> Result<(), String> {
    let target = ensure_authorized_file(&tools, &path)?;
    tauri_plugin_opener::open_path(target, None::<&str>)
        .map_err(|err| format!("error.target.open_failed: {err}"))
}

#[tauri::command]
pub fn file_reveal(tools: State<'_, Tools>, path: String) -> Result<(), String> {
    let target = ensure_authorized_file(&tools, &path)?;
    tauri_plugin_opener::reveal_item_in_dir(target)
        .map_err(|err| format!("error.target.open_failed: {err}"))
}

const MAX_IMAGE_PREVIEW_BYTES: u64 = 8 * 1024 * 1024;

fn image_mime_for_path(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

/// Returns a bounded base64 data URL for previewing an image file.
#[tauri::command]
pub async fn file_preview_image(path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = std::path::PathBuf::from(&path);
        if path.trim().is_empty() || !target.is_absolute() || files::has_parent_traversal(&target) {
            return Err("error.target.not_absolute".into());
        }
        let Some(mime) = image_mime_for_path(&target) else {
            return Ok(None);
        };
        let Ok(meta) = std::fs::metadata(&target) else {
            return Ok(None);
        };
        if !meta.is_file() || meta.len() > MAX_IMAGE_PREVIEW_BYTES {
            return Ok(None);
        }
        let Ok(bytes) = std::fs::read(&target) else {
            return Ok(None);
        };
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(Some(format!("data:{mime};base64,{encoded}")))
    })
    .await
    .map_err(|_| "error.read_failed".to_string())?
}

const MAX_TEXT_PREVIEW_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileTextPreview {
    pub content: String,
    pub truncated: bool,
}

/// Returns a bounded UTF-8 text preview for a plain text or source file.
/// Binary files (containing NUL bytes) return `Ok(None)`.
#[tauri::command]
pub fn file_preview_text(path: String) -> Result<Option<FileTextPreview>, String> {
    let target = std::path::PathBuf::from(&path);
    if path.trim().is_empty() || !target.is_absolute() || files::has_parent_traversal(&target) {
        return Err("error.target.not_absolute".into());
    }
    let Ok(meta) = std::fs::metadata(&target) else {
        return Ok(None);
    };
    if !meta.is_file() {
        return Ok(None);
    }
    let Ok(file) = std::fs::File::open(&target) else {
        return Ok(None);
    };
    use std::io::Read;
    let mut buf = Vec::with_capacity(MAX_TEXT_PREVIEW_BYTES.min(meta.len() as usize) + 1);
    if file
        .take((MAX_TEXT_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .is_err()
    {
        return Ok(None);
    }
    if buf.iter().take(8192).any(|byte| *byte == 0) {
        return Ok(None);
    }
    let truncated = buf.len() > MAX_TEXT_PREVIEW_BYTES;
    if truncated {
        buf.truncate(MAX_TEXT_PREVIEW_BYTES);
    }
    let content = String::from_utf8_lossy(&buf).into_owned();
    Ok(Some(FileTextPreview { content, truncated }))
}

const MAX_DOCUMENT_PREVIEW_BYTES: u64 = 48 * 1024 * 1024;
const MAX_DOCUMENT_PREVIEW_CHARS: usize = 40_000;

/// Extracts the readable text of a zipped document (docx, xlsx, pptx, epub)
/// for the inline preview. Unsupported or malformed packages return `None`.
fn file_preview_document_blocking(path: String) -> Result<Option<FileTextPreview>, String> {
    let target = std::path::PathBuf::from(&path);
    if path.trim().is_empty() || !target.is_absolute() || files::has_parent_traversal(&target) {
        return Err("error.target.not_absolute".into());
    }
    let extension = target
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(extension.as_str(), "docx" | "xlsx" | "pptx" | "epub") {
        return Ok(None);
    }
    let Ok(metadata) = std::fs::metadata(&target) else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_DOCUMENT_PREVIEW_BYTES {
        return Ok(None);
    }
    let Ok(bytes) = std::fs::read(&target) else {
        return Ok(None);
    };
    Ok(
        flickdash_core::document_preview::preview_document_text(
            &bytes,
            &extension,
            MAX_DOCUMENT_PREVIEW_CHARS,
        )
        .map(|preview| FileTextPreview {
            content: preview.content,
            truncated: preview.truncated,
        }),
    )
}

/// Async wrapper so reading and unpacking a document never blocks the panel.
#[tauri::command]
pub async fn file_preview_document(path: String) -> Result<Option<FileTextPreview>, String> {
    tauri::async_runtime::spawn_blocking(move || file_preview_document_blocking(path))
        .await
        .map_err(|_| "error.read_failed".to_string())?
}

#[tauri::command]
pub fn file_apply_changes_simulated(
    tools: State<'_, Tools>,
    changes: Vec<FileChange>,
) -> Result<usize, String> {
    let roots = tools
        .authorized_roots
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let rules = tools.ignore_rules.lock().map_err(|_| "error.privacy.rules_unavailable")?;
    let mut index = tools
        .incremental_files
        .lock()
        .map_err(|_| "error.files.index_unavailable")?;
    *index = merge_authorized_changes(&roots, &rules, &index, &changes);
    tools.file_index_revision.fetch_add(1, Ordering::Release);
    Ok(index.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::clipboard::{default_sensitive_rules, CaptureDecision, RetentionPolicy};
    use flickdash_core::files::FileEntry;
    use std::path::PathBuf;

    #[test]
    fn clipboard_reads_png_dimensions_from_the_header() {
        let mut header = [0; 33];
        header[..16].copy_from_slice(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR");
        header[16..20].copy_from_slice(&1632_u32.to_be_bytes());
        header[20..24].copy_from_slice(&1802_u32.to_be_bytes());
        assert_eq!(
            png_dimensions(header.as_slice()),
            Some(ImageDimensions {
                width: 1632,
                height: 1802,
            })
        );
        assert_eq!(png_dimensions(&header[..24]), None);
        header[20..24].fill(0);
        assert_eq!(png_dimensions(header.as_slice()), None);
        header[20..24].copy_from_slice(&1802_u32.to_be_bytes());
        header[12..16].copy_from_slice(b"IDAT");
        assert_eq!(png_dimensions(header.as_slice()), None);
    }

    #[test]
    fn stored_clipboard_image_keeps_its_identity_and_preview() {
        use base64::Engine;
        const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aNMcAAAAASUVORK5CYII=";
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let fixture = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir_in(root)
            .unwrap();
        let dir = fixture.path().join("clipboard_images");
        let png = base64::engine::general_purpose::STANDARD.decode(PNG).unwrap();
        let image = ClipboardEntry::image(png.len(), &png, 11);
        cache_clipboard_image(&dir, &image.content_hash, &png);
        let store = Store::open_in_memory().unwrap();
        let limits = flickdash_core::clipboard::ClipboardLimits::default();
        store.push_clipboard(image.clone(), &limits, 11).unwrap();
        let entry = store.clipboard_history(limits.max_items).unwrap().remove(0);
        let hash = entry.content_hash.clone();
        let row = serde_json::to_value(ClipHistoryRow::new(entry, Some(&dir))).unwrap();
        assert_eq!(row["id"], image.id);
        assert_eq!(row["kind"], "image");
        assert!(row["text"].is_null());
        assert_eq!(row["image_dimensions"], serde_json::json!({"width": 1, "height": 1}));
        assert_eq!(
            clipboard_preview_data_url(&dir, &hash),
            Some(format!("data:image/png;base64,{PNG}"))
        );
    }

    #[test]
    fn clip_is_opt_in_and_pins_survive_clear() {
        let mut history = ClipboardHistory::default();
        let mut mirror = String::from("sample");
        assert!(update_history(false, &mut history, &mut mirror, ClipAction::Capture).is_err());
        assert!(history.is_empty());
        let mut execute = |action| update_history(true, &mut history, &mut mirror, action).unwrap();
        let id = execute(ClipAction::Capture)[0].id.clone();
        execute(ClipAction::Pin { id, pinned: true });
        assert_eq!(execute(ClipAction::Clear).len(), 1);
    }
    #[test]
    fn only_supplied_children_are_visible() {
        assert!(injected("{}").unwrap().is_empty());
        let index = injected(
            r#"{"demo":[{"name":"report","is_dir":false},{"name":"../escape","is_dir":false}]}"#,
        )
        .unwrap();
        assert_eq!(index.len(), 1);
        assert_eq!(index.entries()[0].name, "report");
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
        assert_eq!(limited_rows(&index, query, Sensitivity::Medium, 8, None).len(), 8);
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
        assert_eq!(merged.entries()[0].name, "notes.md");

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
        let result = ensure_authorized_file(&tools, "/tmp/some-file.txt");
        assert_eq!(result.unwrap_err(), "files.error.permissionDenied");
    }

    #[test]
    fn file_preview_text_reads_truncates_and_rejects_binary_or_traversal() {
        assert_eq!(
            file_preview_text("/tmp/../etc/passwd".into()).unwrap_err(),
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
        let preview = file_preview_text(text_path.to_string_lossy().into_owned())
            .unwrap()
            .unwrap();
        assert_eq!(preview.content, "hello flickdash");
        assert!(!preview.truncated);

        let big_path = base.join("big.log");
        let big_content = "a".repeat(MAX_TEXT_PREVIEW_BYTES + 128);
        std::fs::write(&big_path, big_content).unwrap();
        let big_preview = file_preview_text(big_path.to_string_lossy().into_owned())
            .unwrap()
            .unwrap();
        assert_eq!(big_preview.content.len(), MAX_TEXT_PREVIEW_BYTES);
        assert!(big_preview.truncated);

        let bin_path = base.join("data.bin");
        std::fs::write(&bin_path, [0x61u8, 0x00u8, 0x62u8]).unwrap();
        assert!(file_preview_text(bin_path.to_string_lossy().into_owned())
            .unwrap()
            .is_none());

        let _ = std::fs::remove_file(&text_path);
        let _ = std::fs::remove_file(&big_path);
        let _ = std::fs::remove_file(&bin_path);
        let _ = std::fs::remove_dir(&base);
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
        assert!(file_preview_document_blocking(plain.to_string_lossy().into_owned())
            .unwrap()
            .is_none());
        let broken = base.join("broken.docx");
        std::fs::write(&broken, b"not a zip").unwrap();
        assert!(file_preview_document_blocking(broken.to_string_lossy().into_owned())
            .unwrap()
            .is_none());
        let missing = base.join("missing.docx");
        assert!(file_preview_document_blocking(missing.to_string_lossy().into_owned())
            .unwrap()
            .is_none());
        let _ = std::fs::remove_file(&plain);
        let _ = std::fs::remove_file(&broken);
        let _ = std::fs::remove_dir(&base);
    }
}
