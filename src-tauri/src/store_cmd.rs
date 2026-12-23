use std::path::Path;

use flickdash_core::registry::Registry;
use flickdash_core::store_registry::{
    filter_extensions, install_status, parse_and_validate_registry, verify_archive_bytes,
    StoreExtensionView, DEFAULT_ALLOWED_HOSTS, DEFAULT_REGISTRY_URL,
};
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreConfig {
    pub default_registry_url: &'static str,
    pub allowed_hosts: &'static [&'static str],
}

#[tauri::command]
pub fn store_get_config() -> StoreConfig {
    StoreConfig {
        default_registry_url: DEFAULT_REGISTRY_URL,
        allowed_hosts: DEFAULT_ALLOWED_HOSTS,
    }
}

#[tauri::command]
pub fn store_search_extensions(
    registry_json: String,
    query: Option<String>,
    category: Option<String>,
    platform: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<StoreExtensionView>, String> {
    let registry = parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
        .map_err(|err| err.to_string())?;
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let installed = store.plugins().unwrap_or_default();
    let matches = filter_extensions(
        &registry,
        query.as_deref().unwrap_or(""),
        category.as_deref(),
        platform.as_deref(),
    );
    Ok(matches
        .into_iter()
        .map(|ext| {
            let (status, installed_version) = install_status(ext, &installed);
            StoreExtensionView {
                extension: ext.clone(),
                status,
                installed_version,
            }
        })
        .collect())
}

#[tauri::command]
pub fn store_verify_and_install_local(
    local_dir: String,
    archive_bytes: Vec<u8>,
    expected_sha256: String,
    expected_size_bytes: usize,
    state: State<'_, AppState>,
) -> Result<String, String> {
    verify_archive_bytes(&archive_bytes, &expected_sha256, expected_size_bytes)
        .map_err(|err| err.to_string())?;
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    let plugin = registry
        .install(Path::new(&local_dir))
        .map_err(|err| err.to_string())?;
    Ok(plugin.id)
}

#[tauri::command]
pub fn store_uninstall_extension(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    registry.uninstall(&id).map_err(|err| err.to_string())
}
