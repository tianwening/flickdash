mod commands;
mod plugin;
mod selftest;
mod state;

use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::AppState;

const BLUR_GRACE: Duration = Duration::from_millis(300);

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub title: String,
    pub message: String,
}

pub fn show_window(app: &AppHandle) {
    eprintln!("flickdash: window shown");
    let state = app.state::<AppState>();
    let previous = flickdash_platform::frontmost_application()
        .filter(|application| application.id != state::BUNDLE_ID);
    if let Ok(mut guard) = state.previous_app.lock() {
        *guard = previous;
    }
    if let Ok(mut guard) = state.shown_at.lock() {
        *guard = Some(SystemTime::now());
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app.emit("launcher://shown", ());
}

pub fn hide_window(app: &AppHandle, restore_focus: bool, stop_session: bool) {
    eprintln!("flickdash: window hidden (restore_focus={restore_focus})");
    let state = app.state::<AppState>();
    if stop_session {
        plugin::stop_active_session(app);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    if let Ok(mut guard) = state.shown_at.lock() {
        *guard = None;
    }
    let previous = state
        .previous_app
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if restore_focus {
        if let Some(previous) = previous {
            let _ = flickdash_platform::activate_application(&previous.id);
        }
    }
    let _ = app.emit("launcher://hidden", ());
}

fn toggle_window(app: &AppHandle) {
    let visible = app
        .get_webview_window("main")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    if visible {
        hide_window(app, true, true);
    } else {
        show_window(app);
    }
}

fn register_hotkey(app: &AppHandle) -> Result<(), String> {
    let shortcut = Shortcut::new(Some(Modifiers::ALT), Code::Space);
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                eprintln!("flickdash: global shortcut pressed");
                toggle_window(app);
            }
        })
        .map_err(|error| error.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let state = AppState::initialize(&handle)?;
            app.manage(state);
            plugin::install_sink(&handle);
            let selftest_enabled = std::env::var_os("FLICKDASH_SELFTEST").is_some();
            if !selftest_enabled {
                if let Err(error) = register_hotkey(&handle) {
                    eprintln!("flickdash: global shortcut unavailable: {error}");
                    if let Ok(mut guard) = app.state::<AppState>().hotkey_error.lock() {
                        *guard = Some(error.clone());
                    }
                    let _ = handle.emit(
                        "launcher://notice",
                        Notice {
                            title: "Global shortcut unavailable".to_string(),
                            message: format!(
                                "Alt+Space is already taken by another app: {error}"
                            ),
                        },
                    );
                }
            }
            let scan_handle = handle.clone();
            std::thread::spawn(move || {
                let _ = state::rebuild_index(&scan_handle);
            });
            if selftest_enabled {
                selftest::run(handle.clone());
            } else if std::env::var_os("FLICKDASH_SHOW_ON_START").is_some() {
                show_window(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::activate,
            commands::hide,
            commands::rescan,
            commands::plugin_dispatch,
            commands::plugin_pop,
            commands::plugin_stop,
            commands::diagnostics,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(false) = event {
                let app = window.app_handle();
                if plugin::session_active(app) {
                    return;
                }
                let state = app.state::<AppState>();
                let recently_shown = state
                    .shown_at
                    .lock()
                    .ok()
                    .and_then(|guard| *guard)
                    .map(|shown_at| shown_at.elapsed().unwrap_or_default() < BLUR_GRACE)
                    .unwrap_or(false);
                if !recently_shown {
                    hide_window(app, true, true);
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run flickdash");
}
