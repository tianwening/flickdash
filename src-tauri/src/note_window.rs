use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const NOTE_LABEL: &str = "note";
pub const NOTE_DEFAULT_WIDTH: f64 = 380.0;
pub const NOTE_DEFAULT_HEIGHT: f64 = 240.0;
pub const NOTE_MIN_WIDTH: f64 = 280.0;
pub const NOTE_MIN_HEIGHT: f64 = 160.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteOpenPayload {
    pub note_id: Option<String>,
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b':' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

fn initial_note_url(note_id: Option<&str>) -> String {
    let mut url = String::from("index.html?window=note");
    if let Some(note_id) = note_id.filter(|value| !value.trim().is_empty()) {
        url.push_str("&id=");
        url.push_str(&encode_query_value(note_id.trim()));
    }
    url
}

const OPEN_FAILED: &str = "error.notes.open_failed";
static OPEN_LOCK: Mutex<()> = Mutex::new(());

pub fn request_open(app: &AppHandle, note_id: Option<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if open(&app, note_id).is_err() {
            let _ = app.emit(
                "launcher://notice",
                crate::Notice {
                    code: OPEN_FAILED.into(),
                    detail: String::new(),
                },
            );
        }
    });
}

/// Opens the floating Notes window from a worker so WebView2 can start.
pub fn open(app: &AppHandle, note_id: Option<String>) -> Result<(), String> {
    let _creation = OPEN_LOCK.lock().map_err(|_| OPEN_FAILED)?;
    if let Some(window) = app.get_webview_window(NOTE_LABEL) {
        return present(app, window, Some(NoteOpenPayload { note_id }));
    }

    let url = initial_note_url(note_id.as_deref());
    let builder = WebviewWindowBuilder::new(app, NOTE_LABEL, WebviewUrl::App(url.into()))
        .title("Flickdash Notes")
        .inner_size(NOTE_DEFAULT_WIDTH, NOTE_DEFAULT_HEIGHT)
        .min_inner_size(NOTE_MIN_WIDTH, NOTE_MIN_HEIGHT)
        .resizable(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .center()
        .visible(false)
        .shadow(true)
        .transparent(cfg!(any(target_os = "macos", target_os = "windows")));

    let window = builder
        .build()
        .map_err(|error| format!("error.notes.open_failed: {error}"))?;
    crate::high_refresh::apply_stored_to(app, &window);

    let _ = window.set_always_on_top(true);
    #[cfg(target_os = "macos")]
    let _ = window.set_visible_on_all_workspaces(true);

    let requested = crate::commands::stored_material_value(app);
    let color = crate::material::panel_background(app);
    let _ = crate::material::apply_to_window(&window, requested, color);

    present(app, window, None)
}

fn present(
    app: &AppHandle,
    window: WebviewWindow,
    navigation: Option<NoteOpenPayload>,
) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if !crate::place_window_on_builtin_if_requested(&window) {
            return;
        }
        crate::hide_window(&handle, false, true);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        #[cfg(target_os = "macos")]
        let _ = flickdash_platform::activate_self();
        if let Some(navigation) = navigation {
            let _ = window.emit("note://open", navigation);
        }
    })
    .map_err(|error| format!("{OPEN_FAILED}: {error}"))
}

/// Closes the floating Notes window if it is currently open.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(NOTE_LABEL) {
        let _ = window.close();
    }
}
