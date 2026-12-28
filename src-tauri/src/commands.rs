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
    state: State<'_, AppState>,
    query: String,
    kind: Option<CommandKind>,
) -> Result<Vec<flickdash_core::index::HomeRow>, String> {
    let (exclude_apps, favorites) = {
        let store = state.store.lock().map_err(|_| "error.search.unavailable")?;
        let disabled = store.get_setting(crate::state::APPS_ENABLED_SETTING)
            .map_err(|_| "error.search.unavailable")?.as_deref() == Some("false");
        (disabled, store.favorites().map_err(|_| "error.search.unavailable")?)
    };
    let sensitivity = *state.sensitivity.read().map_err(|_| "error.search.unavailable")?;
    let usage = state.usage.read().map_err(|_| "error.search.unavailable")?;
    let index = state.index.read().map_err(|_| "error.search.unavailable")?;
    Ok(index.home(&query, sensitivity, &usage, now_seconds(), flickdash_core::index::HomeScope {
        kind, exclude_apps, favorites: &favorites,
    }))
}

#[tauri::command]
pub fn commands_list(state: State<'_, AppState>) -> Result<Vec<SearchResult>, String> {
    let usage = state
        .usage
        .read()
        .map_err(|_| "usage is poisoned".to_string())?;
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;
    let favorite_ids = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.favorites().ok())
        .unwrap_or_default();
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
pub fn command_details(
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
                let matched = entries.into_iter().find(|entry| {
                    if let Some(ref bid) = bundle_id {
                        if &entry.id == bid {
                            return true;
                        }
                    }
                    entry.id == path || entry.name.eq_ignore_ascii_case(&details.title)
                });
                details.uninstall_id = matched.map(|entry| entry.id);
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
            extension,
            command,
            ..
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
        let should_paste = !state.simulated_clipboard
            && state
                .previous_input_focused
                .load(std::sync::atomic::Ordering::Relaxed);
        if should_paste {
            crate::hide_window(&app, true, true);
            std::thread::spawn(|| {
                #[cfg(target_os = "macos")]
                let settle = std::time::Duration::from_millis(20);
                #[cfg(not(target_os = "macos"))]
                let settle = std::time::Duration::from_millis(80);
                std::thread::sleep(settle);
                if let Err(error) = flickdash_platform::paste::paste_into_frontmost_app() {
                    eprintln!("flickdash: calculator paste failed: {error}");
                }
            });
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
                crate::note_window::open(&app, None)?;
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
                crate::note_window::open(&app, Some(note.id))?;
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
                crate::note_window::open(&app, Some(note.id))?;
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
                let screens = crate::workspaces::native_screens(&app)?;
                let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
                let insets = window_gap_insets(&state);
                let previous_rect = if action == "window.restore" {
                    let windows = flickdash_platform::window_ops::list_windows(true).ok();
                    windows
                        .as_deref()
                        .and_then(|list| {
                            crate::window_bridge::pick_target_window(
                                list,
                                target_pid,
                                std::process::id(),
                            )
                        })
                        .and_then(|win| peek_window_rect(&state, win.id))
                } else {
                    None
                };
                let (window_id, original, _result) = crate::window_bridge::apply_active_layout_command_for_target(
                    &screens,
                    action,
                    target_pid,
                    std::process::id(),
                    previous_rect,
                    insets,
                )?;
                if action == "window.restore" {
                    pop_window_rect(&state, window_id);
                } else {
                    push_window_rect(&state, window_id, original);
                }
                record_use(&state, &command.id)?;
                record_history(
                    &state,
                    "builtin",
                    &command.id,
                    query.as_deref().unwrap_or(""),
                );
                crate::hide_window(&app, true, true);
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

#[tauri::command]
pub async fn process_list() -> Result<Vec<ProcessRow>, String> {
    // The list is polled while the process monitor is open; collecting it
    // spawns `ps` / `tasklist` and reads kernel counters, so it runs on the
    // blocking pool instead of stalling the window thread every poll.
    tauri::async_runtime::spawn_blocking(|| {
        flickdash_platform::processes::list_processes()
            .map(|rows| {
                rows.into_iter()
                    .map(|row| ProcessRow {
                        pid: row.pid,
                        name: row.name,
                        cpu_percent: row.cpu_percent,
                        cpu_value: row.cpu_value,
                        memory: row.memory,
                        memory_kb: row.memory_kb,
                        start_time: row.start_time,
                        icon_path: row.icon_path,
                    })
                    .collect()
            })
            .map_err(|error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.process.unsupported: {detail}")
                }
                other => format!("error.process.list_failed: {other}"),
            })
    })
    .await
    .map_err(|_| "error.process.list_failed".to_string())?
}

#[tauri::command]
pub async fn process_kill(pid: u32, force: bool, start_time: Option<u64>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::processes::kill_process_checked(pid, force, start_time).map_err(
            |error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.process.unsupported: {detail}")
                }
                flickdash_platform::PlatformError::ApplicationNotRunning(_) => {
                    "error.process.target_unavailable".to_string()
                }
                other => format!("error.process.kill_failed: {other}"),
            },
        )
    })
    .await
    .map_err(|_| "error.process.kill_failed".to_string())?
}

/// Returns a data URL for the icon of the application behind a process.
///
/// Processes share icons by application bundle, so requests are keyed by
/// their path and reuse the bounded icon cache and extraction limiter.
/// Extraction runs on the blocking pool; the window thread stays free.
#[tauri::command]
pub async fn process_icon(
    state: State<'_, AppState>,
    path: String,
) -> Result<Option<String>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return Ok(None);
    }
    let key = format!("process:{trimmed}");
    let icon_path = trimmed.to_string();
    let mut retried = false;
    loop {
        if let Some(cached) = state.icon_cache.get(&key) {
            return Ok(cached);
        }
        let generation = state.icon_cache.generation();
        if let Some(waiter) = state.icon_cache.subscribe(&key) {
            let icon = tauri::async_runtime::spawn_blocking(move || waiter.recv().unwrap_or(None))
                .await
                .unwrap_or(None);
            if icon.is_some() || state.icon_cache.generation() == generation {
                return Ok(icon);
            }
            if retried {
                return Ok(state.icon_cache.get(&key).unwrap_or(None));
            }
            retried = true;
            continue;
        }
        let limiter = state.icon_limiter.clone();
        let extraction_path = icon_path.clone();
        let bytes = tauri::async_runtime::spawn_blocking(move || {
            let _slot = limiter.acquire();
            flickdash_platform::application_icon(&extraction_path)
        })
        .await
        .ok()
        .flatten();
        let icon = bytes.map(|bytes| {
            const PREFIX: &str = "data:image/png;base64,";
            use base64::Engine;
            format!(
                "{PREFIX}{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        });
        state.icon_cache.store_at(&key, generation, icon.clone());
        return Ok(icon);
    }
}

/// A snapshot of the machine: CPU, memory and disk usage.
#[tauri::command]
pub async fn system_metrics() -> Result<SystemMetricsView, String> {
    // Polled every two seconds by the monitor page; the kernel calls and the
    // disk statfs stay off the window thread.
    tauri::async_runtime::spawn_blocking(|| {
        let metrics = flickdash_platform::metrics::sample().map_err(|error| match error {
            flickdash_platform::PlatformError::Unsupported(detail) => {
                format!("error.metrics.unsupported: {detail}")
            }
            other => format!("error.metrics.sample_failed: {other}"),
        })?;
        Ok(SystemMetricsView {
            cpu_percent: metrics.cpu_percent,
            cpu_user_percent: metrics.cpu_user_percent,
            cpu_system_percent: metrics.cpu_system_percent,
            cpu_cores: metrics.cpu_cores,
            memory_used: format_kb(metrics.memory_used_kb),
            memory_total: format_kb(metrics.memory_total_kb),
            memory_percent: flickdash_platform::metrics::memory_percent(
                metrics.memory_used_kb,
                metrics.memory_total_kb,
            ),
            disk_used: format_kb(metrics.disk_used_kb),
            disk_total: format_kb(metrics.disk_total_kb),
            disk_percent: flickdash_platform::metrics::disk_percent(
                metrics.disk_used_kb,
                metrics.disk_total_kb,
            ),
        })
    })
    .await
    .map_err(|_| "error.metrics.sample_failed".to_string())?
}

/// Formats a size in kilobytes the way the process list does.
fn format_kb(kb: u64) -> String {
    if kb >= 1024 * 1024 {
        format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
    } else if kb >= 1024 {
        format!("{:.0} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: String,
    pub cpu_value: f64,
    pub memory: String,
    pub memory_kb: u64,
    pub start_time: Option<u64>,
    pub icon_path: Option<String>,
}

/// The applications that can be uninstalled.
#[tauri::command]
pub async fn uninstall_list() -> Result<Vec<UninstallRow>, String> {
    // Enumerating application bundles reads and parses every Info.plist.
    tauri::async_runtime::spawn_blocking(|| {
        flickdash_platform::uninstall::list_applications()
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| UninstallRow {
                        id: entry.id,
                        name: entry.name,
                        version: entry.version,
                        location: entry.location,
                    })
                    .collect()
            })
            .map_err(|error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.uninstall.unsupported: {detail}")
                }
                other => format!("error.uninstall.list_failed: {other}"),
            })
    })
    .await
    .map_err(|_| "error.uninstall.list_failed".to_string())?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    /// False means the platform only handed off to its uninstaller so far.
    pub verified: bool,
}

/// Removes an application by its id.
#[tauri::command]
pub async fn uninstall_run(id: String) -> Result<UninstallResult, String> {
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::uninstall::uninstall(&id)
    })
        .await
        .map_err(|_| "error.uninstall.failed".to_string())?
        .map_err(|error| match error {
            flickdash_platform::PlatformError::ApplicationStillRunning(detail) => {
                format!("error.uninstall.running: {detail}")
            }
            flickdash_platform::PlatformError::Unsupported(detail) => {
                format!("error.uninstall.unsupported: {detail}")
            }
            other => format!("error.uninstall.failed: {other}"),
        })?;
    Ok(UninstallResult {
        verified: outcome.verified,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsView {
    pub cpu_percent: f32,
    pub cpu_user_percent: f32,
    pub cpu_system_percent: f32,
    pub cpu_cores: u32,
    pub memory_used: String,
    pub memory_total: String,
    pub memory_percent: f32,
    pub disk_used: String,
    pub disk_total: String,
    pub disk_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallRow {
    pub id: String,
    pub name: String,
    pub version: String,
    pub location: String,
}

#[tauri::command]
pub fn window_layout_commands() -> Vec<crate::window_bridge::WindowCommandDescriptor> {
    crate::window_bridge::list_window_layout_commands()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowScreenView {
    pub id: u32,
    pub name: String,
    pub frame: flickdash_core::window_layout::Rect,
    pub work_area: flickdash_core::window_layout::Rect,
    pub scale_factor: f64,
    pub is_primary: bool,
}

fn collect_screen_views(app: &AppHandle) -> Vec<WindowScreenView> {
    let primary_name = app
        .primary_monitor()
        .ok()
        .flatten()
        .and_then(|monitor| monitor.name().cloned());
    let primary_pos = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| *monitor.position());
    let monitors = app.available_monitors().unwrap_or_default();
    monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let scale = monitor.scale_factor();
            let safe_scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            let pos = monitor.position();
            let size = monitor.size();
            let work = monitor.work_area();
            let frame = flickdash_core::window_layout::Rect::new(
                (f64::from(pos.x) / safe_scale).round() as i32,
                (f64::from(pos.y) / safe_scale).round() as i32,
                (f64::from(size.width) / safe_scale).round() as i32,
                (f64::from(size.height) / safe_scale).round() as i32,
            );
            let work_area = flickdash_core::window_layout::Rect::new(
                (f64::from(work.position.x) / safe_scale).round() as i32,
                (f64::from(work.position.y) / safe_scale).round() as i32,
                (f64::from(work.size.width) / safe_scale).round() as i32,
                (f64::from(work.size.height) / safe_scale).round() as i32,
            );
            let name = monitor
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Display {}", index + 1));
            let is_primary = match (&primary_name, primary_pos) {
                (Some(p_name), _) => monitor.name() == Some(p_name),
                (None, Some(p_pos)) => *pos == p_pos,
                (None, None) => index == 0,
            };
            WindowScreenView {
                id: (index + 1) as u32,
                name,
                frame,
                work_area,
                scale_factor: safe_scale,
                is_primary,
            }
        })
        .collect()
}

pub(crate) fn collect_screens(app: &AppHandle) -> Vec<flickdash_core::window_layout::Screen> {
    collect_screen_views(app)
        .into_iter()
        .map(|view| {
            flickdash_core::window_layout::Screen::new(
                view.id,
                view.frame,
                view.work_area,
                view.scale_factor,
                view.is_primary,
            )
        })
        .collect()
}

#[tauri::command]
pub fn window_layout_screens(app: AppHandle) -> Vec<WindowScreenView> {
    collect_screen_views(&app)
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

fn window_gap_insets(state: &AppState) -> flickdash_core::window_layout::Insets {
    let gap = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting(crate::state::WINDOW_GAP_SETTING).ok().flatten())
        .and_then(|raw| raw.parse::<i32>().ok())
        .filter(|value| matches!(value, 0 | 4 | 8 | 12 | 16))
        .unwrap_or(0);
    flickdash_core::window_layout::Insets::new(gap, gap, gap, gap)
}

fn push_window_rect(
    state: &AppState,
    window_id: u64,
    rect: flickdash_platform::window_ops::WindowRect,
) {
    if let Ok(mut guard) = state.last_window_rects.lock() {
        let stack = guard.entry(window_id).or_default();
        if stack.last().copied() == Some(rect) {
            return;
        }
        stack.push(rect);
        if stack.len() > crate::state::MAX_WINDOW_RESTORE_HISTORY {
            let overflow = stack.len() - crate::state::MAX_WINDOW_RESTORE_HISTORY;
            stack.drain(0..overflow);
        }
    }
}

fn peek_window_rect(
    state: &AppState,
    window_id: u64,
) -> Option<flickdash_platform::window_ops::WindowRect> {
    state
        .last_window_rects
        .lock()
        .ok()
        .and_then(|guard| guard.get(&window_id).and_then(|stack| stack.last().copied()))
}

fn pop_window_rect(state: &AppState, window_id: u64) {
    if let Ok(mut guard) = state.last_window_rects.lock() {
        if let Some(stack) = guard.get_mut(&window_id) {
            stack.pop();
            if stack.is_empty() {
                guard.remove(&window_id);
            }
        }
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn window_layout_apply(
    app: AppHandle,
    state: State<'_, AppState>,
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
    let previous = previous_rect
        .map(|rect| {
            flickdash_platform::window_ops::WindowRect::new(rect.x, rect.y, rect.width, rect.height)
        })
        .or_else(|| {
            let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
            let windows = flickdash_platform::window_ops::list_windows(true).ok()?;
            let win = crate::window_bridge::pick_target_window(
                &windows,
                target_pid,
                std::process::id(),
            )?;
            peek_window_rect(&state, win.id)
        });
    let insets = insets.unwrap_or_else(|| window_gap_insets(&state));
    let result = if dry_run == Some(false) {
        let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
        let native_screens = crate::workspaces::native_screens(&app)?;
        let (window_id, original, op_result) = crate::window_bridge::apply_active_layout_command_for_target(
            &native_screens,
            &command_id,
            target_pid,
            std::process::id(),
            previous,
            insets,
        )?;
        if command_id == "window.restore" {
            pop_window_rect(&state, window_id);
        } else {
            push_window_rect(&state, window_id, original);
        }
        crate::hide_window(&app, true, true);
        op_result
    } else {
        let resolved_screens = if screens.is_empty() {
            collect_screens(&app)
        } else {
            screens
        };
        crate::window_bridge::plan_layout_command(
            flickdash_platform::window_ops::window_ops_enabled(dry_run),
            &resolved_screens,
            current,
            &command_id,
            previous,
            insets,
        )?
    };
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
pub fn window_open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .status()
            .map_err(|_| crate::window_bridge::ERR_UNSUPPORTED.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(crate::window_bridge::ERR_UNSUPPORTED.to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(crate::window_bridge::ERR_UNSUPPORTED.to_string())
    }
}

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
pub fn clip_write(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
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

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleShortcutItemDto {
    pub name: String,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerToysStatusDto {
    pub supported: bool,
    pub installed: bool,
    pub install_dir: Option<String>,
    pub has_settings_cli: bool,
    pub has_light_switch_cli: bool,
    pub has_awake_cli: bool,
    pub download_url: String,
}

#[tauri::command]
pub fn apple_shortcuts_available() -> bool {
    flickdash_platform::apple_shortcuts::is_available()
}

#[tauri::command]
pub async fn apple_shortcuts_list() -> Result<Vec<AppleShortcutItemDto>, String> {
    let items = tauri::async_runtime::spawn_blocking(flickdash_platform::apple_shortcuts::list_shortcuts)
        .await
        .map_err(|_| "error.apple_shortcuts.list_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.apple_shortcuts.unsupported".to_string()
            }
            _ => format!("error.apple_shortcuts.list_failed: {err}"),
        })?;
    Ok(items
        .into_iter()
        .map(|item| AppleShortcutItemDto {
            name: item.name,
            folder: item.folder,
        })
        .collect())
}

#[tauri::command]
pub async fn apple_shortcuts_run(name: String) -> Result<(), String> {
    if !flickdash_platform::apple_shortcuts::is_valid_name(&name) {
        return Err("error.apple_shortcuts.invalid_name".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::apple_shortcuts::run_shortcut(&name)
    })
    .await
    .map_err(|_| "error.apple_shortcuts.run_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.apple_shortcuts.unsupported".to_string()
        }
        _ => format!("error.apple_shortcuts.run_failed: {err}"),
    })
}

#[tauri::command]
pub async fn apple_shortcuts_view(name: String) -> Result<(), String> {
    if !flickdash_platform::apple_shortcuts::is_valid_name(&name) {
        return Err("error.apple_shortcuts.invalid_name".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::apple_shortcuts::view_shortcut(&name)
    })
    .await
    .map_err(|_| "error.apple_shortcuts.view_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.apple_shortcuts.unsupported".to_string()
        }
        _ => format!("error.apple_shortcuts.view_failed: {err}"),
    })
}

#[tauri::command]
pub fn powertoys_status() -> PowerToysStatusDto {
    let status = flickdash_platform::powertoys::detect();
    PowerToysStatusDto {
        supported: status.supported,
        installed: status.installed,
        install_dir: status.install_dir,
        has_settings_cli: status.has_settings_cli,
        has_light_switch_cli: status.has_light_switch_cli,
        has_awake_cli: status.has_awake_cli,
        download_url: status.download_url,
    }
}

#[tauri::command]
pub async fn powertoys_modules() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::list_modules_json)
        .await
        .map_err(|_| "error.powertoys.modules_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.modules_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_set_module_enabled(module_id: String, enabled: bool) -> Result<(), String> {
    if !flickdash_platform::powertoys::is_safe_module_id(&module_id) {
        return Err("error.powertoys.invalid_module_id".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::powertoys::set_module_enabled(&module_id, enabled)
    })
    .await
    .map_err(|_| "error.powertoys.action_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.powertoys.not_installed".to_string()
        }
        _ => format!("error.powertoys.action_failed: {err}"),
    })
}

#[tauri::command]
pub async fn powertoys_light_switch_status() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::light_switch_status_json)
        .await
        .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.light_switch_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_light_switch_toggle() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::light_switch_toggle)
        .await
        .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.light_switch_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_light_switch_set_mode(mode: String) -> Result<(), String> {
    if !flickdash_platform::powertoys::is_safe_light_switch_mode(&mode) {
        return Err("error.powertoys.invalid_mode".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::powertoys::light_switch_set_mode(&mode)
    })
    .await
    .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.powertoys.not_installed".to_string()
        }
        _ => format!("error.powertoys.light_switch_failed: {err}"),
    })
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
pub fn settings_close(app: AppHandle) {
    crate::settings_window::close(&app);
}

#[tauri::command]
pub fn preview_open(app: AppHandle, path: String, name: Option<String>) -> Result<(), String> {
    let label = name.unwrap_or_else(|| {
        std::path::Path::new(&path)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone())
    });
    crate::preview_window::open(&app, path, label)
}

#[tauri::command]
pub fn preview_close(app: AppHandle) {
    crate::preview_window::close(&app);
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

fn create_note_record(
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

fn create_daily_note_record(
    state: &AppState,
    date: Option<&str>,
) -> Result<flickdash_core::notes::Note, String> {
    let target_date = match date {
        Some(value) => flickdash_core::notes::validate_daily_date(value)
            .map_err(|code| code.to_string())?,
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
pub fn note_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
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
pub fn note_open(app: AppHandle, note_id: Option<String>) -> Result<(), String> {
    crate::note_window::open(&app, note_id)
}

#[tauri::command]
pub fn note_close(app: AppHandle) {
    crate::note_window::close(&app);
}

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
    use super::notice_code;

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
