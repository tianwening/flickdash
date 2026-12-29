use crate::state::{now_seconds, AppState};
use flickdash_core::clipboard::{CaptureDecision, ClipboardLimits};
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
use flickdash_platform::clipboard::{ClipboardBackend, ClipboardPayload};
use flickdash_platform::fs_watch::{FsWatcher, DEFAULT_WATCH_INTERVAL};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use tauri::{Manager, State};
pub const PRIVACY_KEY: &str = "clipboard.policy.v1";

pub const AUTHORIZED_ROOTS_KEY: &str = "file.authorized_roots";
const FILE_INDEX_VERSION_KEY: &str = "file.index_version";
const FILE_INDEX_VERSION: &str = "3";

pub struct Tools {
    history: Mutex<ClipboardHistory>,
    privacy: Mutex<ClipboardPrivacy>,
    privacy_epoch: AtomicU64,
    capture_baseline: AtomicU64,
    files: FileIndex,
    authorized_roots: Mutex<AuthorizedRoots>,
    file_commit: Arc<Mutex<()>>,
    roots_epoch: Arc<AtomicU64>,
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
            privacy_epoch: AtomicU64::new(0),
            capture_baseline: AtomicU64::new(u64::MAX),
            files: FileIndex::default(),
            authorized_roots: Mutex::new(AuthorizedRoots::default()),
            file_commit: Default::default(),
            roots_epoch: Default::default(),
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

/// Returns an empty [`FileIndex`] without touching disk when `roots` is empty.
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

    pub(crate) fn is_file_index_refreshing(&self) -> bool {
        self.rescanning.load(Ordering::Acquire)
    }

    pub(crate) fn screenshot_index_candidates(
        &self,
    ) -> Result<(u64, Vec<files::FileEntry>), String> {
        let index = self
            .incremental_files
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        Ok((
            self.file_index_revision(),
            index
                .entries()
                .iter()
                .filter(|entry| {
                    !entry.is_dir && crate::screenshot_search::is_supported_image(&entry.path)
                })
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
            let cached = if current {
                store.load_file_index().ok().filter(|entries| {
                    !entries.is_empty()
                        && entries
                            .iter()
                            .all(|e| roots.validate_lexical(&e.path).is_ok())
                })
            } else {
                None
            };
            let warm = cached.is_some();
            let index = cached.map(FileIndex::new).unwrap_or_else(|| {
                scan_real_if_authorized(&roots, &rules, &ScanOptions::default())
            });
            let result = publish_scan(&tools.file_commit, &tools.roots_epoch, epoch, || {
                if warm {
                    *tools
                        .incremental_files
                        .lock()
                        .map_err(|_| "error.files.index_unavailable")? = index;
                    tools.file_index_revision.fetch_add(1, Ordering::Release);
                    tools.restart_watcher(&roots);
                } else {
                    tools.publish_roots(&store, roots, index)?;
                }
                Ok(())
            });
            if result.is_err() {
                use tauri::Emitter;
                let _ = app.emit(
                    "launcher://notice",
                    crate::Notice {
                        code: "error.files.index_unavailable".into(),
                        detail: String::new(),
                    },
                );
            }
        });
    }

    // Called with file_commit held, never with the application's database lock.
    fn publish_roots(
        &self,
        store: &Store,
        roots: AuthorizedRoots,
        index: FileIndex,
    ) -> Result<Vec<String>, String> {
        let list = roots
            .roots()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let json = serde_json::to_string(&list).map_err(|_| "error.save_failed")?;
        store
            .save_file_snapshot(
                index.entries(),
                &[
                    (AUTHORIZED_ROOTS_KEY, &json),
                    (FILE_INDEX_VERSION_KEY, FILE_INDEX_VERSION),
                ],
            )
            .map_err(|_| "error.save_failed")?;
        {
            let mut current = self
                .authorized_roots
                .lock()
                .map_err(|_| "error.listing.allowlist_unavailable")?;
            let mut slot = self
                .incremental_files
                .lock()
                .map_err(|_| "error.files.index_unavailable")?;
            *current = roots.clone();
            *slot = index;
            self.roots_epoch.fetch_add(1, Ordering::Release);
            self.file_index_revision.fetch_add(1, Ordering::Release);
        }
        self.restart_watcher(&roots);
        Ok(list)
    }

    /// Schedules a non-blocking background rescan when the watcher reports
    /// changes so `file_search` never stalls a keystroke.
    pub fn schedule_refresh_if_changed(&self, data_dir: std::path::PathBuf) -> bool {
        if self.rescanning.load(Ordering::Acquire) {
            return false;
        }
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
        let index_slot = Arc::clone(&self.incremental_files);
        let revision = Arc::clone(&self.file_index_revision);
        let flag = Arc::clone(&self.rescanning);
        let worker = std::thread::Builder::new()
            .name("flickdash-file-rescan".into())
            .spawn(move || {
                let rebuilt = files::scan_authorized_dirs(
                    &roots_snapshot,
                    &rules_snapshot,
                    &ScanOptions::default(),
                );
                let db_path = data_dir.join("flickdash.sqlite3");
                let _ = publish_scan(&commit, &epoch, expected, || {
                    let store = Store::open(&db_path).map_err(|_| "error.database.unavailable")?;
                    store
                        .save_file_index(rebuilt.entries())
                        .map_err(|_| "error.save_failed")?;
                    let mut guard = index_slot
                        .lock()
                        .map_err(|_| "error.files.index_unavailable")?;
                    *guard = rebuilt;
                    revision.fetch_add(1, Ordering::Release);
                    Ok(())
                });
                flag.store(false, Ordering::Release);
            });
        if worker.is_err() {
            self.rescanning.store(false, Ordering::Release);
        }
        worker.is_ok()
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
    app: tauri::AppHandle,
    query: String,
    home: Option<HomeFiles>,
    recent_filter: Option<RecentFileFilter>,
) -> Result<Vec<FileRow>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let tools = app.state::<Tools>();
        let epoch = tools.roots_epoch.load(Ordering::Acquire);
        let sensitivity = *state
            .sensitivity
            .read()
            .map_err(|_| "error.search.unavailable")?;
        let limit = file_search_limit(home.as_ref());
        if home.is_some() && query.trim().is_empty() {
            return Ok(Vec::new());
        }
        if let Some(direct) =
            files::resolve_direct_path(&query, limit, &tools.authorized_file_roots()?)
        {
            if tools.roots_epoch.load(Ordering::Acquire) != epoch {
                return Err("error.files.access_changed".into());
            }
            return Ok(direct.into_iter().map(FileRow::from_entry).collect());
        }
        let rows = |index: &FileIndex| {
            limited_rows(
                index,
                &query,
                sensitivity,
                limit.min(index.len()),
                recent_filter.as_ref(),
            )
        };
        let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
        if let Ok(indexed) = tools.incremental_files.lock() {
            if !indexed.is_empty() {
                return Ok(rows(&indexed));
            }
        }
        Ok(rows(&tools.files))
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
                        .save_file_index(stale.entries())
                        .unwrap();
                    *tools.incremental_files.lock().unwrap() = stale;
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
        assert!(tools.incremental_files.lock().unwrap().is_empty());
        drop(store);
        let store = Store::open(&path).unwrap();
        let next = Tools::default();
        next.load_persisted_roots(&store).unwrap();
        assert!(next.authorized_file_roots().unwrap().is_empty());
        assert!(store.load_file_index().unwrap().is_empty());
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
}
