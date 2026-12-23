use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const CONFIRM_TIMEOUT: Duration = Duration::from_secs(30);

fn pending_confirms() -> &'static Mutex<HashMap<(String, u64), ()>> {
    static PENDING: OnceLock<Mutex<HashMap<(String, u64), ()>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn take_pending_confirm(session_id: &str, call_id: u64) -> bool {
    pending_confirms()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&(session_id.to_string(), call_id)))
        .is_some()
}

fn cancel_confirms_for_session(app: &AppHandle, session_id: &str) {
    let call_ids: Vec<u64> = match pending_confirms().lock() {
        Ok(mut map) => {
            let keys: Vec<(String, u64)> = map
                .keys()
                .filter(|(sid, _)| sid == session_id)
                .cloned()
                .collect();
            keys.into_iter()
                .filter_map(|key| {
                    let id = key.1;
                    map.remove(&key).map(|_| id)
                })
                .collect()
        }
        Err(_) => return,
    };
    let state = app.state::<AppState>();
    for call_id in call_ids {
        let _ =
            state
                .plugin_host
                .respond(session_id, call_id, true, Some(Value::Bool(false)), None);
    }
}

#[tauri::command]
pub fn plugin_confirm_reply(
    app: AppHandle,
    session_id: String,
    call_id: u64,
    confirmed: bool,
) -> Result<(), String> {
    if !take_pending_confirm(&session_id, call_id) {
        return Ok(());
    }
    let state = app.state::<AppState>();
    let _ = state.plugin_host.respond(
        &session_id,
        call_id,
        true,
        Some(Value::Bool(confirmed)),
        None,
    );
    Ok(())
}

use flickdash_core::capabilities::{self, Capability};
use flickdash_core::host::MessageSink;
use flickdash_core::model::{CommandKind, CommandPayload};
use flickdash_core::oauth::{AuthorizationCallback, TokenSet};
use flickdash_core::open_target;
use flickdash_core::protocol::RuntimeMessage;
use flickdash_core::registry::{Plugin, Registry};
use flickdash_core::secrets::SecretValue;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::oauth_host::OAuthHost;
use crate::state::AppState;

/// The clock skew the OAuth client applies to an expiry.
const OAUTH_CLOCK_SKEW: Duration = Duration::from_secs(30);

/// How many commands a plugin may launch after another one.
///
/// The bound is what keeps a cycle of two plugins that launch each other
/// from spinning forever.
const MAX_LAUNCH_DEPTH: u16 = 3;

#[tauri::command]
pub fn list_plugins(app: AppHandle) -> Result<Vec<Plugin>, String> {
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "store is poisoned")?;
    store.plugins().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn install_plugin(app: AppHandle, source: String) -> Result<Plugin, String> {
    tauri::async_runtime::spawn_blocking(move || install_local(app, source))
        .await
        .map_err(|_| "error.plugin.install_failed")?
}

pub(crate) fn install_local(app: AppHandle, source: String) -> Result<Plugin, String> {
    if !std::path::Path::new(&source).is_absolute()
        || source.starts_with("//")
        || source.starts_with(r"\\")
    {
        return Err("error.plugin.path_not_absolute".into());
    }
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "store is poisoned")?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    let plugin = registry
        .install(std::path::Path::new(&source))
        .map_err(|error| error.to_string())?;
    drop(store);
    refresh_plugin(&app, &plugin.id, Some(false))?;
    Ok(plugin)
}

#[tauri::command]
pub fn set_plugin_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    refresh_plugin(&app, &id, Some(enabled))
}

#[tauri::command]
pub fn uninstall_plugin(app: AppHandle, id: String) -> Result<(), String> {
    refresh_plugin(&app, &id, None)
}

fn refresh_plugin(app: &AppHandle, id: &str, enabled: Option<bool>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "store is poisoned")?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    let aliases = store.aliases().map_err(|error| error.to_string())?;
    let mut index = state.index.write().map_err(|_| "index is poisoned")?;
    match enabled {
        Some(value) => registry.set_enabled(id, value),
        None => registry.uninstall(id),
    }
    .map_err(|error| error.to_string())?;
    if enabled.is_none() {
        // An uninstalled extension must not leave a credential behind.
        let erased = crate::preferences::erase_extension_secrets(state.secret_store.as_ref(), id)
            .unwrap_or(0);
        if erased > 0 {
            log_line("debug", "extension secrets erased on uninstall");
        }
        if let Ok(mut hosts) = state.oauth_hosts.lock() {
            hosts.remove(id);
        }
    }
    let mut commands = index.commands().iter().filter(|command| {
        !matches!(&command.payload, CommandPayload::Plugin { extension, .. } if extension.eq_ignore_ascii_case(id))
    }).cloned().collect::<Vec<_>>();
    let mut closed_sessions = Vec::new();
    if enabled == Some(true) {
        commands.extend(registry.commands().map_err(|error| error.to_string())?.into_iter().filter(|command| {
            matches!(&command.payload, CommandPayload::Plugin { extension, .. } if extension == id)
        }));
    } else {
        closed_sessions = state.plugin_host.stop_extension(id);
    }
    index.replace(commands);
    index.set_aliases(&crate::state::alias_map(&aliases));
    let count = index.len();
    drop(index);
    drop(store);
    if !closed_sessions.is_empty() {
        let cleared = state.active_session.lock().ok().and_then(|mut guard| {
            if guard
                .as_deref()
                .map(|active| closed_sessions.iter().any(|session| session == active))
                .unwrap_or(false)
            {
                guard.take()
            } else {
                None
            }
        });
        if let Some(session_id) = cleared {
            let _ = app.emit("plugin://closed", json!({ "sessionId": session_id }));
        }
    }
    state.icon_cache.invalidate();
    let _ = app.emit("launcher://index-updated", count);
    Ok(())
}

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
    cancel_confirms_for_session(app, session_id);
    let state = app.state::<AppState>();
    if let Ok(mut depths) = state.launch_depth.lock() {
        depths.remove(session_id);
    }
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
        cancel_confirms_for_session(app, &session_id);
        let _ = state.plugin_host.stop_session(&session_id);
        let _ = app.emit("plugin://closed", json!({ "sessionId": session_id }));
    }
}

pub fn handle_message(app: &AppHandle, message: RuntimeMessage) {
    let state = app.state::<AppState>();
    match message {
        RuntimeMessage::Ready { node_version } => {
            log_line(
                "info",
                &format!("plugin runtime ready on node {node_version}"),
            );
        }
        RuntimeMessage::Log { .. } => log_line("debug", "plugin log received"),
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

fn optional_string(args: &[Value], key: &str) -> Option<String> {
    args.first()
        .and_then(|value| value.get(key))
        .and_then(|value| value.as_str())
        .map(|value| value.to_string())
}

/// The names of the commands an extension offers.
fn plugin_commands_of(state: &AppState, extension: &str) -> Vec<String> {
    let index = match state.index.read() {
        Ok(index) => index,
        Err(_) => return Vec::new(),
    };
    index
        .commands()
        .iter()
        .filter_map(|command| match &command.payload {
            CommandPayload::Plugin {
                extension: name,
                command,
                ..
            } if name.eq_ignore_ascii_case(extension) => Some(command.clone()),
            _ => None,
        })
        .collect()
}

/// The applications the host knows about.
///
/// The list comes from the read-only index, so a plugin never gets a path
/// the launcher does not already show. A path filter narrows the list to
/// the applications below that path.
fn application_list(state: &AppState, path_filter: Option<&str>) -> Value {
    let index = match state.index.read() {
        Ok(index) => index,
        Err(_) => return Value::Array(Vec::new()),
    };
    let rows: Vec<Value> = index
        .commands()
        .iter()
        .filter(|command| command.kind == CommandKind::App)
        .filter_map(|command| match &command.payload {
            CommandPayload::App { path, bundle_id } => {
                if let Some(filter) = path_filter {
                    if !path.starts_with(filter) {
                        return None;
                    }
                }
                Some(json!({
                    "id": command.id,
                    "name": command.title,
                    "path": path,
                    "bundleId": bundle_id,
                }))
            }
            _ => None,
        })
        .collect();
    Value::Array(rows)
}

/// The OAuth coordinator of one extension.
fn oauth_host<'a>(
    hosts: &'a mut HashMap<String, OAuthHost>,
    extension: &str,
) -> Result<&'a mut OAuthHost, String> {
    if !hosts.contains_key(extension) {
        let host = OAuthHost::new(extension.to_string(), OAUTH_CLOCK_SKEW)?;
        hosts.insert(extension.to_string(), host);
    }
    hosts
        .get_mut(extension)
        .ok_or_else(|| "error.oauth.state_unavailable".to_string())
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
            // The target is checked again right before it is handed to the
            // system, so a value that got past the runtime boundary can never
            // reach the opener.
            open_target::open_validated(&target, |value| {
                flickdash_platform::open_target(value).map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string())?;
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
        Capability::ConfirmAlert => Ok(Value::Bool(false)),
        Capability::CloseWindow => {
            crate::hide_window(app, true, false);
            Ok(Value::Null)
        }
        Capability::StorageGet
        | Capability::StorageSet
        | Capability::StorageRemove
        | Capability::StorageAll => {
            let _guard = state.index.read().map_err(|_| "index is poisoned")?;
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
            string_argument(args, "message")?;
            log_line("debug", "plugin log received");
            Ok(Value::Null)
        }
        Capability::GetApplications => {
            let filter = optional_string(args, "path");
            Ok(application_list(state, filter.as_deref()))
        }
        Capability::GetFrontmostApplication => {
            let injected = state
                .frontmost_override
                .lock()
                .ok()
                .and_then(|guard| guard.clone());
            let app = match injected {
                Some(app) => Some(app),
                None => flickdash_platform::frontmost_application(),
            };
            Ok(match app {
                Some(app) => json!({ "id": app.id, "name": app.name }),
                None => Value::Null,
            })
        }
        Capability::OpenExtensionPreferences => {
            let extension = state
                .plugin_host
                .session_extension(session_id)
                .ok_or_else(|| "error.plugin.unknown_session".to_string())?;
            let _ = app.emit(
                "launcher://plugin-preferences",
                json!({ "extensionId": extension }),
            );
            Ok(json!({ "extensionId": extension }))
        }
        Capability::OpenCommandPreferences => {
            let extension = state
                .plugin_host
                .session_extension(session_id)
                .ok_or_else(|| "error.plugin.unknown_session".to_string())?;
            let commands = plugin_commands_of(state, &extension);
            let command = commands.first().cloned();
            let _ = app.emit(
                "launcher://plugin-preferences",
                json!({ "extensionId": extension, "command": command }),
            );
            Ok(json!({ "extensionId": extension, "command": command }))
        }
        Capability::LaunchCommand => launch_command(app, state, session_id, args),
        Capability::OAuthAuthorizationRequest => oauth_authorization_request(state, session_id),
        Capability::OAuthAuthorize => oauth_authorize(state, session_id, args),
        Capability::OAuthGetTokens => oauth_get_tokens(state, session_id),
        Capability::OAuthSetTokens => oauth_set_tokens(state, session_id, args),
        Capability::OAuthRemoveTokens => oauth_remove_tokens(state, session_id),
        Capability::BrowserExtensionGetTabs => {
            Ok(serde_json::to_value(state.browser_tabs.get_tabs())
                .unwrap_or_else(|_| serde_json::json!([])))
        }
        Capability::BrowserExtensionGetFrontmostTab => {
            Ok(serde_json::to_value(state.browser_tabs.get_frontmost_tab())
                .unwrap_or(serde_json::Value::Null))
        }
    }
}

/// Runs another command on behalf of a plugin.
///
/// Only an application, a quick link or an enabled plugin command can be
/// started. A plugin may not start a command of its own extension, and the
/// chain of launched commands is bounded, so two plugins that launch each
/// other cannot spin forever.
fn launch_command(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    args: &[Value],
) -> Result<Value, String> {
    let name = optional_string(args, "name");
    let command_id = optional_string(args, "commandId");
    if name.is_none() && command_id.is_none() {
        return Err("error.plugin.no_command".into());
    }
    let target = {
        let index = state
            .index
            .read()
            .map_err(|_| "index is poisoned".to_string())?;
        match &command_id {
            Some(id) => index.find(id).cloned(),
            None => {
                let wanted = name.unwrap_or_default().to_lowercase();
                index
                    .commands()
                    .iter()
                    .find(|command| {
                        command.title.to_lowercase() == wanted
                            || matches!(
                                &command.payload,
                                CommandPayload::Plugin { command, .. }
                                    if command.to_lowercase() == wanted
                            )
                    })
                    .cloned()
            }
        }
    }
    .ok_or_else(|| "error.plugin.unknown_command".to_string())?;
    match target.payload {
        CommandPayload::App { path, .. } => {
            flickdash_platform::launch_application(&path).map_err(|error| error.to_string())?;
            Ok(json!({ "kind": "app" }))
        }
        CommandPayload::Link { target } => {
            flickdash_core::link::open_validated(&target, |value| {
                flickdash_platform::open_target(value).map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string())?;
            Ok(json!({ "kind": "link" }))
        }
        CommandPayload::Builtin { .. } => Err("error.plugin.builtin_not_launchable".into()),
        CommandPayload::Plugin {
            extension,
            entry,
            mode,
            ..
        } => {
            let caller = state.plugin_host.session_extension(session_id);
            {
                let mut depths = state
                    .launch_depth
                    .lock()
                    .map_err(|_| "error.plugin.launch_depth_unavailable".to_string())?;
                let depth = depths.get(session_id).copied().unwrap_or(0);
                launch_depth_allows(caller.as_deref(), &extension, depth)?;
                depths.insert(session_id.to_string(), depth + 1);
            }
            let context = json!({
                "launchType": "userInitiated",
                "arguments": {},
                "extension": extension,
            });
            let started = state
                .plugin_host
                .start_session(state, &extension, &entry, mode, context)
                .map_err(|error| error.to_string())?;
            crate::state::note_session(app, &started);
            {
                let mut active = state
                    .active_session
                    .lock()
                    .map_err(|_| "session state is poisoned".to_string())?;
                *active = Some(started.clone());
            }
            Ok(json!({ "kind": "plugin", "sessionId": started }))
        }
    }
}

fn session_extension(state: &AppState, session_id: &str) -> Result<String, String> {
    state
        .plugin_host
        .session_extension(session_id)
        .ok_or_else(|| "error.plugin.unknown_session".to_string())
}

/// Decides whether a plugin may start another plugin command.
///
/// A plugin may not start a command of its own extension: that is the
/// shape a recursive loop takes. The depth of the chain is bounded as
/// well, so two extensions that start each other cannot spin forever.
fn launch_depth_allows(
    caller_extension: Option<&str>,
    target_extension: &str,
    depth: u16,
) -> Result<(), String> {
    if let Some(caller) = caller_extension {
        if caller.eq_ignore_ascii_case(target_extension) {
            return Err("error.plugin.recursive_launch".into());
        }
    }
    if depth >= MAX_LAUNCH_DEPTH {
        return Err("error.plugin.launch_depth_exceeded".into());
    }
    Ok(())
}

fn oauth_authorization_request(state: &AppState, session_id: &str) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let mut hosts = state
        .oauth_hosts
        .lock()
        .map_err(|_| "error.oauth.state_unavailable".to_string())?;
    let host = oauth_host(&mut hosts, &extension)?;
    let start = host.begin_authorization()?;
    Ok(json!({
        "state": start.state,
        "codeChallenge": start.code_challenge,
        "codeChallengeMethod": start.code_challenge_method,
        "codeVerifier": start.code_verifier,
    }))
}

fn oauth_authorize(state: &AppState, session_id: &str, args: &[Value]) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let callback = AuthorizationCallback {
        state: string_argument(args, "state")?,
        code: optional_string(args, "code"),
        error: optional_string(args, "error"),
    };
    let mut hosts = state
        .oauth_hosts
        .lock()
        .map_err(|_| "error.oauth.state_unavailable".to_string())?;
    let host = oauth_host(&mut hosts, &extension)?;
    let code = host.accept_callback(callback)?;
    Ok(json!({ "code": code }))
}

fn oauth_get_tokens(state: &AppState, session_id: &str) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let mut hosts = state
        .oauth_hosts
        .lock()
        .map_err(|_| "error.oauth.state_unavailable".to_string())?;
    let host = oauth_host(&mut hosts, &extension)?;
    let tokens = host.stored_tokens(state.secret_store.as_ref());
    Ok(match tokens {
        Some(tokens) => json!({
            "extensionId": host.extension_id(),
            "accessToken": tokens.access_token().expose(),
            "refreshToken": tokens.refresh_token().map(|value| value.expose().to_string()),
            "expiresAt": tokens
                .expires_at()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs()),
            "scope": tokens.scope(),
        }),
        None => Value::Null,
    })
}

fn oauth_set_tokens(state: &AppState, session_id: &str, args: &[Value]) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let tokens = args
        .first()
        .and_then(|value| value.get("tokens"))
        .ok_or_else(|| "error.oauth.missing_token".to_string())?;
    let access_token = tokens
        .get("accessToken")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "error.oauth.missing_access_token".to_string())?;
    let refresh_token = tokens
        .get("refreshToken")
        .and_then(|value| value.as_str())
        .map(|value| SecretValue::new(value.to_string()));
    let scope = tokens
        .get("scope")
        .and_then(|value| value.as_str())
        .map(|value| value.to_string());
    let expires_at = tokens
        .get("expiresAt")
        .and_then(|value| value.as_u64())
        .map(|secs| std::time::UNIX_EPOCH + Duration::from_secs(secs));
    let set = TokenSet::new(
        SecretValue::new(access_token.to_string()),
        refresh_token,
        expires_at,
        scope,
    );
    let mut hosts = state
        .oauth_hosts
        .lock()
        .map_err(|_| "error.oauth.state_unavailable".to_string())?;
    let host = oauth_host(&mut hosts, &extension)?;
    host.put_tokens(state.secret_store.as_ref(), &set)?;
    Ok(Value::Null)
}

fn oauth_remove_tokens(state: &AppState, session_id: &str) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let mut hosts = state
        .oauth_hosts
        .lock()
        .map_err(|_| "error.oauth.state_unavailable".to_string())?;
    let host = oauth_host(&mut hosts, &extension)?;
    host.revoke(state.secret_store.as_ref())?;
    Ok(Value::Null)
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
    if !state.plugin_host.has_session(session_id) {
        let _ = state.plugin_host.respond(
            session_id,
            call_id,
            false,
            None,
            Some("unknown session".to_string()),
        );
        return;
    }
    let capability = match capabilities::resolve(api, method) {
        Ok(value) => value,
        Err(error) => {
            let _ = state.plugin_host.respond(
                session_id,
                call_id,
                false,
                None,
                Some(error.to_string()),
            );
            return;
        }
    };
    if capability == Capability::ConfirmAlert {
        let title = match string_argument(args, "title") {
            Ok(value) => value,
            Err(error) => {
                let _ = state
                    .plugin_host
                    .respond(session_id, call_id, false, None, Some(error));
                return;
            }
        };
        let message = args
            .first()
            .and_then(|value| value.get("message"))
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        let primary_title = args
            .first()
            .and_then(|value| value.get("primaryTitle"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let primary_style = args
            .first()
            .and_then(|value| value.get("primaryStyle"))
            .and_then(|value| value.as_str())
            .unwrap_or("default");
        let dismiss_title = args
            .first()
            .and_then(|value| value.get("dismissTitle"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if let Ok(mut map) = pending_confirms().lock() {
            map.insert((session_id.to_string(), call_id), ());
        }
        let _ = app.emit(
            "plugin://confirm",
            json!({
                "sessionId": session_id,
                "callId": call_id,
                "title": title,
                "message": message,
                "primaryTitle": primary_title,
                "primaryStyle": primary_style,
                "dismissTitle": dismiss_title,
            }),
        );
        let handle = app.clone();
        let sid = session_id.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(CONFIRM_TIMEOUT);
            if take_pending_confirm(&sid, call_id) {
                let state = handle.state::<AppState>();
                let _ =
                    state
                        .plugin_host
                        .respond(&sid, call_id, true, Some(Value::Bool(false)), None);
            }
        });
        return;
    }
    match execute(app, &state, session_id, capability, args) {
        Ok(value) => {
            log_line("debug", &format!("host call {api}.{method} ok"));
            let _ = state
                .plugin_host
                .respond(session_id, call_id, true, Some(value), None);
        }
        Err(error) => {
            log_line("debug", "host call failed");
            let _ = state
                .plugin_host
                .respond(session_id, call_id, false, None, Some(error));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_may_not_start_a_command_of_its_own_extension() {
        assert!(launch_depth_allows(Some("alpha"), "alpha", 0).is_err());
        assert!(launch_depth_allows(Some("alpha"), "ALPHA", 0).is_err());
        assert!(launch_depth_allows(Some("alpha"), "beta", 0).is_ok());
        assert!(launch_depth_allows(None, "beta", 0).is_ok());
    }

    #[test]
    fn the_chain_of_launched_commands_is_bounded() {
        assert!(launch_depth_allows(Some("alpha"), "beta", 0).is_ok());
        assert!(launch_depth_allows(Some("alpha"), "beta", MAX_LAUNCH_DEPTH - 1).is_ok());
        assert!(launch_depth_allows(Some("alpha"), "beta", MAX_LAUNCH_DEPTH).is_err());
    }
}
