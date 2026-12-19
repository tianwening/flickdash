use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flickdash_core::fuzzy::Sensitivity;
use flickdash_core::host::{HostConfig, PluginHost};
use flickdash_core::index::{CommandIndex, UsageMap};
use flickdash_core::manifest::{ExtensionManifest, Platform};
use flickdash_core::model::{Command, PluginMode};
use flickdash_core::protocol::BootConfig;
use flickdash_core::storage::PluginStorage;
use flickdash_core::store::Store;
use flickdash_platform::FrontmostApp;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager};

pub const BUNDLE_ID: &str = "dev.flickdash.app";
pub const SESSION_TIMEOUT: Duration = Duration::from_secs(180);

pub struct AppState {
    pub store: Mutex<Store>,
    pub index: RwLock<CommandIndex>,
    pub usage: RwLock<UsageMap>,
    pub sensitivity: Sensitivity,
    pub plugin_host: PluginHost,
    pub plugin_storage: PluginStorage,
    pub plugin_dir: PathBuf,
    pub runtime_path: PathBuf,
    pub active_session: Mutex<Option<String>>,
    pub previous_app: Mutex<Option<FrontmostApp>>,
    pub shown_at: Mutex<Option<SystemTime>>,
    pub hotkey_error: Mutex<Option<String>>,
}

pub fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

fn resolve_runtime_path(app: &AppHandle) -> PathBuf {
    if let Some(value) = std::env::var_os("FLICKDASH_RUNTIME_PATH") {
        return PathBuf::from(value);
    }
    if let Ok(resource) = app
        .path()
        .resolve("plugin-runtime/runtime.cjs", BaseDirectory::Resource)
    {
        if resource.exists() {
            return resource;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugin-runtime/dist/runtime.cjs")
}

fn plugin_commands(directory: &Path) -> Vec<Command> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut commands = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path.join("package.json")) else {
            continue;
        };
        let Ok(manifest) = ExtensionManifest::parse(&text) else {
            continue;
        };
        for command in manifest.available_commands(Platform::current()) {
            let Ok(mode) = manifest.command_mode(command) else {
                continue;
            };
            if mode == PluginMode::MenuBar {
                continue;
            }
            let Ok(entry_path) = manifest.entry_path(&path, command) else {
                continue;
            };
            if !entry_path.is_file() {
                continue;
            }
            commands.push(Command::plugin(
                manifest.name.clone(),
                command.name.clone(),
                entry_path.to_string_lossy().to_string(),
                mode,
                command
                    .title
                    .clone()
                    .unwrap_or_else(|| command.name.clone()),
                Some(manifest.display_title().to_string()),
                command.keywords.clone(),
            ));
        }
    }
    commands
}

impl AppState {
    pub fn initialize(app: &AppHandle) -> Result<Self, String> {
        let data_dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&data_dir).map_err(|error| error.to_string())?;
        let store =
            Store::open(&data_dir.join("flickdash.sqlite3")).map_err(|error| error.to_string())?;

        let sensitivity = match store
            .get_setting("search.sensitivity")
            .ok()
            .flatten()
            .as_deref()
        {
            Some("low") => Sensitivity::Low,
            Some("high") => Sensitivity::High,
            _ => Sensitivity::Medium,
        };

        let plugin_dir = std::env::var_os("FLICKDASH_PLUGIN_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("plugins"));
        let runtime_path = resolve_runtime_path(app);
        let node_path = std::env::var_os("FLICKDASH_NODE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(if cfg!(target_os = "windows") {
                    "node.exe"
                } else {
                    "node"
                })
            });

        let usage = store.usage().unwrap_or_default();
        let cached = store.load_command_cache("app").unwrap_or_default();

        let plugin_host = PluginHost::new(HostConfig {
            node_path,
            runtime_path: runtime_path.clone(),
            session_timeout: SESSION_TIMEOUT,
            boot: BootConfig {
                platform: Platform::current().manifest_name().to_string(),
                locale: "en".into(),
                app_version: env!("CARGO_PKG_VERSION").into(),
                data_dir: Some(data_dir.to_string_lossy().to_string()),
            },
        });

        Ok(AppState {
            store: Mutex::new(store),
            index: RwLock::new(CommandIndex::new(cached)),
            usage: RwLock::new(usage),
            sensitivity,
            plugin_host,
            plugin_storage: PluginStorage::new(data_dir.join("plugin-storage")),
            plugin_dir,
            runtime_path,
            active_session: Mutex::new(None),
            previous_app: Mutex::new(None),
            shown_at: Mutex::new(None),
            hotkey_error: Mutex::new(None),
        })
    }
}

pub fn rebuild_index(app: &AppHandle) -> Result<usize, String> {
    let state = app.state::<AppState>();
    let mut seen = HashSet::new();
    let mut app_commands = Vec::new();
    for entry in flickdash_platform::scan_applications() {
        let command = Command::app(entry.path, entry.bundle_id, entry.title)
            .with_keywords(entry.keywords);
        if seen.insert(command.id.clone()) {
            app_commands.push(command);
        }
    }
    let mut commands = app_commands.clone();
    for command in plugin_commands(&state.plugin_dir) {
        if seen.insert(command.id.clone()) {
            commands.push(command);
        }
    }
    let count = commands.len();
    {
        let store = state.store.lock().map_err(|_| "store is poisoned".to_string())?;
        store
            .replace_command_cache("app", &app_commands, now_seconds())
            .map_err(|error| error.to_string())?;
    }
    state
        .index
        .write()
        .map_err(|_| "index is poisoned".to_string())?
        .replace(commands);
    Ok(count)
}
