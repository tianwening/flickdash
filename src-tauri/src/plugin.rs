use std::sync::Arc;

use flickdash_core::capabilities::{self, Capability};
use flickdash_core::host::MessageSink;
use flickdash_core::protocol::RuntimeMessage;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

fn debug_enabled() -> bool {
    std::env::var_os("FLICKDASH_DEBUG").is_some()
}

fn log_line(level: &str, message: &str) {
    if debug_enabled() {
        eprintln!("[flickdash:{level}] {message}");
    }
}

pub fn install_sink(app: &AppHandle) {
    let handle = app.clone();
    let state = app.state::<AppState>();
    let sink: MessageSink = Arc::new(move |message| handle_message(&handle, message));
    state.plugin_host.set_sink(sink);
}

fn clear_session(app: &AppHandle, session_id: &str) {
    let state = app.state::<AppState>();
    let mut guard = match state.active_session.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    if guard.as_deref() == Some(session_id) {
        *guard = None;
    }
}

pub fn session_active(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    state
        .active_session
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

pub fn stop_active_session(app: &AppHandle) {
    let state = app.state::<AppState>();
    let session = state
        .active_session
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(session_id) = session {
        let _ = state.plugin_host.stop_session(&session_id);
        let _ = app.emit("plugin://closed", json!({ "sessionId": session_id }));
    }
}

pub fn handle_message(app: &AppHandle, message: RuntimeMessage) {
    let state = app.state::<AppState>();
    match message {
        RuntimeMessage::Ready { node_version } => {
            log_line("info", &format!("plugin runtime ready on node {node_version}"));
        }
        RuntimeMessage::Log { level, message } => log_line(&level, &message),
        RuntimeMessage::Render { session_id, tree } => {
            // A tree of an older session must not replace the tree of the
            // session the user is looking at.
            if !crate::state::session_is_current(&state, &session_id) {
                log_line("debug", &format!("ignoring a late render of {session_id}"));
                return;
            }
            let _ = app.emit(
                "plugin://render",
                json!({ "sessionId": session_id, "tree": tree }),
            );
        }
        RuntimeMessage::Finished { session_id } => {
            clear_session(app, &session_id);
            if !crate::state::session_is_current(&state, &session_id) {
                return;
            }
            let _ = app.emit("plugin://finished", json!({ "sessionId": session_id }));
        }
        RuntimeMessage::Failed {
            session_id,
            message,
        } => {
            clear_session(app, &session_id);
            if !crate::state::session_is_current(&state, &session_id) {
                return;
            }
            let _ = app.emit(
                "plugin://failed",
                json!({ "sessionId": session_id, "message": message }),
            );
        }
        RuntimeMessage::HostCall {
            session_id,
            call_id,
            api,
            method,
            args,
        } => handle_host_call(app, &session_id, call_id, &api, &method, &args),
    }
}

fn string_argument(args: &[Value], key: &str) -> Result<String, String> {
    args.first()
        .and_then(|value| value.get(key))
        .and_then(|value| value.as_str())
        .map(|value| value.to_string())
        .ok_or_else(|| format!("missing {key}"))
}

fn execute(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    capability: Capability,
    args: &[Value],
) -> Result<Value, String> {
    match capability {
        Capability::ClipboardCopy => {
            let text = string_argument(args, "text")?;
            crate::commands::write_clipboard(app, state, text)?;
            Ok(Value::Null)
        }
        Capability::ClipboardRead => {
            let text = crate::commands::read_clipboard(app, state)?;
            Ok(Value::String(text))
        }
        Capability::ClipboardClear => {
            crate::commands::write_clipboard(app, state, String::new())?;
            Ok(Value::Null)
        }
        Capability::OpenTarget => {
            let target = string_argument(args, "target")?;
            flickdash_platform::open_target(&target).map_err(|error| error.to_string())?;
            Ok(Value::Null)
        }
        Capability::ShowToast => {
            let title = string_argument(args, "title")?;
            let message = args
                .first()
                .and_then(|value| value.get("message"))
                .and_then(|value| value.as_str())
                .unwrap_or_default();
            let style = args
                .first()
                .and_then(|value| value.get("style"))
                .and_then(|value| value.as_str())
                .unwrap_or("info");
            let _ = app.emit(
                "plugin://toast",
                json!({ "style": style, "title": title, "message": message }),
            );
            Ok(Value::Null)
        }
        Capability::ShowHud => {
            let title = string_argument(args, "title")?;
            let _ = app.emit("plugin://hud", json!({ "title": title }));
            Ok(Value::Null)
        }
        Capability::CloseWindow => {
            crate::hide_window(app, true, false);
            Ok(Value::Null)
        }
        Capability::StorageGet
        | Capability::StorageSet
        | Capability::StorageRemove
        | Capability::StorageAll => {
            let extension = state
                .plugin_host
                .session_extension(session_id)
                .ok_or_else(|| "unknown session".to_string())?;
            match capability {
                Capability::StorageGet => {
                    let key = string_argument(args, "key")?;
                    let value = state
                        .plugin_storage
                        .get(&extension, &key)
                        .map_err(|error| error.to_string())?;
                    Ok(value.map(Value::String).unwrap_or(Value::Null))
                }
                Capability::StorageSet => {
                    let key = string_argument(args, "key")?;
                    let value = string_argument(args, "value")?;
                    state
                        .plugin_storage
                        .set(&extension, &key, &value)
                        .map_err(|error| error.to_string())?;
                    Ok(Value::Null)
                }
                Capability::StorageRemove => {
                    let key = string_argument(args, "key")?;
                    let value = state
                        .plugin_storage
                        .remove(&extension, &key)
                        .map_err(|error| error.to_string())?;
                    Ok(value.map(Value::String).unwrap_or(Value::Null))
                }
                _ => {
                    let values = state
                        .plugin_storage
                        .all(&extension)
                        .map_err(|error| error.to_string())?;
                    Ok(json!(values))
                }
            }
        }
        Capability::Log => {
            let message = string_argument(args, "message")?;
            let level = args
                .first()
                .and_then(|value| value.get("level"))
                .and_then(|value| value.as_str())
                .unwrap_or("info");
            log_line(level, &message);
            Ok(Value::Null)
        }
    }
}

fn handle_host_call(
    app: &AppHandle,
    session_id: &str,
    call_id: u64,
    api: &str,
    method: &str,
    args: &[Value],
) {
    let state = app.state::<AppState>();
    let capability = match capabilities::resolve(api, method) {
        Ok(value) => value,
        Err(error) => {
            let _ = state
                .plugin_host
                .respond(call_id, false, None, Some(error.to_string()));
            return;
        }
    };
    match execute(app, &state, session_id, capability, args) {
        Ok(value) => {
            log_line("debug", &format!("host call {api}.{method} ok"));
            let _ = state.plugin_host.respond(call_id, true, Some(value), None);
        }
        Err(error) => {
            log_line("debug", &format!("host call {api}.{method} failed: {error}"));
            let _ = state.plugin_host.respond(call_id, false, None, Some(error));
        }
    }
}
