use super::*;

fn note_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn new_note_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("note-{}-{seq}", note_now_ms())
}

fn utc_today_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}

pub(super) fn create_note_record(
    state: &AppState,
    content: Option<&str>,
    daily_date: Option<&str>,
) -> Result<flickdash_core::notes::Note, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let body = content.unwrap_or("");
    store
        .note_create(&new_note_id(), body, daily_date, note_now_ms())
        .map_err(|error| format!("error.notes.create_failed: {error}"))
}

pub(super) fn create_daily_note_record(
    state: &AppState,
    date: Option<&str>,
) -> Result<flickdash_core::notes::Note, String> {
    let target_date = match date {
        Some(value) => {
            flickdash_core::notes::validate_daily_date(value).map_err(|code| code.to_string())?
        }
        None => utc_today_date(),
    };
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .note_get_or_create_daily(&new_note_id(), &target_date, note_now_ms())
        .map_err(|error| format!("error.notes.create_failed: {error}"))
}

#[tauri::command]
pub fn notes_list(state: State<'_, AppState>) -> Result<Vec<flickdash_core::notes::Note>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .notes()
        .map_err(|error| format!("error.notes.load_failed: {error}"))
}

#[tauri::command]
pub fn note_get(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<flickdash_core::notes::Note>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .note_get(&id)
        .map_err(|error| format!("error.notes.load_failed: {error}"))
}

#[tauri::command]
pub fn note_create(
    app: AppHandle,
    state: State<'_, AppState>,
    content: Option<String>,
) -> Result<flickdash_core::notes::Note, String> {
    let note = create_note_record(&state, content.as_deref(), None)?;
    let _ = app.emit("notes://changed", ());
    Ok(note)
}

#[tauri::command]
pub fn note_create_daily(
    app: AppHandle,
    state: State<'_, AppState>,
    date: Option<String>,
) -> Result<flickdash_core::notes::Note, String> {
    let note = create_daily_note_record(&state, date.as_deref())?;
    let _ = app.emit("notes://changed", ());
    Ok(note)
}

#[tauri::command]
pub fn note_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    content: String,
) -> Result<flickdash_core::notes::Note, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let updated = store
        .note_update(&id, &content, note_now_ms())
        .map_err(|error| format!("error.notes.save_failed: {error}"))?
        .ok_or_else(|| "error.notes.not_found".to_string())?;
    let _ = app.emit("notes://changed", ());
    Ok(updated)
}

#[tauri::command]
pub fn note_set_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<flickdash_core::notes::Note, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let updated = store
        .note_set_pinned(&id, pinned, note_now_ms())
        .map_err(|error| format!("error.notes.save_failed: {error}"))?
        .ok_or_else(|| "error.notes.not_found".to_string())?;
    let _ = app.emit("notes://changed", ());
    Ok(updated)
}

#[tauri::command]
pub fn note_delete(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let removed = store
        .note_delete(&id)
        .map_err(|error| format!("error.notes.delete_failed: {error}"))?;
    let _ = app.emit("notes://changed", ());
    Ok(removed)
}

#[tauri::command]
pub async fn note_open(app: AppHandle, note_id: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::note_window::open(&app, note_id))
        .await
        .map_err(|_| "error.notes.open_failed")?
}

#[tauri::command]
pub fn note_close(app: AppHandle) {
    crate::note_window::close(&app);
}
