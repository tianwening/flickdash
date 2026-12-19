use flickdash_core::model::{CommandKind, CommandPayload, PluginMode};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::state::{now_seconds, AppState};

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
    }
}

fn record_use(state: &AppState, command_id: &str) -> Result<(), String> {
    let now = now_seconds();
    {
        let store = state.store.lock().map_err(|_| "store is poisoned".to_string())?;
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

#[tauri::command]
pub fn search(state: State<'_, AppState>, query: String) -> Result<Vec<SearchResult>, String> {
    let usage = state
        .usage
        .read()
        .map_err(|_| "usage is poisoned".to_string())?;
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;
    let results = index.search(&query, state.sensitivity, &usage, now_seconds(), 50);
    Ok(results
        .into_iter()
        .map(|item| SearchResult {
            id: item.command.id,
            kind: kind_name(item.command.kind).to_string(),
            title: item.command.title,
            subtitle: item.command.subtitle,
            positions: item.positions,
        })
        .collect())
}

#[tauri::command]
pub fn activate(
    app: AppHandle,
    state: State<'_, AppState>,
    command_id: String,
) -> Result<Activation, String> {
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
    record_use(&state, &command.id)?;

    match command.payload {
        CommandPayload::App { path, .. } => {
            flickdash_platform::launch_application(&path).map_err(|error| error.to_string())?;
            crate::hide_window(&app, false, true);
            Ok(Activation {
                kind: "app".into(),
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
                .start_session(&extension, &entry, mode, context)
                .map_err(|error| error.to_string())?;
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
                Ok(Activation {
                    kind: "builtin".into(),
                    session_id: None,
                    mode: None,
                    hidden: false,
                })
            }
            "quit" => {
                crate::plugin::stop_active_session(&app);
                app.exit(0);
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
pub fn hide(app: AppHandle) {
    crate::hide_window(&app, true, true);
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
    pub plugin_dir: String,
    pub runtime_path: String,
    pub runtime_exists: bool,
    pub plugin_runtime_running: bool,
    pub platform: String,
    pub version: String,
    pub hotkey_error: Option<String>,
}

#[tauri::command]
pub fn diagnostics(state: State<'_, AppState>) -> Result<Diagnostics, String> {
    let index_size = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?
        .len();
    Ok(Diagnostics {
        index_size,
        plugin_dir: state.plugin_dir.to_string_lossy().to_string(),
        runtime_path: state.runtime_path.to_string_lossy().to_string(),
        runtime_exists: state.runtime_path.exists(),
        plugin_runtime_running: state.plugin_host.is_running(),
        platform: std::env::consts::OS.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        hotkey_error: state
            .hotkey_error
            .lock()
            .ok()
            .and_then(|guard| guard.clone()),
    })
}
