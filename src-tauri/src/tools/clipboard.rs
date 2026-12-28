use super::*;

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
                    history.push(ClipboardEntry::text(mirror.as_str(), now), now,),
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
pub async fn clip_history(
    app: tauri::AppHandle,
    action: ClipAction,
) -> Result<Vec<ClipHistoryRow>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        clip_history_now(app.clone(), app.state(), app.state(), action)
    })
    .await
    .map_err(|_| "error.read_failed".to_string())?
}

pub(crate) fn clip_history_now(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    action: ClipAction,
) -> Result<Vec<ClipHistoryRow>, String> {
    if !state.simulated_clipboard {
        let limits = flickdash_core::clipboard::ClipboardLimits::default();
        let now = now_seconds();
        let privacy = {
            let store = db(&state)?;
            let privacy = tools
                .privacy
                .lock()
                .map_err(|_| "error.privacy.policy_unavailable")?
                .clone();
            retain_history(&store, &privacy, now)?;
            privacy
        };
        match action {
            ClipAction::List => {}
            ClipAction::Capture => {
                let backend = flickdash_platform::clipboard::SystemClipboardBackend::new(true);
                let source = frontmost_source().ok_or("error.clipboard.capture_blocked")?;
                let version = backend
                    .change_count()
                    .map_err(|_| "error.clipboard.read_failed")?;
                if !capture_allowed(&privacy, &source) {
                    return Err("error.clipboard.capture_blocked".into());
                }
                let payload = read_stable_payload(&privacy, &backend, version, &source)
                    .ok_or("error.clipboard.read_failed")?;
                let guard = db(&state)?;
                let current = tools
                    .privacy
                    .lock()
                    .map_err(|_| "error.privacy.policy_unavailable")?;
                if !store_payload(&guard, &current, &source, payload, now)? {
                    return Err("error.clipboard.empty_or_full".into());
                }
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
                            .find(|entry| {
                                entry.id == id
                                    && entry.kind == flickdash_core::clipboard::ClipboardKind::Image
                            })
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
            .map(|entry| {
                let png = (entry.kind == ClipboardKind::Image)
                    .then(|| db(&state).ok()?.clipboard_png(&entry.id).ok().flatten())
                    .flatten();
                let mut row = ClipHistoryRow::new(
                    entry,
                    if png.is_some() {
                        None
                    } else {
                        cache_dir.as_deref()
                    },
                );
                if let Some(bytes) = png {
                    row.image_dimensions = png_dimensions(bytes.as_slice());
                }
                row
            })
            .collect());
    }
    let mut history = tools
        .history
        .lock()
        .map_err(|_| "error.history.unavailable")?;
    let mut mirror = state
        .clipboard_mirror
        .lock()
        .map_err(|_| "error.clipboard.unavailable")?;
    update_history(state.simulated_clipboard, &mut history, &mut mirror, action).map(|entries| {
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

fn safe_image_cache_path(dir: &std::path::Path, content_hash: &str) -> Option<std::path::PathBuf> {
    if content_hash.is_empty()
        || !content_hash
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return None;
    }
    Some(dir.join(format!("{content_hash}.png")))
}

#[cfg(test)]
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
    if path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        let _ = std::fs::remove_file(path);
    }
}

fn read_cached_clipboard_image(dir: &std::path::Path, content_hash: &str) -> Option<Vec<u8>> {
    let path = safe_image_cache_path(dir, content_hash)?;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file()
        || meta.len() > flickdash_platform::clipboard::MAX_CLIPBOARD_IMAGE_BYTES as u64
    {
        return None;
    }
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
        let bytes = db(&state)?
            .clipboard_png(&id)
            .map_err(|_| "error.read_failed")?;
        if let Some(bytes) = bytes {
            return Ok(Some(png_data_url(&bytes)));
        }
        Ok(clipboard_image_cache_dir(&app)
            .and_then(|dir| clipboard_preview_data_url(&dir, &entry.content_hash)))
    })
    .await
    .map_err(|_| "error.read_failed".to_string())?
}

fn clipboard_preview_data_url(dir: &std::path::Path, content_hash: &str) -> Option<String> {
    let bytes = read_cached_clipboard_image(dir, content_hash)?;
    Some(png_data_url(&bytes))
}

fn png_data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:image/png;base64,{encoded}")
}

#[tauri::command]
pub async fn clip_restore_and_paste(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let expected = paste_target(&app.state());
    tauri::async_runtime::spawn_blocking(move || {
        restore_and_paste(app.clone(), app.state(), id, expected)
    })
    .await
    .map_err(|_| "error.clipboard.unavailable".to_string())?
}

fn restore_and_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    expected: PasteTarget,
) -> Result<(), String> {
    if state.simulated_clipboard {
        return Err("error.clipboard.memory_only".into());
    }
    let limits = flickdash_core::clipboard::ClipboardLimits::default();
    let now = now_seconds();
    {
        let store = db(&state)?;
        let tools = app.state::<Tools>();
        let privacy = tools
            .privacy
            .lock()
            .map_err(|_| "error.privacy.policy_unavailable")?;
        retain_history(&store, &privacy, now)?;
    }
    let entries = db(&state)?
        .clipboard_history(limits.max_items)
        .map_err(|_| "error.read_failed")?;
    let entry = entries
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("error.record.not_found")?;
    if entry.kind == flickdash_core::clipboard::ClipboardKind::Image {
        let bytes = db(&state)?
            .clipboard_png(&id)
            .map_err(|_| "error.read_failed")?;
        let bytes = bytes
            .or_else(|| {
                clipboard_image_cache_dir(&app)
                    .and_then(|dir| read_cached_clipboard_image(&dir, &entry.content_hash))
            })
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
    // Bind the version immediately after writing, before database work.
    schedule_paste(&app, expected)?;
    let _ = db(&state)?.touch_clipboard(&id, now);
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
    schedule_paste(&app, paste_target(&state))?;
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
    schedule_paste(&app, paste_target(&state))?;
    Ok(())
}

pub(crate) type PasteTarget = Option<(u64, u32, u64)>;

pub(crate) fn paste_target(state: &AppState) -> PasteTarget {
    state.paste_window.lock().ok().and_then(|target| *target)
}

fn target_matches(
    expected: PasteTarget,
    current: PasteTarget,
    version: u64,
    actual: Option<u64>,
) -> bool {
    expected.is_some() && expected == current && Some(version) == actual
}

pub(crate) fn paste_checked(
    state: &AppState,
    expected: PasteTarget,
    version: u64,
) -> Result<(), String> {
    let current = flickdash_platform::window_ops::active_window(true)
        .ok()
        .flatten()
        .filter(|w| Some(w.pid) == flickdash_platform::frontmost_application_pid())
        .map(|w| (state.show_generation.load(Ordering::SeqCst), w.pid, w.id));
    let actual = flickdash_platform::clipboard::SystemClipboardBackend::new(true)
        .change_count()
        .ok();
    if !target_matches(expected, current, version, actual) {
        return Err("error.clipboard.paste_cancelled".into());
    }
    flickdash_platform::paste::paste_into_frontmost_app()
        .map_err(|_| "error.clipboard.paste_cancelled".into())
}

pub(crate) fn clipboard_version() -> Result<u64, String> {
    flickdash_platform::clipboard::SystemClipboardBackend::new(true)
        .change_count()
        .map_err(|_| "error.clipboard.paste_cancelled".into())
}

pub(crate) fn schedule_paste(app: &tauri::AppHandle, expected: PasteTarget) -> Result<(), String> {
    use tauri::Emitter;
    let version = clipboard_version()?;
    if expected.is_none() || expected != paste_target(&app.state()) {
        return Err("error.clipboard.paste_cancelled".into());
    }
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if expected != paste_target(&handle.state()) {
            return;
        }
        crate::hide_window(&handle, true, true);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(
                if cfg!(target_os = "macos") { 20 } else { 80 },
            ));
            if let Err(code) = paste_checked(&handle.state(), expected, version) {
                let _ = handle.emit(
                    "launcher://notice",
                    crate::Notice {
                        code,
                        detail: String::new(),
                    },
                );
            }
        });
    })
    .map_err(|_| "error.clipboard.paste_cancelled".into())
}

fn capture_allowed(privacy: &ClipboardPrivacy, source: &SourceApp) -> bool {
    privacy.decide(source) == CaptureDecision::Capture && privacy.policy().retention.max_items > 0
}

fn gated_read(
    privacy: &ClipboardPrivacy,
    source: &SourceApp,
    version: u64,
    private: impl FnOnce() -> bool,
    read: impl FnOnce() -> Option<ClipboardPayload>,
    current: impl FnOnce() -> (Option<u64>, Option<SourceApp>),
) -> Option<ClipboardPayload> {
    if !capture_allowed(privacy, source) || private() {
        return None;
    }
    let payload = read()?;
    let (latest, owner) = current();
    (latest == Some(version) && owner.as_ref() == Some(source)).then_some(payload)
}

fn read_stable_payload(
    privacy: &ClipboardPrivacy,
    backend: &flickdash_platform::clipboard::SystemClipboardBackend,
    version: u64,
    source: &SourceApp,
) -> Option<ClipboardPayload> {
    gated_read(
        privacy,
        source,
        version,
        || backend.is_private(),
        || backend.read_payload().ok().flatten(),
        || (backend.change_count().ok(), frontmost_source()),
    )
}

fn retain_history(store: &Store, privacy: &ClipboardPrivacy, now: i64) -> Result<usize, String> {
    let mut history = store
        .clipboard_model(&ClipboardLimits::default())
        .map_err(|_| "error.read_failed")?;
    let count = privacy.apply_retention(&mut history, now).len();
    if count > 0 {
        store
            .replace_clipboard_history(history.entries())
            .map_err(|_| "error.save_failed")?;
    }
    Ok(count)
}

fn store_payload(
    store: &Store,
    privacy: &ClipboardPrivacy,
    source: &SourceApp,
    payload: ClipboardPayload,
    now: i64,
) -> Result<bool, String> {
    if !capture_allowed(privacy, source) {
        return Ok(false);
    }
    let limits = ClipboardLimits::default();
    let (entry, png) = match payload {
        ClipboardPayload::Text(text) => (ClipboardEntry::text(text, now), None),
        ClipboardPayload::Files(paths) => (ClipboardEntry::text(paths.join("\n"), now), None),
        ClipboardPayload::Image { png, .. } => {
            (ClipboardEntry::image(png.len(), &png, now), Some(png))
        }
    };
    if entry.byte_size > limits.max_bytes {
        return Ok(false);
    }
    let id = entry.id.clone();
    let mut history = store
        .clipboard_model(&limits)
        .map_err(|_| "error.read_failed")?;
    privacy.apply_retention(&mut history, now);
    if !privacy.admit(&mut history, entry, now, source).is_stored() {
        return Ok(false);
    }
    store
        .save_clipboard_snapshot(
            history.entries(),
            png.as_deref().map(|bytes| (id.as_str(), bytes)),
        )
        .map_err(|_| "error.save_failed")?;
    Ok(true)
}

pub fn start_clipboard_watcher(handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        let backend = flickdash_platform::clipboard::SystemClipboardBackend::new(true);
        let state = handle.state::<AppState>();
        let tools = handle.state::<Tools>();
        // Take a fresh baseline after every settings change. A copy made while
        // paused must never be picked up by the first poll after resuming.
        let mut epoch = tools.privacy_epoch.load(Ordering::Acquire);
        let mut last = tools
            .privacy
            .lock()
            .ok()
            .is_some_and(|p| p.is_enabled() && !p.is_paused())
            .then(|| backend.change_count().ok())
            .flatten();
        let mut sweep_at = 0;
        while !state.quitting.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let now = now_seconds();
            if now >= sweep_at {
                if let Ok(store) = state.store.lock() {
                    if let Ok(privacy) = tools.privacy.lock() {
                        let _ = retain_history(&store, &privacy, now);
                    }
                }
                sweep_at = now + 60;
            }
            let Ok(snapshot) = tools.privacy.lock().map(|p| p.clone()) else {
                continue;
            };
            if !snapshot.is_enabled() || snapshot.is_paused() {
                continue;
            }
            let current_epoch = tools.privacy_epoch.load(Ordering::Acquire);
            if current_epoch != epoch {
                epoch = current_epoch;
                let baseline = tools.capture_baseline.load(Ordering::Acquire);
                last = (baseline != u64::MAX).then_some(baseline);
            }
            let Ok(version) = backend.change_count() else {
                continue;
            };
            if !matches!(last.replace(version), Some(old) if old != version) {
                continue;
            }
            let Some(source) = frontmost_source() else {
                continue;
            };
            let Some(payload) = read_stable_payload(&snapshot, &backend, version, &source) else {
                continue;
            };
            if let Ok(store) = state.store.lock() {
                if let Ok(privacy) = tools.privacy.lock() {
                    if epoch == tools.privacy_epoch.load(Ordering::Acquire) && *privacy == snapshot
                    {
                        let _ = store_payload(&store, &privacy, &source, payload, now);
                    }
                }
            }
        }
    });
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
pub fn clip_privacy_get(tools: State<'_, Tools>) -> Result<ClipboardPrivacySnapshot, String> {
    let privacy = tools
        .privacy
        .lock()
        .map_err(|_| "error.privacy.policy_unavailable")?;
    Ok(ClipboardPrivacySnapshot::from_privacy(&privacy))
}

pub(super) fn load_privacy(store: &Store) -> ClipboardPrivacy {
    let mut privacy = ClipboardPrivacy::default();
    if let Ok(Some(json)) = store.get_setting(PRIVACY_KEY) {
        if let Ok(saved) = serde_json::from_str::<ClipboardPrivacySnapshot>(&json) {
            privacy.set_policy(saved.policy);
            if saved.paused {
                privacy.pause();
            }
        }
    }
    privacy
}

fn persist_privacy(
    store: &Store,
    privacy: &mut ClipboardPrivacy,
    policy: Option<ClipboardPolicy>,
    paused: Option<bool>,
) -> Result<ClipboardPrivacySnapshot, String> {
    let mut next = privacy.clone();
    if let Some(mut policy) = policy {
        if !policy.retention.is_valid() {
            return Err("error.save_failed".into());
        }
        let defaults = flickdash_core::clipboard::default_sensitive_rules();
        policy
            .rules
            .retain(|rule| !defaults.iter().any(|protected| protected.id == rule.id));
        policy.rules.extend(defaults);
        policy.retention.max_items = policy
            .retention
            .max_items
            .min(ClipboardLimits::default().max_items);
        update_privacy_policy(&mut next, policy);
    }
    if let Some(paused) = paused {
        if paused {
            next.pause();
        } else {
            next.resume();
        }
    }
    let snapshot = ClipboardPrivacySnapshot::from_privacy(&next);
    let json = serde_json::to_string(&snapshot).map_err(|_| "error.save_failed")?;
    store
        .set_setting(PRIVACY_KEY, &json)
        .map_err(|_| "error.save_failed")?;
    *privacy = next;
    Ok(snapshot)
}

#[tauri::command]
pub async fn clip_privacy_set(
    app: tauri::AppHandle,
    policy: ClipboardPolicy,
    paused: Option<bool>,
) -> Result<ClipboardPrivacySnapshot, String> {
    save_policy(app, Some(policy), paused).await
}

#[tauri::command]
pub async fn clip_privacy_pause(
    app: tauri::AppHandle,
    paused: bool,
) -> Result<ClipboardPrivacySnapshot, String> {
    save_policy(app, None, Some(paused)).await
}

async fn save_policy(
    app: tauri::AppHandle,
    policy: Option<ClipboardPolicy>,
    paused: Option<bool>,
) -> Result<ClipboardPrivacySnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let tools = app.state::<Tools>();
        let store = db(&state)?;
        let mut privacy = tools
            .privacy
            .lock()
            .map_err(|_| "error.privacy.policy_unavailable")?;
        let snapshot = persist_privacy(&store, &mut privacy, policy, paused)?;
        let baseline = if !state.simulated_clipboard && privacy.is_enabled() && !privacy.is_paused()
        {
            flickdash_platform::clipboard::SystemClipboardBackend::new(true)
                .change_count()
                .ok()
        } else {
            None
        };
        tools
            .capture_baseline
            .store(baseline.unwrap_or(u64::MAX), Ordering::Release);
        tools.privacy_epoch.fetch_add(1, Ordering::Release);
        retain_history(&store, &privacy, now_seconds())?;
        Ok(snapshot)
    })
    .await
    .map_err(|_| "error.save_failed".to_string())?
}

#[tauri::command]
pub fn clip_admit_simulated(
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    source: SourceApp,
) -> Result<AdmitOutcome, String> {
    let privacy = tools
        .privacy
        .lock()
        .map_err(|_| "error.privacy.policy_unavailable")?;
    let mut history = tools
        .history
        .lock()
        .map_err(|_| "error.history.unavailable")?;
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
pub async fn clip_apply_retention(app: tauri::AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<Tools>();
        let state = app.state::<AppState>();
        if !state.simulated_clipboard {
            let store = db(&state)?;
            let privacy = tools
                .privacy
                .lock()
                .map_err(|_| "error.privacy.policy_unavailable")?;
            return retain_history(&store, &privacy, now_seconds());
        }
        let privacy = tools
            .privacy
            .lock()
            .map_err(|_| "error.privacy.policy_unavailable")?;
        let mut history = tools
            .history
            .lock()
            .map_err(|_| "error.history.unavailable")?;
        Ok(apply_retention_now(&privacy, &mut history, now_seconds()))
    })
    .await
    .map_err(|_| "error.save_failed".to_string())?
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::clipboard::{default_sensitive_rules, RetentionPolicy};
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
        let png = base64::engine::general_purpose::STANDARD
            .decode(PNG)
            .unwrap();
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
        assert_eq!(
            row["image_dimensions"],
            serde_json::json!({"width": 1, "height": 1})
        );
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
    fn paste_cancels_on_a_different_show_window_process_or_clipboard() {
        let expected = Some((1, 2, 3));
        assert!(target_matches(expected, expected, 4, Some(4)));
        for actual in [None, Some((2, 2, 3)), Some((1, 3, 3)), Some((1, 2, 4))] {
            assert!(!target_matches(expected, actual, 4, Some(4)));
        }
        assert!(!target_matches(expected, expected, 4, Some(5)));
        assert!(!target_matches(None, None, 4, None));
    }

    #[test]
    fn capture_gates_run_before_payload_access_and_recheck_owner_and_version() {
        let mut privacy = ClipboardPrivacy::default();
        let app = SourceApp::new("demo");
        let blocked = |p: &ClipboardPrivacy, source: &SourceApp, private| {
            assert!(gated_read(
                p,
                source,
                1,
                || private,
                || panic!("payload read"),
                || unreachable!()
            )
            .is_none());
        };
        blocked(&privacy, &app, false);
        privacy.set_policy(ClipboardPolicy {
            enabled: true,
            ..ClipboardPolicy::default()
        });
        blocked(&privacy, &app, true);
        blocked(&privacy, &SourceApp::new("1password"), false);
        privacy.pause();
        blocked(&privacy, &app, false);
        privacy.resume();
        let capture = |version, owner| {
            gated_read(
                &privacy,
                &app,
                7,
                || false,
                || Some(ClipboardPayload::Text("synthetic".into())),
                || (Some(version), owner),
            )
        };
        assert!(capture(8, Some(app.clone())).is_none());
        assert!(capture(7, Some(SourceApp::new("other"))).is_none());
        assert!(capture(7, Some(app.clone())).is_some());
    }

    #[test]
    fn persistent_capture_applies_privacy_and_png_lifetime_to_real_sqlite() {
        let dir = tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir()
            .unwrap();
        let path = dir.path().join("fixture.sqlite3");
        let store = Store::open(&path).unwrap();
        let source = SourceApp::new("demo");
        let vault = SourceApp::new("com.1password.app");
        let mut privacy = load_privacy(&store);
        let text = || ClipboardPayload::Text("synthetic".into());
        assert!(!store_payload(&store, &privacy, &source, text(), 10).unwrap());
        let policy = ClipboardPolicy {
            enabled: true,
            rules: default_sensitive_rules(),
            retention: RetentionPolicy::new(2, 60),
        };
        persist_privacy(&store, &mut privacy, Some(policy), Some(true)).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        let mut privacy = load_privacy(&store);
        assert!(privacy.is_paused() && privacy.is_enabled());
        assert!(!store_payload(&store, &privacy, &source, text(), 11).unwrap());
        persist_privacy(&store, &mut privacy, None, Some(false)).unwrap();
        assert!(!store_payload(&store, &privacy, &vault, text(), 12).unwrap());
        let image = |png: Vec<u8>| ClipboardPayload::Image { png, byte_size: 1 };
        assert!(!store_payload(&store, &privacy, &source, image(vec![0; 2_097_153]), 13).unwrap());
        assert!(store.clipboard_history(10).unwrap().is_empty());
        let first = ClipboardEntry::image(1, &[1], 14);
        assert!(store_payload(&store, &privacy, &source, image(vec![1]), 14).unwrap());
        assert_eq!(store.clipboard_png(&first.id).unwrap(), Some(vec![1]));
        assert!(store_payload(&store, &privacy, &source, text(), 15).unwrap());
        assert!(store_payload(&store, &privacy, &source, image(vec![2]), 16).unwrap());
        assert_eq!(store.clipboard_png(&first.id).unwrap(), None);
        let second = ClipboardEntry::image(1, &[2], 16);
        store
            .set_clipboard_pinned(&second.id, true, &ClipboardLimits::default())
            .unwrap();
        assert_eq!(retain_history(&store, &privacy, 100).unwrap(), 1);
        store.clear_clipboard(true).unwrap();
        assert_eq!(store.clipboard_png(&second.id).unwrap(), Some(vec![2]));
        store
            .set_clipboard_pinned(&second.id, false, &ClipboardLimits::default())
            .unwrap();
        store.clear_clipboard(true).unwrap();
        assert_eq!(store.clipboard_png(&second.id).unwrap(), None);
    }
}
