use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const PREVIEW_LABEL: &str = "preview";
pub const PREVIEW_DEFAULT_WIDTH: f64 = 960.0;
pub const PREVIEW_DEFAULT_HEIGHT: f64 = 720.0;
pub const PREVIEW_MIN_WIDTH: f64 = 480.0;
pub const PREVIEW_MIN_HEIGHT: f64 = 360.0;

static RETURN_TO_LAUNCHER: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewOpenPayload {
    pub path: String,
    pub name: String,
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

fn initial_preview_url(path: &str) -> String {
    let mut url = String::from("index.html?window=preview");
    if !path.trim().is_empty() {
        url.push_str("&path=");
        url.push_str(&encode_query_value(path.trim()));
    }
    url
}

/// Gives the keyboard to the preview window.
///
/// The window and the web view are two different things on macOS: a window
/// that is key is not enough, because a web view that is not the first
/// responder swallows every key. The web view only becomes the first
/// responder once its page is loaded, so the focus is taken again after the
/// load and the window is asked for it explicitly.
fn focus_preview(app: &AppHandle, window: &tauri::WebviewWindow) {
    let win = window.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_always_on_top(true);
        #[cfg(target_os = "macos")]
        if let Err(err) = flickdash_platform::activate_self() {
            eprintln!("flickdash: preview activate_self failed: {err}");
        }
        let _ = win.set_focus();
        let _ = win.as_ref().set_focus();
    });
}

fn restore_launcher_if_needed(app: &AppHandle) {
    if !RETURN_TO_LAUNCHER.swap(false, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (visible, _) = crate::main_window_visibility_and_focus(&handle);
        if !visible {
            crate::show_window(&handle);
        }
    });
}

/// Opens or focuses the standalone preview window for the given file.
pub fn open(app: &AppHandle, path: String, name: String) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("error.target.not_absolute".into());
    }

    let (visible, _) = crate::main_window_visibility_and_focus(app);
    let was_shown = app
        .state::<crate::state::AppState>()
        .shown_at
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some();
    if visible || was_shown {
        RETURN_TO_LAUNCHER.store(true, Ordering::SeqCst);
    }

    // Dismiss the launcher panel without restoring focus to the previous app:
    // the preview window is about to take the keyboard, and a panel that stays
    // key would swallow every key the preview window needs (Escape included).
    crate::hide_window(app, false, true);

    if let Some(window) = app.get_webview_window(PREVIEW_LABEL) {
        focus_preview(app, &window);
        let _ = window.emit(
            "preview://open",
            PreviewOpenPayload {
                path: path.clone(),
                name: name.clone(),
            },
        );
        return Ok(());
    }

    let url = initial_preview_url(&path);
    let app_for_load = app.clone();
    let builder = WebviewWindowBuilder::new(app, PREVIEW_LABEL, WebviewUrl::App(url.into()))
        .title("Flickdash Preview")
        .inner_size(PREVIEW_DEFAULT_WIDTH, PREVIEW_DEFAULT_HEIGHT)
        .min_inner_size(PREVIEW_MIN_WIDTH, PREVIEW_MIN_HEIGHT)
        .resizable(true)
        .decorations(true)
        .always_on_top(true)
        .focused(true)
        .center()
        .visible(true)
        .shadow(true)
        .transparent(cfg!(any(target_os = "macos", target_os = "windows")))
        .on_page_load(move |webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                focus_preview(&app_for_load, &webview);
            }
        });

    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);

    let window = builder
        .build()
        .map_err(|error| {
            restore_launcher_if_needed(app);
            format!("error.preview.open_failed: {error}")
        })?;

    let _ = window.set_always_on_top(true);
    #[cfg(target_os = "macos")]
    let _ = window.set_visible_on_all_workspaces(true);

    let requested = crate::commands::stored_material_value(app);
    let color = crate::material::panel_background(app);
    let _ = crate::material::apply_to_window(&window, requested, color);

    focus_preview(app, &window);
    Ok(())
}

/// Closes the standalone preview window if it is currently open.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PREVIEW_LABEL) {
        let _ = window.close();
    } else {
        restore_launcher_if_needed(app);
    }
}

/// Restores the main launcher window after the preview window is destroyed.
pub fn on_destroyed(app: &AppHandle) {
    restore_launcher_if_needed(app);
}
