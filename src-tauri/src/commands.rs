use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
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
    pub favorite: bool,
    pub use_count: u32,
    pub suggested: bool,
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

/// Reduces a backend error string to its stable code for a late notice.
///
/// Errors travel as `code` or `code: detail`; only the code is translated.
fn notice_code(message: &str) -> String {
    message
        .split(": ")
        .next()
        .unwrap_or(message)
        .trim()
        .to_string()
}

#[tauri::command]
pub async fn search(
    app: AppHandle,
    query: String,
    kind: Option<CommandKind>,
) -> Result<Vec<flickdash_core::index::HomeRow>, String> {
    tauri::async_runtime::spawn_blocking(move || search_now(app.state(), query, kind))
        .await
        .map_err(|_| "error.search.unavailable".to_string())?
}

fn search_now(
    state: State<'_, AppState>,
    query: String,
    kind: Option<CommandKind>,
) -> Result<Vec<flickdash_core::index::HomeRow>, String> {
    let (exclude_apps, favorites) = {
        let store = state.store.lock().map_err(|_| "error.search.unavailable")?;
        let disabled = store
            .get_setting(crate::state::APPS_ENABLED_SETTING)
            .map_err(|_| "error.search.unavailable")?
            .as_deref()
            == Some("false");
        (
            disabled,
            store.favorites().map_err(|_| "error.search.unavailable")?,
        )
    };
    let sensitivity = *state
        .sensitivity
        .read()
        .map_err(|_| "error.search.unavailable")?;
    let usage = state.usage.read().map_err(|_| "error.search.unavailable")?;
    let index = state.index.read().map_err(|_| "error.search.unavailable")?;
    Ok(index.home(
        &query,
        sensitivity,
        &usage,
        now_seconds(),
        flickdash_core::index::HomeScope {
            kind,
            exclude_apps,
            favorites: &favorites,
        },
    ))
}

#[tauri::command]
pub async fn commands_list(app: AppHandle) -> Result<Vec<SearchResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        commands_list_now(&state.index, &state.usage, || {
            state
                .store
                .lock()
                .ok()
                .and_then(|store| store.favorites().ok())
                .unwrap_or_default()
        })
    })
    .await
    .map_err(|_| "error.search.unavailable".to_string())?
}

fn commands_list_now(
    index: &std::sync::RwLock<flickdash_core::index::CommandIndex>,
    usage: &std::sync::RwLock<flickdash_core::index::UsageMap>,
    read_favorites: impl FnOnce() -> Vec<String>,
) -> Result<Vec<SearchResult>, String> {
    // The writer may be holding the database while it waits to publish.
    let favorite_ids = read_favorites();
    let usage = usage.read().map_err(|_| "error.search.unavailable")?;
    let index = index.read().map_err(|_| "error.search.unavailable")?;
    let favorite_set: std::collections::HashSet<&str> =
        favorite_ids.iter().map(String::as_str).collect();

    let mut items: Vec<SearchResult> = index
        .commands()
        .iter()
        .map(|cmd| {
            let use_count = usage.get(&cmd.id).map(|entry| entry.0).unwrap_or(0);
            SearchResult {
                id: cmd.id.clone(),
                kind: kind_name(cmd.kind).to_string(),
                title: cmd.title.clone(),
                subtitle: cmd.subtitle.clone(),
                positions: Vec::new(),
                favorite: favorite_set.contains(cmd.id.as_str()),
                use_count,
                suggested: false,
            }
        })
        .collect();
    drop(index);
    drop(usage);
    items.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(items)
}

#[tauri::command]
pub fn favorites_list(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store.favorites().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn favorite_toggle(state: State<'_, AppState>, id: String) -> Result<Vec<String>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .favorite_toggle(&id, now_seconds())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn favorites_reorder(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .favorites_reorder(&ids)
        .map_err(|error| error.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDetails {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub path: Option<String>,
    pub bundle_id: Option<String>,
    pub target: Option<String>,
    pub action: Option<String>,
    pub extension: Option<String>,
    pub command: Option<String>,
    pub uninstall_id: Option<String>,
    pub is_running: bool,
}

/// Returns lazily-fetched metadata for a single command when the action panel opens.
/// Keeping this out of `search` protects the 10k-row latency budget.
#[tauri::command]
pub async fn command_details(app: AppHandle, id: String) -> Result<Option<CommandDetails>, String> {
    tauri::async_runtime::spawn_blocking(move || command_details_now(app.state(), id))
        .await
        .map_err(|_| "error.search.unavailable".to_string())?
}

fn command_details_now(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<CommandDetails>, String> {
    let command = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        index.find(&id).cloned()
    };
    let Some(command) = command else {
        return Ok(None);
    };
    let mut details = CommandDetails {
        id: command.id,
        kind: kind_name(command.kind).to_string(),
        title: command.title,
        path: None,
        bundle_id: None,
        target: None,
        action: None,
        extension: None,
        command: None,
        uninstall_id: None,
        is_running: false,
    };
    match command.payload {
        flickdash_core::model::CommandPayload::App { path, bundle_id } => {
            let run_key = bundle_id.as_deref().unwrap_or(path.as_str());
            details.is_running = flickdash_platform::is_application_running(run_key);
            if let Ok(entries) = flickdash_platform::uninstall::list_applications() {
                details.uninstall_id =
                    flickdash_platform::uninstall::match_installation(&entries, &path)
                        .map(|entry| entry.id.clone());
            }
            details.path = Some(path);
            details.bundle_id = bundle_id;
        }
        flickdash_core::model::CommandPayload::Link { target } => {
            details.target = Some(target);
        }
        flickdash_core::model::CommandPayload::Builtin { action } => {
            details.action = Some(action);
        }
        flickdash_core::model::CommandPayload::Plugin {
            extension, command, ..
        } => {
            details.extension = Some(extension);
            details.command = Some(command);
        }
    }
    Ok(Some(details))
}

/// Controls a running application from the action panel (`hide` / `quit` / `forceQuit` / `restart`).
/// Validates the command id against the index so the frontend cannot supply arbitrary paths.
#[tauri::command]
pub async fn app_control(
    state: State<'_, AppState>,
    id: String,
    action: String,
) -> Result<(), String> {
    let (path, bundle_id) = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        let Some(command) = index.find(&id) else {
            return Err("error.app.not_found".to_string());
        };
        match &command.payload {
            flickdash_core::model::CommandPayload::App { path, bundle_id } => {
                (path.clone(), bundle_id.clone())
            }
            _ => return Err("error.app.not_found".to_string()),
        }
    };
    let target = bundle_id.unwrap_or_else(|| path.clone());
    // Restarting waits up to two seconds for the application to quit before
    // launching it again; hiding and quitting talk to other processes too.
    // None of that belongs on the window thread.
    tauri::async_runtime::spawn_blocking(move || {
        let result = match action.as_str() {
            "hide" => flickdash_platform::hide_application(&target),
            "quit" => flickdash_platform::quit_application(&target, false),
            "forceQuit" => flickdash_platform::quit_application(&target, true),
            "restart" => flickdash_platform::restart_application(&target, &path),
            _ => return Err("error.app.unknown_action".to_string()),
        };
        result.map_err(|error| match error {
            flickdash_platform::PlatformError::ApplicationNotRunning(_) => {
                "error.app.not_running".to_string()
            }
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.app.unsupported".to_string()
            }
            other => format!("error.app.control_failed: {other}"),
        })
    })
    .await
    .map_err(|_| "error.app.control_failed".to_string())?
}

#[derive(Debug)]
pub(crate) struct PendingSystem {
    ticket: u64,
    generation: u64,
    created: std::time::Instant,
    command_id: String,
    action: flickdash_platform::system::SystemAction,
    query: Option<String>,
}

impl PendingSystem {
    fn consume(
        slot: &mut Option<Self>,
        ticket: u64,
        generation: u64,
        confirmed: bool,
    ) -> Option<Self> {
        if slot.as_ref()?.ticket != ticket {
            return None;
        }
        let request = slot.take()?;
        (confirmed && request.generation == generation && request.created.elapsed().as_secs() < 30)
            .then_some(request)
    }
}

#[tauri::command]
pub fn system_confirm_reply(
    app: AppHandle,
    state: State<'_, AppState>,
    ticket: u64,
    confirmed: bool,
) -> Result<(), String> {
    let generation = state
        .show_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    let request = PendingSystem::consume(
        &mut *state
            .pending_system
            .lock()
            .map_err(|_| "error.command.unavailable")?,
        ticket,
        generation,
        confirmed,
    );
    if !confirmed {
        return Ok(());
    }
    let request = request.ok_or("error.command.unavailable")?;
    if crate::builtin_preview() || crate::main_window_visibility_and_focus(&app) != (true, true) {
        return Err("error.command.unavailable".into());
    }
    activate_inner(
        app,
        state,
        request.command_id,
        request.query,
        Some(request.action),
    )
    .map(|_| ())
}

/// Runs a command.
///
/// The query that produced the result travels with the command, so the
/// backend decides whether the search belongs in the history. The interface
/// never writes the history itself.
#[tauri::command]
pub async fn activate(
    app: AppHandle,
    command_id: String,
    query: Option<String>,
) -> Result<Activation, String> {
    if command_id.starts_with("plugin:") || command_id.starts_with("window.") {
        return tauri::async_runtime::spawn_blocking(move || {
            activate_inner(app.clone(), app.state(), command_id, query, None)
        })
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?;
    }
    // Window and native panel operations remain on the UI thread. Only the
    // asynchronous caller waits for a reply.
    let (sender, mut receiver) = tauri::async_runtime::channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = activate_inner(handle.clone(), handle.state(), command_id, query, None);
        let _ = sender.try_send(result);
    })
    .map_err(|_| "error.command.unavailable")?;
    receiver.recv().await.ok_or("error.command.unavailable")?
}

fn hide_after_work(
    app: &AppHandle,
    generation: u64,
    restore: bool,
    stop: bool,
) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if handle
            .state::<AppState>()
            .show_generation
            .load(std::sync::atomic::Ordering::SeqCst)
            == generation
        {
            crate::hide_window(&handle, restore, stop);
        }
    })
    .map_err(|_| "error.command.unavailable".into())
}

fn activate_inner(
    app: AppHandle,
    state: State<'_, AppState>,
    command_id: String,
    query: Option<String>,
    approved: Option<flickdash_platform::system::SystemAction>,
) -> Result<Activation, String> {
    let generation = state
        .show_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    if let Some(expression) = command_id.strip_prefix("calculator:") {
        let result = flickdash_core::calculator::evaluate_text(expression)
            .ok_or_else(|| format!("cannot evaluate {expression}"))?;
        write_clipboard(&app, &state, result)?;
        // Calculator output must never be included in search history.
        let should_paste = !state.simulated_clipboard
            && state
                .previous_input_focused
                .load(std::sync::atomic::Ordering::Relaxed);
        if should_paste {
            crate::tools::schedule_paste(&app, crate::tools::paste_target(&state))?;
        }
        return Ok(Activation {
            kind: "calculator".into(),
            session_id: None,
            mode: None,
            hidden: should_paste,
        });
    }
    let command = {
        let index = state
            .index
            .read()
            .map_err(|_| "error.command.unavailable".to_string())?;
        index
            .find(&command_id)
            .cloned()
            .ok_or_else(|| "error.command.not_found".to_string())?
    };
    if let Some(expected) = approved {
        if !matches!(&command.payload, CommandPayload::Builtin { action } if action == expected.as_str())
        {
            return Err("error.command.unavailable".into());
        }
    }
    match command.payload {
        CommandPayload::App { path, .. } => {
            flickdash_platform::launch_application(&path)
                .map_err(|_| "error.app.launch_failed".to_string())?;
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
                hide_after_work(&app, generation, false, false)?;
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
                // Scanning applications and extensions touches a lot of
                // files. The panel came back to the list right away and the
                // `launcher://index-updated` event refreshes it when done.
                let rescan_app = app.clone();
                std::thread::spawn(move || {
                    if crate::state::rebuild_index(&rescan_app).is_err() {
                        let _ = rescan_app.emit(
                            "launcher://notice",
                            crate::Notice {
                                code: "error.index.unavailable".to_string(),
                                detail: String::new(),
                            },
                        );
                    }
                });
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
                crate::settings_window::request_open(&app, None, None);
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
            "clipboard-history" | "file-search" | "snippets" | "window-layout" | "emoji"
            | "apple-shortcuts" | "powertoys" | "kill-process" | "system-monitor"
            | "uninstall-app" | "packages" | "create-quicklink" => {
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
            // The color picker takes over the screen: the panel hides itself
            // and a native overlay follows the pointer. The capture runs on a
            // worker, so the window thread is free right away.
            "color-picker" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                crate::color_picker::start(app.clone())?;
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            // Browser tabs never enter search history or logs.
            "browser" | "file-contents" | "screenshots" | "search-windows" | "workspaces" => {
                let _ = app.emit(format!("launcher://{action}").as_str(), ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "install-browser-extension" => {
                let _ = app.emit("launcher://settings-browser", ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "search-notes" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let _ = app.emit("launcher://notes", ());
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "notes" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                crate::note_window::request_open(&app, None);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            "create-note" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let note = create_note_record(&state, None, None)?;
                let _ = app.emit("notes://changed", ());
                crate::note_window::request_open(&app, Some(note.id));
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            "create-daily-note" => {
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                let note = create_daily_note_record(&state, None)?;
                let _ = app.emit("notes://changed", ());
                crate::note_window::request_open(&app, Some(note.id));
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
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
                crate::settings_window::request_open(&app, Some("import".to_string()), None);
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            action if action.starts_with("window.") => {
                layouts::apply_builtin(&app, &state, action)?;
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                hide_after_work(&app, generation, true, true)?;
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: true,
                })
            }
            action if action.starts_with("script:") => {
                let script_id = action.trim_start_matches("script:");
                // A script can run for up to its 15 second timeout; waiting
                // for it on the window thread froze the whole panel.
                let notice_app = app.clone();
                crate::scripts::start_script(script_id, move |outcome| {
                    if let Err(error) = outcome {
                        let _ = notice_app.emit(
                            "launcher://notice",
                            crate::Notice {
                                code: notice_code(&error),
                                detail: String::new(),
                            },
                        );
                    }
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
            action if action.starts_with("system.") => {
                let system_action = flickdash_platform::system::SystemAction::parse(action)
                    .ok_or_else(|| format!("error.system.unknown_command: {action}"))?;
                if crate::builtin_preview() {
                    return Err("error.command.unavailable".into());
                }
                if system_action.requires_confirmation() && approved != Some(system_action) {
                    use std::sync::atomic::{AtomicU64, Ordering};
                    static NEXT: AtomicU64 = AtomicU64::new(1);
                    let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
                    let generation = state.show_generation.load(Ordering::SeqCst);
                    let mut pending = state
                        .pending_system
                        .lock()
                        .map_err(|_| "error.command.unavailable")?;
                    if pending.as_ref().is_some_and(|p| {
                        p.generation == generation && p.created.elapsed().as_secs() < 30
                    }) {
                        return Err("error.command.unavailable".into());
                    }
                    *pending = Some(PendingSystem {
                        ticket,
                        generation,
                        created: std::time::Instant::now(),
                        command_id,
                        action: system_action,
                        query,
                    });
                    if app.emit_to("main", "launcher://system-confirm", json!({ "ticket": ticket, "title": command.title, "generation":generation })).is_err() {
                        *pending = None;
                        return Err("error.command.unavailable".into());
                    }
                    return Ok(Activation {
                        kind: "confirmation".into(),
                        session_id: None,
                        mode: None,
                        hidden: false,
                    });
                }
                // The helper keeps running after the panel closes: Finder
                // emptying a large Trash, System Events waiting on its own
                // prompt. Start it, release the panel, and report a late
                // failure as a notice instead of an error.
                let notice_app = app.clone();
                flickdash_platform::system::execute_detached(system_action, move |outcome| {
                    if let Err(error) = outcome {
                        let _ = notice_app.emit(
                            "launcher://notice",
                            crate::Notice {
                                code: system_action.failure_code(&error).to_string(),
                                detail: String::new(),
                            },
                        );
                    }
                })
                .map_err(|error| system_action.failure_code(&error).to_string())?;
                // At this point the system action has already happened.
                let _ = record_use(&state, &command.id);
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

mod processes;
pub(crate) use processes::*;
mod layouts;
pub(crate) use layouts::*;
#[tauri::command]
pub fn hide(app: AppHandle) {
    crate::hide_window(&app, true, true);
}

/// Writes text to the system clipboard.
///
/// The panel uses it for the text a snippet expanded into: the user edits
/// it in the search field and copies what they see, so the text that goes
/// to the clipboard is the text on screen — never the stored body.
#[tauri::command]
pub fn clip_write(app: AppHandle, state: State<'_, AppState>, text: String) -> Result<(), String> {
    // A snippet body may be long, but not endless: the clipboard of the
    // system has its own limits and a runaway text is a mistake.
    if text.len() > 1_048_576 {
        return Err("error.clipboard.content_too_long".into());
    }
    write_clipboard(&app, &state, text).map_err(|_| "error.clipboard.unavailable".into())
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
pub fn panel_start_drag(app: AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = app_handle.get_webview_window("main") else {
            return;
        };
        #[cfg(target_os = "macos")]
        if let Ok(pointer) = window.ns_window() {
            let end_handle = app_handle.clone();
            flickdash_platform::drag_guides_begin(pointer, move || {
                let persist_handle = end_handle.clone();
                let _ = end_handle.run_on_main_thread(move || {
                    flickdash_platform::drag_guides_end();
                    crate::persist_panel_positions(&persist_handle);
                });
            });
        }
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = window.hwnd() {
            let end_handle = app_handle.clone();
            flickdash_platform::drag_guides_begin(hwnd.0, move || {
                let persist_handle = end_handle.clone();
                let _ = end_handle.run_on_main_thread(move || {
                    flickdash_platform::drag_guides_end();
                    crate::persist_panel_positions(&persist_handle);
                });
            });
        }
        let _ = window.start_dragging();
    });
}

#[tauri::command]
pub async fn rescan(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || crate::state::rebuild_index(&app))
        .await
        .map_err(|_| "error.index.unavailable".to_string())?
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

mod integrations;
pub(crate) use integrations::*;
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

mod shortcuts;
pub(crate) use shortcuts::*;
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
    if key.starts_with("verified.plugin.")
        || matches!(
            key.as_str(),
            crate::tools::AUTHORIZED_ROOTS_KEY
                | crate::tools::PRIVACY_KEY
                | "file.index_version"
                | "files.authorized_roots"
        )
    {
        return Err("files.error.permissionDenied".into());
    }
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
        // Enabling the extra panes rescans applications; keep that file walk
        // off the window thread and let `launcher://index-updated` refresh
        // the launcher when the new index is ready.
        let rescan_app = app.clone();
        std::thread::spawn(move || {
            let _ = crate::state::rebuild_index(&rescan_app);
        });
    }
    if key == crate::state::THEME_SETTING {
        crate::material::sync_window_themes(&app);
    }
    if key == crate::high_refresh::HIGH_REFRESH_SETTING {
        crate::high_refresh::apply_all(&app, value == "true");
    }
    let _ = app.emit(
        "settings://changed",
        serde_json::json!({ "key": key, "value": value }),
    );
    Ok(())
}

#[tauri::command]
pub async fn settings_open(
    app: AppHandle,
    section: Option<String>,
    extension_id: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_window::open(&app, section, extension_id)
    })
    .await
    .map_err(|_| "error.settings.open_failed")?
}

#[tauri::command]
pub fn settings_close(app: AppHandle) {
    crate::settings_window::close(&app);
}

#[tauri::command]
pub async fn preview_open(
    app: AppHandle,
    path: String,
    name: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tools = app.state::<crate::tools::Tools>();
        let epoch = tools.authorization_version();
        let path = crate::tools::ensure_authorized_file(&tools, &path)?;
        let label = name.unwrap_or_else(|| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        });
        crate::preview_window::open(&app, path.to_string_lossy().into_owned(), label, epoch)
    })
    .await
    .map_err(|_| "error.preview.open_failed")?
}

#[tauri::command]
pub fn preview_close(app: AppHandle) {
    crate::preview_window::close(&app);
}

#[tauri::command]
pub async fn settings_reveal_dir(app: AppHandle, target: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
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
    })
    .await
    .map_err(|_| "error.target.open_failed".to_string())?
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

mod notes;
pub(crate) use notes::*;
/// Resizes the main launcher panel height while keeping width fixed at 720.
#[tauri::command]
pub fn panel_set_height(app: AppHandle, height: f64) -> Result<(), String> {
    const PANEL_WIDTH: f64 = 720.0;
    const MIN_HEIGHT: f64 = 112.0;
    const MAX_HEIGHT: f64 = 520.0;
    if !height.is_finite() {
        return Ok(());
    }
    let target = height.clamp(MIN_HEIGHT, MAX_HEIGHT).round();
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    #[cfg(target_os = "macos")]
    {
        let win = window.clone();
        let _ = app.run_on_main_thread(move || {
            if let Ok(pointer) = win.ns_window() {
                let _ = flickdash_platform::set_panel_size_keep_top(pointer, PANEL_WIDTH, target);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.set_size(tauri::LogicalSize::new(PANEL_WIDTH, target));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{notice_code, PendingSystem};

    #[test]
    fn slow_favorites_never_hold_the_index_during_rebuild() {
        use std::sync::{Barrier, RwLock};
        let index = RwLock::new(flickdash_core::index::CommandIndex::new(vec![]));
        let usage = RwLock::new(flickdash_core::index::UsageMap::new());
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            let listing = scope.spawn(|| {
                super::commands_list_now(&index, &usage, || {
                    barrier.wait();
                    barrier.wait();
                    vec![]
                })
            });
            barrier.wait();
            let can_publish = index.try_write().is_ok() && usage.try_write().is_ok();
            barrier.wait();
            assert!(can_publish);
            assert!(listing.join().unwrap().unwrap().is_empty());
        });
    }

    #[test]
    fn confirmation_is_bound_to_one_show_and_consumed_once() {
        let request = || {
            Some(PendingSystem {
                ticket: 42,
                generation: 7,
                created: std::time::Instant::now(),
                command_id: "builtin:system.restart".into(),
                action: flickdash_platform::system::SystemAction::Restart,
                query: None,
            })
        };
        let mut pending = request();
        assert!(PendingSystem::consume(&mut pending, 41, 7, true).is_none());
        assert_eq!(
            PendingSystem::consume(&mut pending, 42, 7, true)
                .unwrap()
                .command_id,
            "builtin:system.restart"
        );
        assert!(PendingSystem::consume(&mut pending, 42, 7, true).is_none());
        for (generation, confirmed) in [(7, false), (8, true)] {
            let mut pending = request();
            assert!(PendingSystem::consume(&mut pending, 42, generation, confirmed).is_none());
            assert!(pending.is_none());
        }
        let mut expired = request();
        expired.as_mut().unwrap().created -= std::time::Duration::from_secs(31);
        assert!(PendingSystem::consume(&mut expired, 42, 7, true).is_none());
    }

    #[test]
    fn notice_code_keeps_only_the_stable_error_code() {
        assert_eq!(
            notice_code("error.script.timeout: slow.sh"),
            "error.script.timeout"
        );
        assert_eq!(
            notice_code("error.script.failed: exit status: 1"),
            "error.script.failed"
        );
        assert_eq!(notice_code("error.script.failed"), "error.script.failed");
    }
}
