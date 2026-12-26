use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flickdash_core::registry::Registry;
use flickdash_core::store_registry::{
    filter_extensions, install_status, parse_and_validate_registry, validate_archive_url,
    verify_archive_bytes, StoreExtensionView, DEFAULT_ALLOWED_HOSTS, DEFAULT_REGISTRY_URL,
    MAX_ARCHIVE_BYTES, MAX_REGISTRY_BYTES,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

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

fn archive_suffix(url: &str) -> &'static str {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        ".tar.gz"
    } else if path.ends_with(".tar") {
        ".tar"
    } else {
        ".zip"
    }
}

fn download_archive(url: &str) -> Result<Vec<u8>, String> {
    validate_archive_url(url, DEFAULT_ALLOWED_HOSTS).map_err(|err| err.to_string())?;
    let response = ureq::get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|err| format!("error.store.download_failed: {err}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take((MAX_ARCHIVE_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("error.store.download_failed: {err}"))?;
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err("error.store.archive_too_large".to_string());
    }
    Ok(bytes)
}

fn fetch_registry(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("error.store.https_only".to_string());
    }
    let response = ureq::get(trimmed)
        .timeout(std::time::Duration::from_secs(15))
        .call()
        .map_err(|err| format!("error.store.fetch_failed: {err}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take((MAX_REGISTRY_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("error.store.fetch_failed: {err}"))?;
    if bytes.len() > MAX_REGISTRY_BYTES {
        return Err("error.store.registry_too_large".to_string());
    }
    String::from_utf8(bytes).map_err(|err| format!("error.store.fetch_failed: {err}"))
}

#[tauri::command]
pub async fn store_fetch_registry(url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || fetch_registry(&url))
        .await
        .map_err(|_| "error.store.fetch_failed".to_string())?
}

fn write_staging_archive(data_dir: &Path, url: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let staging = data_dir.join("plugin-staging");
    std::fs::create_dir_all(&staging)
        .map_err(|err| format!("error.store.install_failed: {err}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let suffix = archive_suffix(url);
    let path = staging.join(format!("store-{}-{stamp}{suffix}", std::process::id()));
    std::fs::write(&path, bytes).map_err(|err| format!("error.store.install_failed: {err}"))?;
    Ok(path)
}

/// Downloads a verified extension archive from an allowlisted HTTPS host and
/// installs it into the local plugin registry.
#[tauri::command]
pub async fn store_install_remote(
    app: AppHandle,
    archive_url: String,
    expected_sha256: String,
    expected_size_bytes: usize,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = download_archive(&archive_url)?;
        verify_archive_bytes(&bytes, &expected_sha256, expected_size_bytes)
            .map_err(|err| err.to_string())?;
        let state = app.state::<AppState>();
        let temp_path = write_staging_archive(&state.data_dir, &archive_url, &bytes)?;
        let install_result = {
            let store = state
                .store
                .lock()
                .map_err(|_| "store is poisoned".to_string())?;
            let registry = Registry {
                store: &store,
                data: &state.data_dir,
            };
            registry
                .install(&temp_path)
                .map_err(|err| format!("error.store.install_failed: {err}"))
        };
        let _ = std::fs::remove_file(&temp_path);
        let plugin = install_result?;
        crate::plugin::refresh_plugin(&app, &plugin.id, Some(false))?;
        Ok(plugin.id)
    })
    .await
    .map_err(|_| "error.store.install_failed".to_string())?
}

#[tauri::command]
pub fn store_uninstall_extension(app: AppHandle, id: String) -> Result<(), String> {
    crate::plugin::refresh_plugin(&app, &id, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_suffix_handles_common_extensions_and_queries() {
        assert_eq!(
            archive_suffix("https://github.com/org/repo/releases/download/v1/ext.tar.gz?foo=bar"),
            ".tar.gz"
        );
        assert_eq!(archive_suffix("https://github.com/ext.tgz"), ".tar.gz");
        assert_eq!(archive_suffix("https://github.com/ext.tar"), ".tar");
        assert_eq!(archive_suffix("https://github.com/ext.zip?raw=1"), ".zip");
        assert_eq!(archive_suffix("https://github.com/ext.bin"), ".zip");
    }

    #[test]
    fn download_archive_rejects_disallowed_urls_before_connecting() {
        assert!(download_archive("http://github.com/ext.zip").is_err());
        assert!(download_archive("https://evil.example.com/ext.zip").is_err());
    }

    #[test]
    fn fetch_registry_rejects_non_https_urls_before_connecting() {
        assert_eq!(
            fetch_registry("http://example.com/registry.json"),
            Err("error.store.https_only".to_string())
        );
        assert_eq!(
            fetch_registry("   "),
            Err("error.store.https_only".to_string())
        );
    }

    #[test]
    fn write_staging_archive_writes_expected_bytes_under_plugin_staging() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!("flickdash-store-cmd-test-{stamp}"));
        let path = write_staging_archive(&base, "https://github.com/demo.tar.gz", b"payload")
            .expect("staging write should succeed");
        assert!(path.starts_with(base.join("plugin-staging")));
        assert!(path.to_string_lossy().ends_with(".tar.gz"));
        assert_eq!(std::fs::read(&path).unwrap(), b"payload");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(base.join("plugin-staging"));
        let _ = std::fs::remove_dir(base);
    }
}
