mod autostart;
mod bookmarks;
mod browser_bridge;
mod browser_tabs;
mod color_picker;
mod color_picker_helper;
mod color_picker_hud;
mod color_picker_protocol;
mod command_hotkey;
mod commands;
mod favicon;
mod file_content_index;
mod file_contents;
mod file_paging;
mod high_refresh;
mod hotkey;
mod icons;
mod import;
mod material;
mod native_strings;
mod network;
mod node;
mod note_window;
mod oauth_host;
mod packages;
mod plugin;
mod preferences;
mod preview_media;
mod preview_window;
mod screenshot_search;
mod scripts;
mod secret_backend;
mod selftest;
mod settings_window;
mod state;
mod store_cmd;
#[cfg(test)]
mod test_support;
mod tools;
mod tray;
mod video_posters;
mod webview_suspend;
mod window_bridge;
mod workspaces;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
use tauri_nspanel::{tauri_panel, ManagerExt, WebviewWindowExt};

use crate::hotkey::HotkeyRegistry;
use crate::state::AppState;

const BLUR_GRACE: Duration = Duration::from_millis(150);

// The panel class of the launcher window on macOS.
//
// The window is a real `NSPanel`, so showing it does not take the
// application activation away from the app the user was working in: the
// traffic lights of that app keep their colour and its window shadow is
// untouched. The panel still takes the keyboard, so the search field and
// the Chinese input method work as usual.
#[cfg(target_os = "macos")]
tauri_panel! {
    panel!(FlickdashPanel {
        config: {
            can_become_key_window: true,
            is_floating_panel: true,
            becomes_key_only_if_needed: false
        }
    })
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    /// A stable message key. The front end renders the localized text.
    pub code: String,
    /// Technical detail for the log; never shown as a sentence.
    pub detail: String,
}

pub fn show_window(app: &AppHandle) {
    if !place_on_builtin_if_requested(app) {
        return;
    }
    stop_outside_dismiss_monitor(app);
    app.state::<tools::Tools>().cancel_file_doze();
    let state = app.state::<AppState>();
    // The generation is the show number: it lets a measurement run pair every
    // report with the show it belongs to.
    let generation = state.show_generation.fetch_add(1, Ordering::SeqCst) + 1;
    eprintln!("flickdash: window shown (show {generation})");
    let own = state::own_identifier(app);
    let previous =
        flickdash_platform::frontmost_application().filter(|application| application.id != own);
    let previous_app_name = previous
        .as_ref()
        .map(|application| application.name.clone())
        .filter(|name| !name.is_empty());
    let previous_pid = if previous.is_some() {
        flickdash_platform::frontmost_application_pid().filter(|pid| *pid != std::process::id())
    } else {
        None
    };
    if let Ok(mut target) = state.paste_window.lock() {
        *target = previous_pid.and_then(|pid| {
            previous
                .as_ref()?
                .id
                .parse::<u64>()
                .ok()
                .map(|id| (generation, pid, id))
        });
    }
    if let Ok(mut guard) = state.previous_app.lock() {
        *guard = previous;
    }
    if let Ok(mut guard) = state.previous_pid.lock() {
        *guard = previous_pid;
    }
    #[cfg(target_os = "macos")]
    let initial_input_focused = false;
    #[cfg(not(target_os = "macos"))]
    let initial_input_focused =
        previous_pid.is_some_and(flickdash_platform::selection::has_focused_text_input_for_pid);
    state
        .previous_input_focused
        .store(initial_input_focused, Ordering::Relaxed);
    if let Ok(mut guard) = state.shown_at.lock() {
        *guard = Some(Instant::now());
    }
    if let Ok(mut guard) = state.ready_generation.lock() {
        *guard = None;
    }
    state.focused_since_show.store(false, Ordering::Relaxed);
    // The flag belongs to the show that just ended: a new panel starts with
    // the normal rule that a focus loss dismisses it.
    state.keep_alive.store(false, Ordering::Relaxed);
    if let Some(window) = app.get_webview_window("main") {
        if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none() {
            if let Some(origin) = std::env::var_os("FLICKDASH_WINDOW_ORIGIN") {
                let origin = origin.to_string_lossy();
                if let Some((x, y)) = origin.split_once(',') {
                    if let (Ok(x), Ok(y)) = (x.trim().parse::<f64>(), y.trim().parse::<f64>()) {
                        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
                    }
                }
            }
        }
        // The panel belongs in the middle of the screen the user is working
        // on. A panel that already sits on that screen keeps the place it was
        // dragged to.
        #[cfg(target_os = "macos")]
        if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none()
            && std::env::var_os("FLICKDASH_WINDOW_ORIGIN").is_none()
        {
            match window.ns_window() {
                Ok(pointer) => {
                    if let Err(error) = flickdash_platform::center_on_pointer(pointer) {
                        eprintln!("flickdash: could not place the panel: {error}");
                    }
                }
                Err(error) => {
                    eprintln!("flickdash: no native window to place: {error}");
                }
            }
        }
        // Windows has no per-screen placement yet: the window is centred once
        // and then keeps the position the user dragged it to.
        #[cfg(not(target_os = "macos"))]
        if generation == 1 && std::env::var_os("FLICKDASH_WINDOW_ORIGIN").is_none() {
            let _ = window.center();
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(panel) = app.get_webview_panel("main") {
                panel.show_and_make_key();
                // Do not call `window.set_focus()` here: on macOS `tao` activates
                // the whole application, which steals focus away from the target
                // input box. `show_and_make_key()` keeps the panel non-activating,
                // and the web view becomes first responder *after* the panel is
                // key because `tauri-nspanel` only focuses the wry parent view.
                focus_webview_with_retry(app, generation);
                if std::env::var_os("FLICKDASH_DEBUG").is_some() {
                    eprintln!(
                        "flickdash: debug panel key={} visible={}",
                        panel.as_panel().isKeyWindow(),
                        panel.is_visible()
                    );
                }
            } else {
                let _ = window.show();
                let _ = window.set_focus();
            }
            if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_some() {
                if let Err(error) = flickdash_platform::activate_self() {
                    eprintln!("flickdash: could not activate application: {error}");
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            webview_suspend::on_show(app);
            let _ = window.show();
            let _ = window.set_focus();
        }
        if let Ok(mut guard) = state.focus_wait_started_at.lock() {
            *guard = Some(Instant::now());
        }
    }
    let _ = app.emit(
        "launcher://shown",
        serde_json::json!({
            "generation": generation,
            "inputFocused": initial_input_focused,
            "previousAppName": previous_app_name,
        }),
    );
    #[cfg(target_os = "macos")]
    if let Some(pid) = previous_pid {
        let handle = app.clone();
        std::thread::spawn(move || {
            let window = flickdash_platform::window_ops::list_windows(true)
                .ok()
                .and_then(|windows| windows.into_iter().find(|w| w.pid == pid));
            if let Ok(mut target) = handle.state::<AppState>().paste_window.lock() {
                if handle
                    .state::<AppState>()
                    .show_generation
                    .load(Ordering::SeqCst)
                    == generation
                {
                    *target = window.map(|w| (generation, pid, w.id));
                }
            }
            let focused = flickdash_platform::selection::has_focused_text_input_for_pid(pid);
            let state = handle.state::<AppState>();
            if state.show_generation.load(Ordering::SeqCst) == generation {
                state
                    .previous_input_focused
                    .store(focused, Ordering::Relaxed);
                let _ = handle.emit(
                    "launcher://input-focus",
                    serde_json::json!({
                        "generation": generation,
                        "focused": focused,
                    }),
                );
            }
        });
    }
    if let Ok(mut guard) = state.emitted_at.lock() {
        *guard = Some(Instant::now());
    };
}

/// Hands the keyboard to the web view of the launcher panel.
///
/// The wry web view becomes the first responder exactly once, while the
/// window is created. Every later show has to do it again, otherwise the
/// panel is visible but no key ever reaches the search field.
#[cfg(target_os = "macos")]
fn focus_webview_first_responder(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.with_webview(|webview| {
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::{NSResponder, NSWindow};
        unsafe {
            let responder: &NSResponder = &*(webview.inner() as *const NSResponder);
            let ns_window: &NSWindow = &*(webview.ns_window() as *const NSWindow);
            let accepted = ns_window.makeFirstResponder(Some(responder));
            if std::env::var_os("FLICKDASH_DEBUG").is_some() {
                let current = ns_window.firstResponder().map(|first| {
                    let any: &AnyObject = &*(Retained::as_ptr(&first) as *const AnyObject);
                    String::from_utf8_lossy(any.class().name().to_bytes()).into_owned()
                });
                eprintln!(
                    "flickdash: webview first responder accepted={accepted} current={current:?}"
                );
            }
        }
    });
}

/// Hands the keyboard to the web view and keeps asking for it.
///
/// Activating the application is asynchronous, and the activation can take
/// the first responder back from the web view. The last attempt therefore
/// has to happen after the activation has settled.
#[cfg(target_os = "macos")]
fn focus_webview_with_retry(app: &AppHandle, generation: u64) {
    focus_webview_first_responder(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        for delay in [40u64, 120, 300] {
            std::thread::sleep(Duration::from_millis(delay));
            let state = handle.state::<AppState>();
            if state.show_generation.load(Ordering::SeqCst) != generation {
                break;
            }
            let still_shown = state
                .shown_at
                .lock()
                .ok()
                .and_then(|guard| *guard)
                .is_some();
            if !still_shown {
                break;
            }
            let retry = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                let retry_state = retry.state::<AppState>();
                if retry_state.show_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                let (visible, focused) = main_window_visibility_and_focus(&retry);
                if !visible || !focused {
                    return;
                }
                focus_webview_first_responder(&retry);
            });
        }
    });
}

pub(crate) fn main_window_visibility_and_focus(app: &AppHandle) -> (bool, bool) {
    #[cfg(target_os = "macos")]
    if let Ok(panel) = app.get_webview_panel("main") {
        return (panel.is_visible(), panel.as_panel().isKeyWindow());
    }
    let window = app.get_webview_window("main");
    let visible = window
        .as_ref()
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let focused = window
        .as_ref()
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false);
    (visible, focused)
}

fn stop_outside_dismiss_monitor(app: &AppHandle) {
    flickdash_platform::stop_outside_dismiss_monitor();
    let _ = app.run_on_main_thread(flickdash_platform::stop_outside_dismiss_monitor);
}

fn arm_outside_dismiss_monitor(app: &AppHandle, own_id: String) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    #[cfg(target_os = "macos")]
    let raw_window = window.ns_window().unwrap_or(std::ptr::null_mut());
    #[cfg(target_os = "windows")]
    let raw_window = window
        .hwnd()
        .map(|hwnd| hwnd.0)
        .unwrap_or(std::ptr::null_mut());
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let raw_window = std::ptr::null_mut();

    let previous_app_id = app
        .state::<AppState>()
        .previous_app
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|entry| entry.id.clone()));
    let dismiss_app = app.clone();
    flickdash_platform::start_outside_dismiss_monitor(
        raw_window,
        own_id,
        previous_app_id,
        move || {
            let handle = dismiss_app.clone();
            let _ = dismiss_app.run_on_main_thread(move || {
                let state = handle.state::<AppState>();
                if state.native_dialog_depth.load(Ordering::Relaxed) > 0
                    || state.keep_alive.load(Ordering::Relaxed)
                {
                    return;
                }
                eprintln!("flickdash: outside interaction after transient blur, hiding");
                hide_window(&handle, false, true);
            });
        },
    );
}

pub(crate) fn on_native_dialog_closed(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = handle.state::<AppState>();
        if state.native_dialog_depth.load(Ordering::SeqCst) > 0 {
            return;
        }
        let (visible, focused) = main_window_visibility_and_focus(&handle);
        if visible && !focused {
            let own_id = state::own_identifier(&handle);
            arm_outside_dismiss_monitor(&handle, own_id);
        }
    });
}

pub fn hide_window(app: &AppHandle, restore_focus: bool, stop_session: bool) {
    eprintln!("flickdash: window hidden (restore_focus={restore_focus})");
    stop_outside_dismiss_monitor(app);
    let state = app.state::<AppState>();
    if let Ok(mut pending) = state.pending_system.lock() {
        *pending = None;
    }
    let (visible, _) = main_window_visibility_and_focus(app);
    let shown = state
        .shown_at
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some();
    if !visible && !shown {
        // Already hidden. Hiding again would restore focus a second time.
        return;
    }
    if stop_session {
        plugin::stop_active_session(app);
    }
    flickdash_platform::drag_guides_end();
    persist_panel_positions(app);
    #[cfg(target_os = "macos")]
    {
        if let Ok(panel) = app.get_webview_panel("main") {
            panel.hide();
        } else if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    if let Ok(mut guard) = state.shown_at.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = state.hotkey_pressed_at.lock() {
        *guard = None;
    }
    state.focused_since_show.store(false, Ordering::Relaxed);
    state.keep_alive.store(false, Ordering::Relaxed);
    state.previous_input_focused.store(false, Ordering::Relaxed);
    let previous = state
        .previous_app
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if restore_focus {
        if let Some(previous) = previous {
            #[cfg(target_os = "macos")]
            let already_frontmost = flickdash_platform::frontmost_application()
                .map(|current| current.id == previous.id)
                .unwrap_or(false);
            #[cfg(not(target_os = "macos"))]
            let already_frontmost = false;
            if !already_frontmost {
                let _ = flickdash_platform::activate_application(&previous.id);
            }
        }
    }
    let _ = app.emit("launcher://hidden", ());
    webview_suspend::on_hide(app);
    app.state::<tools::Tools>().schedule_file_doze();
}

fn persist_panel_positions(_app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let entries = flickdash_platform::snapshot_panel_positions();
        if entries.is_empty() {
            return;
        }
        let Ok(value) = serde_json::to_string(&entries) else {
            return;
        };
        let app = _app.clone();
        std::thread::spawn(move || {
            let state = app.state::<AppState>();
            let Ok(store) = state.store.lock() else {
                return;
            };
            let _ = store.set_setting(state::PANEL_POSITIONS_SETTING, &value);
        });
    }
}

fn toggle_window(app: &AppHandle) {
    let (visible, focused) = main_window_visibility_and_focus(app);
    if visible {
        hide_window(app, focused, true);
    } else {
        show_window(app);
    }
}

/// Test-only trigger used by `scripts/latency-run.sh`.
///
/// Touching the file toggles the panel exactly like the global shortcut does,
/// including the same latency timestamp. It is only installed when
/// `FLICKDASH_TEST_TRIGGER` names a path, so normal builds have no such hook.
fn install_test_trigger(app: &AppHandle) {
    let Some(path) = std::env::var_os("FLICKDASH_TEST_TRIGGER") else {
        return;
    };
    let path = std::path::PathBuf::from(path);
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("flickdash-test-trigger".into())
        .spawn(move || {
            let stamp = |path: &std::path::Path| {
                std::fs::metadata(path)
                    .ok()
                    .and_then(|meta| meta.modified().ok())
            };
            let mut last = stamp(&path);
            loop {
                std::thread::sleep(Duration::from_millis(5));
                let current = stamp(&path);
                if current == last {
                    continue;
                }
                last = current;
                eprintln!("flickdash: test trigger fired");
                let owner = handle.clone();
                let action = handle.clone();
                let _ = owner.run_on_main_thread(move || {
                    if let Ok(mut guard) = action.state::<AppState>().hotkey_pressed_at.lock() {
                        *guard = Some(Instant::now());
                    }
                    toggle_window(&action);
                });
            }
        });
    if let Err(error) = spawned {
        eprintln!("flickdash: test trigger unavailable: {error}");
    } else {
        eprintln!("flickdash: test trigger ready");
    }
}

/// Default global shortcut.
///
/// On macOS it is the familiar `cmd+space`. Windows reserves `Win+Space`
/// (which `cmd+space` parses to there) for switching the input language, so
/// the default is `ctrl+space` instead.
#[cfg(target_os = "macos")]
pub const DEFAULT_HOTKEY: &str = "cmd+space";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_HOTKEY: &str = "ctrl+space";

fn register_hotkey(app: &AppHandle, spec: &str) -> Result<(), String> {
    let (modifiers, code) = hotkey::parse(spec)?;
    let shortcut = Shortcut::new(Some(modifiers), code);
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                eprintln!("flickdash: global shortcut pressed");
                if let Ok(mut guard) = app.state::<AppState>().hotkey_pressed_at.lock() {
                    *guard = Some(Instant::now());
                }
                toggle_window(app);
            }
        })
        .map_err(|error| error.to_string())
}

struct TauriHotkeyRegistry<'a>(&'a AppHandle);

impl hotkey::HotkeyRegistry for TauriHotkeyRegistry<'_> {
    fn register(&mut self, spec: &str) -> Result<(), String> {
        register_hotkey(self.0, spec)
    }

    fn unregister(&mut self, spec: &str) -> Result<(), String> {
        let (modifiers, code) = hotkey::parse(spec)?;
        self.0
            .global_shortcut()
            .unregister(Shortcut::new(Some(modifiers), code))
            .map_err(|error| error.to_string())
    }
}

/// Replaces the registered global shortcut. The new shortcut is registered
/// before the old one is released, so a rejected shortcut leaves the previous
/// hotkey working.
pub fn apply_hotkey(app: &AppHandle, spec: &str) -> Result<String, String> {
    if builtin_preview() {
        return Err("error.hotkey.preview_disabled".into());
    }
    let previous = state::hotkey_spec(app);
    let mut registry = TauriHotkeyRegistry(app);
    let change = match hotkey::switch(&mut registry, &previous, spec) {
        Ok(change) => change,
        Err(error) => {
            let _ = app.emit(
                "launcher://notice",
                Notice {
                    code: "notice.hotkey_unavailable".to_string(),
                    detail: format!("{spec} failed to register: {error}; {previous} stays active"),
                },
            );
            return Err(error);
        }
    };
    match &change {
        hotkey::HotkeyChange::Unchanged(current) => Ok(current.clone()),
        hotkey::HotkeyChange::Changed { next, .. } => {
            if let Err(error) = state::set_hotkey_spec(app, next) {
                // The new shortcut was registered but could not be stored.
                // It has to be released again, otherwise two shortcuts would
                // be active.
                if let Some(rollback_error) = hotkey::rollback(&mut registry, &change) {
                    let _ = app.emit(
                        "launcher://notice",
                        Notice {
                            code: "notice.hotkey_rollback_failed".to_string(),
                            detail: format!("{error}; {next} may stay active: {rollback_error}"),
                        },
                    );
                    return Err(error);
                }
                return Err(error);
            }
            // The old shortcut could not be released. The new one stays
            // active, the failure is only reported.
            if let Some(error) = hotkey::commit(&mut registry, &change) {
                let _ = app.emit(
                    "launcher://notice",
                    Notice {
                        code: "notice.hotkey_not_released".to_string(),
                        detail: format!(
                            "{next} is active but the old shortcut could not be released: {error}"
                        ),
                    },
                );
            }
            if let Ok(mut guard) = app.state::<AppState>().hotkey_error.lock() {
                *guard = None;
            }
            state::set_registered_hotkey(app, Some(next.clone()));
            Ok(next.clone())
        }
    }
}

/// Registers the stored shortcut at startup. A malformed or taken value falls
/// back to the default shortcut so the app always keeps a way in.
fn install_hotkey(app: &AppHandle) {
    let stored = state::hotkey_spec(app);
    let mut registry = TauriHotkeyRegistry(app);
    if registry.register(&stored).is_ok() {
        state::set_registered_hotkey(app, Some(stored));
        return;
    }
    if stored != DEFAULT_HOTKEY && registry.register(DEFAULT_HOTKEY).is_ok() {
        let _ = state::set_hotkey_spec(app, DEFAULT_HOTKEY);
        state::set_registered_hotkey(app, Some(DEFAULT_HOTKEY.to_string()));
        let _ = app.emit(
            "launcher://notice",
            Notice {
                code: "notice.hotkey_restored".to_string(),
                detail: format!("{stored} was unavailable, {DEFAULT_HOTKEY} is used instead"),
            },
        );
        return;
    }
    let message = format!("{stored} is taken by another app or malformed");
    eprintln!("flickdash: global shortcut unavailable: {message}");
    state::set_registered_hotkey(app, None);
    if let Ok(mut guard) = app.state::<AppState>().hotkey_error.lock() {
        *guard = Some(message.clone());
    }
    let _ = app.emit(
        "launcher://notice",
        Notice {
            code: "notice.hotkey_unavailable_global".to_string(),
            detail: message,
        },
    );
}

fn builtin_preview() -> bool {
    std::env::var_os("FLICKDASH_BUILTIN_PREVIEW").is_some()
}

/// Moves the panel onto the built-in display before it is shown when
/// `FLICKDASH_WINDOW_BUILTIN=1`. If the built-in display cannot be identified
/// or the window does not fit, the show is cancelled instead of risking a
/// window on the main display.
pub(crate) fn place_window_on_builtin_if_requested(window: &tauri::WebviewWindow) -> bool {
    if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none() {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        let pointer = match window.ns_window() {
            Ok(pointer) => pointer,
            Err(error) => {
                eprintln!("flickdash: no native window for built-in placement: {error}");
                return false;
            }
        };
        match flickdash_platform::place_on_builtin(pointer) {
            Ok((x, y, width, height)) => {
                eprintln!(
                    "flickdash: panel placed on built-in display at ({x:.0}, {y:.0}) {width:.0}x{height:.0}"
                );
                true
            }
            Err(error) => {
                eprintln!("flickdash: refusing to show the window: {error}");
                false
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        true
    }
}

fn place_on_builtin_if_requested(app: &AppHandle) -> bool {
    if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none() {
        return true;
    }
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    place_window_on_builtin_if_requested(&window)
}

pub fn run() {
    if let Some(code) = color_picker_helper::run_if_requested() {
        std::process::exit(code);
    }
    if let Some(code) = flickdash_platform::file_contents::run_windows_search_helper_if_requested()
    {
        std::process::exit(code);
    }
    if let Some(code) = flickdash_platform::file_text::run_pdf_text_helper_if_requested() {
        std::process::exit(code);
    }
    if let Some(code) = flickdash_platform::screenshot_ocr::run_ocr_helper_if_requested() {
        std::process::exit(code);
    }
    if let Some(code) = flickdash_platform::thumbnails::run_thumbnail_helper_if_requested() {
        std::process::exit(code);
    }
    // macOS may silently kill an idle app that has no visible windows, which
    // would leave the launcher dead but its global shortcut registered.
    flickdash_platform::keep_alive_when_idle();
    let mut context = tauri::generate_context!();
    let builder = tauri::Builder::default();
    if builtin_preview() {
        if !cfg!(target_os = "macos")
            || std::env::var_os("FLICKDASH_DATA_DIR").is_none()
            || std::env::var_os("FLICKDASH_SELFTEST").is_some()
        {
            eprintln!("Preview requires macOS and isolated data without selftest");
            return;
        }
        for window in &mut context.config_mut().app.windows {
            window.visible = false;
            window.focus = false;
            window.focusable = false;
        }
    }
    let builder = builder
        .register_asynchronous_uri_scheme_protocol(
            preview_media::MEDIA_SCHEME,
            |ctx, request, responder| {
                let app = ctx.app_handle().clone();
                std::thread::spawn(move || {
                    responder.respond(preview_media::handle(&app, &request));
                });
            },
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    // The panel plugin only exists on macOS, so it is registered there only.
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    builder
        .setup(|app| {
            let handle = app.handle().clone();
            // A launcher lives in the background. Without this macOS treats it
            // as a normal windowed app and ends the process once its only
            // window hides, which kills the global shortcut with it.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            // Turn the launcher window into a real `NSPanel`. Showing a
            // panel does not activate the application, so the app the user
            // was working in keeps its focus ring and its window shadow.
            #[cfg(target_os = "macos")]
            {
                let panel_handle = app.handle().clone();
                let _ = panel_handle.clone().run_on_main_thread(move || {
                    let Some(window) = panel_handle.get_webview_window("main") else {
                        return;
                    };
                    match window.to_panel::<FlickdashPanel>() {
                        Ok(panel) => {
                            let _ = panel.add_style_mask(
                                tauri_nspanel::StyleMask::empty()
                                    .nonactivating_panel()
                                    .value(),
                            );
                            panel.set_hides_on_deactivate(false);
                            panel.set_level(i64::from(tauri_nspanel::PanelLevel::Floating));
                            // Built-in-screen diagnostics depend on an isolated Space.
                            if !builtin_preview()
                                && std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none()
                            {
                                flickdash_platform::configure_launcher_spaces(panel.as_panel());
                            }
                        }
                        Err(error) => {
                            eprintln!("flickdash: could not create the panel: {error}");
                        }
                    }
                });
            }
            let state = AppState::initialize(&handle)?;
            let tools_state = tools::Tools::from_env();
            let mut file_preferences_loaded = false;
            if let Ok(store) = state.store.lock() {
                file_preferences_loaded = tools_state.load_persisted_roots(&store).is_ok();
                #[cfg(target_os = "macos")]
                if let Some(raw) = store
                    .get_setting(state::PANEL_POSITIONS_SETTING)
                    .ok()
                    .flatten()
                {
                    if let Ok(entries) = serde_json::from_str::<Vec<([f64; 4], [f64; 2])>>(&raw) {
                        flickdash_platform::restore_panel_positions(&entries);
                    }
                }
            }
            app.manage(tools_state);
            app.manage(state);
            high_refresh::apply_stored(&handle);
            if file_preferences_loaded {
                tools::Tools::bootstrap_files(handle.clone());
            } else {
                let _ = handle.emit("launcher://notice", Notice {code:"error.read_failed".into(),detail:String::new()});
            }
            // The reports of an import live for the session only: an import is
            // one run, and a report that described it is not user data worth
            // persisting.
            app.manage(import::Reports::default());
            app.manage(packages::PackageTaskState::default());
            plugin::install_sink(&handle);
            install_test_trigger(&handle);
            let selftest_enabled = std::env::var_os("FLICKDASH_SELFTEST").is_some();
            if !selftest_enabled && !builtin_preview() {
                install_hotkey(&handle);
                command_hotkey::install_command_hotkeys(&handle);
                if !handle.state::<AppState>().simulated_clipboard {
                    tools::start_clipboard_watcher(handle.clone());
                }
            }
            // The material is applied once at startup, so the first reveal
            // already shows the right surface.
            let material_handle = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                let _ = crate::commands::apply_stored_material(&material_handle);
            });
            // The tray icon is off by default on both axes: the `tray`
            // feature is not compiled into the release build, and even with
            // it the stored setting must say "true". Takes effect at the next
            // start; runtime enabling is intentionally not wired yet.
            tray::install_if_enabled(&handle);
            let scan_handle = handle.clone();
            std::thread::spawn(move || {
                let _ = state::rebuild_index(&scan_handle);
            });
            if builtin_preview() {
                #[cfg(target_os = "macos")]
                {
                    let window = handle.get_webview_window("main").ok_or("missing window")?;
                    if let Err(error) = flickdash_platform::preview_builtin(window.ns_window()?) {
                        eprintln!("Preview stopped: {error}");
                        handle
                            .state::<AppState>()
                            .quitting
                            .store(true, Ordering::Relaxed);
                        handle.exit(1);
                    }
                }
            } else if selftest_enabled {
                selftest::run(handle.clone());
            } else if std::env::var_os("FLICKDASH_SHOW_ON_START").is_some() {
                show_window(&handle);
            } else {
                webview_suspend::on_hide(&handle);
                handle.state::<tools::Tools>().schedule_file_doze();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bookmarks::bookmarks_search,
            bookmarks::bookmark_browsers,
            bookmarks::bookmark_open,
            browser_bridge::browser_status,
            browser_bridge::browser_tabs_search,
            browser_bridge::browser_tab_activate,
            browser_bridge::browser_tab_close,
            browser_bridge::browser_host_install,
            browser_bridge::browser_host_uninstall,
            browser_bridge::browser_forget,
            browser_bridge::browser_allow,
            browser_bridge::browser_set_nickname,
            browser_bridge::browser_set_blocked_sites,
            store_cmd::store_get_config,
            store_cmd::store_fetch_registry,
            store_cmd::store_search_extensions,
            store_cmd::store_verify_and_install_local,
            store_cmd::store_install_remote,
            store_cmd::store_uninstall_extension,
            command_hotkey::command_hotkeys_list,
            command_hotkey::command_hotkey_save,
            command_hotkey::command_hotkey_clear,
            commands::search,
            commands::commands_list,
            commands::command_details,
            commands::app_control,
            plugin::list_plugins,
            plugin::plugin_permissions,
            plugin::plugin_set_permission,
            plugin::install_plugin,
            plugin::pick_plugin_source,
            plugin::inspect_local_plugin,
            plugin::install_plugin_and_enable,
            plugin::set_plugin_enabled,
            plugin::uninstall_plugin,
            preferences::plugin_preferences,
            plugin::plugin_preferences_manifest,
            tools::tools_status,
            tools::clip_history,
            tools::clip_image_preview,
            tools::clip_restore_and_paste,
            tools::clip_write_and_paste_if_focused,
            tools::clip_write_and_paste,
            tools::snippet_list,
            tools::snippet_save,
            tools::snippet_remove,
            tools::snippet_expand,
            tools::file_search,
            file_contents::file_content_search,
            screenshot_search::screenshots_search,
            tools::layout_preview,
            tools::clip_privacy_get,
            tools::clip_privacy_set,
            tools::clip_privacy_pause,
            tools::clip_admit_simulated,
            tools::clip_apply_retention,
            tools::file_roots_add_canonical,
            tools::file_roots_list,
            tools::file_roots_remove,
            tools::file_roots_pick,
            tools::file_open,
            tools::file_reveal,
            tools::file_preview_image,
            tools::file_preview_text,
            tools::file_preview_document,
            video_posters::file_video_poster,
            tools::file_apply_changes_simulated,
            import::raycast_import_preview,
            import::raycast_import_pick_file,
            import::raycast_import_commit,
            import::raycast_import_report,
            autostart::autostart_status,
            autostart::autostart_set,
            commands::activate,
            commands::system_confirm_reply,
            commands::hide,
            commands::clip_write,
            commands::rescan,
            commands::plugin_dispatch,
            commands::plugin_pop,
            commands::plugin_stop,
            plugin::plugin_confirm_reply,
            commands::diagnostics,
            commands::command_icon,
            favicon::favicon_fetch,
            commands::report_ready,
            commands::shown_generation,
            commands::alias_list,
            commands::alias_resolve,
            commands::alias_apply,
            commands::alias_remove,
            commands::link_list,
            commands::link_add,
            commands::link_update,
            commands::link_remove,
            commands::history_list,
            commands::history_remove,
            commands::history_clear,
            commands::tray_set_titles,
            commands::settings_get,
            commands::settings_set,
            commands::settings_open,
            commands::settings_close,
            commands::preview_open,
            commands::preview_close,
            commands::settings_reveal_dir,
            commands::notes_list,
            commands::favorites_list,
            commands::favorite_toggle,
            commands::favorites_reorder,
            commands::note_get,
            commands::note_create,
            commands::note_create_daily,
            commands::note_update,
            commands::note_set_pinned,
            commands::note_delete,
            commands::note_open,
            commands::note_close,
            commands::panel_set_height,
            commands::hotkey_set,
            commands::hotkey_get,
            commands::hotkey_status,
            commands::panel_material,
            commands::panel_material_set,
            commands::panel_material_apply,
            commands::set_keep_alive,
            commands::panel_start_drag,
            commands::window_layout_commands,
            commands::window_layout_screens,
            commands::window_layout_apply,
            workspaces::window_search,
            workspaces::window_activate,
            workspaces::window_minimize,
            workspaces::window_move,
            workspaces::workspace_list,
            workspaces::workspace_save,
            workspaces::workspace_restore,
            workspaces::workspace_remove,
            commands::window_open_accessibility_settings,
            commands::process_list,
            commands::process_kill,
            commands::process_icon,
            commands::system_metrics,
            commands::uninstall_list,
            commands::uninstall_run,
            packages::packages_snapshot,
            packages::packages_providers,
            packages::packages_action,
            packages::packages_tasks,
            packages::packages_start,
            packages::packages_cancel,
            packages::packages_dismiss_task,
            commands::apple_shortcuts_available,
            commands::apple_shortcuts_list,
            commands::apple_shortcuts_run,
            commands::apple_shortcuts_view,
            commands::powertoys_status,
            commands::powertoys_modules,
            commands::powertoys_set_module_enabled,
            commands::powertoys_light_switch_status,
            commands::powertoys_light_switch_toggle,
            commands::powertoys_light_switch_set_mode,
        ])
        .on_window_event(|window, event| {
            let app = window.app_handle();
            if window.label() != "main" {
                if window.label() == preview_window::PREVIEW_LABEL
                    && matches!(event, WindowEvent::Destroyed)
                {
                    preview_window::on_destroyed(app);
                    return;
                }
                if matches!(event, WindowEvent::Focused(true)) {
                    let state = app.state::<AppState>();
                    if state.native_dialog_depth.load(Ordering::Relaxed) == 0
                        && !state.keep_alive.load(Ordering::Relaxed)
                    {
                        hide_window(app, false, true);
                    }
                }
                return;
            }
            match event {
                WindowEvent::Focused(true) => {
                    app.state::<AppState>()
                        .focused_since_show
                        .store(true, Ordering::Relaxed);
                    flickdash_platform::stop_outside_dismiss_monitor();
                }
                WindowEvent::Moved(_) => {
                    #[cfg(target_os = "macos")]
                    if let Ok(pointer) = window.ns_window() {
                        flickdash_platform::drag_guides_update(pointer);
                    }
                    #[cfg(target_os = "windows")]
                    if let Ok(hwnd) = window.hwnd() {
                        flickdash_platform::drag_guides_update(hwnd.0);
                    }
                }
                WindowEvent::Focused(false) => {
                    let state = app.state::<AppState>();
                    // A blur before the window ever took focus is the tail of
                    // the activation race in `show_window`, not the user
                    // switching to another app. Hiding there closed the panel
                    // right after the shortcut was pressed.
                    if !state.focused_since_show.load(Ordering::Relaxed) {
                        return;
                    }
                    // The panel is busy: the user is typing, or the settings
                    // are open and a value has to be copied from another app.
                    // Losing the keyboard focus is not a dismissal then, and
                    // hiding the panel would throw the work away.
                    if state.keep_alive.load(Ordering::Relaxed)
                        || state.native_dialog_depth.load(Ordering::Relaxed) > 0
                    {
                        eprintln!("flickdash: window lost focus, staying (keep alive)");
                        return;
                    }
                    let recently_shown = state
                        .shown_at
                        .lock()
                        .ok()
                        .and_then(|guard| *guard)
                        .map(|shown_at| shown_at.elapsed() < BLUR_GRACE)
                        .unwrap_or(false);
                    let own_id = state::own_identifier(app);
                    let should_dismiss = flickdash_platform::should_dismiss_on_blur(&own_id);
                    if !recently_shown && should_dismiss {
                        eprintln!("flickdash: window lost focus, hiding");
                        hide_window(app, false, true);
                    } else {
                        eprintln!(
                            "flickdash: window lost focus, staying (recently_shown={recently_shown}, screenshot_active={})",
                            !should_dismiss
                        );
                        arm_outside_dismiss_monitor(app, own_id);
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    // The launcher has to stay resident. Closing the only
                    // window would end the app and with it the global
                    // shortcut, so treat a close request as "hide".
                    api.prevent_close();
                    hide_window(app, true, true);
                }
                _ => {}
            }
        })
        .build(context)
        .expect("failed to build flickdash")
        .run(|handle, event| {
            if std::env::var_os("FLICKDASH_DEBUG").is_some() {
                eprintln!("flickdash: run event {event:?}");
            }
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                let quitting = handle.state::<AppState>().quitting.load(Ordering::Relaxed);
                // `code` is set only for an explicit `app.exit(..)`; macOS asks
                // the app to terminate with `None` once its window hides.
                if !quitting && code.is_none() {
                    // macOS asks the application to terminate once its only
                    // window is hidden. A launcher has to stay resident so the
                    // global shortcut keeps working.
                    eprintln!("flickdash: refusing implicit exit, code={code:?}");
                    api.prevent_exit();
                    return;
                }
                eprintln!("flickdash: exit requested, code={code:?}");
            }
            if let tauri::RunEvent::Exit = event {
                color_picker::shutdown();
                flickdash_platform::file_text::shutdown_pdf_text_helper();
                flickdash_platform::screenshot_ocr::shutdown_ocr_helper();
                flickdash_platform::thumbnails::shutdown_thumbnail_helper();
                // Stop the plugin runtime before the process goes away so a
                // Node child is never left orphaned.
                handle.state::<AppState>().plugin_host.shutdown();
                handle.state::<packages::PackageTaskState>().shutdown();
            }
        });
}
