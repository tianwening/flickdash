mod autostart;
mod bookmarks;
mod browser_tabs;
mod command_hotkey;
mod commands;
mod hotkey;
mod icons;
mod import;
mod material;
mod node;
mod oauth_host;
mod plugin;
mod preferences;
mod secret_backend;
mod selftest;
mod settings_window;
mod state;
mod store_cmd;
#[cfg(test)]
mod test_support;
mod tools;
mod tray;
mod window_bridge;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[cfg(target_os = "macos")]
use tauri_nspanel::{tauri_panel, ManagerExt, WebviewWindowExt};

use crate::hotkey::HotkeyRegistry;
use crate::state::AppState;

const BLUR_GRACE: Duration = Duration::from_millis(300);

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
    let state = app.state::<AppState>();
    // The generation is the show number: it lets a measurement run pair every
    // report with the show it belongs to.
    let generation = state.show_generation.fetch_add(1, Ordering::SeqCst) + 1;
    eprintln!("flickdash: window shown (show {generation})");
    let own = state::own_identifier(app);
    let previous =
        flickdash_platform::frontmost_application().filter(|application| application.id != own);
    if let Ok(mut guard) = state.previous_app.lock() {
        *guard = previous;
    }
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
        #[cfg(target_os = "macos")]
        {
            if let Ok(panel) = app.get_webview_panel("main") {
                panel.show_and_make_key();
                let _ = window.set_focus();
                // The web view is the only view that can take the keyboard,
                // and it has to become the first responder *after* the panel
                // is key. `tao`'s `set_focus` only makes the window key, and
                // `tauri-nspanel` asks the content view, which is the wry
                // parent rather than the web view itself. Without this the
                // panel is visible but deaf from the second show on.
                focus_webview_with_retry(app);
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
            let _ = window.show();
            let _ = window.set_focus();
        }
        if let Ok(mut guard) = state.focus_wait_started_at.lock() {
            *guard = Some(Instant::now());
        }
    }
    let _ = app.emit(
        "launcher://shown",
        serde_json::json!({ "generation": generation }),
    );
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
fn focus_webview_with_retry(app: &AppHandle) {
    focus_webview_first_responder(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        for delay in [40u64, 120, 300] {
            std::thread::sleep(Duration::from_millis(delay));
            let retry = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                focus_webview_first_responder(&retry);
            });
        }
    });
}

pub fn hide_window(app: &AppHandle, restore_focus: bool, stop_session: bool) {
    eprintln!("flickdash: window hidden (restore_focus={restore_focus})");
    let state = app.state::<AppState>();
    let visible = app
        .get_webview_window("main")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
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
    #[cfg(target_os = "macos")]
    let (visible, focused) = if let Ok(panel) = app.get_webview_panel("main") {
        (panel.is_visible(), panel.as_panel().isKeyWindow())
    } else {
        let window = app.get_webview_window("main");
        (
            window
                .as_ref()
                .and_then(|window| window.is_visible().ok())
                .unwrap_or(false),
            window
                .as_ref()
                .and_then(|window| window.is_focused().ok())
                .unwrap_or(false),
        )
    };
    #[cfg(not(target_os = "macos"))]
    let (visible, focused) = {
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
    };
    if visible && focused {
        hide_window(app, true, true);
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

/// Default global shortcut. Changed from `alt+space` to avoid conflicting
/// with Raycast.
pub const DEFAULT_HOTKEY: &str = "cmd+space";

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
                    detail: format!("{next} is active but the old shortcut could not be released: {error}"),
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
fn place_on_builtin_if_requested(app: &AppHandle) -> bool {
    if std::env::var_os("FLICKDASH_WINDOW_BUILTIN").is_none() {
        return true;
    }
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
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

pub fn run() {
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
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_nspanel::init())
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
                        }
                        Err(error) => {
                            eprintln!("flickdash: could not create the panel: {error}");
                        }
                    }
                });
            }
            let state = AppState::initialize(&handle)?;
            let tools_state = tools::Tools::from_env();
            if let Ok(store) = state.store.lock() {
                tools_state.load_persisted_roots(&store);
            }
            app.manage(tools_state);
            app.manage(state);
            // The reports of an import live for the session only: an import is
            // one run, and a report that described it is not user data worth
            // persisting.
            app.manage(import::Reports::default());
            plugin::install_sink(&handle);
            install_test_trigger(&handle);
            let selftest_enabled = std::env::var_os("FLICKDASH_SELFTEST").is_some();
            if !selftest_enabled && !builtin_preview() {
                install_hotkey(&handle);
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
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bookmarks::bookmarks_search,
            bookmarks::bookmark_browsers,
            bookmarks::bookmark_open,
            store_cmd::store_get_config,
            store_cmd::store_search_extensions,
            store_cmd::store_verify_and_install_local,
            store_cmd::store_install_remote,
            store_cmd::store_uninstall_extension,
            command_hotkey::command_hotkeys_list,
            command_hotkey::command_hotkey_save,
            command_hotkey::command_hotkey_clear,
            commands::search,
            plugin::list_plugins,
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
            tools::snippet_list,
            tools::snippet_save,
            tools::snippet_remove,
            tools::snippet_expand,
            tools::file_search,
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
            tools::file_apply_changes_simulated,
            import::raycast_import_preview,
            import::raycast_import_pick_file,
            import::raycast_import_commit,
            import::raycast_import_report,
            autostart::autostart_status,
            autostart::autostart_set,
            commands::activate,
            commands::hide,
            commands::rescan,
            commands::plugin_dispatch,
            commands::plugin_pop,
            commands::plugin_stop,
            plugin::plugin_confirm_reply,
            commands::diagnostics,
            commands::command_icon,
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
            commands::settings_reveal_dir,
            commands::hotkey_set,
            commands::hotkey_get,
            commands::hotkey_status,
            commands::panel_material,
            commands::panel_material_set,
            commands::panel_material_apply,
            commands::set_keep_alive,
            commands::window_layout_commands,
            commands::window_layout_apply,
        ])
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let app = window.app_handle();
            match event {
                WindowEvent::Focused(true) => {
                    app.state::<AppState>()
                        .focused_since_show
                        .store(true, Ordering::Relaxed);
                }
                WindowEvent::Focused(false) => {
                    if plugin::session_active(app) {
                        return;
                    }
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
                    if state.keep_alive.load(Ordering::Relaxed) {
                        eprintln!("flickdash: window lost focus, staying (keep alive)");
                        return;
                    }
                    state.focused_since_show.store(false, Ordering::Relaxed);
                    let recently_shown = state
                        .shown_at
                        .lock()
                        .ok()
                        .and_then(|guard| *guard)
                        .map(|shown_at| shown_at.elapsed() < BLUR_GRACE)
                        .unwrap_or(false);
                    if !recently_shown {
                        let own_id = state::own_identifier(app);
                        if flickdash_platform::should_dismiss_on_blur(&own_id) {
                            eprintln!("flickdash: window lost focus, hiding");
                            hide_window(app, true, true);
                        } else {
                            eprintln!("flickdash: window lost focus, staying (transient blur)");
                        }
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
                // Stop the plugin runtime before the process goes away so a
                // Node child is never left orphaned.
                handle.state::<AppState>().plugin_host.shutdown();
            }
        });
}
