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
use flickdash_core::manifest::ExtensionManifest;
use flickdash_core::model::{CommandKind, CommandPayload};
use flickdash_core::oauth::{AuthorizationCallback, TokenSet};
use flickdash_core::open_target;
use flickdash_core::permissions::Permission;
use flickdash_core::permissions::PermissionPolicy;
use flickdash_core::protocol::RuntimeMessage;
use flickdash_core::registry::{Plugin, Registry};
use flickdash_core::secrets::SecretValue;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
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
    let store = state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable")?;
    store.plugins().map_err(|error| error.to_string())
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginPermissionStatus {
    pub name: String,
    pub granted: bool,
}

fn installed_manifest(state: &AppState, id: &str) -> Result<ExtensionManifest, String> {
    if id.trim().is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("error.plugin.not_found".into());
    }
    let installed = {
        let store = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable".to_string())?;
        store
            .plugins()
            .map_err(|_| "error.plugin.unavailable".to_string())?
            .iter()
            .any(|plugin| plugin.id == id)
    };
    if !installed {
        return Err("error.plugin.not_found".into());
    }
    let raw = std::fs::read_to_string(state.data_dir.join("plugins").join(id).join("package.json"))
        .map_err(|_| "error.plugin.manifest_missing".to_string())?;
    ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.manifest_invalid".to_string())
}

pub(crate) fn stop_sessions_of(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let stopped = state.plugin_host.stop_extension(id);
    if stopped.is_empty() {
        return;
    }
    for session_id in &stopped {
        state.network_calls.cancel_session(session_id);
    }
    let cleared = state.active_session.lock().ok().and_then(|mut guard| {
        if guard
            .as_deref()
            .is_some_and(|active| stopped.iter().any(|session| session == active))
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

#[tauri::command]
pub async fn plugin_permissions(
    app: AppHandle,
    id: String,
) -> Result<Vec<PluginPermissionStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || plugin_permissions_now(app, id))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

fn plugin_permissions_now(
    app: AppHandle,
    id: String,
) -> Result<Vec<PluginPermissionStatus>, String> {
    let state = app.state::<AppState>();
    let manifest = installed_manifest(&state, &id)?;
    let policy = PermissionPolicy::from_manifest(&manifest);
    let rows = {
        let store = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable".to_string())?;
        store
            .plugin_permissions(&id)
            .map_err(|_| "error.plugin.unavailable".to_string())?
    };
    Ok(policy
        .declared_names()
        .into_iter()
        .map(|name| PluginPermissionStatus {
            name: name.to_string(),
            granted: rows
                .iter()
                .find(|(permission, _)| permission == name)
                .map(|(_, granted)| *granted)
                .unwrap_or(false),
        })
        .collect())
}

#[tauri::command]
pub async fn plugin_set_permission(
    app: AppHandle,
    id: String,
    permission: String,
    granted: bool,
) -> Result<Vec<PluginPermissionStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        plugin_set_permission_now(app, id, permission, granted)
    })
    .await
    .map_err(|_| "error.plugin.unavailable".to_string())?
}

fn plugin_set_permission_now(
    app: AppHandle,
    id: String,
    permission: String,
    granted: bool,
) -> Result<Vec<PluginPermissionStatus>, String> {
    let state = app.state::<AppState>();
    let _operation = state
        .plugin_lifecycle
        .lock()
        .map_err(|_| "error.plugin.unavailable")?;
    let manifest = installed_manifest(&state, &id)?;
    let policy = PermissionPolicy::from_manifest(&manifest);
    let parsed =
        Permission::parse(&permission).ok_or_else(|| "error.permission.unknown".to_string())?;
    if !policy.declares(parsed) {
        return Err("error.permission.not_declared".into());
    }
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable".to_string())?;
        let changed = store
            .set_plugin_permission(&id, parsed.as_str(), granted)
            .map_err(|_| "error.plugin.unavailable".to_string())?;
        if !changed {
            return Err("error.permission.not_declared".into());
        }
    }
    if !granted {
        // Revocation is live: an already rendered action cannot use the
        // revoked capability because the host checks the table on every call.
        // Ending the session also clears any pending confirmation.
        stop_sessions_of(&app, &id);
    }
    plugin_permissions_now(app.clone(), id)
}

/// Summary of a local Raycast extension directory before installation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInspection {
    pub root_path: String,
    pub id: String,
    pub title: String,
    pub version: String,
    pub command_count: usize,
    pub preference_count: usize,
    pub has_required_preference: bool,
    pub built: bool,
    pub missing_entries: Vec<String>,
    pub already_installed: bool,
    pub installed_version: Option<String>,
}

fn normalize_plugin_source(source: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("error.plugin.path_not_absolute".into());
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() || trimmed.starts_with("//") || trimmed.starts_with(r"\\") {
        return Err("error.plugin.path_not_absolute".into());
    }
    if path.is_file() && path.file_name().and_then(|name| name.to_str()) == Some("package.json") {
        return path
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "error.plugin.manifest_invalid".to_string());
    }
    Ok(path.to_path_buf())
}

fn inspect_plugin_dir(root: &Path, installed: Option<String>) -> Result<PluginInspection, String> {
    if !root.is_dir() {
        return Err("error.plugin.not_found".into());
    }
    let manifest_path = root.join("package.json");
    let metadata = manifest_path
        .symlink_metadata()
        .map_err(|_| "error.plugin.manifest_missing")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("error.plugin.manifest_invalid".into());
    }
    let raw =
        std::fs::read_to_string(&manifest_path).map_err(|_| "error.plugin.manifest_invalid")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.manifest_invalid")?;

    let payload = manifest.preferences_payload();
    let top_prefs = payload
        .get("preferences")
        .and_then(|value| value.as_array())
        .map(|items| items.as_slice())
        .unwrap_or(&[]);
    let commands = payload
        .get("commands")
        .and_then(|value| value.as_array())
        .map(|items| items.as_slice())
        .unwrap_or(&[]);
    let mut preference_count = top_prefs.len();
    let mut has_required_preference = top_prefs
        .iter()
        .any(|item| item.get("required").and_then(|value| value.as_bool()) == Some(true));
    for command in commands {
        if let Some(cmd_prefs) = command
            .get("preferences")
            .and_then(|value| value.as_array())
        {
            preference_count += cmd_prefs.len();
            if !has_required_preference {
                has_required_preference = cmd_prefs.iter().any(|item| {
                    item.get("required").and_then(|value| value.as_bool()) == Some(true)
                });
            }
        }
    }

    let mut missing_entries = Vec::new();
    for command in &manifest.commands {
        let candidate = root.join("dist").join(format!("{}.js", command.name));
        if !candidate.is_file() {
            missing_entries.push(command.name.clone());
        }
    }
    let dist_dir = root.join("dist");
    let has_dist_js = dist_dir.is_dir()
        && std::fs::read_dir(&dist_dir)
            .ok()
            .map(|entries| {
                entries.filter_map(Result::ok).any(|entry| {
                    matches!(
                        entry.path().extension().and_then(|ext| ext.to_str()),
                        Some("js" | "cjs" | "mjs")
                    )
                })
            })
            .unwrap_or(false);
    let built = has_dist_js && missing_entries.is_empty();

    let version = serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|value| {
            value
                .get("version")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "0.0.0".to_string());
    let title = manifest
        .title
        .clone()
        .unwrap_or_else(|| manifest.name.clone());

    Ok(PluginInspection {
        root_path: root.to_string_lossy().to_string(),
        id: manifest.name,
        title,
        version,
        command_count: manifest.commands.len(),
        preference_count,
        has_required_preference,
        built,
        missing_entries,
        already_installed: installed.is_some(),
        installed_version: installed,
    })
}

/// Opens a native folder dialog to select a local Raycast extension directory.
#[tauri::command]
pub async fn pick_plugin_source(app: AppHandle) -> Option<String> {
    let _dialog_guard = crate::state::NativeDialogGuard::acquire(&app);
    rfd::AsyncFileDialog::new()
        .pick_folder()
        .await
        .map(|handle| handle.path().to_string_lossy().to_string())
}

/// Validates a local extension directory and summarizes its manifest, preferences, and build state.
#[tauri::command]
pub async fn inspect_local_plugin(
    app: AppHandle,
    source: String,
) -> Result<PluginInspection, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_local_plugin_now(app, source))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

fn inspect_local_plugin_now(app: AppHandle, source: String) -> Result<PluginInspection, String> {
    let root = normalize_plugin_source(&source)?;
    let initial = inspect_plugin_dir(&root, None)?;
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable")?;
    let installed_version = store
        .plugins()
        .map_err(|_| "error.plugin.unavailable")?
        .into_iter()
        .find(|item| item.id == initial.id)
        .and_then(|item| item.version);
    drop(store);
    inspect_plugin_dir(&root, installed_version)
}

#[tauri::command]
pub async fn install_plugin(app: AppHandle, source: String) -> Result<Plugin, String> {
    tauri::async_runtime::spawn_blocking(move || install_local(app, source))
        .await
        .map_err(|_| "error.plugin.install_failed")?
}

#[tauri::command]
pub async fn install_plugin_and_enable(
    app: AppHandle,
    source: String,
    enable: bool,
) -> Result<Plugin, String> {
    tauri::async_runtime::spawn_blocking(move || install_local_with_state(app, source, enable))
        .await
        .map_err(|_| "error.plugin.install_failed")?
}

pub(crate) fn install_local(app: AppHandle, source: String) -> Result<Plugin, String> {
    install_local_with_state(app, source, false)
}

fn install_local_with_state(
    app: AppHandle,
    source: String,
    enable: bool,
) -> Result<Plugin, String> {
    let root = normalize_plugin_source(&source)?;
    let state = app.state::<AppState>();
    if restricted_runtime() {
        return Err("error.plugin.trusted_only".into());
    }
    let _operation = state
        .plugin_lifecycle
        .lock()
        .map_err(|_| "error.plugin.unavailable")?;
    let store = flickdash_core::store::Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    let plugin = registry.install(&root).map_err(|error| error.to_string())?;
    drop(store);
    refresh_locked(&app, &plugin.id, Some(enable))?;
    Ok(plugin)
}

#[tauri::command]
pub async fn set_plugin_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    // Rebuilding the command index after toggling an extension touches the
    // database and the plugin folder; keep it off the window thread.
    tauri::async_runtime::spawn_blocking(move || refresh_plugin(&app, &id, Some(enabled)))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

#[tauri::command]
pub async fn uninstall_plugin(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || refresh_plugin(&app, &id, None))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

/// The preference definitions of one installed extension.
///
/// The manifest of the extension is the only source: the panel asks for the
/// fields of an extension instead of guessing them. An extension that is
/// not installed is reported as `error.plugin.not_found`, a manifest that
/// cannot be read as `error.plugin.manifest_invalid`.
#[tauri::command]
pub async fn plugin_preferences_manifest(app: AppHandle, id: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || plugin_preferences_manifest_now(app, id))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

fn plugin_preferences_manifest_now(app: AppHandle, id: String) -> Result<Value, String> {
    if id.trim().is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("error.plugin.not_found".into());
    }
    let state = app.state::<AppState>();
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable")?;
        let installed = store
            .plugins()
            .map_err(|_| "error.plugin.unavailable")?
            .iter()
            .any(|item| item.id == id);
        if !installed {
            return Err("error.plugin.not_found".into());
        }
    }
    let root = state.data_dir.join("plugins").join(&id);
    preferences_manifest(&root, &id)
}

/// Reads the manifest of an extension and hands out its fields.
fn preferences_manifest(root: &Path, id: &str) -> Result<Value, String> {
    let path = root.join("package.json");
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "error.plugin.not_found")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("error.plugin.manifest_invalid".into());
    }
    let raw = std::fs::read_to_string(&path).map_err(|_| "error.plugin.manifest_invalid")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.manifest_invalid")?;
    if manifest.name != id {
        return Err("error.plugin.manifest_invalid".into());
    }
    Ok(manifest.preferences_payload())
}

fn restricted_runtime() -> bool {
    cfg!(windows) && !(cfg!(debug_assertions) && std::env::var_os("FLICKDASH_SELFTEST").is_some())
}

pub(crate) fn check_trusted_root(
    state: &AppState,
    store: &flickdash_core::store::Store,
    id: &str,
    root: &Path,
) -> Result<(), String> {
    if !restricted_runtime() {
        return Ok(());
    }
    let approved = store
        .get_setting(&format!("verified.plugin.{id}"))
        .map_err(|_| "error.database.unavailable")?;
    if root != state.data_dir.join("plugins").join(id)
        || approved.is_none()
        || flickdash_core::registry::package_fingerprint(root).ok() != approved
    {
        return Err("error.plugin.trusted_only".into());
    }
    Ok(())
}

pub(crate) fn refresh_plugin(
    app: &AppHandle,
    id: &str,
    enabled: Option<bool>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _operation = state
        .plugin_lifecycle
        .lock()
        .map_err(|_| "error.plugin.unavailable")?;
    refresh_locked(app, id, enabled)
}

pub(crate) fn refresh_locked(
    app: &AppHandle,
    id: &str,
    enabled: Option<bool>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = flickdash_core::store::Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    if enabled == Some(true) {
        check_trusted_root(&state, &store, id, &state.data_dir.join("plugins").join(id))?;
        #[cfg(target_os = "windows")]
        if flickdash_platform::sandbox::sandbox_enabled(
            std::env::var("FLICKDASH_PLUGIN_SANDBOX").ok().as_deref(),
        ) {
            // The installed tree was moved in from staging and did not inherit
            // the container ACE that covers plugins/, so grant it explicitly.
            flickdash_platform::sandbox::grant_plugin_read_access(
                &state.data_dir.join("plugins").join(id),
            )
            .map_err(|_| "error.plugin.sandbox_unavailable")?;
        }
    }
    registry
        .set_enabled(id, enabled.unwrap_or(false))
        .map_err(|_| "error.plugin.unavailable")?;
    if enabled != Some(true) {
        stop_sessions_of(app, id);
    }
    let additions = if enabled == Some(true) {
        registry.commands().map_err(|_| "error.plugin.unavailable")?.into_iter().filter(|command| {
            matches!(&command.payload, CommandPayload::Plugin { extension, .. } if extension == id)
        }).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let count = {
        let db = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable")?;
        let aliases = db.aliases().map_err(|_| "error.database.unavailable")?;
        drop(db);
        let mut index = state.index.write().map_err(|_| "error.index.unavailable")?;
        let mut commands = index.commands().iter().filter(|command| {
            !matches!(&command.payload, CommandPayload::Plugin { extension, .. } if extension.eq_ignore_ascii_case(id))
        }).cloned().collect::<Vec<_>>();
        commands.extend(additions);
        index.replace(commands);
        index.set_aliases(&crate::state::alias_map(&aliases));
        index.len()
    };
    state.icon_cache.invalidate();
    let _ = app.emit("launcher://index-updated", count);
    if enabled.is_none() {
        if let Ok(mut hosts) = state.oauth_hosts.lock() {
            hosts.remove(id);
        }
        // Keep a disabled, retryable installation until the credential backend succeeds.
        uninstall_after_cleanup(state.secret_store.as_ref(), id, || {
            store
                .set_setting(&format!("verified.plugin.{id}"), "")
                .map_err(|_| "error.save_failed")?;
            registry
                .uninstall(id)
                .map_err(|_| "error.plugin.unavailable".to_string())
        })?;
    }
    Ok(())
}

fn uninstall_after_cleanup(
    secrets: &dyn flickdash_core::secrets::SecretStore,
    id: &str,
    uninstall: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    crate::preferences::erase_extension_secrets(secrets, id)
        .map_err(|_| "error.plugin.credential_cleanup")?;
    uninstall()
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
    state.network_calls.cancel_session(session_id);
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

pub fn stop_active_session(app: &AppHandle) {
    let state = app.state::<AppState>();
    let session = state
        .active_session
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(session_id) = session {
        cancel_confirms_for_session(app, &session_id);
        state.network_calls.cancel_session(&session_id);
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
        RuntimeMessage::CancelHostCall {
            session_id,
            call_id,
        } => {
            state.network_calls.cancel(&session_id, call_id);
        }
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
        Capability::ClipboardReadContents => {
            let text = crate::commands::read_clipboard(app, state)?;
            // The whole clipboard as one object. Only the text is filled in:
            // an image or a rich flavour would need the platform layer to hand
            // over bytes, which it does not do for a plugin yet.
            Ok(serde_json::json!({ "text": text }))
        }
        Capability::ClipboardPaste => {
            let text = string_argument(args, "text")?;
            crate::commands::write_clipboard(app, state, text)?;
            if !state.simulated_clipboard {
                crate::tools::paste_checked(
                    state,
                    crate::tools::paste_target(state),
                    crate::tools::clipboard_version()?,
                )?;
            }
            Ok(Value::Null)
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
        Capability::PopToRoot => {
            let clear_search_bar = args
                .first()
                .and_then(|value| value.get("clearSearchBar"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let _ = app.emit(
                "launcher://pop-to-root",
                json!({
                    "sessionId": session_id,
                    "clearSearchBar": clear_search_bar,
                }),
            );
            Ok(Value::Null)
        }
        Capability::StorageGet
        | Capability::StorageSet
        | Capability::StorageRemove
        | Capability::StorageAll => {
            let _guard = state.index.read().map_err(|_| "error.index.unavailable")?;
            let extension = state
                .plugin_host
                .session_extension(session_id)
                .ok_or_else(|| "error.plugin.unknown_session".to_string())?;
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
            crate::settings_window::request_open(
                app,
                Some("extension".to_string()),
                Some(extension.clone()),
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
            crate::settings_window::request_open(
                app,
                Some("extension".to_string()),
                Some(extension.clone()),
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
            state.browser_tabs.require_connected()?;
            Ok(serde_json::to_value(state.browser_tabs.get_tabs())
                .unwrap_or_else(|_| serde_json::json!([])))
        }
        Capability::BrowserExtensionGetFrontmostTab => {
            state.browser_tabs.require_connected()?;
            Ok(serde_json::to_value(state.browser_tabs.get_frontmost_tab())
                .unwrap_or(serde_json::Value::Null))
        }
        Capability::GetSelectedText => match flickdash_platform::selection::selected_text() {
            Ok(text) => Ok(text.map(Value::String).unwrap_or(Value::Null)),
            Err(error) => Err(map_selection_error(error)),
        },
        Capability::GetSelectedFinderItems => {
            match flickdash_platform::selection::selected_finder_items() {
                Ok(items) => {
                    let rows: Vec<Value> = items
                        .into_iter()
                        .map(|item| json!({ "path": item.path, "name": item.name }))
                        .collect();
                    Ok(Value::Array(rows))
                }
                Err(error) => Err(map_selection_error(error)),
            }
        }
        Capability::WindowManagementGetWindows => window_list(),
        Capability::WindowManagementGetActiveWindow => active_window(),
        Capability::WindowManagementSetWindowBounds => set_window_bounds(args),
        Capability::WindowManagementGetDesktops => Err(ERR_WINDOW_UNSUPPORTED.to_string()),
        Capability::NetworkFetch => {
            crate::network::fetch(args, &crate::network::Cancellation::new())
        }
        Capability::SecretsGet
        | Capability::SecretsSet
        | Capability::SecretsDelete
        | Capability::SecretsList => execute_secrets(state, session_id, capability, args),
    }
}

/// Stable error code for a selection the platform could not read.
fn map_selection_error(error: flickdash_platform::selection::SelectionError) -> String {
    use flickdash_platform::selection::SelectionError;
    match error {
        SelectionError::Unsupported => "error.selection.unsupported".to_string(),
        SelectionError::PermissionDenied => "error.selection.permission_denied".to_string(),
        SelectionError::NotFound => "error.selection.not_found".to_string(),
        SelectionError::Backend => "error.selection.failed".to_string(),
    }
}

/// Stable error code for a window operation the platform could not perform.
const ERR_WINDOW_UNSUPPORTED: &str = "error.window.unsupported";

/// Whether the host may move real windows.
fn window_operations_enabled() -> bool {
    flickdash_platform::window_ops::window_ops_enabled(None)
}

/// Lists the windows of the active desktop.
fn window_list() -> Result<Value, String> {
    let windows = flickdash_platform::window_ops::list_windows(window_operations_enabled())
        .map_err(crate::window_bridge::map_window_op_error)?;
    let rows: Vec<Value> = windows.into_iter().map(window_value).collect();
    Ok(Value::Array(rows))
}

/// Returns the window that currently has the focus.
fn active_window() -> Result<Value, String> {
    let window = flickdash_platform::window_ops::active_window(window_operations_enabled())
        .map_err(crate::window_bridge::map_window_op_error)?;
    Ok(window.map(window_value).unwrap_or(Value::Null))
}

/// Converts a native window into the shape the plugin runtime expects.
fn window_value(window: flickdash_platform::window_ops::NativeWindowInfo) -> Value {
    json!({
        "id": window.id,
        "title": window.title,
        "minimized": window.minimized,
        "bounds": {
            "x": window.bounds.x,
            "y": window.bounds.y,
            "width": window.bounds.width,
            "height": window.bounds.height,
        }
    })
}

/// Moves or resizes a window.
fn set_window_bounds(args: &[Value]) -> Result<Value, String> {
    let window_id = args
        .first()
        .and_then(|value| value.get("windowId"))
        .and_then(|value| value.as_u64())
        .ok_or_else(|| "error.window.invalid_rect".to_string())?;
    let bounds = args
        .first()
        .and_then(|value| value.get("bounds"))
        .ok_or_else(|| "error.window.invalid_rect".to_string())?;
    let coordinate = |key: &str| -> Result<i32, String> {
        bounds
            .get(key)
            .and_then(|value| value.as_i64())
            .and_then(|value| i32::try_from(value).ok())
            .ok_or_else(|| "error.window.invalid_rect".to_string())
    };
    let extent = |key: &str| -> Result<u32, String> {
        bounds
            .get(key)
            .and_then(|value| value.as_u64())
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| *value > 0)
            .ok_or_else(|| "error.window.invalid_rect".to_string())
    };
    let target = flickdash_platform::window_ops::WindowRect::new(
        coordinate("x")?,
        coordinate("y")?,
        extent("width")?,
        extent("height")?,
    );
    let display = flickdash_platform::window_ops::DisplayGeometry::new("active", target, 1.0);
    let result = flickdash_platform::window_ops::set_window_bounds(
        window_operations_enabled(),
        window_id,
        &target,
        &display,
    )
    .map_err(crate::window_bridge::map_window_op_error)?;
    Ok(json!({
        "applied": result.applied,
        "dryRun": result.dry_run,
        "bounds": {
            "x": result.target.x,
            "y": result.target.y,
            "width": result.target.width,
            "height": result.target.height,
        }
    }))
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
            .map_err(|_| "error.index.unavailable".to_string())?;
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
                    .map_err(|_| "error.plugin.session_unavailable".to_string())?;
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

/// Checks the manifest declaration, the per-install grant table and the
/// network destination allowlist for one host call.
fn authorize_host_call(
    state: &AppState,
    session_id: &str,
    capability: Capability,
    args: &[Value],
) -> Result<(), String> {
    let extension = session_extension(state, session_id)?;
    let entry = state
        .plugin_host
        .session_entry(session_id)
        .ok_or_else(|| "error.plugin.unknown_session".to_string())?;
    let root = Path::new(&entry)
        .parent()
        .ok_or_else(|| "error.plugin.invalid_entry".to_string())?;
    let raw = std::fs::read_to_string(root.join("package.json"))
        .map_err(|_| "error.plugin.manifest_missing".to_string())?;
    let manifest =
        ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.manifest_invalid".to_string())?;
    if !manifest.name.eq_ignore_ascii_case(&extension) {
        return Err("error.plugin.manifest_invalid".into());
    }
    let policy = PermissionPolicy::from_manifest(&manifest);
    let required = policy
        .authorizes(capability)
        .map_err(|error| error.to_string())?;
    let installed_grant = match (policy.is_explicit(), required) {
        (true, Some(permission)) => {
            let store = state
                .store
                .lock()
                .map_err(|_| "error.database.unavailable".to_string())?;
            let installed = store
                .plugins()
                .map_err(|_| "error.plugin.unavailable".to_string())?
                .iter()
                .any(|plugin| plugin.id.eq_ignore_ascii_case(&extension));
            if installed {
                Some(
                    store
                        .plugin_permission_allowed(&extension, permission.as_str())
                        .map_err(|_| "error.plugin.unavailable".to_string())?
                        .unwrap_or(false),
                )
            } else {
                // Developer plugins loaded from a dedicated directory are
                // trusted local builds; they still need an explicit manifest
                // declaration, checked above.
                None
            }
        }
        _ => None,
    };
    authorize_policy(&policy, required, installed_grant, capability, args)
}

fn authorize_policy(
    policy: &PermissionPolicy,
    required: Option<Permission>,
    installed_grant: Option<bool>,
    capability: Capability,
    args: &[Value],
) -> Result<(), String> {
    if policy.is_explicit() {
        if let Some(permission) = required {
            if installed_grant == Some(false) {
                return Err(format!("error.permission.denied: {}", permission.as_str()));
            }
        }
    }
    if capability == Capability::NetworkFetch {
        let url = args
            .first()
            .and_then(|value| value.get("url"))
            .and_then(|value| value.as_str())
            .ok_or_else(|| "error.network.invalid_url".to_string())?;
        policy
            .authorizes_url(url)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn secret_key(args: &[Value]) -> Result<String, String> {
    args.first()
        .and_then(|value| value.get("key"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .ok_or_else(|| "error.secret.invalid_name".to_string())
}

fn execute_secrets(
    state: &AppState,
    session_id: &str,
    capability: Capability,
    args: &[Value],
) -> Result<Value, String> {
    let extension = session_extension(state, session_id)?;
    let store = state.secret_store.as_ref();
    match capability {
        Capability::SecretsGet => {
            let key = secret_key(args)?;
            match store.get(&extension, &key) {
                Ok(value) => Ok(Value::String(value.expose_owned())),
                Err(flickdash_core::secrets::SecretError::NotFound) => Ok(Value::Null),
                Err(error) => Err(error.to_string()),
            }
        }
        Capability::SecretsSet => {
            let key = secret_key(args)?;
            let value = string_argument(args, "value")?;
            store
                .put(&extension, &key, &value)
                .map_err(|error| error.to_string())?;
            Ok(Value::Null)
        }
        Capability::SecretsDelete => {
            let key = secret_key(args)?;
            store
                .delete(&extension, &key)
                .map_err(|error| error.to_string())?;
            Ok(Value::Null)
        }
        Capability::SecretsList => {
            store
                .list(&extension)
                .map(|keys| json!(keys))
                .or_else(|error| match error {
                    flickdash_core::secrets::SecretError::NotFound => Ok(json!([])),
                    other => Err(other.to_string()),
                })
        }
        _ => Err("error.plugin.unknown_capability".to_string()),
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
    if !state.plugin_host.has_session(session_id) {
        let _ = state.plugin_host.respond(
            session_id,
            call_id,
            false,
            None,
            Some("error.plugin.unknown_session".to_string()),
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
    // A credential write and the final erase on uninstall must never cross.
    let _operation = if matches!(
        capability,
        Capability::SecretsSet
            | Capability::SecretsDelete
            | Capability::OAuthSetTokens
            | Capability::OAuthRemoveTokens
    ) {
        let Ok(guard) = state.plugin_lifecycle.lock() else {
            let _ = state.plugin_host.respond(
                session_id,
                call_id,
                false,
                None,
                Some("error.plugin.unavailable".into()),
            );
            return;
        };
        if !state.plugin_host.has_session(session_id) {
            return;
        }
        Some(guard)
    } else {
        None
    };
    if let Err(error) = authorize_host_call(&state, session_id, capability, args) {
        log_line("debug", "host call denied by permission policy");
        let _ = state
            .plugin_host
            .respond(session_id, call_id, false, None, Some(error));
        return;
    }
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
    if capability == Capability::NetworkFetch {
        let call = state.network_calls.begin(session_id, call_id);
        let cancel = call.cancellation();
        let handle = app.clone();
        let sid = session_id.to_string();
        let request_args = args.to_vec();
        std::thread::spawn(move || {
            let state = handle.state::<AppState>();
            let result = crate::network::fetch(&request_args, &cancel);
            let was_cancelled = cancel.is_cancelled();
            drop(call);
            if was_cancelled {
                return;
            }
            match result {
                Ok(value) => {
                    let _ = state
                        .plugin_host
                        .respond(&sid, call_id, true, Some(value), None);
                }
                Err(error) => {
                    let _ = state
                        .plugin_host
                        .respond(&sid, call_id, false, None, Some(error));
                }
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
    use serde_json::json;

    #[test]
    fn failed_credential_erasure_prevents_removal_and_reinstall_starts_clean() {
        use flickdash_core::secrets::{InMemorySecretStore, SecretStore, SystemKeychainStore};
        let unavailable = SystemKeychainStore::new();
        assert_eq!(
            uninstall_after_cleanup(&unavailable, "demo", || panic!("uninstall ran")),
            Err("error.plugin.credential_cleanup".into())
        );
        let vault = InMemorySecretStore::new();
        vault.put("demo", "sample", "synthetic").unwrap();
        vault.put("other", "sample", "synthetic").unwrap();
        uninstall_after_cleanup(&vault, "demo", || {
            assert!(vault.get("demo", "sample").is_err());
            Ok(())
        })
        .unwrap();
        assert!(vault.get("other", "sample").is_ok());
    }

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

    /// A folder of its own for one test, so the cases never share a file.
    fn manifest_folder(name: &str) -> std::path::PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "prefs-manifest-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_manifest_reports_the_fields_of_an_installed_extension() {
        let root = manifest_folder("present");
        std::fs::write(
            root.join("package.json"),
            r#"{
                "name": "present",
                "title": "Present",
                "preferences": [
                    {"name": "host", "type": "textfield", "required": true,
                     "label": "Host", "placeholder": "https://example.invalid"},
                    {"name": "every", "type": "checkbox", "default": true}
                ],
                "commands": [
                    {"name": "sync", "title": "Sync",
                     "preferences": [{"name": "mode", "type": "dropdown",
                                       "data": [{"title": "Fast", "value": "fast"}]}]}
                ]
            }"#,
        )
        .unwrap();

        let payload = preferences_manifest(&root, "present").unwrap();
        assert_eq!(payload["name"], "present");
        assert_eq!(payload["title"], "Present");
        assert_eq!(payload["preferences"][0]["type"], "textfield");
        assert_eq!(payload["preferences"][0]["required"], true);
        assert_eq!(payload["preferences"][0]["label"], "Host");
        assert_eq!(payload["preferences"][1]["default"], true);
        assert_eq!(payload["commands"][0]["preferences"][0]["type"], "dropdown");
        assert_eq!(
            payload["commands"][0]["preferences"][0]["data"][0]["value"],
            "fast"
        );
    }

    #[test]
    fn an_extension_without_a_manifest_is_not_found() {
        let root = manifest_folder("absent");
        assert_eq!(
            preferences_manifest(&root, "absent").unwrap_err(),
            "error.plugin.not_found"
        );
    }

    #[test]
    fn a_broken_manifest_is_refused() {
        let root = manifest_folder("broken");
        std::fs::write(root.join("package.json"), "{ not json").unwrap();
        assert_eq!(
            preferences_manifest(&root, "broken").unwrap_err(),
            "error.plugin.manifest_invalid"
        );

        let other = manifest_folder("other-name");
        std::fs::write(
            other.join("package.json"),
            r#"{"name":"somebody-else","preferences":[]}"#,
        )
        .unwrap();
        assert_eq!(
            preferences_manifest(&other, "other-name").unwrap_err(),
            "error.plugin.manifest_invalid"
        );
    }

    #[test]
    fn inspect_reports_build_state_and_preferences() {
        let root = manifest_folder("inspect-unbuilt");
        std::fs::write(
            root.join("package.json"),
            r#"{
                "name": "demo-ext",
                "title": "Demo Ext",
                "version": "1.2.0",
                "preferences": [{"name": "token", "type": "password", "required": true}],
                "commands": [{"name": "run", "title": "Run", "preferences": [{"name": "mode", "type": "textfield"}]}]
            }"#,
        )
        .unwrap();
        let unbuilt = inspect_plugin_dir(&root, Some("1.0.0".to_string())).unwrap();
        assert_eq!(unbuilt.id, "demo-ext");
        assert_eq!(unbuilt.title, "Demo Ext");
        assert_eq!(unbuilt.version, "1.2.0");
        assert_eq!(unbuilt.command_count, 1);
        assert_eq!(unbuilt.preference_count, 2);
        assert!(unbuilt.has_required_preference);
        assert!(!unbuilt.built);
        assert_eq!(unbuilt.missing_entries, vec!["run"]);
        assert!(unbuilt.already_installed);
        assert_eq!(unbuilt.installed_version.as_deref(), Some("1.0.0"));

        std::fs::create_dir_all(root.join("dist")).unwrap();
        std::fs::write(root.join("dist").join("run.js"), "module.exports = {};").unwrap();
        let built = inspect_plugin_dir(&root, None).unwrap();
        assert!(built.built);
        assert!(built.missing_entries.is_empty());
        assert!(!built.already_installed);
    }

    fn native_policy(permissions: &str, network: &str) -> PermissionPolicy {
        let raw = format!(
            r#"{{"name":"native","sdk":"@flickdash/api","permissions":{permissions},"network":{network},"commands":[{{"name":"run"}}]}}"#
        );
        PermissionPolicy::from_manifest(&ExtensionManifest::parse(&raw).unwrap())
    }

    #[test]
    fn host_permission_gate_denies_undeclared_and_revoked_capabilities() {
        let policy = native_policy(r#"["network"]"#, r#"["api.example.com"]"#);
        let required = policy.authorizes(Capability::NetworkFetch).unwrap();
        assert!(authorize_policy(
            &policy,
            required,
            Some(true),
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com/v1"})]
        )
        .is_ok());
        assert!(authorize_policy(
            &policy,
            required,
            Some(false),
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com/v1"})]
        )
        .unwrap_err()
        .starts_with("error.permission.denied"));
        assert!(authorize_policy(
            &policy,
            required,
            Some(true),
            Capability::NetworkFetch,
            &[json!({"url": "https://evil.example/v1"})]
        )
        .unwrap_err()
        .starts_with("error.permission.network_domain"));
        assert!(policy
            .authorizes(Capability::ClipboardCopy)
            .unwrap_err()
            .to_string()
            .starts_with("error.permission.denied"));
    }

    #[test]
    fn host_permission_gate_allows_declared_dev_plugin_but_not_missing_grant() {
        let policy = native_policy(r#"["clipboard.write","storage"]"#, "[]");
        let required = policy.authorizes(Capability::ClipboardCopy).unwrap();
        assert_eq!(required, Some(Permission::ClipboardWrite));
        assert!(authorize_policy(
            &policy,
            required,
            None,
            Capability::ClipboardCopy,
            &[json!({"text": "synthetic"})]
        )
        .is_ok());
        assert!(authorize_policy(
            &policy,
            required,
            Some(false),
            Capability::ClipboardCopy,
            &[json!({"text": "synthetic"})]
        )
        .is_err());
    }
}
