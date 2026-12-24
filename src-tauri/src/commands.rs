use std::collections::HashMap;
use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::state::{now_seconds, AppState};

/// Clipboard access goes through here so automated checks can run against an
/// in-memory clipboard (`FLICKDASH_CLIPBOARD=memory`) instead of the user's.
pub(crate) fn write_clipboard(
    app: &AppHandle,
    state: &AppState,
    text: String,
) -> Result<(), String> {
    if state.simulated_clipboard {
        if let Ok(mut mirror) = state.clipboard_mirror.lock() {
            *mirror = text;
            return Ok(());
        }
        return Err("clipboard mirror is poisoned".to_string());
    }
    app.clipboard()
        .write_text(text)
        .map_err(|error| error.to_string())
}

pub(crate) fn read_clipboard(app: &AppHandle, state: &AppState) -> Result<String, String> {
    if state.simulated_clipboard {
        return state
            .clipboard_mirror
            .lock()
            .map(|mirror| mirror.clone())
            .map_err(|_| "clipboard mirror is poisoned".to_string());
    }
    app.clipboard()
        .read_text()
        .map_err(|error| error.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub positions: Vec<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activation {
    pub kind: String,
    pub session_id: Option<String>,
    pub mode: Option<String>,
    pub hidden: bool,
}

fn kind_name(kind: CommandKind) -> &'static str {
    match kind {
        CommandKind::App => "app",
        CommandKind::Plugin => "plugin",
        CommandKind::Builtin => "builtin",
        CommandKind::Link => "link",
    }
}

fn record_use(state: &AppState, command_id: &str) -> Result<(), String> {
    let now = now_seconds();
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .record_use(command_id, now)
            .map_err(|error| error.to_string())?;
    }
    let mut usage = state
        .usage
        .write()
        .map_err(|_| "usage is poisoned".to_string())?;
    let entry = usage.entry(command_id.to_string()).or_insert((0, now));
    entry.0 += 1;
    entry.1 = now;
    Ok(())
}

/// Writes the query into the search history when the rules allow it.
///
/// The rules live in the core, so the interface and the backend agree on
/// what is worth remembering.
fn record_history(state: &AppState, kind: &str, command_id: &str, query: &str) {
    let enabled = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        match store.get_setting(crate::state::HISTORY_SETTING) {
            Ok(Some(value)) => value != "false",
            Ok(None) => true,
            Err(_) => return,
        }
    };
    if !flickdash_core::history::should_record(kind, command_id, query, enabled) {
        return;
    }
    let Ok(store) = state.store.lock() else {
        return;
    };
    let _ = store.record_search(query.trim(), now_seconds());
}

#[tauri::command]
pub fn search(state: State<'_, AppState>, query: String) -> Result<Vec<SearchResult>, String> {
    let apps_enabled = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting(crate::state::APPS_ENABLED_SETTING).ok().flatten())
        .map(|value| value != "false")
        .unwrap_or(true);
    let usage = state
        .usage
        .read()
        .map_err(|_| "usage is poisoned".to_string())?;
    let sensitivity = state
        .sensitivity
        .read()
        .map_err(|_| "sensitivity is poisoned".to_string())?
        .to_owned();
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;
    let results = index.search(&query, sensitivity, &usage, now_seconds(), 50);
    let mut items = results
        .into_iter()
        .filter(|item| apps_enabled || item.command.kind != CommandKind::App)
        .map(|item| SearchResult {
            id: item.command.id,
            kind: kind_name(item.command.kind).to_string(),
            title: item.command.title,
            subtitle: item.command.subtitle,
            positions: item.positions,
        })
        .collect::<Vec<_>>();
    if flickdash_core::calculator::looks_like_expression(&query) {
        if let Some(result) = flickdash_core::calculator::evaluate_text(&query) {
            items.insert(
                0,
                SearchResult {
                    id: format!("calculator:{query}"),
                    kind: "calculator".to_string(),
                    title: format!("= {result}"),
                    subtitle: Some(query.trim().to_string()),
                    positions: Vec::new(),
                },
            );
        }
    }
    Ok(items)
}

/// Runs a command.
///
/// The query that produced the result travels with the command, so the
/// backend decides whether the search belongs in the history. The interface
/// never writes the history itself.
#[tauri::command]
pub fn activate(
    app: AppHandle,
    state: State<'_, AppState>,
    command_id: String,
    query: Option<String>,
) -> Result<Activation, String> {
    if let Some(expression) = command_id.strip_prefix("calculator:") {
        let result = flickdash_core::calculator::evaluate_text(expression)
            .ok_or_else(|| format!("cannot evaluate {expression}"))?;
        write_clipboard(&app, &state, result)?;
        // A calculation is a copy action, not a search. It never becomes
        // part of the history.
        record_history(
            &state,
            "calculator",
            &command_id,
            query.as_deref().unwrap_or(""),
        );
        // The result is meant to be pasted, so the focus goes back to the
        // application the user came from.
        crate::hide_window(&app, true, true);
        return Ok(Activation {
            kind: "calculator".into(),
            session_id: None,
            mode: None,
            hidden: true,
        });
    }
    let command = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        index
            .find(&command_id)
            .cloned()
            .ok_or_else(|| format!("unknown command: {command_id}"))?
    };
    match command.payload {
        CommandPayload::App { path, .. } => {
            flickdash_platform::launch_application(&path).map_err(|error| error.to_string())?;
            record_use(&state, &command.id)?;
            record_history(&state, "app", &command.id, query.as_deref().unwrap_or(""));
            crate::hide_window(&app, false, true);
            Ok(Activation {
                kind: "app".into(),
                session_id: None,
                mode: None,
                hidden: true,
            })
        }
        CommandPayload::Link { target } => {
            // The target is checked again right before it is handed to the
            // system. A record that was written by an older version and
            // does not pass the rules never reaches the operating system.
            flickdash_core::link::open_validated(&target, |value| {
                flickdash_platform::open_target(value).map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string())?;
            record_use(&state, &command.id)?;
            record_history(&state, "link", &command.id, query.as_deref().unwrap_or(""));
            crate::hide_window(&app, false, true);
            Ok(Activation {
                kind: "link".into(),
                session_id: None,
                mode: None,
                hidden: true,
            })
        }
        CommandPayload::Plugin {
            extension,
            entry,
            mode,
            ..
        } => {
            let context = json!({
                "launchType": "userInitiated",
                "arguments": {},
                "extension": extension,
            });
            let session_id = state
                .plugin_host
                .start_session(&state, &extension, &entry, mode, context)
                .map_err(|error| error.to_string())?;
            record_use(&state, &command.id)?;
            record_history(
                &state,
                "plugin",
                &command.id,
                query.as_deref().unwrap_or(""),
            );
            // From now on this session is the newest one. Events of older
            // sessions are ignored.
            crate::state::note_session(&app, &session_id);
            {
                let mut active = state
                    .active_session
                    .lock()
                    .map_err(|_| "session state is poisoned".to_string())?;
                *active = Some(session_id.clone());
            }
            let hidden = mode == PluginMode::NoView;
            if hidden {
                crate::hide_window(&app, false, false);
            }
            Ok(Activation {
                kind: "plugin".into(),
                session_id: Some(session_id),
                mode: Some(mode.as_str().to_string()),
                hidden,
            })
        }
        CommandPayload::Builtin { action } => match action.as_str() {
            "rescan" => {
                crate::state::rebuild_index(&app)?;
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "quit" => {
                eprintln!("flickdash: quit builtin activated");
                crate::plugin::stop_active_session(&app);
                state
                    .quitting
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                app.exit(0);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            "settings" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = crate::settings_window::open(&app, None, None);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            "clear-history" => {
                // The store lock must be released before `record_use`, which
                // takes the same lock. Holding both would deadlock the command.
                {
                    let store = state
                        .store
                        .lock()
                        .map_err(|_| "store is poisoned".to_string())?;
                    store
                        .clear_search_history()
                        .map_err(|error| error.to_string())?;
                }
                record_use(&state, &command.id)?;
                // Clearing the history must not write itself back into it.
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = app.emit("launcher://history-cleared", ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            // A subview of the panel. The native side only says which one the
            // user asked for; what it shows is decided by the interface, and
            // the data itself comes from its own command.
            "clipboard-history" | "file-search" | "snippets" | "window-layout" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = app.emit(format!("launcher://{action}").as_str(), ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            // Bookmarks never enter search history or logs.
            "bookmarks" => {
                let _ = app.emit("launcher://bookmarks", ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "store" => {
                let _ = app.emit("launcher://store", ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            // The import is a page of the settings, because it needs a path and
            // a password field, and the panel has one input field only. The
            // event carries which page to open.
            "import" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = crate::settings_window::open(&app, Some("import".to_string()), None);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            action if action.starts_with("window.") => {
                flickdash_core::window_layout::LayoutCommand::parse(action).ok_or_else(|| {
                    format!("{}: {action}", crate::window_bridge::ERR_UNKNOWN_COMMAND)
                })?;
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = app.emit("launcher://window-command", action);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            action if action.starts_with("system.") => {
                let system_action = flickdash_platform::system::SystemAction::parse(action)
                    .ok_or_else(|| format!("error.system.unknown_command: {action}"))?;
                flickdash_platform::system::execute(system_action).map_err(|error| match error {
                    flickdash_platform::PlatformError::Unsupported(detail) => {
                        format!("error.system.unsupported: {detail}")
                    }
                    other => format!("error.system.action_failed: {other}"),
                })?;
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                crate::hide_window(&app, false, true);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            other => Err(format!("unsupported builtin action: {other}")),
        },
    }
}

#[tauri::command]
pub fn window_layout_commands() -> Vec<crate::window_bridge::WindowCommandDescriptor> {
    crate::window_bridge::list_window_layout_commands()
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRectInput {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLayoutResultView {
    pub applied: bool,
    pub dry_run: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
pub fn window_layout_apply(
    command_id: String,
    current_rect: WindowRectInput,
    previous_rect: Option<WindowRectInput>,
    screens: Vec<flickdash_core::window_layout::Screen>,
    insets: Option<flickdash_core::window_layout::Insets>,
    dry_run: Option<bool>,
) -> Result<WindowLayoutResultView, String> {
    let current = flickdash_platform::window_ops::WindowRect::new(
        current_rect.x,
        current_rect.y,
        current_rect.width,
        current_rect.height,
    );
    let previous = previous_rect.map(|rect| {
        flickdash_platform::window_ops::WindowRect::new(rect.x, rect.y, rect.width, rect.height)
    });
    let result = crate::window_bridge::plan_layout_command(
        flickdash_platform::window_ops::window_ops_enabled(dry_run),
        &screens,
        current,
        &command_id,
        previous,
        insets.unwrap_or_else(flickdash_core::window_layout::Insets::zero),
    )?;
    Ok(WindowLayoutResultView {
        applied: result.applied,
        dry_run: result.dry_run,
        x: result.target.x,
        y: result.target.y,
        width: result.target.width,
        height: result.target.height,
    })
}

#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::hide_window(&app, true, true);
}

/// Tells the native side that the panel must survive a focus loss.
///
/// A launcher normally disappears when the user clicks another app. That is
/// wrong while the user is in the middle of something: typing a path that
/// has to be copied from another app, or taking a screenshot with a global
/// shortcut that steals the keyboard focus. The web view knows when the
/// panel is busy with text entry, so it raises this flag.
#[tauri::command]
pub fn set_keep_alive(app: AppHandle, enabled: bool) {
    app.state::<AppState>()
        .keep_alive
        .store(enabled, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub fn rescan(app: AppHandle) -> Result<usize, String> {
    crate::state::rebuild_index(&app)
}

#[tauri::command]
pub fn plugin_dispatch(
    state: State<'_, AppState>,
    session_id: String,
    handler_id: String,
    args: Vec<Value>,
) -> Result<(), String> {
    state
        .plugin_host
        .dispatch(&session_id, &handler_id, args)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn plugin_pop(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    state
        .plugin_host
        .pop_navigation(&session_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn plugin_stop(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    state
        .plugin_host
        .stop_session(&session_id)
        .map_err(|error| error.to_string())?;
    if let Ok(mut guard) = state.active_session.lock() {
        if guard.as_deref() == Some(session_id.as_str()) {
            *guard = None;
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    pub index_size: usize,
    pub data_dir: String,
    pub plugin_dir: String,
    pub runtime_path: String,
    pub runtime_exists: bool,
    pub plugin_runtime_running: bool,
    pub platform: String,
    /// The CPU architecture the app runs on, for example `aarch64`.
    pub arch: String,
    pub version: String,
    pub hotkey_error: Option<String>,
    /// The shortcut that is registered with the system. It is empty when no
    /// shortcut could be registered.
    pub hotkey_registered: Option<String>,
    /// The number of icons that are kept in memory.
    pub icon_cache_size: usize,
    /// Milliseconds from the last global shortcut press to the moment the web
    /// view reported the input as ready.
    pub last_ready_ms: Option<f64>,
    /// Shows where the input never became ready in time. These are kept apart
    /// from the success samples.
    pub ready_failures: u64,
}

#[tauri::command]
pub fn diagnostics(app: AppHandle, state: State<'_, AppState>) -> Result<Diagnostics, String> {
    let index_size = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?
        .len();
    Ok(Diagnostics {
        index_size,
        data_dir: state.data_dir.to_string_lossy().to_string(),
        plugin_dir: state.plugin_dir.to_string_lossy().to_string(),
        runtime_path: state.runtime_path.to_string_lossy().to_string(),
        runtime_exists: state.runtime_path.exists(),
        plugin_runtime_running: state.plugin_host.is_running(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        hotkey_error: state
            .hotkey_error
            .lock()
            .ok()
            .and_then(|guard| guard.clone()),
        hotkey_registered: crate::state::registered_hotkey(&app),
        icon_cache_size: state.icon_cache.len(),
        last_ready_ms: state.last_ready_ms.lock().ok().and_then(|guard| *guard),
        ready_failures: state
            .ready_failures
            .load(std::sync::atomic::Ordering::Relaxed),
    })
}

/// Returns a data URL for an application icon.
///
/// The icon is extracted on the blocking pool, never on the window thread:
/// the panel's first paint asks for the icon of every visible result, and
/// while those run the window cannot hide or handle the next shortcut.
///
/// The work is kept small:
///
/// * Only a few extractions run at the same time.
/// * A request for an icon that is already being extracted waits for that
///   extraction instead of starting a second one.
/// * The rendered icons are scaled down to the size the list shows.
/// * The cache is bounded, so the memory use cannot grow without limit.
#[tauri::command]
pub async fn command_icon(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let debug = std::env::var_os("FLICKDASH_DEBUG").is_some();
    // A rescan can land while this request waits or extracts. One retry
    // after such a wake-up lets the front end show an icon without waiting
    // for the next request; a second invalidation simply returns what the
    // re-search of the new index will fetch anyway.
    let mut retried = false;
    loop {
        if let Some(cached) = state.icon_cache.get(&id) {
            if debug {
                eprintln!(
                    "flickdash: icon {id} cached ({} bytes)",
                    cached.as_deref().map(str::len).unwrap_or(0)
                );
            }
            return Ok(cached);
        }
        let generation = state.icon_cache.generation();
        // A request that arrives while the icon is being extracted waits for
        // that result instead of doing the work twice.
        if let Some(waiter) = state.icon_cache.subscribe(&id) {
            // Waiting happens on a blocking thread: the runtime worker must
            // stay free for the other commands.
            let icon = tauri::async_runtime::spawn_blocking(move || waiter.recv().unwrap_or(None))
                .await
                .unwrap_or(None);
            if icon.is_some() || state.icon_cache.generation() == generation {
                return Ok(icon);
            }
            // A rescan woke the waiter with no value. Check the cache once
            // more and, if it is still empty, claim the extraction below.
            if retried {
                return Ok(state.icon_cache.get(&id).unwrap_or(None));
            }
            retried = true;
            continue;
        }
        let path = {
            let index = state
                .index
                .read()
                .map_err(|_| "index is poisoned".to_string())?;
            match index.find(&id).map(|command| command.payload.clone()) {
                Some(CommandPayload::App { path, .. }) => Some(path),
                _ => None,
            }
        };
        let icon = match path {
            Some(path) => {
                let limiter = state.icon_limiter.clone();
                let bytes = tauri::async_runtime::spawn_blocking(move || {
                    let _slot = limiter.acquire();
                    flickdash_platform::application_icon(&path)
                })
                .await
                .ok()
                .flatten();
                if debug {
                    eprintln!(
                        "flickdash: icon {id} extracted ({} bytes)",
                        bytes.as_ref().map(Vec::len).unwrap_or(0)
                    );
                }
                bytes.map(|bytes| {
                    const PREFIX: &str = "data:image/png;base64,";
                    use base64::Engine;
                    format!(
                        "{PREFIX}{}",
                        base64::engine::general_purpose::STANDARD.encode(bytes)
                    )
                })
            }
            None => None,
        };
        if debug && icon.is_none() {
            eprintln!("flickdash: icon {id} has no application path or no bytes");
        }
        // Only cache under the generation the extraction started at: if a
        // rescan happened while it ran, the icon may belong to the old
        // index, and the next request should re-extract.
        state.icon_cache.store_at(&id, generation, icon.clone());
        return Ok(icon);
    }
}

/// Called by the web view once the search input is painted and focused. The
/// returned value is the measured hotkey-to-input latency in milliseconds.
///
/// `generation` is the id from the `launcher://shown` event: a report from an
/// earlier reveal is rejected. `ready` is false when the web view gave up
/// waiting for focus; such a show is counted as a failure, not as a sample.
#[tauri::command]
pub fn report_ready(
    state: State<'_, AppState>,
    generation: u64,
    ready: bool,
) -> Result<Option<f64>, String> {
    // Only a visible panel can report readiness. A late report from a hidden
    // window would otherwise be measured against a stale timestamp.
    let visible = state
        .shown_at
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some();
    if !visible {
        return Ok(None);
    }
    if generation
        != state
            .show_generation
            .load(std::sync::atomic::Ordering::SeqCst)
    {
        return Ok(None);
    }
    {
        let mut reported = state
            .ready_generation
            .lock()
            .map_err(|_| "ready state is poisoned".to_string())?;
        if reported.is_some() {
            // Only the first report for a given show counts.
            return Ok(None);
        }
        *reported = Some(generation);
    }
    if !ready {
        state
            .ready_failures
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        eprintln!("flickdash: input did not become ready for show {generation}");
        return Ok(None);
    }
    // The measurement starts when the shortcut was pressed, not when the
    // window asked for focus: the user waits for the whole path.
    let pressed_at = state.hotkey_pressed_at.lock().ok().and_then(|guard| *guard);
    let focus_started = state
        .focus_wait_started_at
        .lock()
        .ok()
        .and_then(|guard| *guard);
    let Some(started_at) = pressed_at.or(focus_started) else {
        return Ok(None);
    };
    let elapsed = Some(started_at.elapsed().as_secs_f64() * 1000.0);
    if let Some(value) = elapsed {
        if let Ok(mut guard) = state.last_ready_ms.lock() {
            *guard = Some(value);
        }
        if let (Some(pressed), Some(focus)) = (pressed_at, focus_started) {
            let focus_delay = focus.saturating_duration_since(pressed);
            eprintln!(
                "flickdash: ready in {value:.1} ms (focus after {:.1} ms) for show {generation}",
                focus_delay.as_secs_f64() * 1000.0
            );
        }
        if let Some(path) = std::env::var_os("FLICKDASH_LATENCY_LOG") {
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                // The show number comes first so a measurement run can pair
                // every sample with the show it belongs to.
                let _ = writeln!(file, "{generation}\t{value:.3}");
            }
        }
    }
    Ok(elapsed)
}

/// Returns the show number while the panel is visible.
///
/// A show can happen before the web view has installed its event listeners
/// (for example a shortcut pressed during start-up). The event is then lost
/// and the panel would stay open without focus, so after subscribing the
/// web view asks once whether a show is already running. `None` means the
/// panel is hidden and there is nothing to catch up with.
#[tauri::command]
pub fn shown_generation(state: State<'_, AppState>) -> Option<u64> {
    let visible = state
        .shown_at
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some();
    if visible {
        Some(
            state
                .show_generation
                .load(std::sync::atomic::Ordering::SeqCst),
        )
    } else {
        None
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AliasView {
    pub command_id: String,
    pub alias: String,
    pub title: String,
    /// True when the target command is gone (for example the app was
    /// uninstalled). The alias is kept so the user can delete it.
    pub missing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    pub id: String,
    pub title: String,
    pub target: String,
    /// False when the stored target does not pass the link rules. Such a
    /// record is kept so it can be corrected, but it is not in the index
    /// and it cannot be opened.
    pub valid: bool,
    /// Why the target was refused, in the language of the interface.
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub query: String,
    pub use_count: u32,
    pub last_used: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    pub command_id: String,
    pub title: String,
}

fn title_for(state: &AppState, command_id: &str) -> String {
    state
        .index
        .read()
        .ok()
        .and_then(|index| index.find(command_id).map(|command| command.title.clone()))
        .unwrap_or_else(|| command_id.to_string())
}

fn command_exists(state: &AppState, command_id: &str) -> bool {
    state
        .index
        .read()
        .map(|index| index.find(command_id).is_some())
        .unwrap_or(false)
}

/// Resolves a user supplied target to a command id. Exact title matches win
/// over keyword matches, and both win over a fuzzy match.
fn resolve_target(state: &AppState, target: &str) -> Result<String, String> {
    let needle = target.to_lowercase();
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;

    if let Some(command) = index
        .commands()
        .iter()
        .find(|command| command.title.to_lowercase() == needle)
    {
        return Ok(command.id.clone());
    }
    if let Some(command) = index.commands().iter().find(|command| {
        command
            .keywords
            .iter()
            .chain(command.aliases.iter())
            .any(|value| value.to_lowercase() == needle)
    }) {
        return Ok(command.id.clone());
    }

    let usage = state
        .usage
        .read()
        .map_err(|_| "usage is poisoned".to_string())?;
    let results = index.search(
        target,
        flickdash_core::fuzzy::Sensitivity::Medium,
        &usage,
        now_seconds(),
        5,
    );
    results
        .first()
        .map(|item| item.command.id.clone())
        .ok_or_else(|| format!("error.alias.no_match: {target}"))
}

#[tauri::command]
pub fn alias_list(state: State<'_, AppState>) -> Result<Vec<AliasView>, String> {
    let aliases = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store.aliases().map_err(|error| error.to_string())?
    };
    Ok(aliases
        .into_iter()
        .map(|entry| {
            let missing = !command_exists(&state, &entry.command_id);
            AliasView {
                title: title_for(&state, &entry.command_id),
                command_id: entry.command_id,
                alias: entry.alias,
                missing,
            }
        })
        .collect())
}

/// Resolves a target name to the command it points at, so the settings view can
/// show which application an alias will attach to.
#[tauri::command]
pub fn alias_resolve(
    state: State<'_, AppState>,
    target: String,
) -> Result<Option<TargetView>, String> {
    let target = target.trim();
    if target.is_empty() {
        return Ok(None);
    }
    match resolve_target(&state, target) {
        Ok(command_id) => Ok(Some(TargetView {
            title: title_for(&state, &command_id),
            command_id,
        })),
        Err(_) => Ok(None),
    }
}

/// Applies an alias edit.
///
/// The command id is confirmed by the interface before it is sent, so the
/// alias is never attached to a command that only looked similar. The write
/// happens in a single transaction: when it fails the previous alias stays
/// exactly as it was.
#[tauri::command]
pub fn alias_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    alias: String,
    command_id: String,
    previous_command_id: Option<String>,
    previous_alias: Option<String>,
) -> Result<AliasView, String> {
    let alias = alias.trim().to_string();
    let command_id = command_id.trim().to_string();
    if alias.is_empty() || command_id.is_empty() {
        return Err("error.alias.both_empty".to_string());
    }
    if alias.chars().any(char::is_whitespace) {
        return Err("error.alias.spaces".to_string());
    }
    if alias.chars().count() > 40 {
        return Err("error.alias.too_long".to_string());
    }
    if !command_exists(&state, &command_id) {
        return Err(format!("error.alias.target_missing: {command_id}"));
    }

    let edit = flickdash_core::store::AliasEdit {
        command_id: command_id.clone(),
        alias: alias.clone(),
        previous_command_id,
        previous_alias,
    };
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        let outcome = store
            .apply_alias_edit(&edit, now_seconds())
            .map_err(|error| error.to_string())?;
        if let flickdash_core::store::AliasEditOutcome::Conflict { command_id } = outcome {
            let owner = title_for(&state, &command_id);
            return Err(format!("error.alias.taken: {owner}"));
        }
    }
    crate::state::refresh_aliases(&app)?;
    Ok(AliasView {
        title: title_for(&state, &command_id),
        command_id,
        alias,
        missing: false,
    })
}

#[tauri::command]
pub fn alias_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    command_id: String,
    alias: String,
) -> Result<bool, String> {
    let removed = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .remove_alias(&command_id, &alias)
            .map_err(|error| error.to_string())?
    };
    crate::state::refresh_aliases(&app)?;
    if !removed {
        return Err(format!("error.alias.not_found: {alias}"));
    }
    Ok(true)
}

#[tauri::command]
pub fn link_list(state: State<'_, AppState>) -> Result<Vec<LinkView>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let links = store.links().map_err(|error| error.to_string())?;
    Ok(links
        .into_iter()
        .map(|link| {
            let error = flickdash_core::link::validate_target(&link.target)
                .err()
                .map(|error| error.to_string());
            LinkView {
                valid: error.is_none(),
                error,
                id: link.id,
                title: link.title,
                target: link.target,
            }
        })
        .collect())
}

#[tauri::command]
pub fn link_add(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
    target: String,
) -> Result<LinkView, String> {
    let title = title.trim().to_string();
    let target =
        flickdash_core::link::validate_target(&target).map_err(|error| error.to_string())?;
    if title.is_empty() {
        return Err("error.link.title_empty".to_string());
    }
    let link = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .add_link(&title, &target, now_seconds())
            .map_err(|error| error.to_string())?
    };
    crate::state::insert_link(&app, &link)?;
    Ok(LinkView {
        id: link.id,
        title: link.title,
        target: link.target,
        valid: true,
        error: None,
    })
}

/// Updates a link in place. The id is kept, so aliases that point at the link
/// stay attached after a rename.
#[tauri::command]
pub fn link_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: String,
    target: String,
) -> Result<LinkView, String> {
    let title = title.trim().to_string();
    let target =
        flickdash_core::link::validate_target(&target).map_err(|error| error.to_string())?;
    if title.is_empty() {
        return Err("error.link.title_empty".to_string());
    }
    let updated = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .update_link(&id, &title, &target)
            .map_err(|error| error.to_string())?
    };
    if !updated {
        return Err("error.link.not_found".to_string());
    }
    let link = flickdash_core::store::QuickLink {
        id: id.clone(),
        title: title.clone(),
        target: target.clone(),
        created_at: 0,
    };
    crate::state::insert_link(&app, &link)?;
    Ok(LinkView {
        id,
        title,
        target,
        valid: true,
        error: None,
    })
}

#[tauri::command]
pub fn link_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let removed = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store.remove_link(&id).map_err(|error| error.to_string())?
    };
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .remove_aliases_for_command(&id)
            .map_err(|error| error.to_string())?;
    }
    crate::state::remove_link(&app, &id)?;
    Ok(removed)
}

#[tauri::command]
pub fn history_list(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<HistoryView>, String> {
    let limit = limit.unwrap_or(10).clamp(1, 200);
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let history = store
        .search_history(limit)
        .map_err(|error| error.to_string())?;
    Ok(history
        .into_iter()
        .map(|entry| HistoryView {
            query: entry.query,
            use_count: entry.use_count,
            last_used: entry.last_used,
        })
        .collect())
}

#[tauri::command]
pub fn history_remove(state: State<'_, AppState>, query: String) -> Result<bool, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .remove_search_history(&query)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn history_clear(state: State<'_, AppState>) -> Result<(), String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .clear_search_history()
        .map_err(|error| error.to_string())
}

/// Stores the tray menu titles the front end resolved from the dictionary.
///
/// The tray is drawn by the operating system and cannot read the dictionary
/// itself, so the panel pushes the translated titles whenever the language
/// changes. This is what keeps a new language from needing a Rust change.
#[tauri::command]
pub fn tray_set_titles(app: AppHandle, titles: HashMap<String, String>) -> Result<(), String> {
    crate::tray::set_titles(titles);
    crate::tray::rebuild(&app);
    Ok(())
}

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store.get_setting(&key).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    flickdash_core::settings::validate(&key, &value)?;
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .set_setting(&key, &value)
            .map_err(|error| error.to_string())?;
    }
    if key == crate::state::SENSITIVITY_SETTING {
        let sensitivity = match value.as_str() {
            "low" => flickdash_core::fuzzy::Sensitivity::Low,
            "high" => flickdash_core::fuzzy::Sensitivity::High,
            _ => flickdash_core::fuzzy::Sensitivity::Medium,
        };
        let mut guard = state
            .sensitivity
            .write()
            .map_err(|_| "sensitivity is poisoned".to_string())?;
        *guard = sensitivity;
    }
    // The tray menu is drawn by the system and has no front end of its own,
    // so its labels have to be rebuilt when the language changes.
    if key == crate::tray::LOCALE_SETTING {
        crate::tray::rebuild(&app);
    }
    if key == crate::state::APPS_INCLUDE_SYSTEM_SETTINGS_SETTING {
        let _ = crate::state::rebuild_index(&app);
    }
    let _ = app.emit(
        "settings://changed",
        serde_json::json!({ "key": key, "value": value }),
    );
    Ok(())
}

#[tauri::command]
pub fn settings_open(
    app: AppHandle,
    section: Option<String>,
    extension_id: Option<String>,
) -> Result<(), String> {
    crate::settings_window::open(&app, section, extension_id)
}

#[tauri::command]
pub fn settings_reveal_dir(state: State<'_, AppState>, target: String) -> Result<(), String> {
    let path = match target.as_str() {
        "plugins" => &state.plugin_dir,
        "data" => &state.data_dir,
        _ => return Err("error.settings.invalid_dir".to_string()),
    };
    if !path.exists() {
        let _ = std::fs::create_dir_all(path);
    }
    tauri_plugin_opener::reveal_item_in_dir(path)
        .map_err(|err| format!("error.target.open_failed: {err}"))
}

pub(crate) fn stored_material_value(app: &AppHandle) -> crate::material::Material {
    crate::material::Material::from_name(&stored_material(app))
}

#[tauri::command]
pub fn hotkey_set(app: AppHandle, spec: String) -> Result<String, String> {
    let spec = spec.trim().to_string();
    crate::apply_hotkey(&app, &spec)
}

/// Returns the shortcut that is currently in effect, including the default
/// when nothing was stored yet.
#[tauri::command]
pub fn hotkey_get(app: AppHandle) -> Result<String, String> {
    Ok(crate::state::hotkey_spec(&app))
}

/// The material that is in effect.
#[tauri::command]
pub fn panel_material(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::material::MaterialStatus, String> {
    let stored = state
        .material_status
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    Ok(stored.unwrap_or_else(|| crate::material::MaterialStatus {
        requested: crate::material::Material::from_name(&stored_material(&app)),
        effective: crate::material::Material::Solid,
        supported: crate::material::supported(),
        reason: None,
    }))
}

/// Changes the material of the panel.
///
/// The material is stored, so it survives a restart. The fallback to the
/// solid panel is decided by the backend: the interface only learns what is
/// really in effect.
#[tauri::command]
pub fn panel_material_set(
    app: AppHandle,
    state: State<'_, AppState>,
    material: String,
    solid_color: Option<String>,
) -> Result<crate::material::MaterialStatus, String> {
    flickdash_core::settings::validate_material(&material)?;
    let requested = crate::material::Material::from_name(&material);
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .set_setting(crate::state::MATERIAL_SETTING, requested.name())
            .map_err(|error| error.to_string())?;
    }
    let color = solid_color
        .as_deref()
        .and_then(crate::material::parse_color)
        .or_else(|| crate::material::panel_background(&app));
    let status = crate::material::apply(&app, requested, color);
    if let Ok(mut guard) = state.material_status.lock() {
        *guard = Some(status.clone());
    }
    let _ = app.emit("settings://material-changed", status.clone());
    Ok(status)
}

/// Applies a material without storing it.
///
/// The interface uses this when the system asks for less transparency or
/// when the theme changes. The stored choice of the user is not touched.
#[tauri::command]
pub fn panel_material_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    material: String,
    solid_color: Option<String>,
) -> Result<crate::material::MaterialStatus, String> {
    let requested = crate::material::Material::from_name(&material);
    let color = solid_color
        .as_deref()
        .and_then(crate::material::parse_color)
        .or_else(|| crate::material::panel_background(&app));
    let status = crate::material::apply(&app, requested, color);
    if let Ok(mut guard) = state.material_status.lock() {
        *guard = Some(status.clone());
    }
    Ok(status)
}

/// The material that is stored in the preferences.
fn stored_material(app: &AppHandle) -> String {
    let state = app.state::<AppState>();

    state
        .store
        .lock()
        .ok()
        .and_then(|store| {
            store
                .get_setting(crate::state::MATERIAL_SETTING)
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| crate::material::Material::Glass.name().to_string())
}

/// Applies the stored material. It is used at startup and after a restart of
/// the panel.
pub fn apply_stored_material(app: &AppHandle) -> Result<crate::material::MaterialStatus, String> {
    let state = app.state::<AppState>();
    let requested = crate::material::Material::from_name(&stored_material(app));
    let color = crate::material::panel_background(app);
    let status = crate::material::apply(app, requested, color);
    if let Ok(mut guard) = state.material_status.lock() {
        *guard = Some(status.clone());
    }
    Ok(status)
}

/// The state of the global shortcut.
///
/// The stored shortcut and the registered one are reported separately: a
/// shortcut that is stored but could not be registered is not active.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    /// The shortcut that is stored in the preferences.
    pub persisted: String,
    /// The shortcut that is registered with the system.
    pub registered: Option<String>,
    /// Why no shortcut could be registered.
    pub error: Option<String>,
}

#[tauri::command]
pub fn hotkey_status(app: AppHandle, state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    Ok(HotkeyStatus {
        persisted: crate::state::hotkey_spec(&app),
        registered: crate::state::registered_hotkey(&app),
        error: state
            .hotkey_error
            .lock()
            .ok()
            .and_then(|guard| guard.clone()),
    })
}
