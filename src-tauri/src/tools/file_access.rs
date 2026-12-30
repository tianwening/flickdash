use super::*;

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
    let _commit = tools
        .file_commit
        .lock()
        .map_err(|_| "error.files.index_unavailable")?;
    let mut roots = tools.authorized_file_roots()?;
    let folder = std::path::Path::new(&root);
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("error.listing.invalid_format".into());
    }
    roots
        .add_root(root)
        .map_err(|_| "files.error.permissionDenied")?;
    let watch_cursors = tools.capture_watch_cursors(&roots);
    let content_scopes = crate::file_contents::search_scopes(&roots);
    let (scan_result, cursors) =
        scan_real_with_platform(&roots, &tools.file_ignore_rules()?, &ScanOptions::default());
    let store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let published = tools.publish_roots_with_state(
        &store,
        roots,
        scan_result.index,
        scan_result.dir_ids,
        cursors,
        watch_cursors,
    )?;
    tools
        .content_indexer
        .schedule_full(state.data_dir.clone(), content_scopes);
    Ok(published)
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
pub async fn file_roots_remove(app: tauri::AppHandle, root: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || remove_authorized_root(&app, root))
        .await
        .map_err(|_| "error.listing.allowlist_unavailable".to_string())?
}

fn remove_authorized_root(app: &tauri::AppHandle, root: String) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let state = app.state::<AppState>();
    let tools = app.state::<Tools>();
    let _use = tools.file_index.begin_use();
    tools.file_index.cancel_doze();
    tools.ensure_file_index_awake(&state.data_dir)?;
    let _commit = tools
        .file_commit
        .lock()
        .map_err(|_| "error.files.index_unavailable")?;
    let roots = tools.authorized_file_roots()?;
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
    // Revoke without waiting on any remaining (possibly offline) directories.
    // A watcher scan that already started is rejected by the epoch check.
    let rebuilt = {
        let index = tools
            .file_index
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        FileIndex::with_truncated(
            index
                .iter()
                .filter(|entry| next.validate_lexical(&entry.path).is_ok())
                .collect(),
            !next.is_empty() && index.is_truncated(),
        )
    };
    let kept_dir_ids = {
        let ids = tools
            .dir_ids
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        ids.iter()
            .filter(|(_, path)| next.validate_lexical(path).is_ok())
            .map(|(&frn, path)| (frn, path.clone()))
            .collect()
    };
    let kept_cursors = {
        let cursors = tools
            .usn_cursors
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        cursors
            .iter()
            .filter(|(root, _)| next.roots().contains(root))
            .map(|(root, &cursor)| (root.clone(), cursor))
            .collect()
    };
    let watch_cursors = tools.capture_watch_cursors(&next);
    let content_scopes = crate::file_contents::search_scopes(&next);
    let store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let published = tools.publish_roots_with_state(
        &store,
        next,
        rebuilt,
        kept_dir_ids,
        kept_cursors,
        watch_cursors,
    )?;
    tools
        .content_indexer
        .schedule_full(state.data_dir.clone(), content_scopes);
    Ok(published)
}

/// Opens a native folder picker dialog for authorizing a search root.
#[tauri::command]
pub fn file_roots_pick(app: tauri::AppHandle) -> Option<String> {
    let _dialog_guard = crate::state::NativeDialogGuard::acquire(&app);
    rfd::FileDialog::new()
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

pub(crate) fn ensure_authorized_file(
    tools: &Tools,
    path: &str,
) -> Result<std::path::PathBuf, String> {
    let candidate = std::path::PathBuf::from(path);
    if path.trim().is_empty() || !candidate.is_absolute() || files::has_parent_traversal(&candidate)
    {
        return Err("error.target.not_absolute".into());
    }
    let roots = tools.authorized_file_roots()?;
    roots
        .validate(&candidate)
        .map_err(|_| "files.error.permissionDenied".into())
}

#[tauri::command]
pub async fn file_open(app: tauri::AppHandle, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = ensure_authorized_file(&app.state(), &path)?;
        tauri_plugin_opener::open_path(target, None::<&str>)
            .map_err(|err| format!("error.target.open_failed: {err}"))
    })
    .await
    .map_err(|_| "error.target.open_failed".to_string())?
}

#[tauri::command]
pub async fn file_reveal(app: tauri::AppHandle, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = ensure_authorized_file(&app.state(), &path)?;
        tauri_plugin_opener::reveal_item_in_dir(target)
            .map_err(|err| format!("error.target.open_failed: {err}"))
    })
    .await
    .map_err(|_| "error.target.open_failed".to_string())?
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
fn file_preview_image_blocking(path: String) -> Result<Option<String>, String> {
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
}

pub(super) const MAX_TEXT_PREVIEW_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileTextPreview {
    pub content: String,
    pub truncated: bool,
}

/// Returns a bounded UTF-8 text preview for a plain text or source file.
/// Binary files (containing NUL bytes) return `Ok(None)`.
pub(super) fn file_preview_text_blocking(path: String) -> Result<Option<FileTextPreview>, String> {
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
pub(super) fn file_preview_document_blocking(
    path: String,
) -> Result<Option<FileTextPreview>, String> {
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
    Ok(flickdash_core::document_preview::preview_document_text(
        &bytes,
        &extension,
        MAX_DOCUMENT_PREVIEW_CHARS,
    )
    .map(|preview| FileTextPreview {
        content: preview.content,
        truncated: preview.truncated,
    }))
}

async fn authorized_preview<T: Send + 'static>(
    app: tauri::AppHandle,
    path: String,
    read: fn(String) -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Tools>();
        let epoch = tools.roots_epoch.load(Ordering::Acquire);
        let canonical = ensure_authorized_file(&tools, &path)?;
        let result = read(canonical.to_string_lossy().into_owned())?;
        if tools.roots_epoch.load(Ordering::Acquire) != epoch {
            return Err("error.files.access_changed".into());
        }
        Ok(result)
    })
    .await
    .map_err(|_| "error.read_failed".to_string())?
}

#[tauri::command]
pub async fn file_preview_image(
    app: tauri::AppHandle,
    path: String,
) -> Result<Option<String>, String> {
    authorized_preview(app, path, file_preview_image_blocking).await
}

#[tauri::command]
pub async fn file_preview_text(
    app: tauri::AppHandle,
    path: String,
) -> Result<Option<FileTextPreview>, String> {
    authorized_preview(app, path, file_preview_text_blocking).await
}

#[tauri::command]
pub async fn file_preview_document(
    app: tauri::AppHandle,
    path: String,
) -> Result<Option<FileTextPreview>, String> {
    authorized_preview(app, path, file_preview_document_blocking).await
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
    let rules = tools
        .ignore_rules
        .lock()
        .map_err(|_| "error.privacy.rules_unavailable")?;
    let _use = tools.file_index.begin_use();
    tools.file_index.cancel_doze();
    if tools.file_index.is_dozed() {
        return Ok(tools.file_index.count());
    }
    let merged = {
        let index = tools
            .file_index
            .index
            .lock()
            .map_err(|_| "error.files.index_unavailable")?;
        merge_authorized_changes(&roots, &rules, &index, &changes)
    };
    let len = merged.len();
    tools.file_index.replace(merged)?;
    tools.file_index_revision.fetch_add(1, Ordering::Release);
    Ok(len)
}
