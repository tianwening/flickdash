use crate::state::{now_seconds, AppState};
use flickdash_core::{
    clipboard::{
        AdmitOutcome, ClipboardEntry, ClipboardHistory, ClipboardPolicy, ClipboardPrivacy,
        PushOutcome, SourceApp,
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
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use tauri::State;

pub const AUTHORIZED_ROOTS_KEY: &str = "file.authorized_roots";

#[derive(Default)]
pub struct Tools {
    history: Mutex<ClipboardHistory>,
    privacy: Mutex<ClipboardPrivacy>,
    files: FileIndex,
    authorized_roots: Mutex<AuthorizedRoots>,
    ignore_rules: Mutex<IgnoreRules>,
    incremental_files: Mutex<FileIndex>,
    root_mtimes: Mutex<std::collections::BTreeMap<std::path::PathBuf, std::time::SystemTime>>,
    preview: bool,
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
    /// The injected listing, so a caller outside this module can search it.
    pub fn files(&self) -> &FileIndex {
        &self.files
    }

    /// Loads persisted authorized roots from SQLite and indexes them.
    pub fn load_persisted_roots(&self, store: &Store) {
        let raw = match store.get_setting(AUTHORIZED_ROOTS_KEY) {
            Ok(Some(value)) => value,
            _ => return,
        };
        let paths: Vec<String> = match serde_json::from_str(&raw) {
            Ok(list) => list,
            Err(_) => return,
        };
        let mut roots = match self.authorized_roots.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        for path in paths {
            if !path.trim().is_empty() && !files::has_parent_traversal(std::path::Path::new(&path)) {
                roots.add_canonical_root(path);
            }
        }
        let mtimes = snapshot_root_mtimes(&roots);
        let rules = match self.ignore_rules.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
        if let Ok(mut indexed) = self.incremental_files.lock() {
            *indexed = rebuilt;
        }
        if let Ok(mut saved) = self.root_mtimes.lock() {
            *saved = mtimes;
        }
    }

    /// Rescans authorized directories when any root mtime changed.
    pub fn refresh_if_changed(&self) -> bool {
        let roots = match self.authorized_roots.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        if roots.is_empty() {
            return false;
        }
        let current = snapshot_root_mtimes(&roots);
        let changed = self
            .root_mtimes
            .lock()
            .map(|prev| *prev != current)
            .unwrap_or(false);
        if !changed {
            return false;
        }
        let rules = match self.ignore_rules.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
        if let Ok(mut indexed) = self.incremental_files.lock() {
            *indexed = rebuilt;
        }
        if let Ok(mut saved) = self.root_mtimes.lock() {
            *saved = current;
        }
        true
    }

    pub fn from_env() -> Self {
        Self {
            files: std::env::var("FLICKDASH_FILE_LISTINGS")
                .ok()
                .and_then(|raw| injected(&raw).ok())
                .unwrap_or_default(),
            preview: std::env::var("FLICKDASH_WINDOW_LAYOUT").as_deref() == Ok("preview"),
            ..Self::default()
        }
    }
}

fn snapshot_root_mtimes(
    roots: &AuthorizedRoots,
) -> std::collections::BTreeMap<std::path::PathBuf, std::time::SystemTime> {
    let mut map = std::collections::BTreeMap::new();
    for root in roots.roots() {
        if let Ok(meta) = std::fs::metadata(root) {
            if let Ok(modified) = meta.modified() {
                map.insert(root.clone(), modified);
            }
        }
    }
    map
}

fn persist_roots(state: &AppState, list: &[String]) {
    if let Ok(json) = serde_json::to_string(list) {
        if let Ok(store) = state.store.lock() {
            let _ = store.set_setting(AUTHORIZED_ROOTS_KEY, &json);
        }
    }
}

#[derive(Serialize)]
pub struct Status {
    memory: bool,
    files: usize,
    /// The stable ids of the window layout commands.
    layouts: Vec<&'static str>,
}

impl Status {
    /// How many files the injected listing holds.
    pub fn files(&self) -> usize {
        self.files
    }
}

#[tauri::command]
pub fn tools_status(state: State<'_, AppState>, tools: State<'_, Tools>) -> Status {
    let _ = state;
    Status {
        memory: true,
        files: tools.files.len(),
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
) -> Result<Vec<ClipboardEntry>, String> {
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
        return db(&state)?
            .clipboard_history(limits.max_items)
            .map_err(|_| "error.read_failed".into());
    }
    let mut history = tools.history.lock().map_err(|_| "error.history.unavailable")?;
    let mut mirror = state
        .clipboard_mirror
        .lock()
        .map_err(|_| "error.clipboard.unavailable")?;
    update_history(state.simulated_clipboard, &mut history, &mut mirror, action)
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

fn cache_clipboard_image(handle: &tauri::AppHandle, content_hash: &str, png: &[u8]) {
    if png.is_empty() || png.len() > flickdash_platform::clipboard::MAX_CLIPBOARD_IMAGE_BYTES {
        return;
    }
    let Some(dir) = clipboard_image_cache_dir(handle) else {
        return;
    };
    let Some(path) = safe_image_cache_path(&dir, content_hash) else {
        return;
    };
    if path.exists() {
        return;
    }
    if std::fs::create_dir_all(&dir).is_ok() {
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
    handle: &tauri::AppHandle,
    content_hash: &str,
) -> Option<Vec<u8>> {
    let dir = clipboard_image_cache_dir(handle)?;
    let path = safe_image_cache_path(&dir, content_hash)?;
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > flickdash_platform::clipboard::MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    Some(bytes)
}

#[tauri::command]
pub fn clip_image_preview(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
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
    let Some(bytes) = read_cached_clipboard_image(&app, &entry.content_hash) else {
        return Ok(None);
    };
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(Some(format!("data:image/png;base64,{encoded}")))
}

#[tauri::command]
pub fn clip_restore_and_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    use tauri::Manager;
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
        let bytes = read_cached_clipboard_image(&app, &entry.content_hash)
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
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    let _ = flickdash_platform::paste::paste_into_frontmost_app();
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
                        cache_clipboard_image(&handle, &item.content_hash, &png);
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
/// second rule, and the two would disagree about what a search is.
pub fn search_rows(index: &FileIndex, query: &str, sensitivity: Sensitivity) -> Vec<FileRow> {
    index
        .search(query, sensitivity, 50)
        .into_iter()
        .map(|hit| FileRow::from_entry(hit.entry))
        .collect()
}

#[tauri::command]
pub fn file_search(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    query: String,
) -> Result<Vec<FileRow>, String> {
    let sensitivity = *state.sensitivity.read().map_err(|_| "error.search.unavailable")?;
    let _ = tools.refresh_if_changed();
    if let Ok(indexed) = tools.incremental_files.lock() {
        if !indexed.is_empty() {
            return Ok(search_rows(&indexed, &query, sensitivity));
        }
    }
    Ok(search_rows(&tools.files, &query, sensitivity))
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
pub fn file_roots_add_canonical(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    root: String,
) -> Result<Vec<String>, String> {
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
    roots.add_canonical_root(root);
    let mtimes = snapshot_root_mtimes(&roots);
    let rules = tools
        .ignore_rules
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
    if let Ok(mut indexed) = tools.incremental_files.lock() {
        *indexed = rebuilt;
    }
    if let Ok(mut saved) = tools.root_mtimes.lock() {
        *saved = mtimes;
    }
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
pub fn file_roots_remove(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    root: String,
) -> Result<Vec<String>, String> {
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
    let mtimes = snapshot_root_mtimes(&roots);
    let rules = tools
        .ignore_rules
        .lock()
        .map_err(|_| "error.listing.allowlist_unavailable")?;
    let rebuilt = files::scan_authorized_dirs(&roots, &rules, &ScanOptions::default());
    if let Ok(mut indexed) = tools.incremental_files.lock() {
        *indexed = rebuilt;
    }
    if let Ok(mut saved) = tools.root_mtimes.lock() {
        *saved = mtimes;
    }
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
pub fn file_roots_pick() -> Option<String> {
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
    if !roots.is_empty() {
        return roots
            .validate(&candidate)
            .map_err(|_| "files.error.permissionDenied".into());
    }
    Ok(candidate)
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
    Ok(index.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::clipboard::{default_sensitive_rules, CaptureDecision, RetentionPolicy};
    use flickdash_core::files::FileEntry;
    use std::path::PathBuf;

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
}
